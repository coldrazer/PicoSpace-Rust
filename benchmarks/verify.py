"""Recalculate primary values from the evidence, independent of the collector."""

import argparse
import csv
import hashlib
import json
import re
from pathlib import Path

parser = argparse.ArgumentParser()
parser.add_argument("--input", default="results")
root = Path(parser.parse_args().input)
device = json.loads((root / "device.json").read_text())


def check_file(name, expected):
    p = Path(name)
    if root == Path("results") and p.exists():
        assert hashlib.sha256(p.read_bytes()).hexdigest() == expected


for code, file in [("K", "kotlin.apk"), ("R", "rust.apk")]:
    check_file(file, device["apps"][code]["sha256"])
with open(root / "runs.csv") as f:
    captures = list(csv.DictReader(f))
assert "".join(r["app"] for r in captures) == "KRRKKRRK"
poses = set()
for i, row in enumerate(captures, 1):
    code = row["app"]
    folder = root / f"{i:02}-{code}"
    meta = json.loads((folder / "pico.json").read_text())
    assert meta["metadata"]["package"] == device["apps"][code]["pkg"]
    assert meta["metadata"]["durationSeconds"] == 20
    assert len(meta["rawData"]) >= 17
    assert all(d["appFps"] is None for d in meta["rawData"])
    assert (
        meta["diagnosis"]["result"] == "FAIL" and meta["diagnosis"]["category"] == "SPR"
    )
    launch = (folder / "launch.txt").read_text()
    assert (
        "LaunchState: COLD" in launch and "TotalTime: " + row["activity_ms"] in launch
    )
    snap = json.loads((folder / "cpu.json").read_text())
    a, b = snap["start"], snap["end"]
    elapsed = b["up"] - a["up"]
    assert abs(elapsed - 20) < 1
    total = 0
    for proc, pid in snap["pids"].items():
        used = (b[proc] - a[proc]) * 100 / (elapsed * device["tick_hz"])
        assert abs(used - float(row[proc + "_cpu"])) < 0.001
        total += used
        mem = (folder / (proc + "-memory.txt")).read_text()
        assert f"MEMINFO in pid {pid} " in mem
        kib = int(re.search(r"TOTAL PSS:\s+(\d+)", mem)[1])
        assert abs(kib / 1024 - float(row[proc + "_pss_mib"])) < 0.001
    assert abs(total - float(row["combined_cpu"])) < 0.003
    busy = 100 * (
        1
        - sum(b["all"][j] - a["all"][j] for j in (3, 4))
        / (sum(b["all"]) - sum(a["all"]))
    )
    assert abs(busy - float(row["guest_busy_pct"])) < 0.001
    if code == "R":
        log = (folder / "openxr.txt").read_text()
        assert "Passthrough created" in log and "ACTION Mixed Gem Chrome" in log
        poses.update(re.findall("flags=ViewStateFlags.*", log))
    print(folder.name, "verified", len(meta["rawData"]), "profiler samples")
poses.update(
    re.findall("flags=ViewStateFlags.*", (root / "timing/rust.txt").read_text())
)
assert len(poses) == 1
for key in ("rust", "kotlin"):
    with open(root / "timing" / f"{key}.csv") as f:
        samples = list(csv.DictReader(f))
    assert [int(r["interval"]) for r in samples] == list(range(1, 3601))
    ms = sum(
        float(r["callback_ms" if key == "kotlin" else "submit_interval_ms"])
        for r in samples
    )
    print(key, "elapsed milliseconds", round(ms, 3))
    if key == "kotlin":
        assert abs(ms - sum(float(r["sdk_delta_ms"]) for r in samples)) < 1
if (root / "repeat/rust.csv").is_file():
    with open(root / "repeat/rust.csv") as f:
        repeat = list(csv.DictReader(f))
    assert [int(r["interval"]) for r in repeat] == list(range(1, 3601))
    assert "Passthrough created" in (root / "repeat/rust.txt").read_text()
for trace in root.glob("*/rust.csv"):
    with trace.open() as f:
        gpu = [
            float(r["prior_image_gpu_ms"])
            for r in csv.DictReader(f)
            if r["prior_image_gpu_ms"]
        ]
    assert gpu and all(0 < v < 1000 for v in gpu), "Invalid GPU timestamp transfer"
print("All checks passed")
