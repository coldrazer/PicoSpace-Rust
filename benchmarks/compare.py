"""Sequential, order-balanced PICO Emulator tests of the two application APKs."""

import csv
import hashlib
import json
import re
import statistics
import subprocess as sp
import sys
import time
from pathlib import Path

serial = sys.argv[1]
out = Path("results")
out.mkdir(exist_ok=True)
pkgs = {"K": "com.picospatialbench.app", "R": "com.picospatialbench.nativebench"}
spr = "com.pico.spatial.runtime"
services = {
    "spatial": spr,
    "openxr": "com.pico.xr.openxr_runtime",
    "ext": "com.pico.xr.runtime.ext",
    "room": "com.pxr.scenarioprovider",
}


def adb(*args):
    return sp.check_output(["adb", "-s", serial, *args], text=True).strip()


def sh(command):
    return adb("shell", command)


def digest(file):
    return hashlib.sha256(Path(file).read_bytes()).hexdigest()


def verify():
    assert sh("getprop ro.boot.qemu") == "1" and sh(
        "pm path " + services["openxr"]
    ).startswith("package:")
    info = {
        "serial": serial,
        "os": sh("getprop ro.build.display.id"),
        "model": sh("getprop ro.product.model"),
        "api": sh("getprop ro.build.version.sdk"),
        "abi": sh("getprop ro.product.cpu.abi"),
        "tick_hz": int(sh("getconf CLK_TCK")),
        "cores": int(sh("getconf _NPROCESSORS_ONLN")),
        "pico_cli": sp.check_output(["pico-cli", "--version"], text=True).strip(),
        "services": services,
        "apps": {},
    }
    for code, pkg in pkgs.items():
        file = "kotlin.apk" if code == "K" else "rust.apk"
        h = digest(file)
        assert sh("pm path " + pkg + " | cut -d: -f2 | xargs sha256sum").split()[0] == h
        info["apps"][code] = dict(pkg=pkg, sha256=h, bytes=Path(file).stat().st_size)
    (out / "device.json").write_text(json.dumps(info, indent=2))
    (out / "display.txt").write_text(
        sh("dumpsys display | grep 'DisplayDeviceInfo.*Built-in Screen' | head -1")
    )
    return info["tick_hz"]


def cpu(pids):
    lines = sh(
        "date +%s.%N; cat /proc/uptime; head -1 /proc/stat; cat "
        + " ".join("/proc/" + pid + "/stat" for pid in pids.values())
    ).splitlines()
    snap = {
        "epoch": float(lines[0]),
        "up": float(lines[1].split()[0]),
        "all": list(map(int, lines[2].split()[1:9])),
    }
    assert len(lines) == 3 + len(pids)
    for (name, pid), text in zip(pids.items(), lines[3:]):
        assert text.split()[0] == pid
        fields = text.rsplit(")", 1)[1].split()
        snap[name] = int(fields[11]) + int(fields[12])
    return snap


def focus(pkg):
    assert any(
        pkg + "/" in l and "ResumedActivity" in l
        for l in sh("dumpsys activity activities |grep ResumedActivity").splitlines()
    )


