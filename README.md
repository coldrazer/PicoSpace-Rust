<p align="center">
  <img src="docs/media/picospace.png" width="100%" alt="PicoSpace — Rust, OpenXR and Vulkan">
</p>

<p align="center">
  <strong>A native XR workbench for PICO that puts a ruler, a material lab and a frame profiler in the same room.</strong>
</p>

<p align="center">
  <a href="https://github.com/coldrazer/PicoSpace-Rust/releases/download/v1.2.0/PicoSpace-Rust-1.2.0-debug.apk"><strong>Download APK ↓</strong></a> &nbsp; · &nbsp;
  <a href="GUIDE.md">Build and controls</a>
</p>

<p align="center">
  <a href="https://github.com/coldrazer/PicoSpace-Rust/actions/workflows/verify.yml"><img alt="Verification" src="https://github.com/coldrazer/PicoSpace-Rust/actions/workflows/verify.yml/badge.svg"></a>
  <img alt="Android ARM64" src="https://img.shields.io/badge/Android-arm64--v8a-106c62?style=flat">
  <img alt="OpenXR 1.0" src="https://img.shields.io/badge/OpenXR-1.0-185077?style=flat">
  <img alt="Vulkan 1.1" src="https://img.shields.io/badge/Vulkan-1.1-b34038?style=flat">
  <a href="LICENSE"><img alt="Apache 2.0" src="https://img.shields.io/badge/license-Apache_2.0-344558?style=flat"></a>
</p>

PicoSpace reimplements [PICO Spatial Bench](https://github.com/Ra9mirez11/pico-spatial-bench/tree/1e836ec761413390dc9f37ad4537be0f43f9c481) in Rust. Pick a specimen, change its distance or lighting, and watch frame times as you increase the load. The app owns the OpenXR session and records Vulkan commands directly. Android launches the native library through its system NativeActivity.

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

[Build from source](GUIDE.md#build-from-source) · [Keyboard controls](GUIDE.md#emulator-shortcuts) · [Renderer notes](GUIDE.md#renderer-notes)

## Credits and license

Based on [Ra9mirez11’s PICO Spatial Bench](https://github.com/Ra9mirez11/pico-spatial-bench). PicoSpace is an independent project under [Apache 2.0](LICENSE). See [NOTICE](NOTICE), the [upstream MIT license](assets/UPSTREAM-LICENSE) and the [Ubuntu Font Licence](app/src/main/assets/UFL.txt). The [banner](docs/media/picospace.png) uses [AI-generated artwork](docs/media/banner-prompt.txt).
