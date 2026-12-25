use crate::{
    bench::{Action, Bench},
    gpu::{Gpu, Renderer},
    metrics::{Hud, Metrics},
    ui::Ui,
};
use ash::vk;
use openxr::sys::Handle;
use std::time::{Duration, Instant};
const STEREO: xr::ViewConfigurationType = xr::ViewConfigurationType::PRIMARY_STEREO;

use android_activity::{AndroidApp, MainEvent, PollEvent};
use anyhow::{ensure, Context, Result};
use log::{error, info};
use openxr as xr;

#[no_mangle]
fn android_main(app: AndroidApp) {
    android_logger::init_once(
        android_logger::Config::default()
            .with_tag("SpatialBench")
            .with_max_level(log::LevelFilter::Info),
    );
    info!("Spatial Bench Native starting");
    if let Err(e) = run(&app) {
        error!("XR session: {e:#}");
    }
}

fn run(app: &AndroidApp) -> Result<()> {
    let mut ready = false;
    let mut stopped = false;
    while !ready && !stopped {
        app.poll_events(None, |e| match e {
            PollEvent::Main(MainEvent::InitWindow { .. }) => ready = true,
            PollEvent::Main(MainEvent::Destroy) => stopped = true,
            _ => {}
        });
    }
    if stopped {
        return Ok(());
    }
    while session_loop(app)? {}
    Ok(())
}

