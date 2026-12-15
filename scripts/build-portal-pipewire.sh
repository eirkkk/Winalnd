#!/usr/bin/env bash
# Build Portal's Android-native PipeWire clients (AAudio sink + mic/camera
# capture) from the Portal engine now living in native/.
#
#   BIN=sink    -> libwinland-pipewire-aaudio-sink.so
#   BIN=capture -> libwinland-pipewire-capture.so
#
# Termux's clang is used as the linker because the NDK wrappers in
# ~/Android/Sdk/... point at a nonexistent /root/apk/... path on this device.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TARGET="${TARGET:-aarch64-linux-android}"
API="${API:-30}"
ABI="${ABI:-arm64-v8a}"

case "${BIN:-sink}" in
  sink)    BIN_NAME="localdesktop_pipewire_aaudio_sink"; OUT_NAME="libwinland-pipewire-aaudio-sink.so" ;;
  capture) BIN_NAME="localdesktop_pipewire_capture";     OUT_NAME="libwinland-pipewire-capture.so" ;;
  *) echo "BIN must be sink or capture" >&2; exit 2 ;;
esac
OUT="$ROOT/app/src/main/jniLibs/$ABI/$OUT_NAME"

PREFIX="${PIPEWIRE_PREFIX:-/data/data/com.termux/files/usr}"
[[ -d "$PREFIX/include/pipewire-0.3" ]] || { echo "no PipeWire headers at $PREFIX" >&2; exit 2; }

CLANG=/data/data/com.termux/files/usr/bin/clang
WRAPPER="$ROOT/native/cc-android-wrapper.sh"

export "CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=$CLANG"
export "CC_aarch64_linux_android=$WRAPPER"
export "CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS=-C link-arg=-Wl,-z,max-page-size=16384"

export SYSTEM_DEPS_LIBPIPEWIRE_NO_PKG_CONFIG=1
export SYSTEM_DEPS_LIBPIPEWIRE_LIB=pipewire-0.3
export SYSTEM_DEPS_LIBPIPEWIRE_SEARCH_NATIVE="$PREFIX/lib"
export SYSTEM_DEPS_LIBPIPEWIRE_INCLUDE="$PREFIX/include/pipewire-0.3:$PREFIX/include/spa-0.2"
export SYSTEM_DEPS_LIBSPA_NO_PKG_CONFIG=1
export SYSTEM_DEPS_LIBSPA_LIB=pipewire-0.3
export SYSTEM_DEPS_LIBSPA_SEARCH_NATIVE="$PREFIX/lib"
export SYSTEM_DEPS_LIBSPA_INCLUDE="$PREFIX/include/spa-0.2"
export BINDGEN_EXTRA_CLANG_ARGS="--target=$TARGET$API --sysroot=$PREFIX ${BINDGEN_EXTRA_CLANG_ARGS:-}"

cd "$ROOT/native"
cargo build --release --lib --target "$TARGET" --bin "$BIN_NAME" \
    --features pipewire-sink --jobs 4

SO="target/$TARGET/release/$BIN_NAME"
[[ -s "$SO" ]] || { echo "build produced no $SO" >&2; exit 1; }
mkdir -p "$(dirname "$OUT")"
cp "$SO" "$OUT"
echo "wrote $OUT"
