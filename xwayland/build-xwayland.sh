#!/bin/bash
# Build xwayland-24.1.13 for Android arm64 + link libxwayland.so.
# Phase 1: plain Xwayland (SHM, no glamor), patches 01 + adapted 03.
set -e
cd "$(dirname "$0")"

export NDK=/opt/android/ndk
# On-device Termux layout (no /opt): fall back to the SDK NDK install.
if [ ! -d "$NDK" ] && [ -d "$HOME/Android/Sdk/ndk/android-ndk-r29" ]; then
    export NDK="$HOME/Android/Sdk/ndk/android-ndk-r29"
fi
export TC=$NDK/toolchains/llvm/prebuilt/linux-aarch64/bin
export PATH=$PWD/src/prefix-host/bin:$TC:$PATH
export PKG_CONFIG_PATH=$PWD/src/prefix-android/lib/pkgconfig:$PWD/src/prefix-android/share/pkgconfig
export PKG_CONFIG_PATH_FOR_BUILD=$PWD/src/prefix-host/lib/aarch64-linux-gnu/pkgconfig
# libdrm headers live under include/libdrm and xwayland meson only wires
# them for glamor builds; compiler-level include covers our glamor=false build.
# Same for pixman-1: some core libs (os/libxlibc) don't inherit the pixman
# dependency cflags, so cover it at compiler level too.
export C_INCLUDE_PATH=$PWD/src/prefix-android/include/libdrm:$PWD/src/prefix-android/include/pixman-1

# Runtime paths baked into the server (app package layout).
export XKB_BIN_DIR=/data/data/com.winland.server/files/bin
export XKM_OUT_DIR=/data/data/com.winland.server/files/tmp/xkm

# Patches (idempotent): 01 bionic setuid, adapted 03 terminate-rearm,
# 05 XWAYLAND_XKM_DIR per-distro override, 06 XWAYLAND_XKBCOMP override,
# 07 CPU DRI3 backend (Termux:X11 lorie import channels: raw/1274 +
# AHB-socket/1255-1256) for non-glamor screens.
# Patch 02 (TAWC-AHB) deferred.
SRC=xwayland-24.1.13
# Idempotent application: --forward alone is NOT enough (a hunk whose
# context still matches elsewhere gets applied AGAIN, duplicating lines
# on every build -- observed with the monitor call in window.c).
# apply_patch skips a patch that reverse-applies cleanly (already in tree).
apply_patch() {
    if patch -R -p1 --dry-run --directory="$SRC" < "$1" >/dev/null 2>&1; then
        echo "patch already in tree, skipping: $1"
    else
        patch -p1 --directory="$SRC" < "$1" || true
    fi
}
apply_patch ../refs/xwayland-patches/xwayland/01-bionic-no-setuid.patch
apply_patch patches/03-terminate-rearm-21.1.patch
apply_patch patches/05-xkm-dir-env.patch
apply_patch patches/06-xkbcomp-env.patch
# NOTE (tree-authoritative): patches 07 (dri3-cpu/lorie/monitor/crashdiag)
# and 09 (stridecheck) are BAKED INTO the tree (committed) and are NOT
# applied here. Re-applying them duplicates lines: --forward cannot tell
# an already-applied hunk from a shifted context and inserts it AGAIN on
# every build (observed: monitor call x1 -> x2 -> x3). The patch files are
# kept as a human-readable record only. If the tree ever needs a fresh
# upstream rebase, regenerate them from the tree first.
# 08 Android NDK r29 libc fixes (cbrt in libc, meson detection misses it).
apply_patch patches/08-android-libc-fixes.patch
# NOTE: former 09-diag-crash-trace (in-house SIGSEGV backtrace) was MERGED
# into 07 (single canonical feature patch) after split-maintenance proved
# error-prone; the diagnostic stays clearly marked TEMPORARY in
# xwayland-crashdiag.{c,h} and the installer call site. Remove those hunks
# (not the whole patch) once the Present-path SEGV is fixed.

# Stub dri.pc: meson requires the `dri` pkgconfig module (and its
# `dridriverdir` variable) when glx=true. The server-side swrast DRI driver
# (swrast_dri.so, built from Mesa below) is delivered separately via
# LIBGL_DRIVERS_PATH at child-launch time, so this .pc is configure-time
# scaffolding only; nothing links against it.
mkdir -p "$PWD/src/prefix-android/lib/pkgconfig"
cat > "$PWD/src/prefix-android/lib/pkgconfig/dri.pc" <<EOF
prefix=$PWD/src/prefix-android
libdir=\${prefix}/lib
includedir=\${prefix}/include
dridriverdir=\${prefix}/lib/dri

