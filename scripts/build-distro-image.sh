#!/usr/bin/env bash
# Build a sealed, prebuilt Winland rootfs image for one distro.
#
#   scripts/build-distro-image.sh <ubuntu|kali> <rootfs-dir> <image-version> [out-dir]
#
# The image is baked exactly the way a device installs it today: the
# distro's app/src/main/assets/setup_<distro>.sh runs inside the rootfs
# (chroot in CI), then the result is verified, slimmed, sealed with the
# Portal runtime markers, and packed as a deterministic .tar.zst plus a
# manifest + SHA256SUMS in <out-dir> (default ./dist-assets). The app
# downloads that archive, verifies the pinned SHA-256, extracts it, and
# boots directly — no on-device apt/setup on first run.
#
# Firefox is the only bundled browser in both images; Ubuntu keeps the
# xtradeb/apps source and the Chromium wrapper baked (inert until the
# user installs the package), but ships no chromium binary/.desktop.
set -euo pipefail

DISTRO="${1:?usage: build-distro-image.sh <ubuntu|kali> <rootfs-dir> <image-version> [out-dir]}"
ROOTFS="${2:?usage: build-distro-image.sh <ubuntu|kali> <rootfs-dir> <image-version> [out-dir]}"
IMAGE_VERSION="${3:?usage: build-distro-image.sh <ubuntu|kali> <rootfs-dir> <image-version> [out-dir]}"
OUT_DIR="${4:-dist-assets}"

case "$DISTRO" in
    ubuntu) BASE_URL="https://cdimage.ubuntu.com/ubuntu-base/resolute/daily/current/resolute-base-arm64.tar.gz" ;;
    kali)   BASE_URL="https://kali.download/nethunter-images/current/rootfs/kali-nethunter-rootfs-minimal-arm64.tar.xz" ;;
    *) echo "ERROR: unknown distro '$DISTRO' (expected ubuntu|kali)" >&2; exit 1 ;;
esac
case "$IMAGE_VERSION" in
    *[!A-Za-z0-9._-]*|"") echo "ERROR: invalid image version '$IMAGE_VERSION'" >&2; exit 1 ;;
esac

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
ASSET_NAME="winland-${DISTRO}-${IMAGE_VERSION}-arm64.tar.zst"
# Stay comfortably under the GitHub Releases 2 GiB per-asset ceiling.
SIZE_LIMIT=$((1900 * 1024 * 1024))

if [ "$(id -u)" -eq 0 ]; then SUDO=""; else SUDO="sudo"; fi
command -v zstd >/dev/null 2>&1 || { echo "ERROR: zstd not found (apt-get install zstd)" >&2; exit 1; }

MOUNTED=()
cleanup_mounts() {
    local m
    for m in "${MOUNTED[@]}"; do
        $SUDO umount -l "$m" >/dev/null 2>&1 || true
    done
    MOUNTED=()
}
trap cleanup_mounts EXIT

mount_bind() {
    $SUDO mount --bind "$1" "$2"
    MOUNTED+=("$2")
}

mkdir -p "$OUT_DIR" "$ROOTFS"

