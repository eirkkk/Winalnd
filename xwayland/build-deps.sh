#!/bin/bash
# Build the Xwayland phase-1 dependency stack for Android arm64.
# Static libs (-fPIC) so libxwayland.so stays self-contained.
# Patches are COPIED (never touch refs/); @TAWC_TMP_PREFIX@ is substituted.
set -e
cd "$(dirname "$0")"

export NDK=/opt/android/ndk
# On-device Termux layout (no /opt): fall back to the SDK NDK install.
if [ ! -d "$NDK" ] && [ -d "$HOME/Android/Sdk/ndk/android-ndk-r29" ]; then
    export NDK="$HOME/Android/Sdk/ndk/android-ndk-r29"
fi
export TC=$NDK/toolchains/llvm/prebuilt/linux-aarch64/bin
export API=26
export TARGET=aarch64-linux-android
export TMP_PREFIX=/data/data/com.winland.server/files/tmp
export PREFIX=$PWD/src/prefix-android
mkdir -p "$PREFIX" src/build

export PATH=$TC:$PATH
export CC=$TC/${TARGET}${API}-clang
export CXX=$TC/${TARGET}${API}-clang++
export AR=$TC/llvm-ar
export STRIP=$TC/llvm-strip
export PKG_CONFIG_PATH=$PREFIX/lib/pkgconfig:$PREFIX/share/pkgconfig:$PWD/src/prefix-host/lib/pkgconfig:$PWD/src/prefix-host/share/pkgconfig:$PWD/src/prefix-host/lib/aarch64-linux-gnu/pkgconfig
# Meson ignores PKG_CONFIG_PATH for build-machine (native) deps in cross
# builds — this is the variable it actually reads.
export PKG_CONFIG_PATH_FOR_BUILD=$PWD/src/prefix-host/lib/pkgconfig:$PWD/src/prefix-host/share/pkgconfig:$PWD/src/prefix-host/lib/aarch64-linux-gnu/pkgconfig
export PATH=$PWD/src/prefix-host/bin:$PATH
export CFLAGS="-fPIC -O2"
export CXXFLAGS="-fPIC -O2"
# Static-only prefix: pkg-config Requires.private is not always pulled for
# static archives (meson/autotools), so force the X11 dependency closure.
export LDFLAGS="-L$PREFIX/lib -lxcb -lXau"
export CPPFLAGS="-I$PREFIX/include"

# xcb-proto codegen needs its python module at libxcb build time.
export PYTHONPATH=$PREFIX/lib/python3.12/site-packages:$PREFIX/lib/python3.11/site-packages:$PYTHONPATH

mark() { touch src/build/.done-$1; }
done_mark() { [ -f src/build/.done-$1 ]; }

# Ensure a source dir exists (re-extract from src/*.tar.* if missing).
ensure_src() { # $1=dirname $2=tarball-pattern
    if [ ! -d "src/build/$1" ]; then
        echo "extracting $1"
        tar -xf src/$2 -C src/build/
    fi
}

# Replace placeholder in a copied patch, then apply.
# --forward makes re-runs idempotent (already-applied hunks are skipped).
apply_patch() { # $1=srcdir $2=patchfile
    local d=$1 p=$2 tmp
    tmp=$(mktemp)
    sed "s|@TAWC_TMP_PREFIX@|$TMP_PREFIX|g" "$p" > "$tmp"
    patch --forward -p1 --directory="$d" < "$tmp" || true
    rm -f "$tmp"
}

meson_build() { # $1=name $2=srcdir [extra meson args...]
    local name=$1 src=$2; shift 2
    if done_mark "$name"; then echo "SKIP $name"; return; fi
    ensure_src "$src" "$src.tar.*"
    rm -rf src/build/$name-b
    meson setup src/build/$src src/build/$name-b \
        --cross-file ${MESON_CROSS_FILE:-android-arm64-deps.ini} \
        --prefix="$PREFIX" \
        --default-library=static \
        -Db_staticpic=true \
        "$@" > src/build/$name-setup.log 2>&1 || { tail -n 30 src/build/$name-setup.log; return 1; }
    ninja -C src/build/$name-b install > src/build/$name-build.log 2>&1 || { tail -n 30 src/build/$name-build.log; return 1; }
    mark "$name"
    echo "OK $name"
}

auto_build() { # $1=name $2=srcdir [extra configure args...]
    local name=$1 src=$2; shift 2
    if done_mark "$name"; then echo "SKIP $name"; return; fi
    ensure_src "$src" "$src.tar.*"
    ( cd src/build/$src && ./configure --host=$TARGET --prefix="$PREFIX" \
        --disable-shared --enable-static \
        "$@" > ../$name-setup.log 2>&1 ) || { tail -n 30 src/build/$name-setup.log; return 1; }
    make -C src/build/$src -j7 install > src/build/$name-build.log 2>&1 || { tail -n 40 src/build/$name-build.log; return 1; }
    mark "$name"
    echo "OK $name"
}

# xorgproto already installed (no marker needed if pc present)
[ -f $PREFIX/share/pkgconfig/xproto.pc ] || {
    meson_build xorgproto xorgproto-2025.1 -Dlegacy=true; }

# xtrans (autotools + 2 tmp patches)
if ! done_mark xtrans; then
    ensure_src xtrans-1.6.0 "xtrans-1.6.0.tar.*"
    apply_patch src/build/xtrans-1.6.0 ../refs/xwayland-patches/xtrans/01-tmp-prefix-paths.patch
    apply_patch src/build/xtrans-1.6.0 ../refs/xwayland-patches/xtrans/02-tmp-prefix-pipe-paths.patch
