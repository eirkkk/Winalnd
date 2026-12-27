#!/bin/bash
# Build script for Winland Server on ARM64 - Modern Meson Compile Version

set -e

# Toolchain environment (Termux on-device, direct values — no exports needed before running)
export JAVA_HOME="/data/data/com.termux/files/usr/lib/jvm/java-21-openjdk"
export ANDROID_SDK_ROOT="/data/data/com.termux/files/home/Android/Sdk"
export ANDROID_HOME="$ANDROID_SDK_ROOT"
export ANDROID_NDK_HOME="$ANDROID_SDK_ROOT/ndk/android-ndk-r30"
export ANDROID_NDK_ROOT="$ANDROID_NDK_HOME"
# The prebuilt toolchain dir is named after the HOST arch (linux-arm64 on
# this device, linux-x86_64 on a desktop). Hardcoding linux-arm64 made
# every clang/strip path below wrong on any other host.
case "$(uname -m)" in
    aarch64|arm64) _ndk_prebuilt=linux-arm64 ;;
    x86_64|amd64) _ndk_prebuilt=linux-x86_64 ;;
    *) _ndk_prebuilt=linux-arm64 ;;
esac
export ANDROID_NDK_TOOLCHAINS="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/$_ndk_prebuilt"
export PATH="$ANDROID_SDK_ROOT/cmdline-tools/latest/bin:$ANDROID_SDK_ROOT/platform-tools:$ANDROID_NDK_HOME:$ANDROID_NDK_TOOLCHAINS/bin:$PATH"
NDK="$ANDROID_NDK_HOME"
SDK="$ANDROID_SDK_ROOT"

# Fail early with a clear message if the toolchain is not where we expect it
for p in "$JAVA_HOME" "$SDK" "$NDK"; do
    if [ ! -d "$p" ]; then
        echo "ERROR: required toolchain path missing: $p" >&2
        echo "       Edit JAVA_HOME / ANDROID_SDK_ROOT / ANDROID_NDK_HOME at the top of this script." >&2
        exit 1
    fi
done

# Load Rust environment (rustup installs only; Termux `pkg install rust` needs none)
if [ -f "$HOME/.cargo/env" ]; then
    # shellcheck disable=SC1091
    source "$HOME/.cargo/env"
fi

# Colors for output
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
NC='\033[0m' # No Color

echo -e "${YELLOW}🔨 Winland Server - ARM64 Build (Modern Compile Mode)${NC}"
echo "==========================================="

# Check Rust installation
echo -e "${YELLOW}✓ Checking Rust environment...${NC}"
rustc --version
cargo --version

# Check Android targets
echo -e "${YELLOW}✓ Checking ARM64 target...${NC}"
if command -v rustup >/dev/null 2>&1; then
    if ! rustup target list 2>/dev/null | grep -q "aarch64-linux-android (installed)"; then
        echo -e "${RED}✗ ARM64 target not installed${NC}"
        echo "Installing ARM64 target..."
        rustup target add aarch64-linux-android
    fi
else
    # Termux `pkg install rust`: host is aarch64-linux-android, std ships via rust-std package
    if [ ! -d "$(rustc --print sysroot)/lib/rustlib/aarch64-linux-android" ]; then
        echo -e "${RED}✗ aarch64-linux-android std not found (run: pkg install rust-std-aarch64-linux-android)${NC}"
        exit 1
    fi
fi

cd "$(dirname "$0")"
PROJECT_ROOT="$(pwd)"

# Pin the SDK for Gradle. The env vars alone are not enough: a Gradle daemon
# started from another shell keeps its original environment, which made the
# APK step fail with "SDK location not found". local.properties is also the
# documented sdk.dir mechanism and survives daemon reuse.
printf 'sdk.dir=%s\n' "$SDK" > "$PROJECT_ROOT/local.properties"

# =====================================================================
# 🧠 Smart check and direct Meson compile for libxkbcommon
# =====================================================================
XKB_DIR="$PROJECT_ROOT/libxkbcommon"
XKB_OUT_SO="$XKB_DIR/build-android/libxkbcommon.so"
XKB_CROSS_FILE="$XKB_DIR/android-arm64.ini"

# The cross-file ships with a hardcoded /opt/android/ndk path that does not
# exist on this host, which made meson abort with "Unknown compiler(s)".
# Regenerate it from the NDK actually in use so the C build can never go stale.
XKB_CLANG_VER="$(ls "$ANDROID_NDK_TOOLCHAINS/lib/clang" 2>/dev/null | head -1)"
if [ -z "$XKB_CLANG_VER" ]; then
    echo "ERROR: cannot detect clang version under $ANDROID_NDK_TOOLCHAINS/lib/clang" >&2
    exit 1