// OpenXR extensions are negotiated at instance creation. Rebuild the session
// after the user grants permission so no tracking is enabled before consent.
fn session_loop(app: &AndroidApp) -> Result<bool> {
    let platform = unsafe { xr::AndroidPlatformInfo::new(app.vm_as_ptr(), app.activity_as_ptr()) };
    let entry = unsafe { xr::Entry::load(&platform) }.context("Khronos OpenXR loader")?;
    let available = entry.enumerate_extensions()?;
    info!(
        "OpenXR Vulkan1={} Vulkan2={} Android={}",
        available.khr_vulkan_enable,
        available.khr_vulkan_enable2,
        available.khr_android_create_instance
    );
    ensure!(
        available.khr_vulkan_enable2,
        "XR_KHR_vulkan_enable2 missing"
    );
    let mut exts = xr::ExtensionSet::default();
    exts.khr_android_create_instance = true;
    exts.khr_vulkan_enable2 = true;
    exts.bd_controller_interaction = available.bd_controller_interaction;
    exts.bd_ultra_controller_interaction = available.bd_ultra_controller_interaction;
    let allow_hands = crate::platform::allowed(app);
    let hands_available = available.ext_hand_tracking || available.ext_hand_interaction;
    exts.ext_hand_tracking = available.ext_hand_tracking && allow_hands;
    exts.ext_hand_interaction = available.ext_hand_interaction && allow_hands;
    exts.fb_passthrough = available.fb_passthrough;
    exts.khr_generic_controller = available.khr_generic_controller;
    let instance = entry.create_instance(
        &xr::ApplicationInfo {
            application_name: "Spatial Bench Native",
            application_version: 4,
            engine_name: "Spatial Bench",
            engine_version: 1,
            api_version: xr::Version::new(1, 0, 0),
        },
        &exts,
        &[],
        &platform,
    )?;
    let system = instance.system(xr::FormFactor::HEAD_MOUNTED_DISPLAY)?;
    info!(
        "runtime {:?} system {:?}",
        instance.properties()?,
        instance.system_properties(system)?
    );
    let gpu = Gpu::new(&instance, system).context("Vulkan initialization")?;
    // All child handles are dropped in reverse order, before the owning Vulkan device.
    let (session, mut waiter, mut stream) =
        unsafe { instance.create_session::<xr::Vulkan>(system, &gpu.binding()) }
            .context("OpenXR session")?;
    let joint_tracking =
        exts.ext_hand_tracking && instance.supports_hand_tracking(system).unwrap_or(false);
    let hands_supported =
        hands_available && (!allow_hands || joint_tracking || exts.ext_hand_interaction);
    let mut controls = crate::controls::Controls::new(&session, joint_tracking)?;
    let mut bench = Bench::default();
    bench.allowed = allow_hands;
    bench.hands_supported = hands_supported;
    let mut ui = Ui::default();
    let mut hud = Hud::default();
    let mut passthrough: Option<Passthrough> = None;
    let mut last_press = false;
    let mut saved_load = 0;
    let mut pending = std::collections::VecDeque::new();
    let modes = instance.enumerate_environment_blend_modes(system, STEREO)?;
    let blend = modes
        .iter()
        .find(|&&m| m == xr::EnvironmentBlendMode::OPAQUE)
        .or(modes.first())
        .copied()
        .context("No blend modes")?;
    let space =
        session.create_reference_space(xr::ReferenceSpaceType::LOCAL, xr::Posef::IDENTITY)?;
    let sizes = instance.enumerate_view_configuration_views(system, STEREO)?;
    ensure!(sizes.len() == 2, "Expected two views");
    let width = sizes[0].recommended_image_rect_width;
    let height = sizes[0].recommended_image_rect_height;
    ensure!(
        width <= sizes[1].max_image_rect_width && height <= sizes[1].max_image_rect_height,
        "Incompatible eye extents"
    );
    let formats = session.enumerate_swapchain_formats()?;
    let format = [
        vk::Format::R8G8B8A8_SRGB,
        vk::Format::B8G8R8A8_SRGB,
        vk::Format::R8G8B8A8_UNORM,
        vk::Format::B8G8R8A8_UNORM,
    ]
    .into_iter()
    .find(|f| formats.contains(&(f.as_raw() as _)))
    .with_context(|| format!("No supported color format among {formats:?}"))?;
    info!("Stereo {width}x{height} per eye {format:?} blend={blend:?}");
    let mut swapchain = session
        .create_swapchain(&xr::SwapchainCreateInfo {
            create_flags: xr::SwapchainCreateFlags::EMPTY,
            usage_flags: xr::SwapchainUsageFlags::COLOR_ATTACHMENT
                | xr::SwapchainUsageFlags::SAMPLED,
            format: format.as_raw() as _,
            sample_count: 1,
            width,
            height,
            face_count: 1,
            array_size: 2,
            mip_count: 1,
        })
        .context("Stereo swapchain")?;
    let images = swapchain.enumerate_images()?;
    let mut renderer = Renderer::new(&gpu, vk::Extent2D { width, height }, format, &images)
        .context("Graphics pipeline")?;
    let rect = xr::Rect2Di {
        offset: xr::Offset2Di { x: 0, y: 0 },
        extent: xr::Extent2Di {
            width: width as i32,
            height: height as i32,
        },
    };
    let mut buffer = xr::EventDataBuffer::new();
    let mut running = false;
    let mut focused = false;
    let mut metrics = Metrics::new(app.internal_data_path());
    let mut previous = None;
    let mut count = 0_u64;
    crate::platform::display_priority(app);
    let mut retire_ms = 0.;
    let mut check_access = true;
    let mut exports: Vec<std::thread::JoinHandle<()>> = Vec::new();
    let mut recreate = false;
    loop {
        exports.retain(|h| !h.is_finished());
        let mut destroyed = false;
        let delay = if running { 0 } else { 15 };
        app.poll_events(Some(Duration::from_millis(delay)), |event| match event {
            PollEvent::Main(MainEvent::Destroy) => destroyed = true,
            PollEvent::Main(MainEvent::Resume { .. }) => check_access = true,
            PollEvent::Main(MainEvent::InputAvailable) => {
                if let Ok(mut input) = app.input_events_iter() {
                    while input.next(|event| {
                        use android_activity::{
                            input::{InputEvent, KeyAction},
                            InputStatus,
                        };
                        if let InputEvent::KeyEvent(key) = event {
                            if key_action(key.key_code(), &bench).is_some() {
                                if key.action() == KeyAction::Down
                                    && key.repeat_count() == 0
                                    && pending.len() < 16
                                {
                                    pending.push_back(key.key_code());
                                }
                                return InputStatus::Handled;
                            }
                        }
                        InputStatus::Unhandled
                    }) {}
                }
            }
            _ => {}
        });
        if destroyed {
            break;
        }
        while let Some(event) = instance.poll_event(&mut buffer)? {
            match event {
                xr::Event::SessionStateChanged(s) => {
                    info!("Session {:?}", s.state());
                    focused = s.state() == xr::SessionState::FOCUSED;
                    check_access = true;
                    metrics.reset();
                    hud.gap();
                    match s.state() {
                        xr::SessionState::READY => {
                            if !running {
                                session.begin(STEREO)?;
                                running = true;
                            }
                        }
                        xr::SessionState::STOPPING => {
                            if running {
                                session.end()?;
                                running = false;
                            }
                        }
                        xr::SessionState::EXITING | xr::SessionState::LOSS_PENDING => {
                            for h in exports.drain(..) {
                                let _ = h.join();
                            }
                            return Ok(false);
                        }
                        _ => {}
                    }
                }
                xr::Event::InstanceLossPending(_) => {
                    for h in exports.drain(..) {
                        let _ = h.join();
                    }
                    return Ok(false);
                }
                _ => {}
            }
        }
        if !running {
            continue;
        }
        if hands_available
            && focused
            && std::mem::take(&mut check_access)
            && crate::platform::allowed(app) != allow_hands
        {
            info!("Hand tracking access changed. Recreating the OpenXR instance.");
            recreate = true;
            break;
        }
        let before_wait = Instant::now();
        let state = waiter.wait()?;
        let after_wait = Instant::now();
        stream.begin()?;
        let time = state.predicted_display_time;
        if !state.should_render {
            metrics.reset();
            hud.gap();
            stream.end(time, blend, &[])?;
            continue;
        }
        let (flags, eyes) = session.locate_views(STEREO, time, &space)?;
        let valid = xr::ViewStateFlags::ORIENTATION_VALID | xr::ViewStateFlags::POSITION_VALID;
        if eyes.len() != 2 || !flags.contains(valid) {
            metrics.reset();
            hud.gap();
            stream.end(time, blend, &[])?;
            continue;
        }
        let head = (crate::controls::vec(eyes[0].pose.position)
            + crate::controls::vec(eyes[1].pose.position))
            * 0.5;
        let rays = controls.poll(&session, &space, time, head, bench.allowed);
        let pressing = rays.iter().flatten().any(|r| r.pressed);
        if pressing != last_press {
            info!(
                "Pointer down={pressing} {:?}",
                rays.iter()
                    .flatten()
                    .map(|r| (r.cursor(), r.hand))
                    .collect::<Vec<_>>()
            );
            last_press = pressing;
        }
        let ns = time.as_nanos();
        let dt = (ns - previous.replace(ns).unwrap_or(ns)) as f32 * 1e-9;
        let old_cursor = bench.cursor;
        let now_action = if focused {
            bench.interact(rays, &ui.buttons, hud.sweep.is_some())
        } else {
            None
        };
        let mut refresh = old_cursor != bench.cursor || pressing || count.is_multiple_of(6);
        let key_act = if focused {
            pending.pop_front().and_then(|k| key_action(k, &bench))
        } else {
            None
        };
        for a in [key_act, now_action].into_iter().flatten() {
            refresh = true;
            if hud.sweep.is_some() && !matches!(a, Action::Sweep | Action::Reset) {
                bench.say("Stop the sweep to change settings");
            } else {
                bench.action(a);
                match a {
                    Action::Mixed if bench.mixed => {
                        let result = if exts.fb_passthrough {
                            Passthrough::new(&session)
                        } else {
                            Err(xr::sys::Result::ERROR_FEATURE_UNSUPPORTED)
                        };
                        match result {
                            Ok(p) => {
                                passthrough = Some(p);
                                info!("Passthrough created");
                            }
                            Err(e) => {
                                bench.mixed = false;
                                bench.say("Passthrough unavailable");
                                log::warn!("Passthrough: {e}");
                            }
                        }
                    }
                    Action::Mixed => passthrough = None,
                    Action::Clear | Action::Reset => {
                        if a == Action::Reset {
                            passthrough = None;
                        }
                        hud = Hud::default();
                        metrics = Metrics::new(app.internal_data_path());
                    }
                    Action::Hands => {
                        if !bench.hands_supported {
                            bench.say("Hand tracking unavailable");
                        } else if !bench.allowed {
                            crate::platform::request(app);
                        } else {
                            bench.say("Hand tracking permission granted");
                        }
                    }
                    Action::Export => {
                        let snippet = bench.snippet();
                        let copied = crate::platform::copy(app, &snippet);
                        if let Some(dir) = app.internal_data_path() {
                            let path = dir.join("material.kt");
                            let text = snippet.clone();
                            exports.push(std::thread::spawn(move || {
                                if let Err(e) = crate::metrics::write_atomic(&path, text.as_bytes())
                                {
                                    error!("Export write: {e}");
                                }
                                info!("SDK export\n{text}");
                            }));
                            bench.say(if copied {
                                "Copied snippet and saved material.kt"
                            } else {
                                "Saved material.kt and logged snippet"
                            });
                        } else {
                            info!("SDK export\n{snippet}");
                            bench.say("Snippet in logcat only");
                        }
                    }
                    Action::Sweep | Action::Suite => {
                        if hud.sweep.is_some() {
                            hud = Hud::default();
                            bench.load = saved_load;
                            bench.say("Sweep cancelled");
                        } else {
                            saved_load = bench.load;
                            bench.load = 0;
                            bench.right = 0;
                            bench.hidden = false;
                            hud.begin_sweep(a == Action::Suite);
                            if hud.suite {
                                bench.set_case(0);
                            } else {
                                bench.say("Sweep started   /   4 loads");
                            }
                        }
                        metrics = Metrics::new(app.internal_data_path());
                    }
                    _ => {}
                }
            }
        }
        bench.tick(dt.clamp(0., 0.05));
        // Pose, input and timing still update every frame. Static text and graph
        // geometry can be reused between HUD refreshes.
        if refresh {
            ui.compose(&bench, &hud);
        }
        let prepared = Instant::now();
        let index = swapchain.acquire_image()? as usize;
        swapchain.wait_image(xr::Duration::INFINITE)?;
        let start = Instant::now();
        let fallback = renderer.needs_collection(index);
        let draw = renderer.draw(index, &eyes, &bench, &ui);
        let drawn = Instant::now();
        let draw_ms = (drawn - start).as_secs_f64() * 1000.;
        swapchain.release_image()?;
        let gpu_ms = draw.context("Drawing eyes")?;
        let views = [0, 1].map(|i| {
            xr::CompositionLayerProjectionView::new()
                .pose(eyes[i].pose)
                .fov(eyes[i].fov)
                .sub_image(
                    xr::SwapchainSubImage::new()
                        .swapchain(&swapchain)
                        .image_array_index(i as u32)
                        .image_rect(rect),
                )
        });
        let layer = xr::CompositionLayerProjection::new()
            .space(&space)
            .views(&views);
        if let Some(pt) = passthrough.as_ref() {
            let raw = xr::sys::CompositionLayerPassthroughFB {
                ty: xr::sys::CompositionLayerPassthroughFB::TYPE,
                next: std::ptr::null(),
                flags: xr::CompositionLayerFlags::EMPTY,
                space: xr::sys::Space::NULL,
                layer_handle: pt.layer.as_raw(),
            };
            let fg = layer.layer_flags(xr::CompositionLayerFlags::BLEND_TEXTURE_SOURCE_ALPHA);
            // Submit via raw base-header pointers directly so each concrete OpenXR
            // layer keeps its full provenance without casting to a narrower &T.
            let layers: [*const xr::sys::CompositionLayerBaseHeader; 2] = [
                std::ptr::from_ref(&raw).cast(),
                std::ptr::from_ref(fg.as_raw()).cast(),
            ];
            let info = xr::sys::FrameEndInfo {
                ty: xr::sys::FrameEndInfo::TYPE,
                next: std::ptr::null(),
                display_time: time,
                environment_blend_mode: blend,
                layer_count: layers.len() as u32,
                layers: layers.as_ptr(),
            };
            let res = unsafe { (instance.fp().end_frame)(session.as_raw(), &info) };
            ensure!(res.into_raw() >= 0, "xrEndFrame failed: {res}");
        } else {
            stream.end(time, blend, &[&layer])?;
        }
        if focused {
            let now = Instant::now();
            let elapsed = (now - after_wait).as_secs_f64() * 1000.;
            let period = state.predicted_display_period.as_nanos();
            if hud.sweep.is_none() {
                metrics.submit(
                    now,
                    elapsed,
                    draw_ms,
                    gpu_ms,
                    period,
                    crate::metrics::Phases {
                        retire: retire_ms,
                        fallback,
                        wait: (after_wait - before_wait).as_secs_f64() * 1000.,
                        prepare: (prepared - after_wait).as_secs_f64() * 1000.,
                        acquire: (start - prepared).as_secs_f64() * 1000.,
                        finish: (now - drawn).as_secs_f64() * 1000.,
                    },
                );
                hud.capture = metrics.progress();
            }
            if let Some(next) = hud.frame(now, elapsed, draw_ms, gpu_ms, period as f64 / 1e6) {
                if next < hud.steps() {
                    if hud.suite {
                        bench.set_case(next);
                    } else {
                        bench.load = next;
                    }
                } else {
                    bench.load = saved_load;
                    if let Some(dir) = app.internal_data_path() {
                        let filename = hud.filename();
                        let path = dir.join(filename);
                        let csv = hud.csv();
                        let summary = bench.summary();
                        exports.push(std::thread::spawn(
                            move || match crate::metrics::write_atomic(&path, csv.as_bytes()) {
                                Ok(()) => info!("SWEEP_READY {filename} {summary}"),
                                Err(e) => error!("Sweep write: {e}"),
                            },
                        ));
                        hud.saved = true;
                        bench.say(if hud.suite {
                            "Suite complete   /   suite.csv"
                        } else {
                            "Sweep complete   /   sweep.csv"
                        });
                    } else {
                        bench.say("Sweep logged   /   CSV unavailable");
                    }
                }
            }
        }
        let retire = Instant::now();
        renderer.retire_previous(index)?;
        retire_ms = retire.elapsed().as_secs_f64() * 1000.;
        if count.is_multiple_of(300) {
            info!(
                "STEREO frames={} flags={flags:?} left={:?} right={:?}",
                count + 1,
                eyes[0].pose,
                eyes[1].pose
            );
        }
        count += 1;
    }
    if running {
        let _ = session.request_exit();
        let deadline = Instant::now() + Duration::from_millis(300);
        while running && Instant::now() < deadline {
            match instance.poll_event(&mut buffer) {
                Ok(Some(xr::Event::SessionStateChanged(s))) => match s.state() {
                    xr::SessionState::STOPPING => {
                        let _ = session.end();
                        running = false;
                    }
                    xr::SessionState::EXITING | xr::SessionState::LOSS_PENDING => {
                        running = false;
                    }
                    _ => {}
                },
                Ok(Some(_)) => {}
                Ok(None) => std::thread::sleep(Duration::from_millis(5)),
                Err(_) => break,
            }
        }
    }
    for h in exports {
        let _ = h.join();
    }
    Ok(recreate)
}

