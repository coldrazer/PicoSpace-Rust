"""Generate the offline comparison and CSV tables using stdlib only."""

import argparse
import base64
import csv
import json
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
version = "1.0.0" if legacy else "1.1.0"


def rows(path):
    with (root / path).open() as f:
        return list(csv.DictReader(f))


def write(name, items):
    with (root / name).open("w") as f:
        writer = csv.DictWriter(f, fieldnames=items[0].keys())
        writer.writeheader()
        writer.writerows(items)


device = json.loads((root / "device.json").read_text())


def stats(which, trace, key):
    data = rows("timing/" + trace + ".csv")
    assert [int(row["interval"]) for row in data] == list(range(1, 3601))
    dt = sorted(float(row[key]) for row in data)
    assert all(x > 0 for x in dt)
    return dict(
        source=which,
        intervals=len(dt),
        seconds=sum(dt) / 1000,
        hz=1000 / s.mean(dt),
        median_ms=dt[1799],
        p95_ms=dt[3419],
        p99_ms=dt[3563],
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
        ("P99 draw time", vals("draw_ms")[3563], "ms"),
        ("P99 after wait", vals("after_wait_ms")[3563], "ms"),
        ("P99 interval", dt[3563], "ms"),
        ("Longest interval", dt[-1], "ms"),
        ("Intervals over 25 ms", sum(x > 25 for x in dt), ""),
    ]


history = ""
if not legacy:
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

data = dict(
    metrics={r["metric"]: r for r in summary},
    pacing=pacing,
    runs=runs,
    device=device,
    traces=[
        [round(float(x[col]), 4) for x in rows("timing/" + f + ".csv")]
        for col, f in [("callback_ms", "kotlin"), ("submit_interval_ms", "rust")]
    ],
)
docs = Path("../docs")


def image_url(path):
    if not args.site:
        return "data:image/png;base64," + base64.b64encode(path.read_bytes()).decode()
    if path.parent != docs / "media":
        name = version + "-" + path.parent.name + ".png"
        (docs / "media" / name).write_bytes(path.read_bytes())
        return "media/" + name
    return "media/" + path.name


other = "index.html" if legacy else "baseline.html"
doc = Path("view.html").read_text()
changes = {
    "THEME": Path("theme.css").read_text(),
    "BANNER": image_url(docs / "media/picospace.png"),
    "DATA": json.dumps(data, separators=(",", ":")).replace("</", "<\\/"),
    "K": image_url(root / "01-K/scene.png"),
    "R": image_url(root / "02-R/scene.png"),
    "VERSION": version,
    "HISTORY": history,
    "OTHER_TITLE": "Latest comparison" if legacy else "Original 1.0 comparison",
    "OTHER_URL": other
    if args.site
    else "https://coldrazer.github.io/PicoSpace-Rust/" + other,
}
for key, value in changes.items():
    doc = doc.replace("@@" + key + "@@", value)
assert "@@" not in doc
target = (
    docs / ("baseline.html" if legacy else "index.html")
    if args.site
    else Path("comparison.html")
)
target.write_text(doc)
