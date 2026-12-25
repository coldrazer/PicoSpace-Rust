use crate::{
    bench::{Action::*, *},
    metrics::{CaptureStatus, Hud},
};
use glam::{Vec2, Vec3};
use std::f32::consts::{FRAC_PI_2, TAU};
include!(concat!(env!("OUT_DIR"), "/glyphs.rs"));

pub fn atlas_rgba() -> Vec<u8> {
    let glyph_rle = include_bytes!(concat!(env!("OUT_DIR"), "/glyphs.rle"));
    let ibl_rgb = include_bytes!(concat!(env!("OUT_DIR"), "/ibl.rgb"));
    let mut pixels = vec![0u8; 1024 * 768 * 4];
    let mut src = 0;
    let mut dst = 0;
    while src < glyph_rle.len() {
        let header = glyph_rle[src];
        src += 1;
        if header < 128 {
            let len = usize::from(header) + 1;
            for &b in &glyph_rle[src..src + len] {
                pixels[4 * dst] = b;
                dst += 1;
            }
            src += len;
        } else {
            let len = 257 - usize::from(header);
            let b = glyph_rle[src];
            src += 1;
            for _ in 0..len {
                pixels[4 * dst] = b;
                dst += 1;
            }
        }
    }
    debug_assert_eq!(dst, 1024 * 480);
    let mut offset = 0;
    for l in 0..=7 {
        let w = 512 >> l;
        let h = w / 2;
        let x = 1024 - 2 * w;
        for row in 0..h {
            for col in 0..w {
                let start = 4 * ((512 + row) * 1024 + x + col);
                pixels[start..start + 3].copy_from_slice(&ibl_rgb[offset..offset + 3]);
                offset += 3;
            }
        }
    }
    debug_assert_eq!(offset, ibl_rgb.len());
    pixels
}

pub const Z: f32 = 1.5;
const UNIT: f32 = Z / 860.;
pub fn project(p: Vec2) -> Vec2 {
    Vec2::new(900. + p.x / UNIT, 500. - p.y / UNIT)
}
fn world(x: f32, y: f32) -> Vec3 {
    Vec3::new((x - 900.) * UNIT, (500. - y) * UNIT, -Z)
}
const PANEL: u32 = 0x101c2c;
const LINE: u32 = 0x30445b;
const SOFT: u32 = 0x1e3249;
const WHITE: u32 = 0xf6fbff;
const TEXT: u32 = 0xb5c9dc;
const MUTED: u32 = 0x8faac3;
const CYAN: u32 = 0x5ae4fa;
const GREEN: u32 = 0x68edbb;
const ALERT: u32 = 0xff946f;
const DARK: u32 = 0x071520;
type Rect = [f32; 4];

#[derive(Clone, Copy)]
#[repr(C)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub attr: [f32; 3],
    pub data: [f32; 4],
}
impl Vertex {
    fn new(p: Vec3, c: u32, data: [f32; 4]) -> Self {
        Self {
            pos: p.to_array(),
            attr: [16, 8, 0].map(|s| ((c >> s) & 255u32) as f32 / 255.),
            data,
        }
    }
}
pub struct Button {
    rect: Rect,
    pub action: Action,
}
impl Button {
    pub fn contains(&self, p: Vec2) -> bool {
        let [x, y, w, h] = self.rect;
        (x..=x + w).contains(&p.x) && (y..=y + h).contains(&p.y)
    }
}

#[derive(Default)]
pub struct Ui {
    pub revision: u64,
    pub vertices: Vec<Vertex>,
    pub buttons: Vec<Button>,
    cursor: Option<Vec2>,
    pub world_end: u32,
}
fn glyph(c: char) -> [f32; 7] {
    GLYPHS[if c.is_ascii_graphic() {
        c as usize - 32
    } else {
        0
    }]
}
fn width(text: &str, size: f32) -> f32 {
    text.chars().map(|c| glyph(c)[6]).sum::<f32>() * size / 48.
}

