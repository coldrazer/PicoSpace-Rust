"""Generate the offline comparison and CSV tables using stdlib only."""

import argparse
import base64
import csv
import json
import math
import statistics as s
from pathlib import Path

parser = argparse.ArgumentParser()
parser.add_argument("--input", default="results")
parser.add_argument(
    "--site", action="store_true", help="Regenerate the published GitHub Pages report"
)
args = parser.parse_args()
root = Path(args.input)
legacy = root.name == "v1.0.0"
version = root.name[1:] if root.name.startswith("v") else "1.2.0"
extended = version == "1.2.0"
count = 10800 if extended else 3600
duration = 45 if extended else 20


def percentile(values, pct):
    return values[math.ceil(len(values) * pct / 100) - 1]


def rows(path):
    with (root / path).open() as f:
        return list(csv.DictReader(f))


def write(name, items):
    with (root / name).open("w") as f:
        writer = csv.DictWriter(f, fieldnames=items[0].keys())
        writer.writeheader()
        writer.writerows(items)


device = json.loads((root / "device.json").read_text())


def stats(which, trace, key, folder="timing"):
    data = rows(folder + "/" + trace + ".csv")
    assert [int(row["interval"]) for row in data] == list(range(1, count + 1))
    dt = sorted(float(row[key]) for row in data)
    assert all(x > 0 for x in dt)
    return dict(
        source=which,
        intervals=len(dt),
        seconds=sum(dt) / 1000,
        hz=1000 / s.mean(dt),
        median_ms=percentile(dt, 50),
        p95_ms=percentile(dt, 95),
        p99_ms=percentile(dt, 99),
        max_ms=dt[-1],
        over_25_ms=sum(v > 25 for v in dt),
    )


pacing = [
    stats("Kotlin ECS", "kotlin", "callback_ms"),
    stats("Kotlin SDK delta", "kotlin", "sdk_delta_ms"),
    stats("Rust xrEndFrame", "rust", "submit_interval_ms"),
]
write("pacing.csv", pacing)
print(pacing)

runs = rows("runs.csv")
assert "".join(r["app"] for r in runs) == "KRRKKRRK"
assert [int(r["run"]) for r in runs] == list(range(1, 9))


def triple(key, app):
    v = [float(r[key]) for r in runs if r["app"] == app]
    return [s.median(v), min(v), max(v)]


summary = []
for key in [
    "app_pss_mib",
    "activity_ms",
    "app_cpu",
    "spatial_cpu",
    "openxr_cpu",
    "ext_cpu",
    "room_cpu",
    "combined_cpu",
    "guest_busy_pct",
    "FrmTime",
    "MTP",
    "FrmCpu",
    "FrmGpu",
    "runtime_counter",
]:
    k, kl, kh = triple(key, "K")
    r, rl, rh = triple(key, "R")
    summary.append(
        dict(
            metric=key,
            kotlin=k,
            k_min=kl,
            k_max=kh,
            rust=r,
            r_min=rl,
            r_max=rh,
            change_pct=(r / k - 1) * 100 if k else None,
        )
    )
write("summary.csv", summary)
for r in summary:
    print(
        r["metric"],
        round(r["kotlin"], 3),
        round(r["rust"], 3),
        round(r["change_pct"] or 0, 2),
    )


def trace(folder):
    with (folder / "timing/rust.csv").open() as file:
        records = list(csv.DictReader(file))

    def vals(key):
        return sorted(float(r[key]) for r in records)

    dt = vals("submit_interval_ms")
    return [
        ("Mean draw time", s.mean(vals("draw_ms")), "ms"),
        ("P99 draw time", percentile(vals("draw_ms"), 99), "ms"),
        ("P99 after wait", percentile(vals("after_wait_ms"), 99), "ms"),
        ("P99 interval", percentile(dt, 99), "ms"),
        ("Longest interval", dt[-1], "ms"),
        ("Intervals over 25 ms", sum(x > 25 for x in dt), ""),
    ]


