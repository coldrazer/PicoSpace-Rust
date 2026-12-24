"""README plot of every recorded interval from both v1.2.0 captures."""

import csv
import math
from pathlib import Path

root = Path("v1.2.0")
out = Path("../docs/media/intervals.svg")
ink = "#edf7ff"
muted = "#acc6d5"
traces = []
for folder, run in [("timing", "First"), ("repeat", "Repeat")]:
    for name, source, key, color in [
        ("Kotlin ECS", "kotlin", "callback_ms", "#9bafff"),
        ("Rust OpenXR", "rust", "submit_interval_ms", "#45e3ca"),
    ]:
        with open(root / folder / f"{source}.csv") as f:
            series = [float(row[key]) for row in csv.DictReader(f)]
        assert len(series) == 10800 and min(series) > 0
        traces.append((name, run, series, color))
ceiling = 10 * math.ceil(max(max(t[2]) for t in traces) / 10)
svg = [
    """<svg xmlns="http://www.w3.org/2000/svg" width="1120" height="874" viewBox="0 0 1120 874" role="img" aria-labelledby="title description">
<title id="title">Kotlin update and Rust submission intervals on PICO Emulator</title>
<desc id="description">Each lane shows 10,800 unsmoothed intervals on the same time scale. Amber dots mark intervals over 25 milliseconds.</desc>
<rect width="1120" height="874" fill="#061928" rx="18"/>
<g font-family="ui-sans-serif, system-ui, sans-serif">"""
]


def label(x, y, t, size=17, color=muted, weight=450, anchor="start"):
    svg.append(
        f'<text x="{x}" y="{y}" font-size="{size}" font-weight="{weight}" text-anchor="{anchor}" fill="{color}">{t}</text>'
    )


def line(x, y, x2, y2, color="#244155", dash="none"):
    svg.append(
        f'<path d="M{x} {y}L{x2} {y2}" stroke="{color}" stroke-dasharray="{dash}" fill="none"/>'
    )


label(38, 51, "Frame pacing", 30, ink, 640)
label(1080, 49, "PICO Emulator   /   10,800 intervals per trace", 17, muted, 480, "end")
line(38, 77, 1082, 77)
for i, (name, run, data, color) in enumerate(traces):
    base = 240 + 185 * i

    def y(t):
        return round(base - 139 * t / ceiling, 1)

    def x(j):
        return round(338 + 740 * j / (len(data) - 1), 1)

    label(38, base - 118, run.upper(), 14, muted, 650)
    label(38, base - 84, name, 26, color, 650)
    label(38, base - 50, f"{sum(v > 25 for v in data)} over 25 ms", 21, ink, 570)
    label(38, base - 18, f"Peak   {max(data):.2f} ms")
    for ms in (0, 16.67, 25, ceiling):
        line(
            338,
            y(ms),
            1078,
            y(ms),
            "#985c48" if ms == 25 else "#264458",
            "5 6" if ms == 25 else "none",
        )
        label(321, y(ms) + 5, f"{ms:g} ms", 15, muted, 450, "end")
    points = " ".join(f"{x(j)},{y(t)}" for j, t in enumerate(data))
    svg.append(
        f'<polyline fill="none" stroke="{color}" stroke-width="1.1" points="{points}"/>'
    )
    for j, t in enumerate(data):
        if t > 25:
            svg.append(f'<circle cx="{x(j)}" cy="{y(t)}" r="3.5" fill="#ff965f"/>')
    if i == 1:
        line(38, base + 22, 1082, base + 22)
for j in [0, 2699, 5399, 8099, 10799]:
    label(x(j), 825, f"{j + 1:,}", 15, muted, 450, "middle")
label(38, 851, "Independent captures", 15)
label(708, 851, "Interval number", 15, muted, 450, "middle")
svg.append("</g></svg>")
out.write_text("\n".join(svg) + "\n")