impl Ui {
    fn polygon(&mut self, points: &[Vec3], c: u32) {
        let v = |p| Vertex::new(p, c, [0., 0., 2., 1.]);
        for i in 2..points.len() {
            self.vertices
                .extend([v(points[0]), v(points[i - 1]), v(points[i])]);
        }
    }
    fn rect(&mut self, [x, y, w, h]: Rect, c: u32) {
        self.polygon(
            &[
                world(x, y),
                world(x + w, y),
                world(x + w, y + h),
                world(x, y + h),
            ],
            c,
        );
    }
    fn round(&mut self, [x, y, w, h]: Rect, r: f32, c: u32) {
        let centers = [
            (x + w - r, y + h - r),
            (x + r, y + h - r),
            (x + r, y + r),
            (x + w - r, y + r),
        ];
        let pts: [Vec3; 24] = std::array::from_fn(|i| {
            let (a, b) = centers[i / 6];
            let angle = (i / 6) as f32 * FRAC_PI_2 + (i % 6) as f32 * FRAC_PI_2 / 5.;
            world(a + r * angle.cos(), b + r * angle.sin())
        });
        self.polygon(&pts, c);
    }
    fn line(&mut self, a: Vec2, b: Vec2, t: f32, c: u32) {
        let off = (b - a).normalize_or_zero().perp() * t * 0.5;
        self.polygon(
            &[a + off, b + off, b - off, a - off].map(|v| world(v.x, v.y)),
            c,
        );
    }
    fn label(&mut self, p: Vec3, unit: f32, size: f32, c: u32, s: &str) {
        let scale = unit * size / 48.;
        let mut base = p - Vec3::Y * size * unit * 0.34;
        for ch in s.chars() {
            let [u, v, w, h, minx, miny, adv] = glyph(ch);
            if w > 0. {
                let point = |x: f32, y: f32| {
                    Vertex::new(
                        base + Vec3::new(minx + x, miny + h - y, 0.) * scale,
                        c,
                        [u + x, v + y, 3., 1.],
                    )
                };
                let [a, b, d, e] = [
                    point(-1., -1.),
                    point(w + 1., -1.),
                    point(w + 1., h + 1.),
                    point(-1., h + 1.),
                ];
                self.vertices.extend([a, b, d, a, d, e]);
            }
            base.x += adv * scale;
        }
    }
    fn text(&mut self, x: f32, y: f32, size: f32, c: u32, s: &str) {
        self.label(world(x, y), UNIT, size, c, s);
    }
    fn center(&mut self, x: f32, y: f32, size: f32, c: u32, s: &str) {
        self.text(x - width(s, size) * 0.5, y, size, c, s);
    }
    fn end(&mut self, x: f32, y: f32, size: f32, c: u32, s: &str) {
        self.text(x - width(s, size), y, size, c, s);
    }
    fn button(&mut self, r: Rect, s: &str, a: Action, active: bool) {
        let [x, y, w, h] = r;
        let b = Button { rect: r, action: a };
        let hot = self.cursor.is_some_and(|v| b.contains(v));
        self.buttons.push(b);
        let fill = if hot {
            WHITE
        } else if active {
            CYAN
        } else {
            SOFT
        };
        self.round(r, 10., fill);
        let size = 23f32.min((w - 15.) / width(s, 1.).max(0.01));
        self.center(
            x + w / 2.,
            y + h / 2. - 1.,
            size,
            if active || hot { DARK } else { WHITE },
            s,
        );
    }
    fn options(
        &mut self,
        x: f32,
        y: f32,
        labels: &[&str],
        active: usize,
        action: fn(usize) -> Action,
    ) {
        let w = (392. + 7.) / labels.len() as f32;
        for (i, s) in labels.iter().enumerate() {
            self.button(
                [x + w * i as f32, y, w - 7., 50.],
                s,
                action(i),
                active == i,
            );
        }
    }
    fn step(&mut self, y: f32, name: &str, v: &str, minus: Action, plus: Action) {
        self.text(132., y, 24., TEXT, name);
        self.button([314., y - 24., 50., 48.], "-", minus, false);
        self.center(419., y, 25., WHITE, v);
        self.button([474., y - 24., 50., 48.], "+", plus, false);
    }
    fn row(&mut self, y: f32, label: &str, value: &str) {
        self.text(1276., y, 23., TEXT, label);
        self.end(1668., y, 24., WHITE, value);
    }
    fn panel(&mut self, x: f32) {
        self.round([x, 122., 440., 756.], 28., LINE);
        self.round([x + 2., 124., 436., 752.], 26., PANEL);
    }
    fn ruler(&mut self, b: &Bench) {
        let level = -0.24;
        let bar = |x: f32, z: f32, w: f32, d: f32| {
            [
                Vec3::new(x, level, -z),
                Vec3::new(x + w, level, -z),
                Vec3::new(x + w, level, -z - d),
                Vec3::new(x, level, -z - d),
            ]
        };
        for sign in [-1., 1.] {
            self.polygon(&bar(0.14 * sign, 0.50, 0.004, 4.50), MUTED);
        }
        for tick in 2..=20 {
            let z = tick as f32 * 0.25;
            let warn = z >= 4.5;
            let major = tick % 2 == 0;
            let c = if warn {
                ALERT
            } else if major {
                TEXT
            } else {
                MUTED
            };
            for sign in [-1., 1.] {
                self.polygon(
                    &bar(
                        sign * 0.14,
                        z,
                        sign * z * if major { 0.034 } else { 0.016 },
                        0.009 * z,
                    ),
                    c,
                );
            }
            if major && (tick <= 6 || matches!(tick, 8 | 12 | 20)) {
                let p = Vec3::new(
                    if tick == 20 || tick == 6 {
                        0.14 + z * 0.055
                    } else {
                        -0.14 - z * 0.103
                    },
                    level,
                    -z,
                );
                self.label(p, z / 860., 19., c, &format!("{z:.1}"));
            }
        }
        let z = DIST[b.distance];
        for i in 0..96 {
            let pos = |j: f32, r: f32| {
                let a = j * TAU / 96.;
                Vec3::new(r * a.sin(), level + 0.002, -z + r * a.cos())
            };
            let a = i as f32;
            let r = 0.183 * z;
            self.polygon(
                &[
                    pos(a, r),
                    pos(a + 1., r),
                    pos(a + 1., r + 0.013 * z),
                    pos(a, r + 0.013 * z),
                ],
                if z >= 4.5 { ALERT } else { CYAN },
            );
        }
    }
    fn left(&mut self, b: &Bench) {
        let x = 132.;
        self.panel(108.);
        self.options(x, 146., &["Scene", "Surface"], b.left, Left);
        if b.left == 0 {
            self.text(x, 239., 20., MUTED, "GEOMETRY");
            self.options(x, 266., &SHAPES, b.shape, Shape);
            self.text(x, 358., 20., MUTED, "VIEWING DISTANCE");
            for (i, name) in ["Table", "Cockpit", "Wall", "Limit"].iter().enumerate() {
                let p = x + ((i % 2) as f32) * 200.;
                let y = 383. + (i / 2) as f32 * 62.;
                self.button(
                    [p, y, 192., 54.],
                    &format!("{name}  {:.2} m", DIST[i]),
                    Distance(i),
                    i == b.distance,
                );
            }
            self.step(
                552.,
                "Scale",
                &format!("{:.0}%", b.scale * 100.),
                Scale(-0.1),
                Scale(0.1),
            );
            self.rect([x, 610., 392., 2.], LINE);
            self.button(
                [x, 641., 192., 57.],
                if b.spin { "Spin on" } else { "Spin off" },
                Spin,
                b.spin,
            );
            self.button(
                [x + 200., 641., 192., 57.],
                if b.ruler { "Ruler on" } else { "Ruler off" },
                Ruler,
                b.ruler,
            );
            self.button(
                [x, 715., 392., 57.],
                if b.mixed {
                    "Passthrough on"
                } else {
                    "Passthrough off"
                },
                Mixed,
                b.mixed,
            );
            self.button([x, 795., 392., 58.], "Reset scene", Reset, false);
        } else {
            self.text(x, 233., 20., MUTED, "MATERIAL");
            for (i, name) in MATS.iter().enumerate() {
                let y = 255. + (i / 3) as f32 * 58.;
                let w = if i < 3 { 133. } else { 200. };
                self.button(
                    [x + w * (i % 3) as f32, y, w - 7., 49.],
                    name,
                    Material(i),
                    i == b.mat,
                );
            }
            for (i, (name, v, f)) in [
                ("Metallic", b.metal, Metal as fn(f32) -> Action),
                ("Roughness", b.rough, Rough),
                ("Opacity", b.opacity, Opacity),
            ]
            .iter()
            .enumerate()
            {
                self.step(
                    413. + i as f32 * 68.,
                    name,
                    &format!("{v:.2}"),
                    f(-0.05),
                    f(0.05),
                );
            }
            self.button(
                [x, 608., 392., 54.],
                if b.light {
                    "Studio HDR on"
                } else {
                    "Studio HDR off"
                },
                Light,
                b.light,
            );
            self.step(
                710.,
                "Exposure",
                &format!("{:.1}", b.intensity),
                Intensity(-0.5),
                Intensity(0.5),
            );
            self.button(
                [x, 767., 392., 54.],
                &format!("Cull faces     {}", CULL[b.cull]),
                Cull,
                false,
            );
            self.center(
                328.,
                845.,
                18.,
                MUTED,
                if matches!(b.mat, 2 | 3) {
                    "Unlit material  /  HDR bypassed"
                } else {
                    "Cook-Torrance  /  GGX"
                },
            );
        }
    }
    fn right(&mut self, b: &Bench, h: &Hud) {
        let x = 1276.;
        self.panel(1252.);
        self.options(x, 146., &["Timing", "Input", "Guide"], b.right, Right);
        match b.right {
            0 => {
                self.text(
                    x,
                    253.,
                    53.,
                    WHITE,
                    &if h.frames == 0 || h.avg <= 0. {
                        "--".into()
                    } else {
                        format!("{:.1}", h.fps)
                    },
                );
                self.text(x + 124., 265., 23., GREEN, "FPS");
                self.end(1668., 263., 24., TEXT, &format!("{:.2} ms", h.avg));
                self.round([x, 305., 392., 104.], 10., DARK);
                let y = |dt: f32| 400. - (dt * 2.6).min(86.);
                if h.period > 0. {
                    self.rect([x + 6., y(h.period as f32), 380., 1.6], LINE);
                }
                for (i, (&a, &v)) in h.trace.iter().zip(h.trace.iter().skip(1)).enumerate() {
                    let xx = x + 6. + i as f32 * 3.18;
                    self.line(
                        Vec2::new(xx, y(a)),
                        Vec2::new(xx + 3.2, y(v)),
                        2.7,
                        if v > h.period as f32 * 1.5 {
                            ALERT
                        } else {
                            GREEN
                        },
                    );
                }
                self.row(
                    445.,
                    "P95  /  P99",
                    &format!("{:.1}  /  {:.1} ms", h.p95, h.p99),
                );
                self.row(486., "Worst interval", &format!("{:.2} ms", h.worst));
                self.row(527., "After wait", &format!("{:.2} ms", h.cpu));
                self.row(
                    568.,
                    "GPU  /  stereo",
                    &h.gpu
                        .map(|t| format!("{t:.3} ms"))
                        .unwrap_or_else(|| "--".to_string()),
                );
                self.row(
                    609.,
                    "Late 90 / 60 Hz",
                    &format!("{}  /  {}", h.late90, h.late60),
                );
                self.text(x, 661., 20., MUTED, "INSTANCES");
                self.end(
                    1668.,
                    661.,
                    19.,
                    CYAN,
                    &format!(
                        "{} triangles / eye",
                        [1656, 48, 2688, 12][b.shape] * b.count()
                    ),
                );
                self.options(x, 685., &["1", "25", "100", "400"], b.load, Load);
                self.button(
                    [x, 757., 222., 52.],
                    if h.sweep.is_some() && h.suite {
                        "Stop suite"
                    } else if h.sweep.is_some() {
                        "Stop sweep"
                    } else {
                        "Run sweep"
                    },
                    Sweep,
                    h.sweep.is_some(),
                );
                self.button([x + 232., 757., 160., 52.], "Reset stats", Clear, false);
                let message = if let Some(i) = h.sweep {
                    format!(
                        "{} {} / {}     {} / {}",
                        if h.suite { "Case" } else { "Load" },
                        i + 1,
                        h.steps(),
                        h.progress.saturating_sub(h.warmup()),
                        h.samples()
                    )
                } else if h.saved {
                    format!("Saved    /    {}", h.filename())
                } else {
                    match h.capture {
                        CaptureStatus::Saved => "Capture saved    /    frames.csv".into(),
                        CaptureStatus::Writing => "Saving capture    /    frames.csv".into(),
                        CaptureStatus::Failed => "Capture write failed".into(),
                        CaptureStatus::Unavailable => "Capture unavailable".into(),
                        CaptureStatus::Recording(n) => {
                            if h.frames == 0 {
                                "Warming up".into()
                            } else {
                                format!("Capture    {n} / {}", crate::metrics::RUN)
                            }
                        }
                    }
                };
                self.center(1472., 838., 20., MUTED, &message);
            }
            1 => {
                self.text(x, 245., 20., MUTED, "INTERACTION");
                self.row(297., "Pointer", b.input);
                self.row(
                    346.,
                    "Left / right",
                    &format!(
                        "{}  /  {}",
                        if b.source[1] { "Live" } else { "Idle" },
                        if b.source[0] { "Live" } else { "Idle" }
                    ),
                );
                self.row(395., "Taps", &b.gestures.taps.to_string());
                self.row(444., "Drag updates", &b.gestures.drags.to_string());
                self.row(493., "Scale updates", &b.gestures.scales.to_string());
                self.row(542., "Scale", &format!("{:.0}%", b.scale * 100.));
                self.text(x, 603., 20., MUTED, "DRAG   X / Y / Z   (cm)");
                let d = b.gestures.delta * 100.;
                self.text(
                    x,
                    648.,
                    26.,
                    WHITE,
                    &format!("{:+.1}     {:+.1}     {:+.1}", d.x, d.y, d.z),
                );
                for (i, line) in [
                    "Tap the model to pause spin.",
                    "Hold and drag to rotate.",
                    "Pinch with both hands to scale.",
                ]
                .iter()
                .enumerate()
                {
                    self.text(x, 688. + i as f32 * 35., 22., TEXT, line);
                }
                self.button(
                    [x, 799., 392., 52.],
                    if !b.hands_supported {
                        "Hand tracking unavailable"
                    } else if b.allowed {
                        "Hand tracking allowed"
                    } else {
                        "Enable hand tracking"
                    },
                    Hands,
                    b.allowed && b.hands_supported,
                );
            }
            _ => {
                let (title, lines) = GUIDES[b.guide];
                self.text(
                    x,
                    250.,
                    20.,
                    CYAN,
                    &format!("FIELD GUIDE    {} / 5", b.guide + 1),
                );
                self.text(x, 311., 32., WHITE, title);
                for (i, line) in lines.iter().enumerate() {
                    self.text(x, 378. + 40. * i as f32, 23., TEXT, line);
                }
                self.button([x, 643., 392., 50.], "Run 27-scene suite", Suite, false);
                self.button([x, 709., 192., 52.], "Previous", Guide(-1), false);
                self.button([x + 200., 709., 192., 52.], "Next", Guide(1), false);
                self.button([x, 790., 392., 60.], "Export SDK snippet", Export, true);
            }
        }
    }