history = ""
if version == "1.1.0":
    before, after = trace(Path("v1.0.0")), trace(root)
    history = """<section><h2>Rust before and after</h2>
    <p>Version 1.1 reuses recorded Vulkan commands per swapchain image and skips unchanged panel uploads.
    Each column covers a separate 3,600-interval passthrough capture. Draw time includes CPU-side Vulkan calls, image fence waits and submission. After wait covers everything from xrWaitFrame return to xrEndFrame completion.</p>
    <div class="scroll"><table><thead><tr><th>Rust metric</th><th>1.0.0</th><th>1.1.0</th></tr></thead><tbody>"""
    for (title, x, u), (_, y, _) in zip(before, after):
        history += (
            f"<tr><td>{title}</td><td>{x:.3f} {u}</td><td>{y:.3f} {u}</td></tr>"
            if u
            else f"<tr><td>{title}</td><td>{x}</td><td>{y}</td></tr>"
        )
    history += "</tbody></table></div>"
    if (root / "repeat/rust.csv").is_file():
        dt = [float(r["submit_interval_ms"]) for r in rows("repeat/rust.csv")]
        assert len(dt) == 3600
        over = sum(t > 25 for t in dt)
        history += f'<p class="note">In a second independent Rust 1.1 capture, {over} of 3,600 intervals exceeded 25 ms. P99 was {sorted(dt)[3563]:.2f} ms and the maximum was {max(dt):.2f} ms. The primary table uses the first run throughout.</p>'
    history += "</section>"


def traces(folder):
    return [
        [round(float(x[col]), 6) for x in rows(folder + "/" + f + ".csv")]
        for col, f in [("callback_ms", "kotlin"), ("submit_interval_ms", "rust")]
    ]


repeat = []
if extended:
    repeat = [
        stats("Kotlin ECS", "kotlin", "callback_ms", "repeat"),
        stats("Kotlin SDK delta", "kotlin", "sdk_delta_ms", "repeat"),
        stats("Rust xrEndFrame", "rust", "submit_interval_ms", "repeat"),
    ]
    write("repeat/pacing.csv", repeat)
    history = """<section><h2>Inside the Rust frame</h2>
    <p>Version 1.2 checks the preceding image’s fence after submission and reads GPU timestamps when ready. Pending work still waits on image reuse. The render thread requests Android display priority. The table covers both three-minute traces.</p>"""
    phases = [
        ("retire_ms", "Previous image cleanup"),
        ("wait_ms", "OpenXR wait"),
        ("prepare_ms", "Begin, pose, input and UI"),
        ("acquire_ms", "Acquire and wait for image"),
        ("draw_ms", "Vulkan draw and submit"),
        ("finish_ms", "Release and end frame"),
        ("after_wait_ms", "Total after wait"),
    ]
    phase_stats = []
    outliers = []
    history += '<div class="scroll"><table><thead><tr><th>Stage · ms</th><th>Median</th><th>P99</th><th>Peak</th><th>Repeat median</th><th>P99</th><th>Peak</th></tr></thead><tbody>'
    captures = [rows(folder + "/rust.csv") for folder in ("timing", "repeat")]
    for key, label in phases:
        history += f"<tr><td>{label}</td>"
        for folder, samples in zip(("timing", "repeat"), captures):
            v = sorted(float(r[key]) for r in samples)
            trio = [percentile(v, 50), percentile(v, 99), v[-1]]
            phase_stats.append(
                dict(
                    run=folder,
                    stage=key,
                    mean=s.mean(v),
                    median=trio[0],
                    p99=trio[1],
                    peak=trio[2],
                )
            )
            history += "".join(f"<td>{x:.3f}</td>" for x in trio)
        history += "</tr>"
    history += "</tbody></table></div>"
    write("stages.csv", phase_stats)
    for folder, samples in zip(("timing", "repeat"), captures):
        outliers.extend(
            dict(run=folder, **r)
            for r in samples
            if float(r["submit_interval_ms"]) > 25
        )
    if outliers:
        write("outliers.csv", outliers)
    falls = sum(int(r["collect_in_draw"]) for batch in captures for r in batch)
    waits = sum(float(r["wait_ms"]) > 25 for r in outliers)
    peak_draw = max(float(r["draw_ms"]) for batch in captures for r in batch)
    history += f"""<p class="brief">Across both Rust captures, {len(outliers)} of {count * 2:,} intervals exceeded 25 ms. In {waits} of those, xrWaitFrame alone exceeded 25 ms. The longest draw took {peak_draw:.2f} ms. The renderer needed its fallback fence check on {falls:,} frames.</p>
    <p class="note">The wait includes normal pacing. Elapsed times include any scheduling delays. Cleanup, event polling and statistics sit between submissions. Total after wait covers preparation through end frame. Peaks can occur in different frames.</p></section>"""
    if outliers:
        history += """<section id="outliers"><h2>Where the slow frames spent their time</h2>
        <p>Every Rust interval above 25 ms, longest first. Select a bar to inspect the measurements. The wait includes time intentionally spent synchronizing with the runtime.</p>
        <div class="keys"><span>OpenXR wait</span><span>Acquire</span><span>Vulkan draw</span><span>Release and end</span><span>Other</span></div>"""
        parts = ("wait_ms", "acquire_ms", "draw_ms", "finish_ms")
        limit = max(float(r["submit_interval_ms"]) for r in outliers)
        for r in sorted(outliers, key=lambda r: -float(r["submit_interval_ms"])):
            value = float(r["submit_interval_ms"])
            items = [float(r[k]) for k in parts]
            items.append(value - sum(items))
            run = "First" if r["run"] == "timing" else "Repeat"
            history += f'<details class="slow"><summary><span>{run} · #{r["interval"]}</span><span class="segments">'
            history += "".join(
                f'<i style="width:{v / limit * 100:.4f}%"></i>' for v in items
            )
            history += f"</span><strong>{value:.2f} ms</strong></summary><p>"
            history += " · ".join(
                f"{label} {v:.3f} ms"
                for label, v in zip(
                    ("Wait", "Acquire", "Draw", "Release and end", "Other"), items
                )
            )
            history += "</p></details>"
        history += """<p class="note">Other includes preparation, prior image cleanup and time between measured calls.
        <a href="https://github.com/coldrazer/PicoSpace-Rust/blob/main/benchmarks/v1.2.0/outliers.csv">Inspect all columns ↗</a></p></section>"""
    history += """<section><h2>Three Rust releases</h2>
    <p>Separate primary captures. Version 1.1 introduced cached command buffers. Version 1.2 moved fence checks and timestamp reads out of the draw call when possible, so draw alone excludes some work counted in older builds. Compare intervals for the full effect.</p>
    <div class="scroll"><table><thead><tr><th>Measurement</th><th>1.0.0</th><th>1.1.0</th><th>1.2.0</th></tr></thead><tbody>
    <tr><td>Intervals</td><td>3,600</td><td>3,600</td><td>10,800</td></tr>"""
    for fields in zip(trace(Path("v1.0.0")), trace(Path("v1.1.0")), trace(root)):
        history += "<tr><td>" + fields[0][0] + "</td>"
        history += "".join(
            f"<td>{v:.3f} {u}</td>" if u else f"<td>{v}</td>" for _, v, u in fields
        )
        history += "</tr>"
    history += "</tbody></table></div></section>"

