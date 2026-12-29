#!/usr/bin/env bash
# Build the Kali-native Anland KWin .deb set inside a Kali rolling
# environment (GitHub Actions container or a Kali chroot).
#
# Adaptation of the procedure proven on-device in the rootfs_kali build
# chroot, cleaned up for a pristine Kali userspace: there, the leftover
# Debian-trixie toolchain forced download+force-install workarounds; here
# apt resolves everything natively.
#
# Usage: guest-build.sh <repo-checkout> <out-dir>
#   <repo-checkout>  checkout containing scripts/kali-kwin/{patches,debian}
#   <out-dir>        receives the 4 runtime .deb files + SHA256SUMS
#
# Inputs (all in this repository):
#   patches/0001-anland-port-6.7.4.patch  full ported diff (lfdevs Ubuntu
#     Anland patches adapted to KWin 6.7.4 / Qt 6.11, incl. the forced
#     renderable-texture import fix for the Anland layer)
#   patches/0002-0019-..., 0003-0020-...  Portal rotation-comeback and
#     clipboard-on-exit fixes, applied after 0001 in glob order
#   debian/                               adapted lfdevs packaging
#     (version 4:6.7.4-96kali1; its patches/ series is kept for reference
#     and stays inert — the 0001 patch above is the applied form)
set -euo pipefail

REPO=$(realpath "${1:?usage: guest-build.sh <repo-checkout> <out-dir>}")
OUT=$(realpath -m "${2:?usage: guest-build.sh <repo-checkout> <out-dir>}")
export DEBIAN_FRONTEND=noninteractive

# --- apt sources: enable deb-src (kali.sources uses deb822 Types) ---
if [ -f /etc/apt/sources.list.d/kali.sources ]; then
  grep -q 'deb-src' /etc/apt/sources.list.d/kali.sources ||
    sed -i 's/^Types: deb$/Types: deb deb-src/' /etc/apt/sources.list.d/kali.sources
else
  grep -qs 'deb-src' /etc/apt/sources.list /etc/apt/sources.list.d/*.list 2>/dev/null ||
    echo 'deb-src http://http.kali.org/kali kali-rolling main contrib non-free non-free-firmware' \
      > /etc/apt/sources.list.d/kali-src.list
fi

apt-get update
apt-get install -y --no-install-recommends \
  ca-certificates curl dpkg-dev file git patch xz-utils

# --- Kali KWin source (pinned: rolling drift already broke the 0001
# CMakeLists hunks once, when -3 upstreamed the Qt::Qml links; when
# bumping the pin, regenerate 0001 against that tree) ---
WORK=$(mktemp -d)
cd "$WORK"
apt-get source kwin=4:6.7.4-3
SRC=$(echo kwin-*/)
cd "$SRC"

# --- overlay adapted packaging + apply the ported patch series ---
rm -rf debian
cp -a "$REPO/scripts/kali-kwin/debian" debian
for p in "$REPO"/scripts/kali-kwin/patches/*.patch; do
  echo "applying $p"
  patch -p1 --forward --batch -i "$p"
done

# --- build dependencies (from the overlaid control file) and build ---
apt-get build-dep -y ./
dpkg-buildpackage -b -uc -us -j"$(nproc)"
echo BUILD_RC=$?

# --- collect the runtime packages (dbgsym/kwin-dev are not shipped) ---
mkdir -p "$OUT"
cp ../kwin-common_*_arm64.deb ../kwin-data_*_all.deb \
   ../kwin-wayland_*_arm64.deb ../libkwin6_*_arm64.deb "$OUT/"
cd "$OUT"
sha256sum *.deb > SHA256SUMS
ls -lh

# --- smoke test: every symbol must resolve against this userspace ---
# (extract outside OUT so the uploaded artifact stays debs-only)
SMOKE=$(mktemp -d)
for d in ./*.deb; do dpkg-deb -x "$d" "$SMOKE"; done
LD_LIBRARY_PATH="$SMOKE/usr/lib/aarch64-linux-gnu${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}" \
  LD_BIND_NOW=1 "$SMOKE/usr/bin/kwin_wayland" --version
echo BUILD_DONE
