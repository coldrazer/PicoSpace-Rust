#!/bin/sh
# Measure the material matrix, instancing and passthrough in a single PICO AVD.
set -eu
cd "$(dirname "$0")/.."
serial=${1:?Usage: scripts/scenarios.sh emulator-5554 [report-folder]}
out=${2:-build/report}
pkg=com.picospatialbench.nativebench
apk=app/build/outputs/apk/debug/app-debug.apk
device() { adb -s "$serial" "$@"; }
[ "$(device shell getprop ro.boot.qemu | tr -d '\r')" = 1 ] &&
  device shell pm path com.pico.xr.openxr_runtime | grep -q package: ||
  { echo "Select a PICO Emulator with the PICO OpenXR runtime" >&2; exit 1; }
mkdir -p "$out"
device install -r "$apk"
device shell am start -S -n "$pkg/android.app.NativeActivity" -a android.intent.action.MAIN -c android.intent.category.LAUNCHER
sleep 2
pid=$(device shell pidof "$pkg" | tr -d '\r')
[ -n "$pid" ]
log="$out/scenarios.txt"
wait_for() {
    i=0
    while [ "$i" -lt "$2" ]; do
        device logcat -d --pid="$pid" -s SpatialBench:I > "$log"
        if grep -q ' E SpatialBench:' "$log"; then tail "$log"; exit 1; fi
        if grep -q "$1" "$log"; then return; fi
        sleep 2
        i=$((i+2))
    done
    echo "Timed out waiting for $1. Check $log." >&2
    exit 1
}
wait_for 'Session FOCUSED' 30
echo "Measuring 27 scenes on $serial. Leave the app focused."
device shell input keyevent KEYCODE_U
wait_for 'SWEEP_READY suite.csv' 240
device exec-out run-as "$pkg" cat files/suite.csv > "$out/suite.csv"
[ "$(wc -l < "$out/suite.csv")" -eq 28 ]
echo "Measuring 1, 25, 100 and 400 chrome toruses."
device shell input keyevent KEYCODE_R KEYCODE_S KEYCODE_B
wait_for 'SWEEP_READY sweep.csv' 180
device exec-out run-as "$pkg" cat files/sweep.csv > "$out/sweep.csv"
[ "$(wc -l < "$out/sweep.csv")" -eq 5 ]
echo "Measuring the chrome gem in passthrough."
device shell input keyevent KEYCODE_R KEYCODE_P KEYCODE_T
wait_for 'Passthrough created' 10
# Require a fresh window after the clear command and a rendered passthrough layer.
for i in $(seq 1 20); do
    device logcat -d --pid="$pid" -s SpatialBench:I > "$log"
    if sed -n '/ACTION Clear .*mixed=true/,$p' "$log" | grep -m 1 'BENCH window=1 ' > "$out/passthrough.txt"; then
        cat "$out/passthrough.txt"
        device shell input keyevent KEYCODE_R
        exit 0
    fi
    sleep 1
done
echo "No complete passthrough window. Check $log." >&2
exit 1
