<p align="center">
  <img src="docs/media/picospace.png" width="100%" alt="PicoSpace — Rust, OpenXR and Vulkan">
</p>

<p align="center">
  <strong>A native XR workbench for PICO that puts a ruler, a material lab and a frame profiler in the same room.</strong>
</p>

<p align="center">
  <a href="https://github.com/coldrazer/PicoSpace-Rust/releases/download/v1.1.0/PicoSpace-Rust-1.1.0-debug.apk"><strong>Download APK ↓</strong></a> &nbsp; · &nbsp;
  <a href="https://coldrazer.github.io/PicoSpace-Rust/"><strong>Explore the benchmarks ↗</strong></a> &nbsp; · &nbsp;
  <a href="GUIDE.md">Build and controls</a> &nbsp; · &nbsp;
  <a href="benchmarks/README.md">Reproduce the results</a>
</p>

<p align="center">
  <a href="https://github.com/coldrazer/PicoSpace-Rust/actions/workflows/verify.yml"><img alt="Verification" src="https://github.com/coldrazer/PicoSpace-Rust/actions/workflows/verify.yml/badge.svg"></a>
  <img alt="Android ARM64" src="https://img.shields.io/badge/Android-arm64--v8a-106c62?style=flat">
  <img alt="OpenXR 1.0" src="https://img.shields.io/badge/OpenXR-1.0-185077?style=flat">
  <img alt="Vulkan 1.1" src="https://img.shields.io/badge/Vulkan-1.1-b34038?style=flat">
  <a href="LICENSE"><img alt="Apache 2.0" src="https://img.shields.io/badge/license-Apache_2.0-344558?style=flat"></a>
</p>