# --- 1. Base rootfs (download + extract only when the dir is empty) -----
BASE_SHA256="pre-extracted"
if [ ! -e "$ROOTFS/etc/os-release" ]; then
    BASE_DIR="$(mktemp -d)"
    case "$BASE_URL" in
        *.tar.gz) BASE_ARCHIVE="$BASE_DIR/base.tar.gz" ;;
        *.tar.xz) BASE_ARCHIVE="$BASE_DIR/base.tar.xz" ;;
        *) echo "ERROR: unsupported base archive: $BASE_URL" >&2; exit 1 ;;
    esac
    echo "INFO: downloading base rootfs from $BASE_URL"
    curl -fL --retry 3 --retry-delay 5 -o "$BASE_ARCHIVE" "$BASE_URL"
    BASE_SHA256="$(sha256sum "$BASE_ARCHIVE" | awk '{print $1}')"
    echo "INFO: extracting base rootfs into $ROOTFS"
    $SUDO tar -xpf "$BASE_ARCHIVE" -C "$ROOTFS"
    rm -rf "$BASE_DIR"
    # Some archives wrap contents in a single top-level directory
    # (NetHunter); unwrap it the same way the app extractor does.
    if [ ! -e "$ROOTFS/etc/os-release" ]; then
        shopt -s nullglob
        children=( "$ROOTFS"/* )
        shopt -u nullglob
        if [ "${#children[@]}" -eq 1 ] && [ -d "${children[0]}" ]; then
            echo "INFO: unwrapping top-level directory ${children[0]}"
            unwrap_tmp="$(mktemp -d)"
            $SUDO cp -a "${children[0]}/." "$unwrap_tmp/"
            $SUDO rm -rf "${children[0]}"
            $SUDO cp -a "$unwrap_tmp/." "$ROOTFS/"
            $SUDO rm -rf "$unwrap_tmp"
        fi
    fi
fi
[ -e "$ROOTFS/etc/os-release" ] || { echo "ERROR: rootfs extraction failed (no etc/os-release)" >&2; exit 1; }

# --- 2. Prepare the guest: real resolv.conf, staged setup + assets -----
$SUDO rm -f "$ROOTFS/etc/resolv.conf"
# Public resolvers only: the host stub resolver degraded under qemu after
# long apt runs in testing (late temporary resolution failures), while
# direct public DNS carried the full Kali build.
printf 'nameserver 1.1.1.1\nnameserver 8.8.8.8\nnameserver 9.9.9.9\n' | $SUDO tee "$ROOTFS/etc/resolv.conf" >/dev/null
$SUDO mkdir -p "$ROOTFS/proc" "$ROOTFS/sys" "$ROOTFS/dev/pts" "$ROOTFS/run" "$ROOTFS/tmp" "$ROOTFS/root"
$SUDO chmod 1777 "$ROOTFS/tmp"

$SUDO install -m 0755 "$REPO_ROOT/app/src/main/assets/setup_${DISTRO}.sh" "$ROOTFS/tmp/setup_${DISTRO}.sh"
# On an x86 CI host the arm64 guest runs under qemu-user; the binfmt
# interpreter must exist inside the chroot or exec of guest binaries
# fails there. Copy it in now, remove it again before packing (it is a
# host build tool, not part of the image; dpkg never owned it).
if [ -f /usr/bin/qemu-aarch64-static ]; then
    $SUDO install -m 0755 /usr/bin/qemu-aarch64-static "$ROOTFS/usr/bin/qemu-aarch64-static"
fi

# Stage the pinned Mesa runtime exactly like ChrootInstaller does on device.
if [ -f "$REPO_ROOT/app/src/main/assets/mesa/anland-mesa.bin" ]; then
    $SUDO install -m 0644 "$REPO_ROOT/app/src/main/assets/mesa/anland-mesa.bin" "$ROOTFS/tmp/anland-mesa.tar.gz"
fi
# Stage the Kali-native Anland KWin .debs like ChrootInstaller does.
if [ "$DISTRO" = "kali" ]; then
    $SUDO mkdir -p "$ROOTFS/tmp/anland-kali"
    for deb in "$REPO_ROOT"/app/src/main/assets/anland-kali/*.deb; do
        [ -f "$deb" ] || continue
        $SUDO install -m 0644 "$deb" "$ROOTFS/tmp/anland-kali/$(basename "$deb")"
    done
fi

# Pre-stage the browser repo keys host-side. Guest DNS under qemu flakes
# intermittently (temporary resolution failures broke the keyserver and
# Mozilla fetches inside the guest); the runner's network is steady. The
# setup scripts still fetch/verify themselves and only overwrite these
# when their own download succeeds.
if command -v gpg >/dev/null 2>&1; then
    $SUDO mkdir -p "$ROOTFS/etc/apt/keyrings" "$ROOTFS/etc/apt/preferences.d"
    if curl -fsSL --retry 3 --retry-delay 5 -o "$OUT_DIR/.mozilla-key.asc" \
            https://packages.mozilla.org/apt/repo-signing-key.gpg 2>/dev/null \
       && [ -s "$OUT_DIR/.mozilla-key.asc" ] \
       && gpg --batch --yes --dearmor -o "$OUT_DIR/.mozilla-keyring.gpg" "$OUT_DIR/.mozilla-key.asc" 2>/dev/null; then
        $SUDO install -m 0644 "$OUT_DIR/.mozilla-keyring.gpg" "$ROOTFS/etc/apt/keyrings/packages.mozilla.org.gpg"
        printf '%s\n' "deb [signed-by=/etc/apt/keyrings/packages.mozilla.org.gpg] https://packages.mozilla.org/apt mozilla main" \
            | $SUDO tee "$ROOTFS/etc/apt/sources.list.d/mozilla.list" >/dev/null
        printf '%s\n' 'Package: firefox*' 'Pin: origin packages.mozilla.org' 'Pin-Priority: 1001' \
            | $SUDO tee "$ROOTFS/etc/apt/preferences.d/mozilla" >/dev/null
        echo "INFO: pre-staged Mozilla repo keyring/source/pin"
    else
        echo "WARN: host-side Mozilla key pre-stage failed; setup will retry in-guest" >&2
    fi
    rm -f "$OUT_DIR/.mozilla-key.asc" "$OUT_DIR/.mozilla-keyring.gpg"
    if [ "$DISTRO" = ubuntu ]; then
        XTRADEB_FPR="5301FA4FD93244FBC6F6149982BB6851C64F6880"
        if curl -fsSL --retry 3 --retry-delay 5 --proto '=https' --proto-redir '=https' --tlsv1.2 \
                -o "$OUT_DIR/.xtradeb-key.asc" \
                "https://keyserver.ubuntu.com/pks/lookup?op=get&search=0x$XTRADEB_FPR" 2>/dev/null \
           && [ "$(gpg --batch --with-colons --show-keys "$OUT_DIR/.xtradeb-key.asc" 2>/dev/null | awk -F: '/^fpr:/{print $10; exit}')" = "$XTRADEB_FPR" ] \
           && [ "$(gpg --batch --with-colons --show-keys "$OUT_DIR/.xtradeb-key.asc" 2>/dev/null | grep -c '^pub:')" = "1" ] \
           && gpg --batch --yes --dearmor -o "$OUT_DIR/.xtradeb-keyring.gpg" "$OUT_DIR/.xtradeb-key.asc" 2>/dev/null; then
            guest_codename="$(grep '^VERSION_CODENAME=' "$ROOTFS/etc/os-release" 2>/dev/null | cut -d= -f2 | tr -d '"')"
            guest_codename="${guest_codename:-resolute}"
            $SUDO install -m 0644 "$OUT_DIR/.xtradeb-keyring.gpg" "$ROOTFS/etc/apt/keyrings/xtradeb-apps.gpg"
            printf '%s\n' "deb [arch=arm64 signed-by=/etc/apt/keyrings/xtradeb-apps.gpg] https://ppa.launchpadcontent.net/xtradeb/apps/ubuntu $guest_codename main" \
                | $SUDO tee "$ROOTFS/etc/apt/sources.list.d/xtradeb-apps.list" >/dev/null
            echo "INFO: pre-staged xtradeb/apps keyring/source ($guest_codename)"
        else
            echo "WARN: host-side xtradeb key pre-stage failed; setup will retry in-guest" >&2
        fi
        rm -f "$OUT_DIR/.xtradeb-key.asc" "$OUT_DIR/.xtradeb-keyring.gpg"
    fi
fi

# --- 3. Run the distro setup inside the rootfs --------------------------
mount_bind /proc "$ROOTFS/proc"
mount_bind /dev "$ROOTFS/dev"
mount_bind /dev/pts "$ROOTFS/dev/pts"
if ! mount_bind /sys "$ROOTFS/sys"; then
    echo "WARN: could not bind /sys; continuing without it" >&2
    MOUNTED=("${MOUNTED[@]:0:$((${#MOUNTED[@]} - 1))}")
fi

GUEST_PATH="/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin"
echo "INFO: running setup_${DISTRO}.sh inside $ROOTFS (log: $OUT_DIR/setup-${DISTRO}.log)"
$SUDO chroot "$ROOTFS" /usr/bin/env -i \
    HOME=/root USER=root LOGNAME=root PATH="$GUEST_PATH" DEBIAN_FRONTEND=noninteractive \
    /bin/bash "/tmp/setup_${DISTRO}.sh" 2>&1 | tee "$OUT_DIR/setup-${DISTRO}.log"

# --- 4. CI repair pass for qemu/guest-environment flakes -----------------
# Two guest-only failure modes were observed in the Ubuntu build (the
# same flows pass under Kali and on device):
#  * tar in the Ubuntu 26.04 guest dies with ENOSYS ("Cannot mkdir") —
#    its glibc uses newer syscalls (mkdirat2) that the runner's
#    qemu-user does not emulate, so the Mesa overlay never lands.
#    Repair by extracting the pinned tarball host-side (native tar).
#  * Guest DNS collapses late in long qemu apt runs, so the in-setup
#    Firefox install can fail even with a healthy Mozilla source.
#    Repair with a fresh public-resolver resolv.conf + retried install.
# Verification below still gates the final image either way.
echo "INFO: CI repair pass (host-side Mesa overlay, Firefox retry)..."
SETUP_FILE="$REPO_ROOT/app/src/main/assets/setup_${DISTRO}.sh"
MESA_URL_PIN="$(grep -oE 'https://[^" ]*mesa-for-android-container[^" ]*\.tar\.gz' "$SETUP_FILE" | head -1)"
MESA_SHA_PIN="$(grep -oE '(GPU_SHA|MESA_SHA)="[a-f0-9]{64}"' "$SETUP_FILE" | head -1 | cut -d'"' -f2)"
if [ -n "$MESA_URL_PIN" ] && [ -n "$MESA_SHA_PIN" ]; then
    curl -fsSL --retry 3 --retry-delay 5 -o "$OUT_DIR/.mesa-pinned.tar.gz" "$MESA_URL_PIN"
    echo "$MESA_SHA_PIN  $OUT_DIR/.mesa-pinned.tar.gz" | sha256sum -c - >/dev/null
    $SUDO tar -xzf "$OUT_DIR/.mesa-pinned.tar.gz" -C "$ROOTFS"
    $SUDO mkdir -p "$ROOTFS/usr/local/lib/winland"
    printf '%s\n' "$MESA_SHA_PIN" | $SUDO tee "$ROOTFS/usr/local/lib/winland/mesa-gpu.sha" >/dev/null
    rm -f "$OUT_DIR/.mesa-pinned.tar.gz"
    echo "INFO: Mesa overlay repaired host-side"
else
    echo "WARN: could not parse pinned Mesa URL/SHA from setup script; skipping repair" >&2
fi
# rm first: a guest package may have replaced resolv.conf with an
# absolute symlink into the guest /run, which tee would follow to a
# nonexistent host path.
$SUDO rm -f "$ROOTFS/etc/resolv.conf"
printf 'nameserver 1.1.1.1\nnameserver 8.8.8.8\nnameserver 9.9.9.9\n' | $SUDO tee "$ROOTFS/etc/resolv.conf" >/dev/null
guest_bash() {
    $SUDO chroot "$ROOTFS" /usr/bin/env -i HOME=/root PATH="$GUEST_PATH" DEBIAN_FRONTEND=noninteractive /bin/bash -c "$1"
}
guest_bash 'command -v firefox >/dev/null 2>&1' || {
    echo "INFO: Firefox missing after setup; retrying install (public DNS)..."
    for attempt in 1 2 3; do
        if guest_bash 'apt-get update && apt-get install -y firefox'; then
            echo "INFO: Firefox repaired on attempt $attempt"
            break
        fi
        echo "WARN: Firefox repair attempt $attempt failed; retrying in 10s" >&2
        sleep 10
    done
}
guest_bash 'dpkg --configure -a >/dev/null 2>&1; ldconfig || true' || true

# --- 5. Verify the baked image ------------------------------------------
$SUDO tee "$ROOTFS/root/winland-verify.sh" >/dev/null <<'VERIFY_EOF'
#!/bin/bash
DISTRO="$1"
fail=0
ok()   { echo "VERIFY OK:   $1"; }
bad()  { echo "VERIFY FAIL: $1"; fail=1; }
chk()  { if eval "$2"; then ok "$1"; else bad "$1"; fi; }

chk "kwin_wayland executable"        "[ -x /usr/bin/kwin_wayland ]"
chk "startplasma-wayland executable" "[ -x /usr/bin/startplasma-wayland ]"
chk "KGSL dri driver non-empty"      "[ -s /usr/lib/aarch64-linux-gnu/dri/kgsl_dri.so ]"
chk "gallium core non-empty"         "find /usr/lib/aarch64-linux-gnu -maxdepth 1 -name 'libgallium-27.0.0-portal*.so' -size +0c -print -quit | grep -q ."
chk "mesa stamp present"             "[ -s /usr/local/lib/winland/mesa-gpu.sha ]"
chk "portal complete marker"         "[ -s /.portal-runtime-complete ]"
chk "portal version marker"          "[ -s /etc/portal-runtime-version ]"
chk "winland user is uid 1000"       "[ \"$(id -u winland 2>/dev/null)\" = 1000 ]"
chk "firefox installed"              "[ -x /usr/bin/firefox ]"
chk "no chromium binary baked"       "[ ! -e /usr/bin/chromium ]"
chk "no chromium .desktop baked"     "[ ! -e /usr/share/applications/chromium.desktop ]"
chk "chromium wrapper baked"         "[ -x /usr/local/bin/chromium ]"
chk "chromium wayland-ime drop-in"   "[ -f /etc/chromium.d/90-winland-wayland-ime ]"
if [ "$DISTRO" = ubuntu ]; then
    chk "anland daemon built"        "[ -x /usr/local/bin/anland ]"
    chk "xtradeb source baked"       "[ -f /etc/apt/sources.list.d/xtradeb-apps.list ]"
    chk "xtradeb keyring baked"      "[ -s /etc/apt/keyrings/xtradeb-apps.gpg ]"
    chk "mozilla source baked"       "[ -f /etc/apt/sources.list.d/mozilla.list ]"
    chk "mozilla keyring baked"      "[ -s /etc/apt/keyrings/packages.mozilla.org.gpg ]"
    chk "mozilla pin 1001"           "[ -f /etc/apt/preferences.d/mozilla ] && grep -q 'Pin-Priority: 1001' /etc/apt/preferences.d/mozilla"
fi
if [ "$DISTRO" = kali ]; then
    chk "libkwin present"            "[ -e /usr/lib/aarch64-linux-gnu/libkwin.so.6 ]"
    chk "kwin-common installed"      "dpkg -s kwin-common >/dev/null 2>&1"
    chk "mozilla source baked"       "[ -f /etc/apt/sources.list.d/mozilla.list ]"
    chk "mozilla pin 1001 file"      "[ -f /etc/apt/preferences.d/mozilla ] && grep -q 'Pin-Priority: 1001' /etc/apt/preferences.d/mozilla"
fi
chk "dpkg audit clean"               "[ -z \"$(dpkg --audit 2>/dev/null)\" ]"
chk "apt-get check clean"            "apt-get check >/dev/null 2>&1"
if apt-cache policy firefox 2>/dev/null | grep -Eq '(^|[^0-9])1001([^0-9]|$)'; then
    ok "firefox candidate pinned at 1001"
else
    bad "firefox candidate pinned at 1001"
fi
# The baked apt sources (Mozilla pin, optional xtradeb) must not break a
# later user update: a full update has to succeed with no fetch/key errors.
# One retry: transient resolver failures (observed under qemu) must not
# seal-fail an image whose sources are actually fine; persistent errors
# from the baked browser sources fail both attempts.
apt_ok=0
for attempt in 1 2; do
    if apt-get update >/tmp/winland-apt-update.log 2>&1 \
       && ! grep -qiE 'no_pubkey|failed to fetch.*(xtradeb|mozilla|launchpadcontent)' /tmp/winland-apt-update.log; then
        apt_ok=1
        break
    fi
    sleep 5
done
if [ "$apt_ok" -eq 1 ]; then
    ok "apt-get update clean with baked sources"
else
    bad "apt-get update clean with baked sources"
    tail -20 /tmp/winland-apt-update.log || true
fi
if firefox --version >/dev/null 2>&1; then ok "firefox --version runs"; else bad "firefox --version runs"; fi
# The baked Chromium wrapper must stay inert (clean 127) while the package
# is absent, and pick the binary up automatically once installed.
guard_out="$(chromium 2>&1)"; guard_rc=$?
if [ "$guard_rc" -eq 127 ] && printf '%s' "$guard_out" | grep -q 'chromium is not installed'; then ok "chromium wrapper guard exits 127 without package"; else bad "chromium wrapper guard exits 127 without package"; fi
exit "$fail"
VERIFY_EOF

echo "INFO: verifying baked image..."
$SUDO chroot "$ROOTFS" /bin/bash /root/winland-verify.sh "$DISTRO"

# --- 6. Slim + seal ------------------------------------------------------
$SUDO tee "$ROOTFS/root/winland-seal.sh" >/dev/null <<'SEAL_EOF'
#!/bin/bash
set -e
export DEBIAN_FRONTEND=noninteractive
# The compiler was only needed to build the Anland daemon during setup;
# drop it from the shipped image (the built binary stays).
if [ "$1" = ubuntu ] && [ -x /usr/local/bin/anland ] && dpkg -s build-essential >/dev/null 2>&1; then
    apt-get purge -y build-essential || true
fi
apt-get autoremove -y --purge || true
dpkg --configure -a || true
apt-get clean || true
rm -rf /var/lib/apt/lists/* /var/cache/apt/archives/*.deb /var/cache/man/* 2>/dev/null || true
find /var/log -mindepth 1 -delete 2>/dev/null || true
find /tmp -mindepth 1 -delete 2>/dev/null || true
chmod 1777 /tmp || true
# Docs/man pages are dead weight on a phone image; changelog.gz etc. go,
# copyright files stay (license notices must ship with the packages).
find /usr/share/doc -type f ! -name copyright -delete 2>/dev/null || true
find /usr/share/doc -mindepth 1 -type d -empty -delete 2>/dev/null || true
find /usr/share/man -type f -delete 2>/dev/null || true
ldconfig || true
SEAL_EOF

echo "INFO: slimming and sealing image..."
$SUDO chroot "$ROOTFS" /bin/bash /root/winland-seal.sh "$DISTRO"
$SUDO rm -f "$ROOTFS/root/winland-verify.sh" "$ROOTFS/root/winland-seal.sh"

# --- 7. Manifest inside the image ---------------------------------------
PORTAL_VERSION="$(cat "$ROOTFS/etc/portal-runtime-version" 2>/dev/null || echo unknown)"
MESA_SHA="$(cat "$ROOTFS/usr/local/lib/winland/mesa-gpu.sha" 2>/dev/null || echo unknown)"
FIREFOX_VERSION="$($SUDO chroot "$ROOTFS" dpkg-query -W -f='${Version}' firefox 2>/dev/null || echo unknown)"
BUILT_AT="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
$SUDO tee "$ROOTFS/etc/winland-image.json" >/dev/null <<JSON_EOF
{
  "distro": "$DISTRO",
  "imageVersion": "$IMAGE_VERSION",
  "portalVersion": "$PORTAL_VERSION",
  "browser": "firefox-only",
  "firefoxVersion": "$FIREFOX_VERSION",
  "mesaSha256": "$MESA_SHA",
  "baseRootfsSha256": "$BASE_SHA256",
  "builtAtUtc": "$BUILT_AT"
}
JSON_EOF

cleanup_mounts
$SUDO rm -f "$ROOTFS/usr/bin/qemu-aarch64-static"

# --- 8. Pack deterministic .tar.zst + checksums + external manifest -----
echo "INFO: packing $ASSET_NAME (this takes a while)..."
$SUDO tar --sort=name --numeric-owner --owner=0 --group=0 \
    --exclude='./proc/*' --exclude='./sys/*' --exclude='./dev/*' \
    --exclude='./run/*' --exclude='./tmp/*' \
    -cf - -C "$ROOTFS" . | zstd -19 -T0 -q -o "$OUT_DIR/$ASSET_NAME"

ASSET_SIZE="$(stat -c%s "$OUT_DIR/$ASSET_NAME")"
ASSET_SHA256="$(sha256sum "$OUT_DIR/$ASSET_NAME" | awk '{print $1}')"
echo "INFO: $ASSET_NAME is $ASSET_SIZE bytes (sha256 $ASSET_SHA256)"
if [ "$ASSET_SIZE" -gt "$SIZE_LIMIT" ]; then
    echo "ERROR: image exceeds the safe GitHub asset size ($SIZE_LIMIT bytes); slim further before publishing" >&2
    exit 1
fi
( cd "$OUT_DIR" && sha256sum "$ASSET_NAME" > SHA256SUMS )
cat > "$OUT_DIR/winland-${DISTRO}-${IMAGE_VERSION}-image.json" <<JSON_EOF
{
  "distro": "$DISTRO",
  "imageVersion": "$IMAGE_VERSION",
  "portalVersion": "$PORTAL_VERSION",
  "browser": "firefox-only",
  "firefoxVersion": "$FIREFOX_VERSION",
  "mesaSha256": "$MESA_SHA",
  "baseRootfsSha256": "$BASE_SHA256",
  "builtAtUtc": "$BUILT_AT",
  "asset": "$ASSET_NAME",
  "sizeBytes": $ASSET_SIZE,
  "sha256": "$ASSET_SHA256"
}
JSON_EOF

echo "IMAGE_ASSET=$ASSET_NAME"
echo "IMAGE_SHA256=$ASSET_SHA256"
echo "IMAGE_SIZE=$ASSET_SIZE"
if [ -n "${GITHUB_OUTPUT:-}" ]; then
    {
        echo "asset=$ASSET_NAME"
        echo "sha256=$ASSET_SHA256"
        echo "size=$ASSET_SIZE"
    } >> "$GITHUB_OUTPUT"
fi
echo "INFO: done -> $OUT_DIR/$ASSET_NAME"