def run(n, code, hz):
    pkg = pkgs[code]
    folder = out / f"{n:02d}-{code}"
    folder.mkdir(exist_ok=True)
    print(folder, "starting", flush=True)
    for other in [*pkgs.values(), pkgs["K"] + ".probe"]:
        sh("am force-stop " + other)
    time.sleep(1)
    activity = (
        ".platform.LaunchActivity" if code == "K" else "android.app.NativeActivity"
    )
    launch = sh(
        f"am start -W -a android.intent.action.MAIN -c android.intent.category.LAUNCHER -n {pkg}/{activity}"
    )
    (folder / "launch.txt").write_text(launch)
    assert "Status: ok" in launch
    time.sleep(2)
    if code == "R":
        pid = sh("pidof " + pkg)
        for _ in range(15):
            if pid.isdigit() and "Session FOCUSED" in adb(
                "logcat", "-d", "--pid=" + pid, "-s", "SpatialBench:I"
            ):
                break
            time.sleep(1)
            pid = sh("pidof " + pkg)
        sh("input keyevent KEYCODE_P")
    time.sleep(5)
    focus(pkg)
    pids = {key: sh("pidof " + v) for key, v in dict(app=pkg, **services).items()}
    assert all(p.isdigit() for p in pids.values()), pids
    if code == "R":
        log = adb("logcat", "-d", "--pid=" + pids["app"], "-s", "SpatialBench:I")
        assert "Passthrough created" in log and "Session FOCUSED" in log
        (folder / "openxr.txt").write_text(log)
    t0 = cpu(pids)
    with open(folder / "profiler.log", "w") as f:
        sp.run(
            [
                "pico-cli",
                "perf",
                "live",
                "run",
                "--device",
                serial,
                "--package",
                pkg,
                "--duration",
                "45",
                "--save",
                "-o",
                str((folder / "pico.json").resolve()),
            ],
            stdout=f,
            stderr=sp.STDOUT,
            check=True,
        )
    t1 = cpu(pids)
    (folder / "cpu.json").write_text(
        json.dumps(dict(pids=pids, start=t0, end=t1), indent=2)
    )
    focus(pkg)
    # Initial 1 s excluded so a summary can never straddle the warmup.
    lines = adb("logcat", "-v", "epoch", "-d", "-s", "PxrMetric:I").splitlines()
    source = pkg if code == "R" else spr
    data = [
        l
        for l in lines
        if "Pkg=" + source + "," in l
        and t0["epoch"] + 1 < float(l.split()[0]) <= t1["epoch"]
    ]
    (folder / "xr.txt").write_text("\n".join(data) + "\n")
    assert len(data) >= 35, len(data)
    duration = t1["up"] - t0["up"]
    row = {
        "run": n,
        "app": code,
        "activity_ms": int(re.search("TotalTime: (\\d+)", launch)[1]),
        "duration_s": round(duration, 3),
    }
    for name, pid in pids.items():
        row[name + "_cpu"] = round(100 * (t1[name] - t0[name]) / hz / duration, 3)
    row["combined_cpu"] = round(sum(row[k + "_cpu"] for k in pids), 3)
    diff = [b - a for a, b in zip(t0["all"], t1["all"])]
    row["guest_busy_pct"] = round(100 * (1 - (diff[3] + diff[4]) / sum(diff)), 3)
    for key in ["FrmCpu", "FrmGpu", "FrmTime", "MTP"]:
        row[key] = round(
            statistics.mean(
                float(re.search(key + r"=(-?\d+(?:\.\d+)?)ms", l)[1]) for l in data
            ),
            4,
        )
    profiler = json.loads((folder / "pico.json").read_text())
    row["runtime_counter"] = profiler["summary"]["sysFps"]["avg"]
    row["app_fps_valid"] = sum(s["appFps"] is not None for s in profiler["rawData"])
    row["xr_samples"] = len(data)
    for key, pid in pids.items():
        mem = sh("dumpsys meminfo " + pid)
        (folder / (key + "-memory.txt")).write_text(mem)
        row[key + "_pss_mib"] = round(
            int(re.search(r"TOTAL PSS:\s+(\d+)", mem)[1]) / 1024, 3
        )
    if n in [1, 2]:
        sp.run(
            [
                "pico-cli",
                "capture",
                "screenshot",
                "--spatial",
                "--size",
                "1920x1080",
                "-d",
                serial,
                "--out",
                str((folder / "scene.png").resolve()),
                "--replace",
            ],
            check=True,
        )
    print(row, flush=True)
    return row


hz = verify()
start = int(sys.argv[2] if len(sys.argv) > 2 else 1)
existing = []
if start > 1 and (out / "runs.csv").exists():
    with open(out / "runs.csv") as f:
        existing = [r for r in csv.DictReader(f) if int(r["run"]) < start]
for n, code in enumerate("KRRKKRRK", 1):
    if n < start:
        continue
    row = run(n, code, hz)
    existing.append(row)
    with open(out / "runs.csv", "w") as f:
        w = csv.DictWriter(f, fieldnames=row.keys())
        w.writeheader()
        w.writerows(existing)
