#!/bin/sh
# Run only on an explicitly selected PICO virtual device.
set -eu
cd "$(dirname "$0")/.."
serial=${1:?Usage: scripts/benchmark.sh emulator-5554 [report-folder]}
out=${2:-build/report}
pkg=com.picospatialbench.nativebench
apk=app/build/outputs/apk/debug/app-debug.apk
device() { adb -s "$serial" "$@"; }
[ "$(device shell getprop ro.boot.qemu | tr -d '\r')" = 1 ] &&
  device shell pm path com.pico.xr.openxr_runtime | grep -q package: ||
  { echo "Select a PICO Emulator with the PICO OpenXR runtime" >&2; exit 1; }
command -v pico-cli >/dev/null
mkdir -p "$out"
device install -r "$apk"
device shell am start -S -n "$pkg/android.app.NativeActivity" -a android.intent.action.MAIN -c android.intent.category.LAUNCHER
sleep 2
pid=$(device shell pidof "$pkg" | tr -d '\r')
[ -n "$pid" ]
echo "Sampling 10,800 intervals on $serial, PID $pid. Leave the emulator focused."
pico-cli perf live run --device "$serial" --package "$pkg" --duration 180 --save -o "$out/pico-live.json" >"$out/profiler.log" 2>&1 &
profiler=$!
trap 'kill "$profiler" 2>/dev/null || true' EXIT
i=0
while [ "$i" -lt 115 ]; do
    device logcat -d --pid="$pid" -s SpatialBench:I > "$out/session.txt"
    if grep -q 'CSV_READY samples=10800' "$out/session.txt"; then break; fi
    if grep -q ' E SpatialBench:' "$out/session.txt"; then tail "$out/session.txt"; exit 1; fi
    sleep 2
    i=$((i+1))
done
grep -q 'CSV_READY samples=10800' "$out/session.txt" || { echo "No complete capture. Check session.txt."; exit 1; }
device exec-out run-as "$pkg" cat files/frames.csv > "$out/frames.csv"
device shell dumpsys meminfo "$pkg" > "$out/memory.txt"
device shell dumpsys display | grep -m 1 'DisplayDeviceInfo.*Built-in Screen' > "$out/display.txt"
device shell 'getprop ro.product.model; getprop ro.build.display.id; getprop ro.build.version.sdk; dumpsys package com.pico.xr.openxr_runtime | grep versionName' > "$out/device.txt"
wait "$profiler" || { echo "PICO CLI profiler error, see profiler.log."; exit 1; }
trap - EXIT
python3 scripts/summarize.py "$out" "$apk"