fi
auto_build xtrans xtrans-1.6.0

# libXau (meson; -Dxthreads=false: the xthreads probe looks up libnls,
# which does not exist on bionic — XTHREADS only matters for legacy Unix
# MTSAFE API, irrelevant on Android)
meson_build libXau libXau-1.0.12 -Dxthreads=false

# xcb-proto (autotools: python codegen module + pc files)
auto_build xcb-proto xcb-proto-1.17.0

# libxcb (autotools + tmp patch; needs xcb-proto python + libXau)
if ! done_mark libxcb; then
    ensure_src libxcb-1.17.0 "libxcb-1.17.0.tar.*"
    apply_patch src/build/libxcb-1.17.0 ../refs/xwayland-patches/libxcb/01-tmp-prefix.patch
fi
auto_build libxcb libxcb-1.17.0 --disable-xinput --without-doxygen

# libX11 (autotools + fionread patch)
if ! done_mark libX11; then
    ensure_src libX11-1.8.13 "libX11-1.8.13.tar.*"
    patch --forward -p1 --directory=src/build/libX11-1.8.13 < ../refs/xwayland-patches/libx11/01-fionread-bionic.patch || true
fi
auto_build libX11 libX11-1.8.13 --disable-specs --without-xmlto --without-fop

# libxkbfile (meson)
meson_build libxkbfile libxkbfile-1.2.0

# freetype (meson, minimal: no png/harfbuzz/brotli/zlib — only for libXfont2)
meson_build freetype freetype-2.14.3 -Dpng=disabled -Dharfbuzz=disabled -Dbrotli=disabled -Dzlib=disabled -Dbzip2=disabled -Dtests=disabled

# libfontenc (meson; needed by libXfont2)
meson_build libfontenc libfontenc-1.1.9

# libXfont2 (autotools + bionic patch)
if ! done_mark libXfont2; then
    ensure_src libXfont2-2.0.9 "libXfont2-2.0.9.tar.*"
    patch --forward -p1 --directory=src/build/libXfont2-2.0.9 < ../refs/xwayland-patches/libxfont2/01-bionic-open-max.patch || true
fi
auto_build libXfont2 libXfont2-2.0.9 --disable-devel-docs

# libxcvt, pixman (meson)
meson_build libxcvt libxcvt-0.1.3
meson_build pixman pixman-0.46.4 -Dtests=disabled -Ddemos=disabled

# libxshmfence (autotools + bionic values.h patch; Xwayland sync ext needs it)
if ! done_mark libxshmfence; then
    ensure_src libxshmfence-1.3.3 "libxshmfence-1.3.3.tar.*"
    patch --forward -p1 --directory=src/build/libxshmfence-1.3.3 < patches/01-xshmfence-bionic.patch || true
fi
auto_build libxshmfence libxshmfence-1.3.3

# libdrm core only (headers + ioctl wrappers for xwayland-drm-lease).
# All GPU drivers off; core has no extra deps.
meson_build libdrm libdrm-2.4.134 -Dauto_features=disabled

# libmd (autotools, tiny; SHA1 provider for xwayland)
auto_build libmd libmd-1.2.0

# libffi + expat for target (wayland needs both; NDK sysroot has neither)
auto_build libffi libffi-3.8.0
auto_build expat expat-2.8.4 --without-docbook --without-xmlwf

# Host wayland (native; provides wayland-scanner for cross builds).
# Installed to prefix-host to avoid touching the system.
host_wayland() {
    if done_mark host-wayland; then echo "SKIP host-wayland"; return; fi
    ensure_src wayland-1.24.0 "wayland-1.24.0.tar.*"
    rm -rf src/build/wayland-host-b
    # Native toolchain: drop all cross env so system gcc is used.
    # Host-only pkg-config path so target-prefix libs (bionic) never leak in.
    env -u CC -u CXX -u CFLAGS -u CXXFLAGS -u LDFLAGS -u CPPFLAGS \
        PKG_CONFIG_PATH="$PWD/src/prefix-host/lib/pkgconfig:$PWD/src/prefix-host/share/pkgconfig:$PWD/src/prefix-host/lib/aarch64-linux-gnu/pkgconfig" \
    meson setup src/build/wayland-1.24.0 src/build/wayland-host-b \
        --prefix="$PWD/src/prefix-host" \
        --default-library=shared \
        -Ddocumentation=false -Ddtd_validation=false -Dtests=false -Dscanner=true \
        -Dlibraries=true > src/build/host-wayland-setup.log 2>&1 || { tail -n 20 src/build/host-wayland-setup.log; return 1; }
    ninja -C src/build/wayland-host-b install > src/build/host-wayland-build.log 2>&1 || { tail -n 20 src/build/host-wayland-build.log; return 1; }
    mark host-wayland
    echo "OK host-wayland"
}
host_wayland

# wayland target lib (meson + xdg-runtime patch)
if ! done_mark wayland; then
    ensure_src wayland-1.24.0 "wayland-1.24.0.tar.*"
    apply_patch src/build/wayland-1.24.0 ../refs/xwayland-patches/wayland/01-android-xdg-runtime-fallback.patch
fi
meson_build wayland wayland-1.24.0 -Ddocumentation=false -Ddtd_validation=false -Dtests=false -Dscanner=false

# wayland-protocols data (meson, arch-independent)
meson_build wayland-protocols wayland-protocols-1.45 -Dtests=false

# xkbcomp tool (meson; binary ships to assets later)
meson_build xkbcomp xkbcomp-1.5.0

echo "ALL DEPS DONE"
