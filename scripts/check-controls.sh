#!/bin/sh
# Start with the APK running, a centered viewpoint, and right controller mode.
set -eu
cd "$(dirname "$0")/.."
serial=${1:?Usage: scripts/check-controls.sh emulator-5554 [report-folder]}
out=${2:-build/report}
pkg=com.picospatialbench.nativebench
device() { adb -s "$serial" "$@"; }
[ "$(device shell getprop ro.boot.qemu | tr -d '\r')" = 1 ] &&
  device shell pm path com.pico.xr.openxr_runtime | grep -q package: &&
  pico-cli emulator status | grep -Fq "Selected: $serial " &&
  pico-cli emulator input status | grep -q 'Mode: controller_right' ||
  { echo "Select a centered PICO Emulator in right controller mode" >&2; exit 1; }
mkdir -p "$out"
pid=$(device shell pidof "$pkg" | tr -d '\r')
[ -n "$pid" ]
key() { device shell input keyevent "$@"; }
shot() {
    sleep .45
    pico-cli capture screenshot --spatial --size 1920x1080 -d "$serial" --out "$out/$1.png" --replace
}
start=$(device shell date "+%m-%d\ %H:%M:%S.000" | tr -d '\r')
key KEYCODE_R
sleep 3
shot default
key KEYCODE_S KEYCODE_G
# Aim a ray at the model, centered 0.055 times its depth above the local horizon.
x=${PICO_AIM_X:-0.5}
end=$(awk -v x="$x" 'BEGIN {print x+0.08}')
pico-cli emulator input tap --source controller --hand right --x "$x" --y 0.4725
printf '[{"x":%s,"y":0.4725,"atMs":0},{"x":%s,"y":0.39,"atMs":450}]\n' "$x" "$end" > "$out/drag.json"
pico-cli emulator input drag "$out/drag.json" --source controller --hand right
shot input
key KEYCODE_R KEYCODE_S KEYCODE_TAB KEYCODE_EQUALS KEYCODE_EQUALS KEYCODE_EQUALS
sleep 3
shot surface
key KEYCODE_M KEYCODE_G KEYCODE_G
shot guide
key KEYCODE_E
sleep 1
device exec-out run-as "$pkg" cat files/material.kt >"$out/material.kt"
grep -q 'BlendingMode.TRANSPARENT' "$out/material.kt"
key KEYCODE_P KEYCODE_TAB KEYCODE_G
sleep 2
shot mixed
key KEYCODE_R KEYCODE_S KEYCODE_W KEYCODE_W KEYCODE_W
sleep 3
shot stress
key KEYCODE_R
device logcat -d -T "$start" --pid="$pid" -s SpatialBench:I | grep -E 'ACTION |Pointer down|SDK export|Passthrough created| E SpatialBench:' | tail -45 >"$out/controls.txt"
grep -q 'ACTION Spin Torus Chrome' "$out/controls.txt"
grep -q 'ACTION Load(3) Torus Chrome' "$out/controls.txt"
grep -q 'Passthrough created' "$out/controls.txt"