Name: dri
Description: stub DRI pkgconfig for software-only Xwayland (no server DRI drivers)
Version: 24.1.0
Libs:
Cflags:
EOF
# Stub zlib.pc: Mesa requires zlib (default enabled); the NDK sysroot
# ships libz.so + zlib.h but no .pc. Points straight at the sysroot copy.
cat > "$PWD/src/prefix-android/lib/pkgconfig/zlib.pc" <<EOF
prefix=$NDK/toolchains/llvm/prebuilt/linux-aarch64/sysroot/usr
libdir=\${prefix}/lib/aarch64-linux-android/26
includedir=\${prefix}/include

Name: zlib
Description: stub zlib pkgconfig -> NDK sysroot system libz
Version: 1.2.8
Libs: -L\${libdir} -lz
Cflags:
EOF
# Stub gl.pc: the in-tree GLX module is protocol-only code (indirect
# dispatch tables + drisw server glue); its sole GL header need is
# GL/glxtokens.h (pure #defines, already provided by xorgproto's glproto
# above). No libGL exists or is needed on the server side.
cat > "$PWD/src/prefix-android/lib/pkgconfig/gl.pc" <<EOF
prefix=$PWD/src/prefix-android
libdir=\${prefix}/lib
includedir=\${prefix}/include

Name: gl
Description: stub libGL pkgconfig for protocol-only server GLX (no server libGL)
Version: 1.2
Libs:
Cflags:
EOF

# libGLstub.a must EXIST at meson setup time (meson validates the
# toolchain by linking with c_link_args). Seed an empty archive here;
# Phase B below regenerates it with the real stub set.
STUB_A="$PWD/src/prefix-android/lib/libGLstub.a"
if [ ! -f "$STUB_A" ]; then
    echo '/* placeholder */' > "$PWD/src/glstub_seed.c"
    "$TC/aarch64-linux-android26-clang" --target=aarch64-linux-android26 \
        -O2 -c "$PWD/src/glstub_seed.c" -o "$PWD/src/glstub_seed.o"
    "$TC/llvm-ar" rcs "$STUB_A" "$PWD/src/glstub_seed.o"
fi

# Force a fresh meson setup when patch set or feature flags change
# (build.ninja embeds sources; ninja alone will still rebuild, but a stale
# dir from an older patch set must not be reused silently).
PATCH_STAMP=xwayland-b/.winland-patches
PATCH_LIST="01 03 05 06 07 08 glx+dri3+stub nodecor"
if [ ! -f xwayland-b/build.ninja ] || [ "$(cat $PATCH_STAMP 2>/dev/null)" != "$PATCH_LIST" ]; then
    rm -rf xwayland-b
    # NOTE: glamor stays OFF (needs GBM/render-node, absent in the app
    # sandbox; Xwayland even refuses llvmpipe). glx+dri3 are ON following
    # Termux's proven recipe: GLX protocol without glamor serves Mesa
    # swrast (drisw/llvmpipe) clients — pure software GLX, no GPU needed.
    # NOTE: libdecor stays OFF — it is only used for rootful decorations
    # and would add a DT_NEEDED the app sandbox cannot resolve (we always
    # run -rootless, and the loader namespace sees only jniLibs + public
    # NDK libs; see 2026-10-09 dlopen libdecor-0.so failure).
    # NOTE: libunwind stays ON: without it Xorg crash logs contain no
    # backtrace (the fallback prints nothing on Android), leaving SIGSEGVs
    # undebuggable. Static-linked from system libunwind.a via our .pc shim.
    meson setup xwayland-24.1.13 xwayland-b \
        --cross-file android-arm64.ini \
        --prefix="$PWD/src/prefix-android" \
        -Dglamor=false -Dxvfb=false -Ddocs=false -Ddevel-docs=false \
        -Dxv=false -Ddri3=true -Dglx=true -Dxinerama=false -Dmitshm=true \
        -Dlibdecor=false \
        -Dxdmcp=false -Dxdm-auth-1=false -Dsecure-rpc=false -Dinput_thread=false \
        -Dxkb_bin_dir="$XKB_BIN_DIR" -Dxkb_output_dir="$XKM_OUT_DIR"
    echo "$PATCH_LIST" > $PATCH_STAMP
fi

# Phase A: build just the GLX archives (the final links need libGL
# symbols which do not exist in the sandbox; stubs are generated next).
ninja -C xwayland-b glx/liblibxserver_glx.a glx/liblibglxvnd.a || \
    ninja -C xwayland-b -j1 glx/liblibxserver_glx.a glx/liblibglxvnd.a || true