    pub fn compose(&mut self, b: &Bench, h: &Hud) {
        self.revision = self.revision.wrapping_add(1);
        self.cursor = b.cursor;
        self.vertices.clear();
        self.buttons.clear();
        if !b.mixed {
            for (x, y) in [(-1., -1.), (-1., 3.), (3., -1.)] {
                self.vertices
                    .push(Vertex::new(Vec3::new(x, y, 0.), 0, [0.; 4]));
            }
        }
        if b.ruler {
            self.ruler(b);
        }
        self.world_end = self.vertices.len() as u32;
        if !b.hidden {
            self.left(b);
            self.right(b, h);
            self.round([647., 63., 506., 96.], 22., PANEL);
            self.center(900., 98., 32., WHITE, "Spatial Bench");
            self.center(
                900.,
                136.,
                18.,
                CYAN,
                &if b.load == 0 {
                    "OPENXR     /     VULKAN     /     RUST".into()
                } else {
                    format!(
                        "{}    /    {}    /    {} INSTANCES",
                        SHAPES[b.shape],
                        MATS[b.mat],
                        b.count()
                    )
                },
            );
            self.round([611., 758., 578., 111.], 22., PANEL);
            for (i, (name, value)) in [
                ("DISTANCE", format!("{:.2} m", DIST[b.distance])),
                (
                    if b.load == 0 { "SIZE" } else { "EACH" },
                    format!("{:.1} cm", b.diameter() * 100.),
                ),
                ("ANGLE", format!("{:.1} deg", b.fov())),
            ]
            .iter()
            .enumerate()
            {
                let x = 715. + i as f32 * 185.;
                self.center(x, 792., 19., MUTED, name);
                self.center(
                    x,
                    834.,
                    30.,
                    if i == 0 && b.distance == 3 {
                        ALERT
                    } else {
                        WHITE
                    },
                    value,
                );
            }
            if b.load == 0 {
                self.round([772., 185., 256., 52.], 16., PANEL);
                self.center(
                    900.,
                    212.,
                    24.,
                    WHITE,
                    &format!("{}    /    {}", SHAPES[b.shape], MATS[b.mat]),
                );
            }
        }
        self.button(
            [788., 900., 224., 50.],
            if b.hidden {
                "Show panels"
            } else {
                "Hide panels"
            },
            Hide,
            false,
        );
        if b.notice.1 > 0. {
            self.round([622., 670., 556., 58.], 18., DARK);
            self.center(900., 699., 23., GREEN, b.notice.0);
        }
        if let Some(p) = self.cursor {
            let (x, y) = (p.x, p.y);
            self.round([x - 10., y - 10., 20., 20.], 10., DARK);
            self.round([x - 7., y - 7., 14., 14.], 7., CYAN);
        }
    }
}
const GUIDES: [(&str, &[&str]); 5] = [
    (
        "Dark reflections",
        &[
            "Open Surface and turn on",
            "Studio HDR. Choose Chrome",
            "and lower roughness to see",
            "the studio lights clearly.",
            "",
            "Holo and Wire are unlit. They",
            "ignore lighting and metallic.",
        ],
    ),
    (
        "Input and gestures",
        &[
            "Aim a controller and press",
            "the trigger to select a control.",
            "Use a tracked pinch when",
            "hand poses are available.",
            "",
            "Open Input to see live state",
            "and gesture counters.",
        ],
    ),
    (
        "Depth and faces",
        &[
            "The rail spans 0.5 to 5 m.",
            "Orange marks the far end.",
            "Select Limit for a 4.8 m test.",
            "",
            "Cycle Cull faces on Surface",
            "to inspect front faces, back",
            "faces or both.",
        ],
    ),
    (
        "Frame pacing",
        &[
            "The graph shows the last",
            "120 intervals. Orange indicates",
            "over 1.5 display periods.",
            "",
            "Run sweep compares four loads.",
            "Check the P99 and GPU time",
            "in the exported sweep.csv.",
        ],
    ),
    (
        "Export and replay",
        &[
            "Export saves a Kotlin material",
            "snippet for PICO Spatial SDK",
            "6.3.4 and logs the same text.",
            "",
            "Reset stats starts a fresh",
            "10,800-interval CSV capture.",
            "See GUIDE.md for file access.",
        ],
    ),
];
