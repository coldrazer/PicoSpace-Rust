# Benchmark protocol

[Interactive report](https://coldrazer.github.io/PicoSpace-Rust/) · [v1.2.0 evidence](v1.2.0) · [v1.1.0 evidence](v1.1.0) · [v1.0.0 evidence](v1.0.0) · [Native-only tests](../GUIDE.md#run-the-native-only-suite)

All comparisons use the original Kotlin application at [Ra9mirez11/pico-spatial-bench, commit 1e836ec](https://github.com/Ra9mirez11/pico-spatial-bench/tree/1e836ec761413390dc9f37ad4537be0f43f9c481). The main runs use its untouched source. A timing-only APK adds [a timestamp buffer](probe.patch) with a separate package ID. Its results are excluded from CPU, launch, size and memory figures.

## Test design

A single ARM64 PICO Emulator 6.3.1 virtual device ran guest system 6.3.2, Android API 36. The display operated at 60 Hz with six virtual CPU cores. The pose remained fixed within each comparison. The requested scene was one rotating 30 cm chrome gem, 1.25 m from the local origin, back-face culling, studio illumination at 8.5, ruler and controls visible. The Kotlin app uses Mixed Stage. Native Rust composites passthrough over the same simulated room using OpenXR. Geometry, controls and materials were matched by configuration. The UI, transforms, lighting equations and presentation paths differ.

- **Resources.** The order was Kotlin, Rust, Rust, Kotlin, repeated twice. Each run force-stopped the apps, launched one process, allowed seven seconds for setup and ran PICO CLI for 45 seconds in 1.2 and 20 seconds in earlier versions. The native build switched to passthrough two seconds into setup. Activity state and the native layer were checked. Screenshots of the first pair were taken after collection. We report four-run medians per app. The range in the report is the observed minimum and maximum.
- **Pacing.** Version 1.2 measured 10,800 consecutive intervals per app, twice. Earlier versions measured 3,600 per trace. The Kotlin probe waited five seconds and recorded one more monotonic timestamp than the requested interval count at ECS callback entry alongside SDK deltas. It exported on a worker thread after the last timestamp. Rust switched to passthrough, restarted capture three seconds later, skipped 120 intervals and counted completed xrEndFrame calls. Version 1.2 ran Kotlin then Rust, and repeated in reverse order. During the first pass there was concurrent development work on the host, including a Cargo check during Kotlin. The reverse pass ran without concurrent project work. Both appear separately to make run-to-run variation visible. Version 1.0 ran Kotlin first. Version 1.1 ran Rust first and repeated Rust alone.
- **Interpretation.** The 25 ms threshold equals 1.5 predicted display periods. Rates are event counts divided by elapsed time. Percentiles use nearest rank. Neither event source counts photons or dropped display frames. Emulator scheduling and host contention can change the tail. These are application comparisons, and the results cannot isolate the effects of language choice.

The first Kotlin timing APK had SHA-256 `d012ed5693cd86c9f2b294efc37465f8853466983c848a0b4aa831059a6ce1d6`. Android dropped the end of an attempted reverse-order log export. That partial export was excluded. For the complete repeat, the [probe patch](probe.patch) adds a 20 ms pause every ten log messages **after** the final recorded timestamp. The repeat APK had SHA-256 `34c8e174dcd3c2fc5571857deaa802690a2942028cb07b4f5f89903dfee27543`. Reproduction uses the more reliable exporter for both traces. The primary Kotlin APK is identical to the one used for the 1.1 resource comparison.

One [incomplete Kotlin resource run](v1.2.0/incomplete/05-K) ended before memory collection because the PICO runtime emitted negative MTP values and the original parser accepted only positive numbers. Its logs are preserved separately. Run 05 was repeated after allowing signed values. The tables use only complete runs, and MTP values are diagnostic only.

## Reproduce on a dedicated emulator

Use JDK 21, Android SDK 36 with Build Tools 36.0.0, Python 3, ADB and PICO CLI 1.0.0. Follow [the build instructions](../GUIDE.md#build-from-source) to build the native APK first. Run these commands from the repository root. The Kotlin build script expects a fresh directory for each checkout and reads only the pinned commit. The release variant uses the installed SDK 36 to compile. Target and minimum API remain 35. The release lint task was skipped because the lint dependency was unavailable offline. Both primary APKs use a local Android debug certificate. The native APK packages the release-optimized Rust library.

```sh
git clone https://github.com/Ra9mirez11/pico-spatial-bench.git /tmp/picospace-reference
cd benchmarks
./build-kotlin.sh /tmp/picospace-reference
cp ../app/build/outputs/apk/debug/app-debug.apk rust.apk
pico-cli emulator status
export ANDROID_SERIAL=emulator-5554
adb install -r kotlin.apk
adb install -r probe.apk
adb install -r rust.apk
python3 timing.py "$ANDROID_SERIAL"
python3 timing.py "$ANDROID_SERIAL" --repeat
python3 compare.py "$ANDROID_SERIAL"
python3 verify.py
python3 report.py
```

Replace the serial with the dedicated PICO AVD shown by the status command. Leave it focused during measurement and avoid large host workloads. The package `com.picospatialbench.app` is also used by the earlier hybrid app. Installation can update it when signatures match. Build paths and debug certificates affect APK hashes. The collectors check for a PICO runtime and emulator before restarting the test packages. Reruns overwrite `results/` and `comparison.html`. Versioned evidence is separate.

## Read the evidence

| File in each version | What it records |
|---|---|
| [device.json](v1.2.0/device.json) and [display.txt](v1.2.0/display.txt) | Guest details and the two APK hashes checked against installed files |
| [runs.csv](v1.2.0/runs.csv) and [summary.csv](v1.2.0/summary.csv) | All eight launches and per-application medians, minima, maxima and relative changes |
| [timing/](v1.2.0/timing/) and [pacing.csv](v1.2.0/pacing.csv) | First paired interval capture and derived statistics |
| [repeat/](v1.2.0/repeat/) | Reverse order, same Rust binary and post-capture logging adjustment in Kotlin |
| [01-K](v1.2.0/01-K) through [08-K](v1.2.0/08-K) | Android launch output, memory dumps, CPU tick snapshots, XR logs and PICO CLI JSON for each run |

| [stages.csv](v1.2.0/stages.csv) and [outliers.csv](v1.2.0/outliers.csv) | Rust stage statistics and every interval above 25 ms from both traces |

### Reading a Rust interval

The clock starts when one xrEndFrame returns and stops on the next return. All wall-clock durations include scheduling delays. The PICO runtime and driver also run outside the app. A long call localizes elapsed time but cannot identify which thread or system caused the pause.

| CSV column | Timed work |
|---|---|
| `retire_ms` | Check the preceding image’s fence after the previous submission, read completed timestamps and reset a ready fence |
| `wait_ms` | xrWaitFrame, including ordinary pacing |
| `prepare_ms` | xrBeginFrame, locating views, controls, app updates and panel composition |
| `acquire_ms` | Acquire the swapchain image and wait for it |
| `draw_ms` | Update mapped buffers, record if needed and submit. Includes pending image collection when `collect_in_draw` is 1 |
| `finish_ms` | Release the swapchain image, assemble composition layers and complete xrEndFrame |
| `after_wait_ms` | Sum of prepare, acquire, draw and finish |
| `prior_image_gpu_ms` | Timestamp span on the previous use of that swapchain image, excluded from CPU stage sums |

The difference between the full interval and retirement, wait and total after wait includes HUD statistics, Android and OpenXR event polling, logging and any time descheduled between those measurements. P99 uses nearest rank. All submitted intervals remain in the exported traces.

**Activity launch** is Android's TotalTime after a process restart with warm system caches. It does not establish time to the first interactive stereo frame. **Memory** is the app process TOTAL PSS in KiB divided by 1024. Shared services are long-lived, so their memory is recorded separately.

**CPU** percentages are 100 times the change in user and kernel ticks divided by guest clock ticks per second and elapsed guest uptime. Each 100% represents one core. The combined figure sums the app, spatial runtime, OpenXR runtime, XR extension and room provider before taking the median. Unrelated activity in shared services may contribute. Whole-guest busy time measures all six cores and excludes idle time and I/O wait. It includes profiler overhead.

**Profiler limitations.** PICO CLI did not report app FPS. Its runtime count exceeded 60 for Kotlin despite a 60 Hz guest. CLI 1.0.0 flagged FAIL (SPR) against a 90 FPS fallback. The raw PxrMetric fields FrmTime, FrmCpu, FrmGpu and MTP originate in different processes for the two renderers. They remain in the CSV for diagnostics. They cannot establish a like-for-like GPU, display or motion-to-photon comparison.

The Rust-only 400-instance sweep has no counterpart upstream. Run it separately using the [native suite](../GUIDE.md#run-the-native-only-suite).

## Inspect or regenerate the published results

From this directory run `python3 verify.py --input v1.2.0` to check the archived totals directly against the launch records, process counters and memory reports. To rebuild the site from the archived data run the commands below. Generating the site uses only Python's standard library.

```sh
python3 report.py --input v1.0.0 --site
python3 report.py --input v1.1.0 --site
python3 report.py --input v1.2.0 --site
python3 chart.py
```

[Full run table for v1.0.0](v1.0.0/runs.csv) · [First Rust trace](v1.0.0/timing/rust.csv) · [Optimized trace](v1.1.0/timing/rust.csv) · [Repeat](v1.1.0/repeat/rust.csv)
