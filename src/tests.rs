use crate::{bench::*, metrics::Hud, ui::Ui};
use glam::Vec3;
use std::time::{Duration, Instant};

fn ray(x: f32, pressed: bool) -> Option<Ray> {
    Some(Ray {
        pos: Vec3::X * x,
        dir: Vec3::NEG_Z,
        pressed,
        hand: true,
    })
}

#[test]
fn tap_or_drag_never_both() {
    let mut b = Bench::default();
    let mut send = |x, p| b.interact([ray(x, p), None], &[], false);
    assert_eq!(send(0., true), None);
    assert_eq!(send(0., false), Some(Action::Spin));
    assert_eq!(send(0., true), None);
    assert_eq!(send(0.08, true), None);
    assert_eq!(send(0.08, false), None);
    assert_eq!((b.gestures.taps, b.gestures.drags), (1, 1));
    assert!(!b.spin);
    assert!((b.gestures.delta.x - 0.08).abs() < 1e-5);
}

#[test]
fn two_hand_scale_clamps_and_respects_benchmark_lock() {
    let mut b = Bench::default();
    for (span, lock, expected) in [
        (0.1, false, 1.),
        (0.15, false, 1.5),
        (0.3, false, 2.),
        (0.03, false, 0.5),
        (0.1, true, 0.5),
        (0.2, true, 0.5),
    ] {
        b.interact([ray(span, true), ray(-span, true)], &[], lock);
        assert!((b.scale - expected).abs() < 1e-5);
    }
    assert_eq!(b.gestures.scales, 3);
}

#[test]
fn held_reset_fires_once() {
    let mut b = Bench::default();
    let mut ui = Ui::default();
    ui.compose(&b, &Hud::default());
    let mut ray = ray(0., true).unwrap();
    ray.dir = Vec3::new(328. - 900., 500. - 821., -860.).normalize();
    let rays = [Some(ray), None];
    let a = b.interact(rays, &ui.buttons, false).unwrap();
    assert_eq!(a, Action::Reset);
    b.action(a);
    assert_eq!(b.interact(rays, &ui.buttons, false), None);
}

#[test]
fn surface_controls_and_exports() {
    let mut b = Bench::default();
    for (i, &name) in MATS.iter().enumerate() {
        b.action(Action::Material(i));
        let code = b.snippet();
        assert!(code.contains(name));
        assert_eq!(code.contains("UnlitMaterial"), matches!(i, 2 | 3));
        assert_eq!(code.contains("setOpacity"), i == 1);
        assert_eq!(code.contains("PolygonFillMode.LINE"), i == 3);
    }
    b.action(Action::Opacity(-5.));
    b.action(Action::Rough(5.));
    b.action(Action::Intensity(99.));
    b.action(Action::Metal(-1.));
    assert_eq!(
        (b.opacity, b.rough, b.intensity, b.metal),
        (0.05, 1., 12., 0.)
    );
    b.action(Action::Light);
    assert_eq!(b.pose().2[3], 0.);
    b.action(Action::Load(3));
    assert!((b.diameter() - 0.0255).abs() < 1e-5);
}

#[test]
fn every_panel_fits_upload_buffer() {
    let mut ui = Ui::default();
    let mut b = Bench::default();
    let mut h = Hud::default();
    h.trace.extend([16.7; 120]);
    b.say("Copied snippet and saved material.kt");
    for l in 0..2 {
        for r in 0..3 {
            for g in 0..5 {
                b.left = l;
                b.right = r;
                b.guide = g;
                ui.compose(&b, &h);
                assert!(std::mem::size_of_val(ui.vertices.as_slice()) <= 1024 * 1024);
                assert!(ui.world_end > 3 && ui.vertices.len() > ui.world_end as usize);
                assert!(ui.vertices.len().is_multiple_of(3));
            }
        }
    }
}

#[test]
fn complete_runs_exclude_warmup_and_handle_gaps() {
    for suite in [false, true] {
        let mut h = Hud::default();
        h.begin_sweep(suite);
        let mut t = Instant::now();
        let mut b = Bench::default();
        for i in 0..h.steps() {
            if suite {
                b.set_case(i);
                assert_eq!((b.shape, b.mat, b.distance, b.light, b.cull), case(i));
                assert!(b.pose().1[1] == DIST[b.distance]);
            }
            for _ in 0..120 {
                t += Duration::from_millis(50);
                assert_eq!(h.frame(t, 0., 0., None, 16.), None);
            }
            h.gap();
            let count = h.warmup() + h.samples();
            for j in 0..=count {
                t += Duration::from_millis(if j <= h.warmup() { 50 } else { 16 });
                assert_eq!(
                    h.frame(t, 1., 0., Some(0.25), 16.),
                    (j == count).then_some(i + 1)
                );
            }
            assert!(h.results[i].ends_with(",62.50,16.000,16.000,16.000,1.000,0.250"));
        }
        assert_eq!(h.sweep, None);
        assert_eq!(h.csv().lines().count(), if suite { 28 } else { 5 });
    }
}

