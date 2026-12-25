import re
import subprocess as sp
import sys
import time
from pathlib import Path


def adb(*args):
    return sp.check_output(["adb", "-s", sys.argv[1], *args], text=True).strip()


def shell(*args):
    return adb("shell", *args)


assert shell("getprop", "ro.boot.qemu") == "1" and shell(
    "pm", "path", "com.pico.xr.openxr_runtime"
).startswith("package:")
repeat = "--repeat" in sys.argv
out = Path("results/repeat" if repeat else "results/timing")
out.mkdir(parents=True, exist_ok=True)
k = "com.picospatialbench.app"
r = "com.picospatialbench.nativebench"
p = k + ".probe"
order = (r, p) if repeat else (p, r)
if "--rust" in sys.argv:
    order = (r,)
elif "--kotlin" in sys.argv:
    order = (p,)
for pkg in order:
    for name in (k, r, p):
        shell("am", "force-stop", name)
    time.sleep(1)
    activity = (
        "android.app.NativeActivity" if pkg == r else k + ".platform.LaunchActivity"
    )
    print(
        shell(
            "am",
            "start",
            "-W",
            "-a",
            "android.intent.action.MAIN",
            "-c",
            "android.intent.category.LAUNCHER",
            "-n",
            pkg + "/" + activity,
        ),
        flush=True,
    )
    time.sleep(2)
    pid = shell("pidof", pkg)
    assert pid.isdigit()
    if pkg == r:
        for _ in range(15):
            if "Session FOCUSED" in adb(
                "logcat", "-d", "--pid=" + pid, "-s", "SpatialBench:I"
            ):
                break
            time.sleep(1)
        shell("input", "keyevent", "KEYCODE_P")
        time.sleep(3)
        shell("input", "keyevent", "KEYCODE_T")
    tag = "BenchProbe" if pkg == p else "SpatialBench"
    time.sleep(170)
    for _ in range(35):
        time.sleep(2)
        log = adb("logcat", "-d", "--pid=" + pid, "-s", tag + ":I")
        if pkg == p and "BenchProbe: DONE" in log:
            parts = re.findall(r"BenchProbe: part=(\d+) (.*)", log)
            assert all(i == int(j) for i, (j, _) in enumerate(parts))
            raw = "".join(t for _, t in parts).replace(";", "\n")
            assert len(raw.splitlines()) == 10800
            (out / "kotlin.csv").write_text(
                "interval,callback_ms,sdk_delta_ms\n" + raw + "\n"
            )
            break
        if pkg == r and "CSV_READY" in log:
            assert "Passthrough created" in log and "ACTION Clear Gem Chrome" in log
            raw = adb("exec-out", "run-as", r, "cat", "files/frames.csv")
            assert len(raw.splitlines()) == 10801
            (out / "rust.csv").write_text(raw + "\n")
            (out / "rust.txt").write_text(log + "\n")
            break
    else:
        print(log[-900:])
        raise RuntimeError("Missing capture")
    print("Complete", pkg, flush=True)