fi
cat > "$XKB_CROSS_FILE" <<EOF
[binaries]
c = '$ANDROID_NDK_TOOLCHAINS/bin/aarch64-linux-android24-clang'
cpp = '$ANDROID_NDK_TOOLCHAINS/bin/aarch64-linux-android24-clang++'
ar = '$ANDROID_NDK_TOOLCHAINS/bin/llvm-ar'
strip = '$ANDROID_NDK_TOOLCHAINS/bin/llvm-strip'
pkgconfig = '$(command -v pkg-config || echo /usr/bin/pkg-config)'

[properties]
sys_root = '$ANDROID_NDK_TOOLCHAINS/sysroot'
link_args = ['-fuse-ld=lld', '-L$ANDROID_NDK_TOOLCHAINS/lib/clang/$XKB_CLANG_VER/lib/linux/aarch64']
c_args = ['--target=aarch64-linux-android24', '-D__ANDROID_API__=24']
c_link_args = ['--target=aarch64-linux-android24', '-fuse-ld=lld', '-Wl,--threads=1']

[host_machine]
system = 'android'
cpu_family = 'aarch64'
cpu = 'armv8a'
endian = 'little'
EOF

echo -e "${YELLOW}🔍 Checking libxkbcommon.so state...${NC}"
if [ -f "$XKB_OUT_SO" ] && [ -s "$XKB_OUT_SO" ]; then
    echo -e "${GREEN}⚡ Smart Skip: libxkbcommon.so is already built and valid. Skipping C-build pipeline!${NC}"
else
    echo -e "${YELLOW}⚠️ libxkbcommon.so not found or invalid. Compiling target library...${NC}"

    cd "$XKB_DIR"

    if [ -d "build-android" ]; then
        # A half-initialised build dir (aborted setup) has no build.ninja;
        # meson cannot reconfigure it, so start clean instead.
        if [ ! -f "build-android/build.ninja" ]; then
            rm -rf "build-android"
        fi
    fi

    if [ -d "build-android" ]; then
        meson setup --reconfigure build-android \
            --cross-file android-arm64.ini \
            --auto-features=disabled \
            -Denable-tools=false \
            -Denable-x11=false \
            -Denable-xkbregistry=false \
            -Denable-bash-completion=false
    else
        meson setup build-android \
            --cross-file android-arm64.ini \
            --auto-features=disabled \
            -Denable-tools=false \
            -Denable-x11=false \
            -Denable-xkbregistry=false \
            -Denable-bash-completion=false
    fi

    ninja -C build-android libxkbcommon.so

    cd "$PROJECT_ROOT"
    echo -e "${GREEN}✓ libxkbcommon.so built successfully!${NC}"
fi
# =====================================================================

# =====================================================================
# 🧠 Smart check and build for proot (rootless backend, Termux fork)
# Sources live in $PROJECT_ROOT/proot (copied from the original
# /tmp/proot-build). Uses "$NDK" (API 26, static, aarch64).
# =====================================================================
PROOT_OUT_SO="$PROJECT_ROOT/app/src/main/jniLibs/arm64-v8a/libproot.so"
PROOT_OUT_LOADER="$PROJECT_ROOT/app/src/main/jniLibs/arm64-v8a/libproot-loader.so"
echo -e "${YELLOW}🔍 Checking proot binaries state...${NC}"
if [ -f "$PROOT_OUT_SO" ] && [ -s "$PROOT_OUT_SO" ] && [ -f "$PROOT_OUT_LOADER" ] && [ -s "$PROOT_OUT_LOADER" ]; then
    echo -e "${GREEN}⚡ Smart Skip: libproot.so + libproot-loader.so already present. Skipping proot build!${NC}"
else
    echo -e "${YELLOW}⚠️ proot binaries missing. Building proot from source...${NC}"

    cd "$PROJECT_ROOT/proot"
    ./build-proot-android.sh "$NDK"

    cp out/proot "$PROOT_OUT_SO"
    cp out/proot-loader "$PROOT_OUT_LOADER"

    # Legacy fallback copies for old devices (filesDir/bin, non-W^X only)
    mkdir -p "$PROJECT_ROOT/app/src/main/assets/bin"
    cp out/proot "$PROJECT_ROOT/app/src/main/assets/bin/proot"
    cp out/proot-loader "$PROJECT_ROOT/app/src/main/assets/bin/proot-loader"

    cd "$PROJECT_ROOT"
    echo -e "${GREEN}✓ proot built and deployed successfully!${NC}"
