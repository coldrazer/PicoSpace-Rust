# Benchmark protocol

[Interactive report](https://coldrazer.github.io/PicoSpace-Rust/) · [v1.1.0 evidence](v1.1.0) · [v1.0.0 evidence](v1.0.0) · [Native-only tests](../GUIDE.md#run-the-native-only-suite)

Both comparisons use the original Kotlin application at [Ra9mirez11/pico-spatial-bench, commit 1e836ec](https://github.com/Ra9mirez11/pico-spatial-bench/tree/1e836ec761413390dc9f37ad4537be0f43f9c481). The main runs use its untouched source. A timing-only APK adds [a timestamp buffer](probe.patch) with a separate package ID. Its results are excluded from CPU, launch, size and memory figures.

## Test design

A single ARM64 PICO Emulator 6.3.1 virtual device ran guest system 6.3.2, Android API 36. The display operated at 60 Hz with six virtual CPU cores. The pose remained fixed within each comparison. The requested scene was one rotating 30 cm chrome gem, 1.25 m from the local origin, back-face culling, studio illumination at 8.5, ruler and controls visible. The Kotlin app uses Mixed Stage. Native Rust composites passthrough over the same simulated room using OpenXR. Geometry, controls and materials were matched by configuration. The UI, transforms, lighting equations and presentation paths differ.

- **Resources.** The order was Kotlin, Rust, Rust, Kotlin, repeated twice. Each run force-stopped the apps, launched one process, allowed seven seconds for setup and ran PICO CLI for 20 seconds. The native build switched to passthrough two seconds into setup. Activity state and the native layer were checked. Screenshots of the first pair were taken after collection. We report four-run medians per app. The range in the report is the observed minimum and maximum.
- **Pacing.** One separate capture per app measured 3,600 intervals. The Kotlin probe waited five seconds and recorded 3,601 monotonic timestamps at ECS callback entry alongside SDK deltas. It exported on a worker thread after the last timestamp. Rust switched to passthrough, restarted capture three seconds later, skipped 120 intervals and counted completed xrEndFrame calls. The first comparison ran Kotlin first. Version 1.1 ran Rust first. The repeat is a separate confirmation of the Rust capture, excluded from the primary comparison.
- **Interpretation.** The 25 ms threshold equals 1.5 predicted display periods. Rates are event counts divided by elapsed time. Percentiles use nearest rank. Neither event source counts photons or dropped display frames. Emulator scheduling and host contention can change the tail. These are application comparisons, and the results cannot isolate the effects of language choice.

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
python3 compare.py "$ANDROID_SERIAL"
python3 timing.py "$ANDROID_SERIAL" --repeat
python3 verify.py
python3 report.py
```

Replace the serial with the dedicated PICO AVD shown by the status command. Leave it focused during measurement and avoid large host workloads. The package `com.picospatialbench.app` is also used by the earlier hybrid app. Installation can update it when signatures match. Build paths and debug certificates affect APK hashes. The collectors check for a PICO runtime and emulator before restarting the test packages. Reruns overwrite `results/` and `comparison.html`. Versioned evidence is separate.

## Read the evidence

| File in each version | What it records |
|---|---|
| [device.json](v1.1.0/device.json) and [display.txt](v1.1.0/display.txt) | Guest details and the two APK hashes checked against installed files |
| [runs.csv](v1.1.0/runs.csv) and [summary.csv](v1.1.0/summary.csv) | All eight launches and per-application medians, minima, maxima and relative changes |
| [timing/](v1.1.0/timing/) and [pacing.csv](v1.1.0/pacing.csv) | First paired interval capture and derived statistics |
| [repeat/](v1.1.0/repeat/) | Independent confirmation run with the same Rust APK |
| [01-K](v1.1.0/01-K) through [08-K](v1.1.0/08-K) | Android launch output, memory dumps, CPU tick snapshots, XR logs and PICO CLI JSON for each run |

**Activity launch** is Android's TotalTime after a process restart with warm system caches. It does not establish time to the first interactive stereo frame. **Memory** is the app process TOTAL PSS in KiB divided by 1024. Shared services are long-lived, so their memory is recorded separately.

**CPU** percentages are 100 times the change in user and kernel ticks divided by guest clock ticks per second and elapsed guest uptime. Each 100% represents one core. The combined figure sums the app, spatial runtime, OpenXR runtime, XR extension and room provider before taking the median. Unrelated activity in shared services may contribute. Whole-guest busy time measures all six cores and excludes idle time and I/O wait. It includes profiler overhead.

**Profiler limitations.** PICO CLI did not report app FPS. Its runtime count exceeded 60 for Kotlin despite a 60 Hz guest. CLI 1.0.0 flagged FAIL (SPR) against a 90 FPS fallback. The raw PxrMetric fields FrmTime, FrmCpu, FrmGpu and MTP originate in different processes for the two renderers. They remain in the CSV for diagnostics. They cannot establish a like-for-like GPU, display or motion-to-photon comparison.

The Rust-only 400-instance sweep has no counterpart upstream. Run it separately using the [native suite](../GUIDE.md#run-the-native-only-suite).

## Inspect or regenerate the published results

From this directory run `python3 verify.py --input v1.1.0` to check the archived totals directly against the launch records, process counters and memory reports. To rebuild the site from the archived data run the commands below. Generating the site uses only Python's standard library.

```sh
python3 report.py --input v1.0.0 --site
python3 report.py --input v1.1.0 --site
python3 chart.py
```

[Full run table for v1.0.0](v1.0.0/runs.csv) · [First Rust trace](v1.0.0/timing/rust.csv) · [Optimized trace](v1.1.0/timing/rust.csv) · [Repeat](v1.1.0/repeat/rust.csv)
