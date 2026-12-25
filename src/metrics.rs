//! Wall-clock timings on the emulator. No synchronous file I/O while measuring.
use log::{error, info};
use std::{
    io::{self, Write},
    path::PathBuf,
    sync::{
        atomic::{AtomicU8, Ordering},
        Arc,
    },
    thread::JoinHandle,
    time::Instant,
};

const WARMUP: usize = 120;
const WINDOW: usize = 300;
pub const RUN: usize = 10_800;

const STATUS_IDLE: u8 = 0;
const STATUS_WRITING: u8 = 1;
const STATUS_SAVED: u8 = 2;
const STATUS_FAILED: u8 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum CaptureStatus {
    #[default]
    Unavailable,
    Recording(usize),
    Writing,
    Saved,
    Failed,
}

pub fn write_atomic(path: &PathBuf, content: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    let mut f = io::BufWriter::new(std::fs::File::create(&tmp)?);
    f.write_all(content)?;
    f.flush()?;
    std::fs::rename(tmp, path)
}

// Wall-clock subdivisions, all in ms. Retirement is from the preceding
// submission's slack, so all five measurements belong to the same interval.
#[derive(Default, Clone, Copy)]
pub struct Phases {
    pub retire: f64,
    pub fallback: bool,
    pub wait: f64,
    pub prepare: f64,
    pub acquire: f64,
    pub finish: f64,
}

struct Sample {
    phases: Phases,
    interval: f64,
    after_wait: f64,
    draw: f64,
    prior_gpu: Option<f64>,
    budget: f64,
}

pub struct Metrics {
    last: Option<Instant>,
    warmup: usize,
    samples: Vec<Sample>,
    window: u64,
    output: Option<PathBuf>,
    export_status: Arc<AtomicU8>,
    export_task: Option<JoinHandle<()>>,
}
impl Drop for Metrics {
    fn drop(&mut self) {
        if let Some(task) = self.export_task.take() {
            let _ = task.join();
        }
    }
}
fn percentile(sorted: &[f64], pct: usize) -> f64 {
    let idx = (sorted.len() * pct)
        .div_ceil(100)
        .saturating_sub(1)
        .min(sorted.len() - 1);
    sorted[idx]
}
fn mean_gpu(samples: &[Sample]) -> Option<f64> {
    let (sum, count) = samples
        .iter()
        .filter_map(|s| s.prior_gpu)
        .fold((0.0_f64, 0_usize), |(acc, n), v| (acc + v, n + 1));
    (count > 0).then(|| sum / count as f64)
}

impl Metrics {
    pub fn new(directory: Option<PathBuf>) -> Self {
        Self {
            last: None,
            warmup: 0,
            samples: Vec::with_capacity(RUN),
            window: 0,
            output: directory.map(|p| p.join("frames.csv")),
            export_status: Arc::new(AtomicU8::new(STATUS_IDLE)),
            export_task: None,
        }
    }
    pub fn progress(&self) -> CaptureStatus {
        if self.output.is_some() {
            return CaptureStatus::Recording(self.samples.len());
        }
        match self.export_status.load(Ordering::Acquire) {
            STATUS_WRITING => CaptureStatus::Writing,
            STATUS_SAVED => CaptureStatus::Saved,
            STATUS_FAILED => CaptureStatus::Failed,
            _ => CaptureStatus::Unavailable,
        }
    }
    pub fn reset(&mut self) {
        self.last = None;
        self.warmup = 0;
        self.samples.clear();
        self.window = 0;
    }