fi
# =====================================================================
# Busybox as jniLib for the root/chroot path: the static busybox binary
# ships disguised as libbusybox.so (like libproot.so above) so the
# installer extracts it into exec-allowed nativeLibraryDir on API 29+
# instead of a filesDir/bin copy (W^X). The assets/bin copy remains
# as the legacy fallback deployed by deployInternalBusybox.
# =====================================================================
BUSYBOX_SRC="$PROJECT_ROOT/app/src/main/assets/bin/busybox"
BUSYBOX_LIB="$PROJECT_ROOT/app/src/main/jniLibs/arm64-v8a/libbusybox.so"
if [ -f "$BUSYBOX_SRC" ]; then
    cp "$BUSYBOX_SRC" "$BUSYBOX_LIB"
    echo -e "${GREEN}✓ busybox staged as libbusybox.so${NC}"
fi
# =====================================================================
# 🧠 Smart check for Xwayland stack (libxwayland.so + runner + xkbcomp).
# Built by xwayland/build-xwayland.sh (NDK API 26, arm64).
# Executables ship disguised as lib*.so in jniLibs (exec-allowed
# nativeLibraryDir on API 29+), plus assets/bin legacy fallbacks.
# =====================================================================
XWAYLAND_OUT_SO="$PROJECT_ROOT/app/src/main/jniLibs/arm64-v8a/libxwayland.so"
XWAYLAND_RUNNER_SO="$PROJECT_ROOT/app/src/main/jniLibs/arm64-v8a/libxwayland_runner.so"
XKBCOMP_OUT_SO="$PROJECT_ROOT/app/src/main/jniLibs/arm64-v8a/libxkbcomp.so"
# Mesa swrast DRI driver for server-side GLX visuals (built by
# xwayland/build-xwayland.sh alongside the server). swrast_dri.so ships in
# jniLibs (auto-extracted to nativeLibraryDir); libgbm.so.1 (its only
# non-system DT_NEEDED) rides in assets/dri/ and is extracted to
# filesDir/dri/ at runtime because its versioned name is not packageable
# as a jniLib.
SWRAST_OUT_SO="$PROJECT_ROOT/app/src/main/jniLibs/arm64-v8a/swrast_dri.so"
GBM_ASSET="$PROJECT_ROOT/app/src/main/assets/dri/libgbm.so.1"
echo -e "${YELLOW}🔍 Checking Xwayland stack state...${NC}"
if [ -f "$XWAYLAND_OUT_SO" ] && [ -s "$XWAYLAND_OUT_SO" ] && [ -f "$XWAYLAND_RUNNER_SO" ] && [ -s "$XWAYLAND_RUNNER_SO" ] && [ -f "$XKBCOMP_OUT_SO" ] && [ -s "$XKBCOMP_OUT_SO" ] && [ -f "$SWRAST_OUT_SO" ] && [ -s "$SWRAST_OUT_SO" ] && [ -f "$GBM_ASSET" ] && [ -s "$GBM_ASSET" ]; then
    echo -e "${GREEN}⚡ Smart Skip: libxwayland.so + libxwayland_runner.so + libxkbcomp.so + swrast_dri.so + libgbm.so.1 already present. Skipping xwayland build!${NC}"
else
    echo -e "${YELLOW}⚠️ Xwayland stack missing. Building via xwayland/build-xwayland.sh...${NC}"
    (cd "$PROJECT_ROOT/xwayland" && bash build-xwayland.sh)
    mkdir -p "$PROJECT_ROOT/app/src/main/jniLibs/arm64-v8a" "$PROJECT_ROOT/app/src/main/assets/bin" "$PROJECT_ROOT/app/src/main/assets/dri"
    cp "$PROJECT_ROOT/xwayland/libxwayland.so" "$XWAYLAND_OUT_SO"
    cp "$PROJECT_ROOT/xwayland/libxwayland_runner.so" "$XWAYLAND_RUNNER_SO"
    cp "$PROJECT_ROOT/xwayland/swrast_dri.so" "$SWRAST_OUT_SO"
    cp "$PROJECT_ROOT/xwayland/libgbm.so.1" "$GBM_ASSET"
    # Authoritative DRI runtime for filesDir/dri extraction (both files
    # together; see XwaylandManager.resolveDriDir).
    cp "$PROJECT_ROOT/xwayland/swrast_dri.so" "$PROJECT_ROOT/app/src/main/assets/dri/swrast_dri.so"
    "$PROJECT_ROOT/xwayland/src/prefix-android/bin/xkbcomp" --version >/dev/null 2>&1 || true
    "$ANDROID_NDK_TOOLCHAINS"/bin/llvm-strip --strip-unneeded \
        "$PROJECT_ROOT/xwayland/src/prefix-android/bin/xkbcomp" -o "$XKBCOMP_OUT_SO"
    "$ANDROID_NDK_TOOLCHAINS"/bin/llvm-strip --strip-unneeded \
        "$PROJECT_ROOT/xwayland/src/prefix-android/lib/libxcvt.so" \
        -o "$PROJECT_ROOT/app/src/main/jniLibs/arm64-v8a/libxcvt.so"
    # Legacy fallback copies for old devices (filesDir/bin, non-W^X only)
    cp "$PROJECT_ROOT/xwayland/xwayland-runner" "$PROJECT_ROOT/app/src/main/assets/bin/xwayland-runner"
    cp "$PROJECT_ROOT/xwayland/src/prefix-android/bin/xkbcomp" "$PROJECT_ROOT/app/src/main/assets/bin/xkbcomp"
    cd "$PROJECT_ROOT"
    echo -e "${GREEN}✓ Xwayland stack built and deployed successfully!${NC}"
