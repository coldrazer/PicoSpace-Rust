# PicoSpace operator guide

[Repository overview](README.md) · [Kotlin comparison protocol](benchmarks/README.md) · [Download v1.2.0](https://github.com/coldrazer/PicoSpace-Rust/releases/tag/v1.2.0)

The Android launcher displays **Spatial Bench Native**. The OpenXR app owns an immersive session and composites an optional passthrough layer. It uses a local coordinate system and does not join the Spatial SDK shared stage.

## Run

Use the debug-signed APK on an ARM64 PICO Emulator with Vulkan and OpenXR. The package is `com.picospatialbench.nativebench`. It updates earlier versions signed with the same key. An APK you build locally will normally use a different key from the distributed APK. It can coexist with the separate Spatial SDK app. Start your AVD if necessary and replace the example serial with the one shown in the emulator status.

```sh
pico-cli emulator start --avd SpatialBenchNative
pico-cli emulator status
adb -s emulator-5554 install -r app/build/outputs/apk/debug/app-debug.apk
adb -s emulator-5554 shell am start -S -n com.picospatialbench.nativebench/android.app.NativeActivity -a android.intent.action.MAIN -c android.intent.category.LAUNCHER
```

The benchmark VM ran PICO Emulator 6.3.1 with system build 6.3.2, API 36. The OpenXR runtime selected two 1920 × 1920 views with a 16.67 ms predicted period. All performance results come from this virtual device. Host unit tests check logic only.

## Workbench

- **Scene** selects Sphere, Gem, Torus or Cube. Table, Cockpit, Wall and Limit place the model at 0.65, 1.25, 2.20 and 4.80 m from the local origin. The ruler spans 0.5 to 5 m. The last half meter is orange. The readout shows target size per specimen, its depth and nominal angular diameter. Scaling ranges from 50% to 200%.
- **Surface** switches between Chrome, Glass, Holo, Wire and Matte. Tune metallic, roughness, opacity, studio HDR exposure and culling. Chrome, Glass and Matte use GGX shading with directional lights and a filtered studio panorama. Glass approximates transmission with the environment map. Holo and Wire are unlit additive effects. Wire uses barycentric triangle edges.
- **Timing** shows the last 120 intervals, rolling averages, P95, P99, worst interval since reset, wall time after waiting and asynchronous stereo GPU timestamps. Orange graph segments exceed 1.5 predicted periods. The cumulative 90 and 60 Hz counters use the upstream 11.6 and 17.2 ms thresholds. At 60 Hz most frames will exceed 11.6 ms.
- **Input** displays active input sources, taps, drag and scale updates. Aim with a controller and use the trigger to select a control. Tap a model to toggle rotation. Hold and move to rotate. Drag X/Y use the ray intersection at model depth and Z follows the ray origin. Holding both inputs scales by their change in separation.
- **Hand tracking** is optional. Select Enable hand tracking under Input to bring up PICO's permission prompt. The app checks permission when it resumes or regains focus. A permission change recreates the XR session. The app uses valid thumb and index tips, with 22 mm pinch and 38 mm release thresholds. Controller access works independently. No webcam or hand permission was enabled for the included validation. Two-hand scaling was tested with synthetic rays.
- **Guide** contains five troubleshooting pages, the deterministic 27-scene suite and material export. Export copies a PICO Spatial SDK 6.3.4 Kotlin snippet, logs it under SpatialBench and saves it in app storage. This is an integration example for a consuming project with its own SDK context, entities and HDR texture. The native app does not compile or execute the snippet.


### Emulator shortcuts

Use `adb -s emulator-5554 shell input keyevent KEYCODE_S` to send a key to the focused app. Shortcuts also work from a forwarded keyboard.

| Keys | Effect |
|---|---|
| S, M, D | Cycle shape, material or distance |
| Plus / Minus | Increase or decrease specimen size |
| Space, L, P | Toggle rotation, ruler or passthrough |
| C, I | Cycle face culling or toggle studio HDR |
| Tab, G, H | Change left tab, right tab or panel visibility |
| W | Cycle 1, 25, 100 or 400 instances |
| B | Start load sweep or stop active benchmark |
| U | Start 27-scene suite |
| T, R | Reset stats and restart capture, or reset the entire scene |
| E, J | Export current material or request hand access |

## Build from source

Use macOS or Linux, recent stable Rust, JDK 21, Android SDK platform 36, Build Tools 36.0.0 and NDK r27c. Set `JAVA_HOME`, `ANDROID_HOME` and `ANDROID_NDK_HOME` to the corresponding directories. Put Cargo and Android platform-tools on PATH. Dependency downloads need a network connection on the first build.

```sh
rustup target add aarch64-linux-android
cargo test --locked
cargo clippy --target aarch64-linux-android --locked -- -D warnings
./gradlew clean assembleDebug
```

Gradle packages the release-optimized Rust library, the Khronos OpenXR loader and Android resources in `app/build/outputs/apk/debug/app-debug.apk`. It signs with the local Android debug certificate. Use a separate release signing configuration for distribution. Android's system NativeActivity hosts the Rust app. JNI calls reach OS permission and clipboard services. Application logic, rendering commands, interaction, text layout and sampling are written in Rust. The build compiles GLSL into validated SPIR-V with the NDK tools and generates the glyph and HDR atlas.

## Run the native-only suite

Run the following commands sequentially from the project root. They require ADB, PICO CLI and Python 3. Both scripts check for an emulator and PICO OpenXR runtime before installing the built APK. They restart this package. Keep the virtual camera centered, leave the app focused, and avoid video capture or other workloads during sampling. A complete run takes roughly four minutes at 60 Hz.

```sh
./scripts/benchmark.sh emulator-5554 build/report
./scripts/scenarios.sh emulator-5554 build/report
python3 scripts/report.py build/report
```

1. The first script captures 10,800 consecutive intervals after 120 warmup intervals. It runs the PICO CLI live profiler and records memory and display information. The app times completed `xrEndFrame` calls. The Vulkan timestamp belongs to the previous use of the same swapchain image. A blank GPU value means the timing was unavailable.
2. The second script measures 27 scenes at 180 intervals each after 60 warmup intervals per case. It then measures a chrome torus at four loads with 90 warmup and 600 measured intervals per load. A separate 300-interval sample checks passthrough. An interrupted case restarts its warmup. While a run is active, only Stop and Reset are available.
3. The final command validates case order and completeness and merges the data into `build/report/benchmark.md`. PICO CLI 1.0.0 can flag a 60 Hz run as FAIL (SPR) when its app FPS channel is unavailable. Read that result alongside the measured runtime FPS and predicted OpenXR period. The emulator does not establish physical headset thermals, GPU utilization, battery consumption or sustained frame rates.

For manual runs, use Reset stats after setting up a scene. Wait for the CSV completion message before pulling a file. The next completed run of that type replaces its previous file. A suite uses the current environment, resets the scene to known settings and finishes on the last case. A load sweep uses the current shape and surface.

```sh
adb -s emulator-5554 logcat -s SpatialBench
# From a second terminal after the relevant capture or export
for file in frames.csv suite.csv sweep.csv material.kt; do
  adb -s emulator-5554 exec-out run-as com.picospatialbench.nativebench cat "files/$file" > "$file"
done
```

## Source map

| Location | Role |
|---|---|
| `src/app.rs`, `src/platform.rs` | Native activity, session lifecycle, passthrough, Android services |
| `src/controls.rs`, `src/bench.rs` | Action bindings, joints, ray tests, state, scenarios, snippet export |
| `src/gpu.rs`, `src/resources.rs`, `shaders/` | Vulkan device, memory, graphics pipelines, instancing, timestamps |
| `src/mesh.rs`, `src/view.rs`, `src/ui.rs` | Geometry, stereo projection, world-space panels and calibration rail |
| `src/metrics.rs`, `scripts/` | Rolling statistics, logs, CSV export, emulator automation and reporting |

## Renderer notes

The OpenXR swapchain has one array layer per eye. Each image owns its command buffer, fence, panel buffer and mapped scene data. Two 128-byte camera blocks begin at byte offsets 0 and 256 in that data. Three indirect draw records follow at offsets 512, 528 and 544. They describe the background and ruler, instanced specimen, and overlay. The model draw uses one instance per object.

After xrEndFrame returns, the renderer polls the preceding image’s fence. If ready, it reads the timestamps and resets the fence. It falls back to a blocking wait on reuse for any outstanding image. Mapped data stays untouched until completion. The two descriptors per image bind the appropriate eye block. Changes to lighting, motion, mesh selection, view poses, load and UI geometry only change buffer contents. Switching the blend or culling pipeline triggers command recording on the next use of each image. Query results are read once the image fence has completed.

OpenXR and input polling run each frame. The HUD mesh refreshes every sixth rendered frame and immediately on interaction. Each image uploads a new mesh only when its revision changes. Timing samples still count every completed focused frame.

## Visual QA

Use a centered view and right controller mode with the APK focused. Running `./scripts/check-controls.sh emulator-5554 build/report` exercises a virtual controller, captures the panels and saves a Kotlin example. The export replaces the emulator clipboard. For a host viewport offset, set `PICO_AIM_X` to the normalized horizontal ray coordinate. Use the logged pointer position to check alignment. The virtual UI center is x = 900.

### Frame diagnostics in 1.2

Android’s display-priority request applies to the native render loop. If the OS declines the request the app logs the exception and continues. No system or emulator settings change. After 120 warmup intervals the app records 10,800 consecutive submissions. The [stage definitions](benchmarks/README.md#reading-a-rust-interval) explain the CSV columns. The `collect_in_draw` flag lets you check whether a pending image still needed synchronization in the draw call.