    pub fn submit(
        &mut self,
        now: Instant,
        after_wait: f64,
        draw: f64,
        prior_gpu: Option<f64>,
        period_ns: i64,
        phases: Phases,
    ) {
        let Some(last) = self.last.replace(now) else {
            return;
        };
        if self.warmup < WARMUP {
            self.warmup += 1;
            if self.warmup == WARMUP {
                info!("Warmup complete; sampling {RUN} consecutive frame intervals");
            }
            return;
        }
        self.samples.push(Sample {
            phases,
            interval: (now - last).as_secs_f64() * 1000.,
            after_wait,
            draw,
            prior_gpu,
            budget: period_ns as f64 / 1e6,
        });
        if !self.samples.len().is_multiple_of(WINDOW) {
            return;
        }
        self.window += 1;
        let batch = self.samples.last_chunk::<WINDOW>().unwrap();
        let mut times = batch.each_ref().map(|s| s.interval);
        times.sort_unstable_by(f64::total_cmp);
        let avg = times.iter().sum::<f64>() / WINDOW as f64;
        let slow = batch.iter().filter(|s| s.interval > 1.5 * s.budget).count();
        let draw = batch.iter().map(|s| s.draw).sum::<f64>() / WINDOW as f64;
        let gpu = mean_gpu(batch)
            .map(|mean| format!("{mean:.4}"))
            .unwrap_or_else(|| "NA".into());
        let fps = if avg > 0. { 1000. / avg } else { 0. };
        info!("BENCH window={} n={WINDOW} fps={fps:.3} mean_ms={avg:.4} p50_ms={:.4} p95_ms={:.4} p99_ms={:.4} max_ms={:.4} period_ms={:.4} over_1_5x={slow} draw_ms={draw:.4} gpu_ms={gpu}",
            self.window,percentile(&times,50),percentile(&times,95),percentile(&times,99),times[WINDOW-1],batch[0].budget);
        if self.samples.len() == RUN {
            if let Some(path) = self.output.take() {
                if let Some(prev) = self.export_task.take() {
                    let _ = prev.join();
                }
                let samples = std::mem::replace(&mut self.samples, Vec::with_capacity(RUN));
                let status = Arc::clone(&self.export_status);
                status.store(STATUS_WRITING, Ordering::Release);
                self.export_task = Some(std::thread::spawn(move || match export(path, &samples) {
                    Ok(()) => {
                        status.store(STATUS_SAVED, Ordering::Release);
                        info!("CSV_READY samples={RUN} files/frames.csv");
                    }
                    Err(e) => {
                        status.store(STATUS_FAILED, Ordering::Release);
                        error!("CSV export: {e}");
                    }
                }));
            } else {
                self.samples.clear();
            }
        }
    }
}

fn export(path: PathBuf, samples: &[Sample]) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    let mut f = io::BufWriter::new(std::fs::File::create(&tmp)?);
    writeln!(
        f,
        "interval,submit_interval_ms,predicted_period_ms,after_wait_ms,draw_ms,prior_image_gpu_ms,retire_ms,wait_ms,prepare_ms,acquire_ms,finish_ms,collect_in_draw"
    )?;
    for (i, s) in samples.iter().enumerate() {
        write!(
            f,
            "{},{:.6},{:.6},{:.6},{:.6},",
            i + 1,
            s.interval,
            s.budget,
            s.after_wait,
            s.draw
        )?;
        if let Some(ms) = s.prior_gpu {
            write!(f, "{ms:.6}")?;
        }
        let p = s.phases;
        writeln!(
            f,
            ",{:.6},{:.6},{:.6},{:.6},{:.6},{}",
            p.retire,
            p.wait,
            p.prepare,
            p.acquire,
            p.finish,
            u8::from(p.fallback)
        )?;
    }
    f.flush()?;
    std::fs::rename(tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nearest_rank_ignores_single_outlier_at_p99() {
        let mut values = [11.; 300];
        values[299] = 200.;
        assert_eq!(percentile(&values, 99), 11.);
        assert_eq!(percentile(&values, 100), 200.);
    }
    #[test]
    fn phase_csv_preserves_slow_samples_and_missing_gpu_time() {
        let file = std::env::temp_dir().join(format!("picospace-{}.csv", std::process::id()));
        let sample = Sample {
            interval: 29.25,
            budget: 16.666666,
            after_wait: 4.,
            draw: 1.,
            prior_gpu: None,
            phases: Phases {
                wait: 23.,
                prepare: 1.,
                acquire: 1.,
                finish: 1.,
                retire: 2.,
                fallback: true,
            },
        };
        export(file.clone(), &[sample]).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        std::fs::remove_file(file).unwrap();
        let mut lines = text.lines();
        assert_eq!(lines.next().unwrap().split(',').count(), 12);
        assert_eq!(lines.next().unwrap(), "1,29.250000,16.666666,4.000000,1.000000,,2.000000,23.000000,1.000000,1.000000,1.000000,1");
        assert!(lines.next().is_none());
    }

    #[test]
    fn warmup_and_full_window() {
        let mut m = Metrics::new(None);
        let start = Instant::now();
        for i in 0..=WARMUP + WINDOW {
            m.submit(
                start + std::time::Duration::from_millis(i as u64 * 10),
                0.3,
                0.1,
                None,
                10_000_000,
                Phases::default(),
            );
        }
        assert_eq!(m.window, 1);
        assert_eq!(m.samples.len(), WINDOW);
        assert_eq!(m.samples[0].interval, 10.);
        m.reset();
        assert!(m.last.is_none() && m.samples.is_empty());
    }
}

