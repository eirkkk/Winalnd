#!/bin/bash
# Link libxwayland.so from the meson-built static archives.
# Reuses the exact Xwayland executable link (objects + LINK_ARGS from
# build.ninja) with: -pie -> -shared, no rpath, stubmain replaced by
# xwayland-main.o (exported xwayland_main entry for dlopen).
set -e
cd "$(dirname "$0")"

TC=/opt/android/ndk/toolchains/llvm/prebuilt/linux-aarch64/bin
if [ ! -d "$TC" ] && [ -d "$HOME/Android/Sdk/ndk/android-ndk-r29/toolchains/llvm/prebuilt/linux-aarch64/bin" ]; then
    TC="$HOME/Android/Sdk/ndk/android-ndk-r29/toolchains/llvm/prebuilt/linux-aarch64/bin"
fi
CC=$TC/aarch64-linux-android26-clang
B=xwayland-b
OUT=libxwayland.so

# 1. Entry object (same include set as hw/xwayland objects).
$CC --target=aarch64-linux-android26 -fPIC -O2 -DHAVE_DIX_CONFIG_H \
    -I$B -Ixwayland-24.1.13 -I$B/Xext -Ixwayland-24.1.13/Xext \
    -I$B/include -Ixwayland-24.1.13/include \
    -Isrc/prefix-android/include -Isrc/prefix-android/include/pixman-1 \
    -c xwayland-24.1.13/hw/xwayland/xwayland-main.c -o $B/xwayland-main.o
echo "entry object OK"

# 2. Object list + LINK_ARGS from the Xwayland rule in build.ninja.
cd $B
OBJS=$(awk '/^build hw\/xwayland\/Xwayland: c_LINKER/{sub(/^build hw\/xwayland\/Xwayland: c_LINKER /,""); sub(/ \| .*$/,""); print}' build.ninja)
LINK_ARGS=$(awk '/^build hw\/xwayland\/Xwayland: c_LINKER/{found=1} found && /^[ ]*LINK_ARGS =/{sub(/^[ ]*LINK_ARGS = /,""); print; exit}' build.ninja)
[ -n "$OBJS" ] || { echo "FATAL: no objects parsed"; exit 1; }
[ -n "$LINK_ARGS" ] || { echo "FATAL: no LINK_ARGS parsed"; exit 1; }

# 3. Adapt: drop -pie/rpath, swap stubmain archive for our entry object.
LINK_ARGS=$(echo "$LINK_ARGS" | sed \
    -e 's/-pie/-shared -Wl,-soname,libxwayland.so/' \
    -e 's/-Wl,-rpath,[^ ]*//g' \
    -e 's/-Wl,-rpath-link,[^ ]*//g' \
    -e 's|dix/liblibxserver_main.a|xwayland-main.o|')

# shellcheck disable=SC2086
$CC $OBJS -o ../$OUT $LINK_ARGS
echo "linked ../$OUT"
cd ..
ls -la $OUT
command -v file >/dev/null && file $OUT || true
$TC/llvm-nm -D $OUT | grep -w xwayland_main && echo "ENTRY EXPORTED"
$TC/llvm-readelf -d $OUT | grep NEEDED
