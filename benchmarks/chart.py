"""Produce the README graphic from full, unsmoothed trace samples."""

import csv
from pathlib import Path

out = Path("../docs/media/intervals.svg")
ink = "#edf7ff"
muted = "#acc6d5"
svg = [
    """<svg xmlns="http://www.w3.org/2000/svg" width="1120" height="505" viewBox="0 0 1120 505" role="img" aria-labelledby="title description">
<title id="title">Rust frame submission intervals on PICO Emulator</title>
<desc id="description">Each lane shows 3,600 unsmoothed intervals on the same time scale. Dots mark values over 25 milliseconds.</desc>
<rect width="1120" height="505" fill="#061928" rx="18"/>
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


label(38, 51, "Rust frame pacing", 30, ink, 640)
label(1080, 49, "PICO Emulator   /   3,600 intervals per trace", 17, muted, 480, "end")
line(38, 77, 1082, 77)
for i, (version, color) in enumerate([("1.0.0", "#9bafff"), ("1.1.0", "#45e3ca")]):
    with open(f"v{version}/timing/rust.csv") as f:
        data = [float(r["submit_interval_ms"]) for r in csv.DictReader(f)]
    assert len(data) == 3600 and 0 < min(data) and max(data) < 40
    base = 240 + 185 * i

    def y(t):
        return round(base - 3.48 * t, 1)

    def x(j):
        return round(338 + 740 * j / 3599, 1)

    label(38, base - 101, "v" + version, 26, color, 650)
    label(38, base - 61, f"{sum(v > 25 for v in data)} over 25 ms", 21, ink, 570)
    label(38, base - 25, f"Peak   {max(data):.2f} ms")
    for ms in (0, 16.67, 25, 40):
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
        f'<polyline fill="none" stroke="{color}" stroke-width="1.15" points="{points}"/>'
    )
    for j, t in enumerate(data):
        if t > 25:
            svg.append(f'<circle cx="{x(j)}" cy="{y(t)}" r="4" fill="#ff965f"/>')
    if i == 1:
        for j in [0, 899, 1799, 2699, 3599]:
            label(x(j), 455, f"{j + 1:,}", 15, muted, 450, "middle")
label(38, 482, "Completed xrEndFrame calls", 15)
label(708, 482, "Interval number", 15, muted, 450, "middle")
svg.append("</g></svg>")
out.write_text("\n".join(svg) + "\n")
