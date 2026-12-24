<p align="center">
  <img src="docs/media/picospace.png" width="100%" alt="PicoSpace — Rust, OpenXR and Vulkan">
</p>

<p align="center">
  <strong>A native XR workbench for PICO that puts a ruler, a material lab and a frame profiler in the same room.</strong>
</p>

<p align="center">
  <a href="https://github.com/coldrazer/PicoSpace-Rust/releases/download/v1.2.0/PicoSpace-Rust-1.2.0-debug.apk"><strong>Download APK ↓</strong></a> &nbsp; · &nbsp;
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

### Test scene

| Original Kotlin · Spatial SDK | PicoSpace 1.2 · OpenXR + Vulkan |
|:---:|:---:|
| [![Original app in Mixed Stage](docs/media/1.2.0-01-K.png)](docs/media/1.2.0-01-K.png) | [![Rust app with passthrough](docs/media/1.2.0-02-R.png)](docs/media/1.2.0-02-R.png) |

*PICO Emulator captures after sampling. Both scenes use a rotating 30 cm chrome gem at a nominal 1.25 m with studio HDR, back-face culling, the ruler and panels enabled.*

## PICO Emulator benchmarks

| [![Test scene](docs/media/scene.webp)](#test-scene) | [![Frame pacing](docs/media/pacing.webp)](#frame-pacing) | [![Resource use](docs/media/resources.webp)](#resource-use) | [![Individual runs](docs/media/runs.webp)](https://coldrazer.github.io/PicoSpace-Rust/#all-runs) |
|:---:|:---:|:---:|:---:|
| [Test scene](#test-scene) | [Frame pacing](#frame-pacing) | [Resource use](#resource-use) | [Individual runs ↗](https://coldrazer.github.io/PicoSpace-Rust/#all-runs) |

*The four navigation images are [AI illustrations](docs/media/benchmark-prompt.txt). The scene captures and timing chart use emulator output.*

### Frame pacing

**Rust recorded 8 intervals above 25 ms across 21,600 submissions.** The quieter repeat had three such intervals in each app. Kotlin measures ECS callbacks using a [timing-only probe](benchmarks/probe.patch). Rust measures completed OpenXR submissions. Both ran near the emulator’s 60 Hz cadence.

| Capture · 10,800 intervals each | Event rate | P95 | P99 | Peak | Over 25 ms |
|---|---:|---:|---:|---:|---:|
| First · Kotlin | 59.94 Hz | 19.18 ms | 20.89 ms | 42.27 ms | 25 |
| First · Rust | 59.98 Hz | 17.34 ms | 17.81 ms | 36.41 ms | 5 |
| Repeat · Rust | 59.99 Hz | 17.26 ms | 17.69 ms | 29.22 ms | 3 |
| Repeat · Kotlin | 59.98 Hz | 18.66 ms | 19.60 ms | 84.25 ms | 3 |

The first pass overlapped development work on the host. The repeat reversed the order and ran without concurrent project work. An incomplete Kotlin export was discarded and recaptured with slower logging after sampling. The [protocol](benchmarks/README.md) describes the two timing builds.

[![All Kotlin and Rust intervals from both captures](docs/media/intervals.svg)](https://coldrazer.github.io/PicoSpace-Rust/#pacing)

### Where the spikes occurred

Version 1.2 polls the preceding swapchain image’s fence after submission. It reads completed timestamps and resets that fence before the next OpenXR wait. The safety check on image reuse remained in place and **no measured draw needed the fallback**. The render thread also requests Android display priority.

| Rust measurement | 1.1 first | 1.1 repeat | 1.2 first | 1.2 repeat |
|---|---:|---:|---:|---:|
| Intervals | 3,600 | 3,600 | 10,800 | 10,800 |
| P99 Vulkan draw | 0.474 ms | 0.759 ms | 0.192 ms | 0.169 ms |
| P99 wait return to submission | 1.156 ms | 1.714 ms | 1.327 ms | 1.263 ms |
| P99 submission interval | 17.56 ms | 17.87 ms | 17.81 ms | 17.69 ms |
| Intervals above 25 ms per 10,000 | 2.78 | 5.56 | 4.63 | 2.78 |

The draw call got shorter partly because cleanup moved outside it. Overall frame pacing still varied. In two of the eight long intervals, `xrWaitFrame` alone exceeded 25 ms. In the worst interval, 15.12 ms elapsed during image release and frame completion. These timings include scheduling delays. They cannot distinguish the runtime, driver and host scheduler.

[Inspect all eight slow intervals](https://coldrazer.github.io/PicoSpace-Rust/#outliers) · [Stage statistics](benchmarks/v1.2.0/stages.csv) · [Raw traces](benchmarks/v1.2.0/timing) · [Reverse order](benchmarks/v1.2.0/repeat)

### Resource use

**PICO Emulator 6.3.1** · Guest 6.3.2 · Android API 36 · ARM64 · 60 Hz

Four launches per app, each followed by seven seconds of setup and a 45-second profiler capture. The table shows medians and the change relative to Kotlin. These runs use the original Kotlin source.

| Measurement | Kotlin | Rust 1.2.0 | Change |
|---|---:|---:|---:|
| APK size | 26.00 MiB | 6.95 MiB | −73.3% |
| App memory (PSS) | 95.62 MiB | 54.42 MiB | −43.1% |
| Activity launch | 231.5 ms | 132.5 ms | −42.8% |
| App CPU | 6.33% | 7.56% | +19.6% |
| Spatial runtime CPU | 58.29% | 3.68% | −93.7% |
| OpenXR runtime CPU | 12.73% | 10.85% | −14.7% |
| App and four services combined | 82.27% | 26.69% | −67.6% |
| Whole guest busy | 25.53% | 13.05% | −48.9% |

CPU uses one virtual core as 100%. The combined figure adds the app and the spatial, OpenXR, XR extension and room services inside each run. Whole-guest busy time covers all six cores. Launch measures Android activity startup with warm caches. [Inspect all runs](benchmarks/v1.2.0/runs.csv).

> [!IMPORTANT]
> PICO CLI 1.0.0 reported no app FPS and flagged both builds as **FAIL (SPR)** against its 90 FPS fallback on a 60 Hz emulator. The runtime counter can exceed the guest refresh rate. These measurements cannot establish displayed FPS, physical headset performance or a language-only speedup.

[v1.2 dashboard](https://coldrazer.github.io/PicoSpace-Rust/) · [v1.1 dashboard](https://coldrazer.github.io/PicoSpace-Rust/v1.1.html) · [v1.0 dashboard](https://coldrazer.github.io/PicoSpace-Rust/baseline.html)

<details>
<summary><strong>Earlier comparison · Kotlin vs. Rust 1.1.0</strong></summary>

| Metric | Kotlin | Rust 1.1.0 |
|---|---:|---:|
| APK size | 26.00 MiB | 6.91 MiB |
| App memory (PSS) | 100.22 MiB | 54.19 MiB |
| Activity launch | 186.5 ms | 114.0 ms |
| Combined CPU | 73.87% | 22.31% |
| Whole guest busy | 22.77% | 10.75% |
| P99 interval | 20.05 ms | 17.56 ms |
| Intervals over 25 ms | 0 | 1 |

[All eight runs](benchmarks/v1.1.0/runs.csv) · [3,600-interval traces](benchmarks/v1.1.0/timing)

</details>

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

Download the [debug-signed ARM64 APK](https://github.com/coldrazer/PicoSpace-Rust/releases/tag/v1.2.0). It contains a release-optimized Rust library. With your PICO AVD running, substitute the serial from `pico-cli emulator status` if necessary.

```sh
adb -s emulator-5554 install -r PicoSpace-Rust-1.2.0-debug.apk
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

[Build from source](GUIDE.md#build-from-source) · [Keyboard controls](GUIDE.md#emulator-shortcuts) · [Renderer notes](GUIDE.md#renderer-notes) · [Benchmark protocol](benchmarks/README.md) · [Raw measurements](benchmarks/v1.2.0)

## Credits and license

Based on [Ra9mirez11’s PICO Spatial Bench](https://github.com/Ra9mirez11/pico-spatial-bench). PicoSpace is an independent project under [Apache 2.0](LICENSE). See [NOTICE](NOTICE), the [upstream MIT license](assets/UPSTREAM-LICENSE) and the [Ubuntu Font Licence](app/src/main/assets/UFL.txt). The [banner](docs/media/picospace.png) uses [AI-generated artwork](docs/media/banner-prompt.txt). The app screenshots and traces come from the emulator.
