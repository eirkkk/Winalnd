#!/usr/bin/env bash
# Build the Anland display consumer for the Winland app.
#
# The upstream JNI symbols are bound to `com.anland.termux.Native` by name, so
# this script generates package-renamed copies (com.winland.server.AnlandNative)
# in a scratch dir, then cross-compiles with the NDK and drops the resulting
# libs into app/src/main/jniLibs/arm64-v8a.
#
# Usage: native/anland/jni/build-winland.sh
set -euo pipefail

HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$HERE/../../.." && pwd)
NDK=${ANDROID_NDK_HOME:-/data/data/com.termux/files/home/Android/Sdk/ndk/android-ndk-r29}
OUT_DIR="$ROOT/app/src/main/jniLibs/arm64-v8a"
BUILD_ROOT=${BUILD_ROOT:-/data/data/com.termux/files/usr/tmp/anland-jni-build}
SRC_COPY="$BUILD_ROOT/src"

if [ ! -d "$NDK" ]; then
    echo "NDK not found at $NDK (set ANDROID_NDK_HOME)" >&2
    exit 1
fi

rm -rf "$SRC_COPY" "$BUILD_ROOT/termux-va"
mkdir -p "$SRC_COPY"
cp -a "$HERE/." "$SRC_COPY/"
# The CMake build references ../termux-va, and it also builds from the scratch
# copy, so the vendored daemon has to sit next to it.
cp -a "$HERE/../termux-va" "$BUILD_ROOT/termux-va"

# Rebind the JNI entry points to the Winland package.
find "$SRC_COPY" -type f \( -name '*.c' -o -name '*.h' \) -print0 |
    xargs -0 sed -i \
        -e 's/com_anland_termux_Native/com_winland_server_AnlandNative/g' \
        -e 's/com_anland_termux_CameraServices/com_winland_server_AnlandCamera/g'

cmake -S "$SRC_COPY" -B "$BUILD_ROOT/build" -G Ninja \
    -DCMAKE_TOOLCHAIN_FILE="$NDK/build/cmake/android.toolchain.cmake" \
    -DANDROID_ABI=arm64-v8a \
    -DANDROID_PLATFORM=android-31 \
    -DCMAKE_BUILD_TYPE=Release

cmake --build "$BUILD_ROOT/build" --parallel

mkdir -p "$OUT_DIR"
cp "$BUILD_ROOT/build/libanland_consumer.so" "$OUT_DIR/libanland_consumer.so"
if [ -f "$BUILD_ROOT/build/libfdhelper.so" ]; then
    cp "$BUILD_ROOT/build/libfdhelper.so" "$OUT_DIR/libfdhelper.so"
fi
if [ -f "$BUILD_ROOT/build/libwinland_va_daemon.so" ]; then
    cp "$BUILD_ROOT/build/libwinland_va_daemon.so" "$OUT_DIR/libwinland_va_daemon.so"
fi
echo "Installed:"
ls -la "$OUT_DIR"/libanland_consumer.so "$OUT_DIR"/libfdhelper.so \
    "$OUT_DIR"/libwinland_va_daemon.so 2>/dev/null || true