#[test]
fn ui_revision_marks_each_new_upload_even_when_vertex_count_is_unchanged() {
    let mut ui = Ui::default();
    let mut b = Bench::default();
    let h = Hud::default();
    b.cursor = Some(glam::Vec2::new(800., 400.));
    ui.compose(&b, &h);
    let first = (ui.revision, ui.vertices.len(), ui.world_end);
    b.cursor = Some(glam::Vec2::new(900., 400.));
    ui.compose(&b, &h);
    assert_ne!(ui.revision, first.0);
    assert_eq!(ui.vertices.len(), first.1);
    assert_eq!(ui.world_end, first.2);
    let revision = ui.revision;
    b.tick(1.0 / 60.0);
    assert_eq!(ui.revision, revision);
    b.action(Action::Mixed);
    ui.compose(&b, &h);
    assert_eq!(ui.world_end, first.2 - 3);
    assert_ne!(ui.revision, revision);
}

#[test]
fn world_and_hud_draw_ranges_stay_in_bounds_across_scene_changes() {
    let mut ui = Ui::default();
    let mut b = Bench::default();
    let h = Hud::default();
    for action in [
        Action::Hide,
        Action::Mixed,
        Action::Ruler,
        Action::Hide,
        Action::Load(3),
        Action::Material(1),
        Action::Material(3),
        Action::Reset,
    ] {
        b.action(action);
        ui.compose(&b, &h);
        assert!(ui.world_end as usize <= ui.vertices.len());
        assert_eq!(ui.world_end % 3, 0);
        assert_eq!((ui.vertices.len() - ui.world_end as usize) % 3, 0);
        assert_eq!(b.count(), LOAD[b.load] * LOAD[b.load]);
    }
}

#[test]
fn ray_reanchor_guards_backwards_and_past_plane_rays() {
    let mut back = Ray {
        pos: Vec3::ZERO,
        dir: Vec3::Z,
        pressed: false,
        hand: true,
    };
    reanchor_ray_to_plane(&mut back, Vec3::new(0.1, 0., -0.2), crate::ui::Z);
    assert_eq!(back.pos, Vec3::ZERO);
    assert_eq!(back.dir, Vec3::Z);

    let mut past = Ray {
        pos: Vec3::new(0., 0., -2.0),
        dir: Vec3::NEG_Z,
        pressed: false,
        hand: true,
    };
    reanchor_ray_to_plane(&mut past, Vec3::new(0.1, 0., -2.1), crate::ui::Z);
    assert_eq!(past.pos, Vec3::new(0., 0., -2.0));
    assert_eq!(past.dir, Vec3::NEG_Z);

    let mut forward = Ray {
        pos: Vec3::ZERO,
        dir: Vec3::NEG_Z,
        pressed: false,
        hand: true,
    };
    let origin = Vec3::new(0.15, -0.05, -0.3);
    reanchor_ray_to_plane(&mut forward, origin, crate::ui::Z);
    assert_eq!(forward.pos, origin);
    let hit = forward.cursor().unwrap();
    assert!((hit.x - 900.).abs() < 1e-3 && (hit.y - 500.).abs() < 1e-3);
}

#[test]
fn hud_and_metrics_handle_unavailable_capture_and_partial_gpu() {
    use crate::metrics::{CaptureStatus, Metrics, Phases};

    let m = Metrics::new(None);
    assert_eq!(m.progress(), CaptureStatus::Unavailable);

    let mut h = Hud::default();
    let mut t = Instant::now();
    for j in 0..=h.warmup() + 2 {
        t += Duration::from_millis(16);
        let gpu = if j == h.warmup() + 1 { None } else { Some(0.4) };
        h.frame(t, 0.5, 0.1, gpu, 16.67);
    }
    assert!(h.fps > 60. && h.avg > 0.);
    assert!(h.gpu.is_none());

    let mut h2 = Hud::default();
    h2.begin_sweep(false);
    let mut t2 = Instant::now();
    let count = h2.warmup() + h2.samples();
    for j in 0..=count {
        t2 += Duration::from_millis(16);
        let gpu = if j == h2.warmup() + 1 {
            None
        } else {
            Some(0.5)
        };
        h2.frame(t2, 0.5, 0.1, gpu, 16.67);
    }
    assert!(h2.results[0].ends_with(",0.500"));
    let _ = Phases::default();
}

#[test]
fn multi_instance_grid_outer_corner_is_tappable() {
    let mut b = Bench::default();
    b.action(Action::Load(3));
    let z = DIST[b.distance];
    let corner = Ray {
        pos: Vec3::new(0.30 * z, 0.055 * z + 0.30 * z, 0.),
        dir: Vec3::NEG_Z,
        pressed: true,
        hand: false,
    };
    assert_eq!(b.interact([Some(corner), None], &[], false), None);
    let release = Ray {
        pressed: false,
        ..corner
    };
    assert_eq!(
        b.interact([Some(release), None], &[], false),
        Some(Action::Spin)
    );
}

#[test]
fn packed_atlas_unpacks_glyphs_and_ibl_levels() {
    let rgba = crate::ui::atlas_rgba();
    assert_eq!(rgba.len(), 1024 * 768 * 4);
    let glyph_nonzero = (0..1024 * 480).filter(|&i| rgba[4 * i] > 0).count();
    let ibl_nonzero = (512 * 1024..768 * 1024)
        .filter(|&i| rgba[4 * i] > 0 || rgba[4 * i + 1] > 0 || rgba[4 * i + 2] > 0)
        .count();
    assert!(glyph_nonzero > 10_000);
    assert!(ibl_nonzero > 100_000);
}