#[derive(Default)]
pub struct Hud {
    pub trace: std::collections::VecDeque<f32>,
    pub fps: f64,
    pub avg: f64,
    pub p95: f64,
    pub p99: f64,
    pub worst: f64,
    pub gpu: Option<f64>,
    pub cpu: f64,
    pub late90: u64,
    pub late60: u64,
    pub frames: u64,
    pub period: f64,
    pub sweep: Option<usize>,
    pub suite: bool,
    pub saved: bool,
    pub progress: usize,
    pub results: Vec<String>,
    batch: Vec<Sample>,
    last: Option<Instant>,
    pub capture: CaptureStatus,
}
impl Hud {
    pub fn steps(&self) -> usize {
        if self.suite {
            crate::bench::CASES
        } else {
            crate::bench::LOAD.len()
        }
    }
    pub fn warmup(&self) -> usize {
        if self.suite && self.sweep.is_some() {
            60
        } else {
            90
        }
    }
    pub fn samples(&self) -> usize {
        if self.suite && self.sweep.is_some() {
            180
        } else {
            600
        }
    }
    pub fn filename(&self) -> &'static str {
        if self.suite {
            "suite.csv"
        } else {
            "sweep.csv"
        }
    }
    pub fn begin_sweep(&mut self, suite: bool) {
        *self = Self::default();
        self.suite = suite;
        self.sweep = Some(0);
    }
    pub fn gap(&mut self) {
        self.last = None;
        self.progress = 0;
        self.batch.clear();
    }
    // During a sweep, discard warmup intervals after each scene change.
    pub fn frame(
        &mut self,
        now: Instant,
        after_wait: f64,
        draw: f64,
        prior_gpu: Option<f64>,
        budget: f64,
    ) -> Option<usize> {
        let last = self.last.replace(now)?;
        let dt = (now - last).as_secs_f64() * 1000.;
        self.progress += 1;
        if self.progress <= self.warmup() {
            return None;
        }
        self.frames += 1;
        self.worst = self.worst.max(dt);
        self.late90 += u64::from(dt > 11.6);
        self.late60 += u64::from(dt > 17.2);
        self.period = budget;
        if self.trace.len() >= 120 {
            self.trace.pop_front();
        }
        self.trace.push_back(dt as f32);
        self.batch.push(Sample {
            phases: Phases::default(),
            interval: dt,
            after_wait,
            draw,
            prior_gpu,
            budget,
        });
        if self.batch.len() == 1 || self.batch.len().is_multiple_of(12) {
            let recent = &self.batch[self.batch.len().saturating_sub(120)..];
            let n = recent.len() as f64;
            let mut sorted = [0.; 120];
            for (v, s) in sorted.iter_mut().zip(recent) {
                *v = s.interval;
            }
            let sorted = &mut sorted[..recent.len()];
            sorted.sort_unstable_by(f64::total_cmp);
            self.avg = sorted.iter().sum::<f64>() / n;
            self.fps = if self.avg > 0. { 1000. / self.avg } else { 0. };
            self.p95 = percentile(sorted, 95);
            self.p99 = percentile(sorted, 99);
            self.cpu = recent.iter().map(|s| s.after_wait).sum::<f64>() / n;
            self.gpu = mean_gpu(recent);
        }
        if self.batch.len() == self.samples() {
            if let Some(i) = self.sweep {
                let mut times: Vec<_> = self.batch.iter().map(|s| s.interval).collect();
                times.sort_unstable_by(f64::total_cmp);
                let n = times.len() as f64;
                let total_ms = times.iter().sum::<f64>();
                let fps = if total_ms > 0. {
                    n * 1000. / total_ms
                } else {
                    0.
                };
                let gpu = mean_gpu(&self.batch)
                    .map(|mean| format!("{mean:.3}"))
                    .unwrap_or_else(|| "NA".into());
                let label = if self.suite {
                    use crate::bench::{case, CULL, DIST, MATS, SHAPES};
                    let (s, m, d, l, c) = case(i);
                    format!(
                        "{},{},{},{:.2},{},{}",
                        i + 1,
                        SHAPES[s],
                        MATS[m],
                        DIST[d],
                        l,
                        CULL[c]
                    )
                } else {
                    crate::bench::LOAD[i].pow(2).to_string()
                };
                let row = format!(
                    "{},{fps:.2},{:.3},{:.3},{:.3},{:.3},{gpu}",
                    label,
                    percentile(&times, 95),
                    percentile(&times, 99),
                    times[times.len() - 1],
                    self.batch.iter().map(|s| s.after_wait).sum::<f64>() / n
                );
                info!("SWEEP {row}");
                self.results.push(row);
                self.sweep = (i + 1 < self.steps()).then_some(i + 1);
                self.gap();
                return Some(i + 1);
            }
            self.batch.drain(..self.batch.len() - 120);
        }
        None
    }
    pub fn csv(&self) -> String {
        format!(
            "{},fps,p95_ms,p99_ms,max_ms,after_wait_ms,prior_image_gpu_ms\n{}\n",
            if self.suite {
                "case,shape,material,distance_m,studio_hdr,cull"
            } else {
                "instances"
            },
            self.results.join("\n")
        )
    }
}