PicoSpace reimplements [PICO Spatial Bench](https://github.com/Ra9mirez11/pico-spatial-bench/tree/1e836ec761413390dc9f37ad4537be0f43f9c481) in Rust. Pick a specimen, change its distance or lighting, and watch frame times as you increase the load. The app owns the OpenXR session and records Vulkan commands directly. Android launches the native library through its system NativeActivity.

| Original Kotlin · Spatial SDK | PicoSpace 1.1 · OpenXR + Vulkan |
|:---:|:---:|
| [![Original app in Mixed Stage](docs/media/1.1.0-01-K.png)](docs/media/1.1.0-01-K.png) | [![Rust app with passthrough](docs/media/1.1.0-02-R.png)](docs/media/1.1.0-02-R.png) |

*PICO Emulator captures after sampling. Both scenes use a rotating 30 cm chrome gem at a nominal 1.25 m with studio HDR, back-face culling, the ruler and panels enabled.*

## What changed in 1.1

The original Rust trace showed long pauses around Vulkan submission. Version 1.1 caches command buffers per swapchain image, moves changing camera and draw data into mapped buffers and skips uploads when panel geometry is unchanged. Tracking and timing still run every frame.

![Rust 1.0 and 1.1 frame intervals in the PICO Emulator](docs/media/intervals.svg)

| Rust passthrough trace | 1.0.0 | 1.1.0 |
|---|---:|---:|
| Mean CPU time inside the Vulkan draw call | 0.394 ms | **0.196 ms** |
| P99 draw time | 1.043 ms | **0.474 ms** |
| P99 from wait return through submission | 2.488 ms | **1.156 ms** |
| Longest submission interval | 36.46 ms | **25.87 ms** |
| Intervals above 25 ms | 8 / 3,600 | **1 / 3,600** |

The first optimized run had one interval above the threshold. A second independent 3,600-interval run had two, with a 28.45 ms peak and 17.87 ms P99. Spikes remain possible.

[Original trace](benchmarks/v1.0.0/timing/rust.csv) · [Optimized trace](benchmarks/v1.1.0/timing/rust.csv) · [Independent repeat](benchmarks/v1.1.0/repeat/rust.csv)

## Kotlin vs. Rust

**PICO Emulator 6.3.1** · Guest 6.3.2 · Android API 36 · ARM64 · 60 Hz

Each comparison used four process starts per app, with a 20-second profiler capture after each warmup. Values below are medians. The two timing traces were collected separately. The [interactive dashboard](https://coldrazer.github.io/PicoSpace-Rust/) includes every run, observed ranges and a frame-by-frame plot.

| Measurement | Kotlin | Rust 1.1.0 | Change |
|---|---:|---:|---:|
| APK size | 26.00 MiB | 6.91 MiB | −73.4% |
| App memory (PSS) | 100.22 MiB | 54.19 MiB | −45.9% |
| Activity launch | 186.5 ms | 114.0 ms | −38.9% |
| App CPU | 6.11% | 5.70% | −6.8% |
| Spatial runtime CPU | 51.73% | 3.16% | −93.9% |
| OpenXR runtime CPU | 11.37% | 9.19% | −19.2% |
| App and four services combined | 73.87% | 22.31% | −69.8% |
| Whole guest busy | 22.77% | 10.75% | −52.8% |

CPU for the app and its services uses one virtual core as 100%. The combined figure includes the app, Spatial Runtime, OpenXR Runtime, XR extension and room provider. Kotlin delegates much of its rendering to the spatial runtime. Whole-guest utilization includes all six virtual cores. Launch time measures Android activity startup, before any guarantee of an interactive stereo frame.

### Frame pacing

| 3,600 intervals per trace | Kotlin ECS update | Rust OpenXR submission |
|---|---:|---:|
| Event rate | 60.00 Hz | 60.00 Hz |
| Median | 16.66 ms | 16.67 ms |
| P95 | 18.89 ms | 17.22 ms |
| P99 | 20.05 ms | 17.56 ms |
| Maximum | **21.73 ms** | 25.87 ms |
| Over 25 ms | **0** | 1 |

The two events occur at different points in the graphics pipeline. The Kotlin trace uses a [timing-only probe](benchmarks/probe.patch). All primary resource measurements use the unmodified Kotlin source. Rust had a shorter P99 while Kotlin had the shorter maximum.

> [!IMPORTANT]
> PICO CLI 1.0.0 reported no app FPS and flagged both builds as **FAIL (SPR)** against its 90 FPS fallback on a 60 Hz emulator. The runtime counter can exceed the guest refresh rate. These measurements cannot establish displayed FPS, physical headset performance or a language-only speedup.

<details>
<summary><strong>Earlier comparison · Kotlin vs. Rust 1.0.0</strong></summary>

| Metric | Kotlin | Rust 1.0.0 |
|---|---:|---:|
| APK size | 26.00 MiB | 6.90 MiB |
| App memory (PSS) | 100.26 MiB | 54.29 MiB |
| Activity launch | 256 ms | 126 ms |
| Combined CPU | 78.23% | 25.31% |
| Whole guest busy | 24.17% | 12.55% |
| P99 interval | 19.93 ms | 18.16 ms |
| Intervals over 25 ms | 2 | 8 |

[Earlier dashboard](https://coldrazer.github.io/PicoSpace-Rust/baseline.html) · [All eight earlier runs](benchmarks/v1.0.0/runs.csv)

</details>

## Try it on PICO Emulator

Download the [debug-signed ARM64 APK](https://github.com/coldrazer/PicoSpace-Rust/releases/tag/v1.1.0). It contains a release-optimized Rust library. With your PICO AVD running, substitute the serial from `pico-cli emulator status` if necessary.

```sh
adb -s emulator-5554 install -r PicoSpace-Rust-1.1.0-debug.apk
adb -s emulator-5554 shell am start -n com.picospatialbench.nativebench/android.app.NativeActivity \
  -a android.intent.action.MAIN -c android.intent.category.LAUNCHER
```

Use a controller to select controls, tap the model to pause it, or drag to rotate. The launcher name is **Spatial Bench Native**. Hand tracking is opt-in. The tests use synthetic rays for two-hand scaling. Live joint input remains unverified.

| Explore | Controls |
|---|---|
| **Calibration** | Choose one of four viewing distances from 0.65 to 4.80 m. Check specimen size and angular diameter against the depth ruler. |
| **Materials** | Switch among Sphere, Gem, Torus and Cube. Tune Chrome, Glass, Holo, Wire or Matte, then export a Kotlin SDK material example. |
| **Timing** | Run the 27-scene suite or sweep 1, 25, 100 and 400 instances. Save frame data and summary CSVs. |
| **Room** | Switch between the calibration grid and the simulated room with passthrough. |

[Build from source](GUIDE.md#build-from-source) · [Keyboard controls](GUIDE.md#emulator-shortcuts) · [Renderer notes](GUIDE.md#renderer-notes) · [Benchmark protocol](benchmarks/README.md) · [Raw measurements](benchmarks/v1.1.0)

## Credits and license

Based on [Ra9mirez11’s PICO Spatial Bench](https://github.com/Ra9mirez11/pico-spatial-bench). PicoSpace is an independent project under [Apache 2.0](LICENSE). See [NOTICE](NOTICE), the [upstream MIT license](assets/UPSTREAM-LICENSE) and the [Ubuntu Font Licence](app/src/main/assets/UFL.txt). The [banner](docs/media/picospace.png) uses [AI-generated artwork](docs/media/banner-prompt.txt). The app screenshots and traces come from the emulator.