data = dict(
    metrics={r["metric"]: r for r in summary},
    pacing=pacing,
    runs=runs,
    device=device,
    traces=traces("timing"),
    repeat=repeat,
    repeatTraces=traces("repeat") if extended else [],
)
docs = Path("../docs")


def image_url(path):
    if not args.site:
        return (
            f"data:image/{path.suffix[1:]};base64,"
            + base64.b64encode(path.read_bytes()).decode()
        )
    if path.parent != docs / "media":
        name = version + "-" + path.parent.name + ".png"
        (docs / "media" / name).write_bytes(path.read_bytes())
        return "media/" + name
    return "media/" + path.name


pages = {"1.0.0": "baseline.html", "1.1.0": "v1.1.html", "1.2.0": "index.html"}
prefix = "" if args.site else "https://coldrazer.github.io/PicoSpace-Rust/"
doc = Path("view.html").read_text()
changes = {
    "THEME": Path("theme.css").read_text(),
    "BANNER": image_url(docs / "media/picospace.png"),
    "DATA": json.dumps(data, separators=(",", ":")).replace("</", "<\\/"),
    "K": image_url(root / "01-K/scene.png"),
    "R": image_url(root / "02-R/scene.png"),
    "VERSION": version,
    "HISTORY": history,
    "CONTEXT": '<p class="note">During the first pass the host also ran development tasks. The reverse pass ran without concurrent project work. The Kotlin repeat was recaptured after an incomplete log export. The replacement paced writes after measurement ended.</p>'
    if extended
    else "",
    "INCOMPLETE": "<li>A Kotlin run stopped before collecting memory when the runtime returned negative MTP values. The archived incomplete run is excluded. Run 05 was repeated with a parser that accepts signed values.</li>"
    if extended
    else "",
    "COUNT": f"{count:,}",
    "DURATION": str(duration),
    "VERSIONS": " ".join(
        f'<a href="{prefix}{page}">v{v} ↗</a>' if v != version else f"<b>v{v}</b>"
        for v, page in pages.items()
    ),
    "REPEAT": '<label>Capture <select id="capture"><option>First · Kotlin then Rust</option><option>Repeat · Rust then Kotlin</option></select></label>'
    if extended
    else "",
    **{
        plate.upper(): image_url(docs / "media" / (plate + ".webp"))
        for plate in ["scene", "pacing", "resources", "runs"]
    },
}
for key, value in changes.items():
    doc = doc.replace("@@" + key + "@@", value)
assert "@@" not in doc
target = docs / pages[version] if args.site else Path("comparison.html")
target.write_text(doc)
