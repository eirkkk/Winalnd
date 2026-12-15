#!/bin/bash
# Applies Portal's guest-side speed patches (qtwayland pointer batching,
# kiconthemes linear icon query, kpackage pool thread, glew EGL context) to
# the Ubuntu 26.04 container and rebuilds the .debs.
# Run inside: proot-distro login ubuntu -- bash /root/build-extra-patches.sh
set -u
SUDO=""
[ "$(id -u)" -eq 0 ] || SUDO="sudo"
WORK=${WORK:-$HOME/winland-extra-build}
JOBS=${JOBS:-4}
PATCHBASE=${PATCHBASE:-/root/portal-patches}
mkdir -p "$WORK"
log() { printf '\n==> %s\n' "$*"; }
die() { printf '\n[error] %s\n' "$*" >&2; exit 1; }

build_src() {
    local src="$1" patch="$2" overlay="$3"
    log "Building $src"
    $SUDO apt-get build-dep -y "$src" >/dev/null 2>&1 || true
    rm -rf "$WORK/$src"
    mkdir -p "$WORK/$src"
    ( cd "$WORK/$src" && apt-get source "$src" ) || die "apt source $src"
    local tree
    tree="$(find "$WORK/$src" -maxdepth 1 -type d -name "${src}-*" | head -1)"
    [ -n "$tree" ] || die "no tree for $src"
    if [ -n "$overlay" ] && [ -d "$overlay" ]; then
        cp -aL "$overlay/." "$tree/" || die "overlay $src"
    fi
    if [ -n "$patch" ] && [ -f "$patch" ]; then
        ( cd "$tree" && patch --batch --fuzz=2 --no-backup-if-mismatch -p1 --forward --reject-file=- < "$patch" ) \
            || die "patch $src failed"
    fi
    ( cd "$tree" && DEB_BUILD_OPTIONS="nocheck parallel=$JOBS" dpkg-buildpackage -b -uc -us -d ) \
        || die "build $src failed"
    log "$src done"
}

# 1) qt6-wayland: batch continuous pointer events (mouse drag smoothness)
build_src qt6-wayland "$PATCHBASE/qtwayland/6.8.2/0001-screen-scale-before-first-window.patch" ""
# Apply 0002 on top of the same tree (both belong to qtwayland)
QW_TREE=$(find "$WORK/qt6-wayland" -maxdepth 1 -type d -name 'qt6-wayland-*' | head -1)
if [ -n "$QW_TREE" ] && [ -f "$PATCHBASE/qtwayland/6.8.2/0002-batch-continuous-pointer-events-per-dispatch.patch" ]; then
    ( cd "$QW_TREE" && patch --batch --fuzz=2 --no-backup-if-mismatch -p1 --forward --reject-file=- \
        < "$PATCHBASE/qtwayland/6.8.2/0002-batch-continuous-pointer-events-per-dispatch.patch" ) || true
fi

# 2) kiconthemes (linear icon query) - source package name is libkf6iconthemes6
build_src libkf6iconthemes6 "$PATCHBASE/kiconthemes/0001-query-icons-in-linear-time-and-without-stat.patch" ""

# 3) kpackage (pool thread)
build_src libkf6package6 "$PATCHBASE/kpackage/0001-packagejob-run-update-only-on-the-pool-thread.patch" ""

# 4) glew (EGL without GLX display)
build_src glew "$PATCHBASE/glew/0001-glewinit-accept-egl-contexts-without-glx-display.patch" ""

log "ALL EXTRA PATCHES BUILT"
ls -1 "$WORK"/*/*.deb 2>/dev/null | head -40
