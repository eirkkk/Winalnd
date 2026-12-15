#!/usr/bin/env bash
# Builds the Winland desktop Rust engine (libwinland_desktop.so) from the
# source vendored in ../engine. No prebuilt binary is shipped in the APK.
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$HERE/.." && pwd)"
ENGINE="$ROOT/engine"
OUT="${1:-$ROOT/app/build/generated/jniLibs/arm64-v8a}"

export PATH="$HOME/.cargo/bin:$PATH"

cd "$ENGINE"
cargo build --release --lib --target aarch64-linux-android \
    --jobs "${WINLAND_CARGO_JOBS:-4}"

mkdir -p "$OUT"
cp -f target/aarch64-linux-android/release/libwinland_desktop.so "$OUT/"
echo "engine: $OUT/libwinland_desktop.so"
