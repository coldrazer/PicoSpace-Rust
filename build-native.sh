#!/bin/sh
set -eu
cd "$(dirname "$0")"
: "${ANDROID_NDK_HOME:?Set ANDROID_NDK_HOME to your Android NDK}"
set -- "$ANDROID_NDK_HOME"/toolchains/llvm/prebuilt/*/bin/aarch64-linux-android29-clang
[ -x "$1" ] || { echo "Missing aarch64-linux-android29-clang under ANDROID_NDK_HOME=$ANDROID_NDK_HOME" >&2; exit 1; }
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$1"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
cargo build --locked --release --target aarch64-linux-android
out=app/build/rustJni/arm64-v8a
mkdir -p "$out"
cp "${CARGO_TARGET_DIR:-target}/aarch64-linux-android/release/libspatial_bench_native.so" "$out/"
