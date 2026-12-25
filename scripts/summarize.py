"""Summarize one PICO Emulator capture using standard-library Python only."""

import csv
import hashlib
import json
import math
import statistics
import sys
from pathlib import Path

folder, apk = map(Path, sys.argv[1:])
with (folder / "frames.csv").open() as file:
    rows = list(csv.DictReader(file))
if [int(r["interval"]) for r in rows] != list(range(1, 10801)):
    raise ValueError("Expected 10,800 consecutive measured intervals")


def samples(key):
    return [float(r[key]) for r in rows if r[key]]


def summary(label, values):
    if not values:
        return f"| {label} | unavailable | – | – | – | – |"
    values.sort()

    def pct(rank):
        return values[math.ceil(len(values) * rank / 100) - 1]

    stats = [statistics.mean(values), pct(50), pct(95), pct(99), max(values)]
    return f"| {label} | " + " | ".join(f"{v:.3f}" for v in stats) + " |"


raw = json.loads((folder / "pico-live.json").read_text())
runtime = raw["summary"]["sysFps"]
verdict = raw["diagnosis"]
app = [r["appFps"] for r in raw["rawData"] if r["appFps"] is not None]
app_fps = f"{statistics.mean(app):.2f} FPS" if app else "unavailable"
intervals = samples("submit_interval_ms")
seconds = sum(intervals) / 1000
periods = samples("predicted_period_ms")
slow = sum(dt > 1.5 * period for dt, period in zip(intervals, periods))
gpu_samples = samples("prior_image_gpu_ms")
device = (folder / "device.txt").read_text().splitlines()
session = (folder / "session.txt").read_text().splitlines()
settings = next(
    (s.split("::app: ")[-1] for s in session if "per eye" in s),
    "Stereo swapchain settings unavailable",
)
explanation = ""
if not app and verdict.get("category") == "SPR":
    explanation = (
        "In PICO CLI 1.0.0, the runtime-only test flags any sample below 90 FPS "
        "when app FPS is unavailable. This run averaged "
        f"{1000 / statistics.mean(periods):.2f} Hz in the predicted OpenXR cadence. "
        "The flag alone cannot establish a rendering bottleneck."
    )
report = f"""# PicoSpace Rust 1.2.0

## PICO Emulator run

{device[0]}, system build {device[1]}, Android API {device[2]}. {settings}.

**{len(rows) / seconds:.2f} stereo submissions per second** across {len(rows):,} intervals in {seconds:.3f} seconds.
The OpenXR predicted display period averaged {statistics.mean(periods):.3f} ms. Across all samples, {100 * slow / len(rows):.2f}% ({slow:,} of {len(rows):,}) exceeded 1.5 times the predicted period.

| Duration in ms | Mean | P50 | P95 | P99 | Max |
|---|---:|---:|---:|---:|---:|
{summary("Between completed xrEndFrame calls", intervals)}
{summary("From xrWaitFrame return through xrEndFrame", samples("after_wait_ms"))}
{summary("Prior image cleanup", samples("retire_ms"))}
{summary("OpenXR wait", samples("wait_ms"))}
{summary("Pose, input and UI preparation", samples("prepare_ms"))}
{summary("Image acquisition and wait", samples("acquire_ms"))}
{summary("Vulkan recording and submission", samples("draw_ms"))}
{summary("Image release and end frame", samples("finish_ms"))}
{summary("Vulkan timestamps across both eyes", gpu_samples)}

## PICO CLI live profiler

The separate {raw["metadata"]["durationSeconds"]}-second collection reported spatial runtime FPS averaging {runtime["avg"]} (range {runtime["min"]}–{runtime["max"]}). Its app FPS channel was {app_fps}.

**Profiler verdict — {verdict["result"]} ({verdict.get("category", "")})**

> {verdict.get("suggestion", "")}

{explanation}

The app counts completed submissions. The runtime and physical display can present frames at different rates. The profiler verdict is preserved independently. Zeroed hardware counters cannot establish GPU utilization, frequencies or temperatures on an emulator.

## Method

The camera stayed centered while a chrome gem rotated at 1.25 m with the ruler, panels and studio lighting enabled. The app discarded the first 120 intervals after focus and restarted collection on invalid poses, skipped rendering or focus changes. It wrote the CSV after sampling. Percentiles use nearest rank. Long intervals indicate timing variation and cannot by themselves establish dropped display frames.

Draw timing includes command recording, submission and any fallback image fence wait and query read. It measures elapsed wall time on the app thread. Vulkan query results ({len(gpu_samples):,} valid samples) cover the two eye passes on the emulated graphics queue. They are associated with the next reuse of each swapchain image, so the GPU column refers to an earlier frame. These values measure neither compositor cost nor physical headset performance.

APK SHA-256 `{hashlib.sha256(apk.read_bytes()).hexdigest()}`

[Frame data](frames.csv) · [Session](session.txt) · [Profiler](pico-live.json) · [Display](display.txt) · [Memory after capture](memory.txt)
"""
(folder / "benchmark.md").write_text(report)
print(report)
