#!/usr/bin/env bash
# Build Winland's Android-native PipeWire clients (AAudio sink + mic/camera
# capture) from the Winland engine crate in engine/.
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
  sink)    BIN_NAME="winland_pipewire_aaudio_sink"; OUT_NAME="libwinland-pipewire-aaudio-sink.so" ;;
  capture) BIN_NAME="winland_pipewire_capture";     OUT_NAME="libwinland-pipewire-capture.so" ;;
  *) echo "BIN must be sink or capture" >&2; exit 2 ;;
esac
OUT="$ROOT/app/src/main/jniLibs/$ABI/$OUT_NAME"

PREFIX="${PIPEWIRE_PREFIX:-/data/data/com.termux/files/usr}"
[[ -d "$PREFIX/include/pipewire-0.3" ]] || { echo "no PipeWire headers at $PREFIX" >&2; exit 2; }

# Link with the NDK clang when present: the engine lib target needs the
# NDK sysroot's libc++_static/libc++abi, which Termux clang cannot find.
CLANG=/data/data/com.termux/files/usr/bin/clang
for c in "$HOME"/Android/Sdk/ndk/*/toolchains/llvm/prebuilt/*/bin/aarch64-linux-android31-clang; do
  [ -x "$c" ] && { CLANG="$c"; break; }
done
WRAPPER="$ROOT/engine/cc-android-wrapper.sh"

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
# Termux keeps the arch-specific kernel headers under include/<triple>/,
# which a plain --sysroot=$PREFIX lookup misses (asm/types.h).
EXTRA_INCLUDES=""
[ -d "$PREFIX/include/aarch64-linux-android" ] && EXTRA_INCLUDES="-I$PREFIX/include/aarch64-linux-android"
export BINDGEN_EXTRA_CLANG_ARGS="--target=$TARGET$API --sysroot=$PREFIX $EXTRA_INCLUDES ${BINDGEN_EXTRA_CLANG_ARGS:-}"

cd "$ROOT/engine"
cargo build --release --target "$TARGET" --bin "$BIN_NAME" \
    --features pipewire-sink --jobs 4

SO="target/$TARGET/release/$BIN_NAME"
[[ -s "$SO" ]] || { echo "build produced no $SO" >&2; exit 1; }
mkdir -p "$(dirname "$OUT")"
cp "$SO" "$OUT"
echo "wrote $OUT"
# Keep the mirrored copy under engine/assets/libs in sync (same bytes).
MIRROR="$ROOT/engine/assets/libs/$ABI/lib$BIN_NAME.so"
mkdir -p "$(dirname "$MIRROR")"
cp "$SO" "$MIRROR"
echo "wrote $MIRROR"