struct Passthrough {
    layer: xr::PassthroughLayerFB,
    _source: xr::Passthrough,
}
impl Passthrough {
    fn new(s: &xr::Session<xr::Vulkan>) -> xr::Result<Self> {
        let flags = xr::PassthroughFlagsFB::IS_RUNNING_AT_CREATION;
        let source = s.create_passthrough(flags)?;
        let layer = s.create_passthrough_layer(
            &source,
            flags,
            xr::PassthroughLayerPurposeFB::RECONSTRUCTION,
        )?;
        Ok(Self {
            layer,
            _source: source,
        })
    }
}

fn key_action(k: android_activity::input::Keycode, b: &Bench) -> Option<Action> {
    use android_activity::input::Keycode as K;
    use Action::*;
    Some(match k {
        K::S => Shape((b.shape + 1) % 4),
        K::M => Material((b.mat + 1) % 5),
        K::D => Distance((b.distance + 1) % 4),
        K::C => Cull,
        K::I => Light,
        K::P => Mixed,
        K::H => Hide,
        K::Space => Spin,
        K::R => Reset,
        K::L => Ruler,
        K::B => Sweep,
        K::U => Suite,
        K::G => Right((b.right + 1) % 3),
        K::Tab => Left(1 - b.left),
        K::E => Export,
        K::J => Hands,
        K::T => Clear,
        K::W => Load((b.load + 1) % 4),
        K::Plus | K::Equals => Scale(0.1),
        K::Minus => Scale(-0.1),
        _ => return None,
    })
}