# Phase B: generate dead-code libGL stubs. The in-tree GLX indirect-
# dispatch tables reference ~650 libGL entry points; they are never
# executed in our setup (swrast clients use drisw, not server-side
# indirect dispatch), so no-op stubs only satisfy the link. Xorg-internal
# symbols (glxServer, glxGetScreen, ...) are excluded — they resolve
# within the link itself.
STUB_C="$PWD/src/glstub_gen.c"
STUB_A="$PWD/src/prefix-android/lib/libGLstub.a"
{
    echo '/* Auto-generated by build-xwayland.sh: dead-code libGL stubs. */'
    "$TC/llvm-nm" -u xwayland-b/glx/liblibxserver_glx.a xwayland-b/glx/liblibglxvnd.a 2>/dev/null \
        | awk '{print $NF}' | grep -E '^(gl[A-Z]|egl[A-Z])' | sort -u \
        | while read -r sym; do printf 'void %s(void){}\n' "$sym"; done
} > "$STUB_C"
"$TC/aarch64-linux-android26-clang" --target=aarch64-linux-android26 \
    -O2 -c "$STUB_C" -o "$PWD/src/glstub_gen.o"
"$TC/llvm-ar" rcs "$STUB_A" "$PWD/src/glstub_gen.o"
echo "libGLstub.a: $(grep -c '^void' "$STUB_C") stubs"

# Phase C: full build (stub archive now satisfies the GLX links).
ninja -C xwayland-b || ninja -C xwayland-b -j1
bash link-libxwayland.sh

# xwayland-runner: tiny PIE executable (shipped as libxwayland_runner.so
# in jniLibs, same disguise mechanism as libproot.so). Built with the
# same NDK toolchain (API 26 to match the rest of the stack).
"$TC/aarch64-linux-android26-clang" \
    -pie -fPIE -O2 -Wall \
    -o xwayland-runner xwayland-runner.c -ldl
"$TC/llvm-strip" --strip-unneeded xwayland-runner -o libxwayland_runner.so
ls -la libxwayland_runner.so libxwayland.so

# --- Mesa swrast DRI driver (server-side GLX visuals) ---
# SKIP via SKIP_MESA_SWRAST=1 (env): only needed for GLX visuals, not for
# DRI3/Present testing. The mesa build dir carries stale foreign-machine
# paths; re-enable when GLX visuals are required (also rebuilds libgbm).
if [ -n "$SKIP_MESA_SWRAST" ]; then
    echo "SKIP mesa swrast (SKIP_MESA_SWRAST set)"
    exit 0
fi
# The in-tree GLX DRISWRAST provider dlopens `<LIBGL_DRIVERS_PATH>/
# swrast_dri.so` for fbconfigs/visuals; actual rendering stays client-side
# (guest Mesa llvmpipe via drisw), so softpipe (no LLVM) is sufficient.
# Minimal config: gallium softpipe only, GBM on (dril loader needs it),
# x11 platform on (dril gate; needs nothing beyond our stack), everything
# else off. See src/mesa-bionic.ini + src/mesa-stubs (cutils/log header
# stubs, -fno-emulated-tls, link stubs for sync_merge/__android_log_write).
MESA_STAMP=src/mesa-b/.winland-mesa
MESA_FLAGS="-Dgallium-drivers=softpipe -Dvulkan-drivers= -Dglx=disabled -Dllvm=disabled -Dplatforms=x11 -Dgbm=enabled -Dxlib-lease=disabled"
MESA_KEY="$MESA_FLAGS $(md5sum < src/mesa-bionic.ini | cut -d' ' -f1)"
if [ ! -f src/mesa-25.3.3/meson.build ]; then
    tar -xf src/mesa-25.3.3.tar.xz -C src/
fi
if [ ! -f "$MESA_STAMP" ] || [ "$(cat $MESA_STAMP 2>/dev/null)" != "$MESA_KEY" ]; then
    rm -rf src/mesa-b
    meson setup src/mesa-b src/mesa-25.3.3 \
        --cross-file src/mesa-bionic.ini \
        --prefix="$PWD/src/mesa-stage" \
        --default-library=shared \
        $MESA_FLAGS
    echo "$MESA_KEY" > "$MESA_STAMP"
fi
ninja -C src/mesa-b || ninja -C src/mesa-b -j1
"$TC/llvm-strip" --strip-unneeded \
    src/mesa-b/src/gallium/targets/dril/libdril_dri.so -o swrast_dri.so
"$TC/llvm-strip" --strip-unneeded \
    src/mesa-b/src/gbm/libgbm.so.1.0.0 -o "$PWD/libgbm.so.1"
ls -la swrast_dri.so "$PWD/libgbm.so.1"