fi
# =====================================================================

# 📟 Build Terminal Emulator JNI library (libtermux.so) - fixed path
# =====================================================================
echo -e "${YELLOW}📟 Building Terminal Emulator JNI library (libtermux.so)...${NC}"
cd "$PROJECT_ROOT/terminal-emulator/src/main"

"$NDK"/ndk-build NDK_PROJECT_PATH=. clean
"$NDK"/ndk-build \
    NDK_PROJECT_PATH=. \
    APP_ABI=arm64-v8a \
    APP_PLATFORM=android-31

echo -e "${GREEN}✓ libtermux.so built successfully!${NC}"
cd "$PROJECT_ROOT"
# =====================================================================

# Set Android compilers for Rust (each variable exported separately: lumping
# AR_*/TARGET_AR onto the PATH line is easy to break silently).
export CC_aarch64_linux_android="$ANDROID_NDK_TOOLCHAINS"/bin/aarch64-linux-android31-clang
export CXX_aarch64_linux_android="$ANDROID_NDK_TOOLCHAINS"/bin/aarch64-linux-android31-clang++
export AR_aarch64_linux_android="$ANDROID_NDK_TOOLCHAINS"/bin/llvm-ar
export TARGET_AR="$ANDROID_NDK_TOOLCHAINS"/bin/llvm-ar
export PATH="$HOME/.cargo/bin:${NDK}/toolchains/llvm/prebuilt/linux-arm64/bin:$PATH"
# Build Rust native library
echo -e "${YELLOW}📦 Building Rust native library (ARM64)...${NC}"
cd native
rm -f target/aarch64-linux-android/release/libuniffi_winland_core.so
cargo build \
    --release \
    --lib \
    --target aarch64-linux-android \
    --features smithay_android \
    --jobs 4

echo -e "${GREEN}✓ Rust build completed!${NC}"

# Copy native libraries to JNI directory
echo -e "${YELLOW}📦 Copying native libraries to JNI...${NC}"
mkdir -p ../app/src/main/jniLibs/arm64-v8a
rm -rf "$PROJECT_ROOT"/app/build/outputs/apk/debug/*

# Copy Rust core library
cp target/aarch64-linux-android/release/libuniffi_winland_core.so "$PROJECT_ROOT"/app/src/main/jniLibs/arm64-v8a

# Remove old APK from sdcard (optional, ignore if not exists)
rm -f /sdcard/app-debug.apk 2>/dev/null || true

# Copy terminal library from the new correct path
cp ../terminal-emulator/src/main/libs/arm64-v8a/libtermux.so "$PROJECT_ROOT"/app/src/main/jniLibs/arm64-v8a

echo -e "${GREEN}✓ All native libraries copied to target!${NC}"

# Build Android APK
echo -e "${YELLOW}🔨 Building Android APK...${NC}"
cd ..

export ANDROID_HOME="$SDK"
export ANDROID_SDK_ROOT="$SDK"
export ANDROID_NDK_ROOT="$NDK"

./gradlew clean assembleDebug --offline

APK_DIR="$PROJECT_ROOT/app/build/outputs/apk/debug"
APK_FILE="$(ls -t "$APK_DIR"/*.apk 2>/dev/null | head -1 || true)"
if [ -z "$APK_FILE" ]; then
    echo "ERROR: APK build reported success but no .apk was produced in $APK_DIR" >&2
    exit 1
fi

echo -e "${GREEN}✓ Build completed successfully!${NC}"
echo "==========================================="
echo -e "${GREEN}APK: ${NC}$APK_FILE"

if cp "$APK_FILE" /sdcard/ 2>/dev/null; then
    echo -e "${GREEN}APK copied to /sdcard/$(basename "$APK_FILE")${NC}"
else
    echo "⚠️ Could not copy APK to /sdcard (storage permission?) — APK is at $APK_FILE"
fi
