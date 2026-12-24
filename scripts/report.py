"""Add scenario results to the PICO Emulator report after both runs."""

import csv
import math
import re
import sys
from pathlib import Path

out = Path(sys.argv[1] if len(sys.argv) > 1 else "build/report")


def read(name):
    with (out / name).open() as f:
        return list(csv.DictReader(f))


suite, sweep = read("suite.csv"), read("sweep.csv")
cases = [
    (s, m, "1.25", "true", "Back")
    for s in ("Sphere", "Gem", "Torus", "Cube")
    for m in ("Chrome", "Glass", "Holo", "Wire", "Matte")
]
cases.extend(
    ("Torus", "Chrome", d, "true", "Back") for d in ("0.65", "1.25", "2.20", "4.80")
)
cases.extend(
    ("Torus", "Chrome", "1.25", hdr, cull)
    for hdr, cull in [("false", "Back"), ("true", "None"), ("true", "Front")]
)
if cases != [
    (r["shape"], r["material"], r["distance_m"], r["studio_hdr"], r["cull"])
    for r in suite
]:
    raise ValueError("Scene matrix incomplete")
if [r["instances"] for r in sweep] != ["1", "25", "100", "400"]:
    raise ValueError("Load sweep incomplete")
log = (out / "scenarios.txt").read_text()
if (
    "ACTION Sweep Torus Chrome 1.25m x1.00 instances=1 cull=Back ibl=true mixed=false"
    not in log
):
    raise ValueError("Load sweep must use the default chrome torus")
if (
    "Passthrough created" not in log
    or "ACTION Clear Gem Chrome 1.25m x1.00 instances=1 cull=Back ibl=true mixed=true"
    not in log
):
    raise ValueError("Passthrough did not activate")
pt = dict(re.findall(r"(\w+)=([\d.]+|NA)", (out / "passthrough.txt").read_text()))
if pt["n"] != "300":
    raise ValueError("Incomplete passthrough sample")
for r in suite + sweep:
    for key in (
        "fps",
        "p95_ms",
        "p99_ms",
        "max_ms",
        "after_wait_ms",
        "prior_image_gpu_ms",
    ):
        if key == "prior_image_gpu_ms" and r[key] == "NA":
            continue
        if not math.isfinite(float(r[key])) or float(r[key]) <= 0:
            raise ValueError(r)
    if not float(r["p95_ms"]) <= float(r["p99_ms"]) <= float(r["max_ms"]):
        raise ValueError(r)


def table(rows, titles, keys):
    columns = keys + [
        "fps",
        "p95_ms",
        "p99_ms",
        "max_ms",
        "after_wait_ms",
        "prior_image_gpu_ms",
    ]
    header = titles + ["FPS", "P95", "P99", "Max", "After wait", "GPU"]
    lines = [
        "| " + " | ".join(header) + " |",
        "|---" + "|---:" * (len(header) - 1) + "|",
    ]
    lines += ["| " + " | ".join(row[k] for k in columns) + " |" for row in rows]
    return "\n".join(lines)


for row in sweep:
    row["triangles"] = f"{2688 * int(row['instances']):,}"
for row in suite:
    row["scene"] = row["shape"] + " / " + row["material"]
    row["hdr"] = "On" if row["studio_hdr"] == "true" else "Off"
heading = "## Additional PICO Emulator runs"
report = out / "benchmark.md"
base = report.read_text().split(heading)[0].rstrip()
report.write_text(
    base
    + f"""

{heading}

All tests used the optimized Rust library in the debug-signed ARM64 APK. Each row represents one run with a fixed viewpoint and visible panels. FPS counts completed stereo submissions. P95, P99 and Max describe the intervals between them. After wait and GPU are means. All timings are in milliseconds. Small differences between short runs can reflect host scheduling.

### Instance sweep

A rotating chrome torus at 1.25 m with HDR and back-face culling. Each load discards 90 intervals and measures 600. Triangle counts cover the specimen in one eye. The grid shrinks each object as the count rises, so fragment coverage changes too.

{table(sweep, ["Instances", "Triangles / eye"], ["instances", "triangles"])}

### Scene matrix

Each scene discards 60 intervals and measures 180. The first 20 combine four shapes with five material presets. The remaining seven isolate viewing distance, lighting and culling using the chrome torus. Holo and Wire bypass the HDR sampler even when enabled.

{table(suite, ["Scene", "Meters", "HDR", "Cull"], ["scene", "distance_m", "hdr", "cull"])}

### Passthrough

The chrome gem ran at 1.25 m over the emulated room. After 120 warmup intervals, the next 300 averaged **{pt["fps"]} FPS**. P95 was {pt["p95_ms"]} ms, P99 was {pt["p99_ms"]} ms and mean stereo GPU time was {pt["gpu_ms"]} ms. This measures app submissions with a passthrough layer enabled. The compositor handles the room separately.

[Raw load sweep](sweep.csv) · [Scene data](suite.csv) · [Passthrough window](passthrough.txt) · [Run log](scenarios.txt)
"""
)
print(report)

# Keep every sample, including one-frame spikes, in a vector plot. Use actual
# elapsed time on the horizontal axis and mark each long interval separately.
frames = read("frames.csv")
if len(frames) != 10800:
    raise ValueError("Incomplete frame capture")
dt = [float(r["submit_interval_ms"]) for r in frames]
budget = [float(r["predicted_period_ms"]) for r in frames]
total = sum(dt)
limit = math.ceil(max(max(dt), 2 * max(budget)) / 10) * 10
svg = [
    '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1120 568" width="1120" height="568">',
    "<title>Frame intervals and average stereo Vulkan time on PICO Emulator</title>",
    '<rect width="1120" height="568" fill="#101c2c" rx="20"/>',
    '<g font-family="system-ui, sans-serif" font-size="17" fill="#bbcee1">',
]


def label(x, y, text, anchor="start", size=17, color="#bbcee1"):
    svg.append(
        f'<text x="{x}" y="{y}" text-anchor="{anchor}" font-size="{size}" fill="{color}">{text}</text>'
    )


def line(x1, y1, x2, y2, color="#2c4259"):
    svg.append(
        f'<path d="M{x1} {y1} L{x2} {y2}" stroke="{color}" stroke-width="1.25"/>'
    )


def y(ms):
    return round(282 - 194 * ms / limit, 2)


label(40, 47, "Frame pacing", size=26, color="#f6fbff")
long_count = sum(a > 1.5 * b for a, b in zip(dt, budget))
label(
    1068,
    46,
    f"{long_count} of 10,800 intervals above 1.5 display periods",
    "end",
    18,
    "#ffac7d",
)
for i in range(5):
    v = limit * i / 4
    label(92, y(v) + 5, f"{v:g} ms", "end", 15)
    line(110, y(v), 1068, y(v))
for i in range(7):
    x = 110 + 958 * i / 6
    label(x, 310, f"{total / 1000 * i / 6:.0f} s", "middle", 15)
points = []
elapsed = 0
for i, (a, b) in enumerate(zip(dt, budget), 1):
    elapsed += a
    x = round(110 + 958 * elapsed / total, 2)
    points.append(f"{x},{y(a)}")
    if a > 1.5 * b:
        svg.append(
            f'<circle cx="{x}" cy="{y(a)}" r="4.5" fill="#ffac7d"><title>Interval {i} • {a:.3f} ms</title></circle>'
        )
svg.append(
    '<polyline fill="none" stroke="#57e1fa" stroke-width="1.05" opacity=".85" points="'
    + " ".join(points)
    + '"/>'
)
line(40, 340, 1080, 340)
label(40, 382, "Stereo GPU time", size=26, color="#f6fbff")
label(1068, 381, "Chrome torus   /   600 intervals per load", "end", 17)
gpu = [
    None if r["prior_image_gpu_ms"] == "NA" else float(r["prior_image_gpu_ms"])
    for r in sweep
]
maximum = max([v for v in gpu if v] or [1])
for i, (r, value) in enumerate(zip(sweep, gpu)):
    cy = 418 + i * 36
    label(174, cy + 5, "1 instance" if i == 0 else r["instances"] + " instances", "end")
    w = round(743 * (value or 0) / maximum, 2)
    svg.append(
        f'<rect x="197" y="{cy - 9}" width="{w}" height="18" rx="4" fill="#68edbb"/>'
    )
    label(
        212 + w,
        cy + 5,
        "Unavailable" if value is None else f"{value:.3f} ms",
        color="#f6fbff",
    )
svg.append("</g></svg>")
(out / "pacing.svg").write_text("\n".join(svg))
report.write_text(
    report.read_text().replace(
        heading, heading + "\n\n![Frame intervals and GPU times](pacing.svg)", 1
    )
)
