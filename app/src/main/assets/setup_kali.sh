#!/bin/bash
# Winland environment: installs KDE Plasma on Kali for the Anland session
# (same Portal/engine session stack as Ubuntu; no XFCE/LabWC fallback).
#
# Rewritten as a differential updater (backups/setup_kali.sh.2.9.19.bak is
# the pre-rewrite original). Contract with the app, unchanged:
#   * staged input: /tmp/anland-mesa.tar.gz may be pre-placed by the app;
#     a SHA mismatch discards it for the pinned download.
#   * seals /etc/portal-runtime-version + /.portal-runtime-complete.
# Behaviour:
#   * Fresh rootfs (no desktop yet): full provisioning (packages, Plasma,
#     Firefox, VA/Flatpak GL, user), then the component updates below.
#   * Already-provisioned rootfs (app Update after an APK release): ONLY
#     the per-component checks run — Mesa, KWin, Xwayland. Each compares
#     its guest stamp (trimmed) against the pinned value below: match ->
#     skip; differ -> download/upgrade, verify where pinned, install,
#     atomically restamp. A verification failure deletes the temp file,
#     keeps the installed component, warns, and does not restamp.
#   * KWin is then verified (repair pass on a missing KWin, as before);
#     exit is non-zero only when no working KWin exists at seal time.

export PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
export DEBIAN_FRONTEND=noninteractive
export TMPDIR=/tmp
export TEMP=/tmp
export TMP=/tmp

# --- shared helpers -------------------------------------------------------
WINLAND_LIB=/usr/local/lib/winland
UPDATE_FAILURES=0

stamp_read() {
    # Trim ALL whitespace/newlines: stamps written by older setups may
    # carry a trailing newline or spaces.
    tr -d '[:space:]' < "$1" 2>/dev/null || true
}

stamp_write() {
    # Atomic: temp file in the same directory, then mv. Called only after
    # the component verified + installed successfully.
    mkdir -p "$(dirname "$1")" 2>/dev/null || true
    printf '%s\n' "$2" > "$1.tmp.$$" 2>/dev/null && mv "$1.tmp.$$" "$1" 2>/dev/null || true
}

# Pinned component artifacts (single source; bump all together per release).
MESA_URL="https://github.com/eirkkk/Winalnd/releases/download/mesa-27.0.0-devel-portal-20261231/mesa-for-android-container_27.0.0-20261231_debian_trixie_arm64.tar.gz"
MESA_SHA="ccb146e5b4c7defab9ae44e9610651e161484faf2e32ae3b4995ec76f0d35472"
MESA_TAR="/tmp/anland-mesa.tar.gz"
MESA_STAMP=$WINLAND_LIB/mesa-gpu.sha
KWIN_ZIP_URL="https://github.com/eirkkk/Winalnd/releases/download/kali-anland-6.7.4-winland1/kali_kwin_anland-6.7.4-96kali3.zip"
KWIN_ZIP_SHA="f66ccf0e427218d7f2b06a00cb18c9056486121d57bd1c0a7d29697dfa50ee1e"
KWIN_STAMP=$WINLAND_LIB/kwin-anland.sha
XWAYLAND_STAMP=$WINLAND_LIB/xwayland.sha

mkdir -p /tmp /var/tmp /run
chmod 1777 /tmp /var/tmp || true

# proot has no real udev daemon: "udevadm trigger" walks the whole host
# /sys through ptrace (~10s per call), and some postinsts (e.g.
# libfprint-2-2, ~400 trigger calls) effectively hang Setup forever.
# Stub "udevadm trigger" to a no-op (other subcommands delegate to
# the real binary). dpkg maintainer scripts run with a PATH that
# excludes /usr/local/bin, so the stub must also live at
# /usr/bin/udevadm itself - and be (re)applied AFTER the udev
# package is installed, or apt's unpack would overwrite it with
# the real binary again. install_udev_stub is idempotent.
install_udev_stub() {
    mkdir -p /usr/local/bin
    if [ -x /usr/bin/udevadm ] && [ ! -x /usr/bin/udevadm.real-winland ]; then
        if [ "$(head -c 4 /usr/bin/udevadm 2>/dev/null | od -An -tx1 | tr -d ' \n')" = "7f454c46" ]; then
            mv /usr/bin/udevadm /usr/bin/udevadm.real-winland 2>/dev/null || true
        fi
    fi
    cat > /usr/local/bin/udevadm <<'UDEVSTUB'
#!/bin/sh
if [ "$1" = "trigger" ]; then exit 0; fi
if [ -x /usr/bin/udevadm.real-winland ]; then exec /usr/bin/udevadm.real-winland "$@"; fi
if [ -x /usr/bin/udevadm ] && [ "$0" != "/usr/bin/udevadm" ]; then exec /usr/bin/udevadm "$@"; fi
exit 0
UDEVSTUB
    chmod 755 /usr/local/bin/udevadm
    cp /usr/local/bin/udevadm /usr/bin/udevadm 2>/dev/null || true
    chmod 755 /usr/bin/udevadm 2>/dev/null || true
}
install_udev_stub

if ! command -v apt-get >/dev/null 2>&1; then
    echo "ERROR: apt-get not found in rootfs. Extraction appears incomplete/corrupted."
    exit 1
fi

if command -v dpkg-divert >/dev/null 2>&1; then
    dpkg-divert --remove /lib32 2>/dev/null || true
    dpkg-divert --remove /.lib32.usr-is-merged 2>/dev/null || true
fi

install_with_retry() {
    if ! apt-get -yq -o Dpkg::Options::="--force-confdef" -o Dpkg::Options::="--force-confold" install "$@"; then
        echo "WARN: apt install failed, attempting recovery..."
        dpkg --configure -a || true
        apt-get -yq -f install || true
        apt-get -yq -o Dpkg::Options::="--force-confdef" -o Dpkg::Options::="--force-confold" install "$@"
    fi
}

echo "INFO: Setting up Kali desktop"

# Kali rolling alone provides everything this setup needs (KDE Plasma,
# Anland .deb dependencies). The previously added Debian sid source is
# removed: its indexes failed to fetch (SSL verification) and the sid pin
# then made sid-only packages (e.g. fonts-kacst) look required but
# unavailable, aborting the whole install.
rm -f /etc/apt/sources.list.d/debian-sid.list /etc/apt/preferences.d/debian-pin
mkdir -p /etc/apt/sources.list.d /etc/apt/preferences.d

apt-get -yq update || true

# Re-running Setup is also how new packages reach an existing rootfs, so
# it must not reinstall the whole desktop every time.
# DESKTOP_READY=1 => only the differential component updates below run.
DESKTOP_READY=0
if [ -x /usr/bin/startplasma-wayland ] && [ -x /usr/bin/kwin_wayland ]; then
    DESKTOP_READY=1
    echo "INFO: KDE Plasma already provisioned; incremental setup only"
fi

install_mesa_deps() {
    # libgallium-27.0.0-portal20261231.so links libLLVM.so.19.1 and libsensors.so.5.
    # Kali rolling dropped the libllvm19 and libxml2 package names (only
    # LLVM 22 / libxml2t64 remain), and one unavailable name poisons the
    # whole apt transaction — so install the Kali-native deps first, then
    # the two Debian trixie runtime debs those sonames come from, pinned
    # by SHA-256 (libllvm19 needs libxml2.so.2; Kali only ships .so.16).
    apt-get -yq install libllvm21 libsensors5 libzstd1 libexpat1 libdrm2 \
        libxcb1 libxcb-randr0 libxcb-dri3-0 libxcb-present0 libxcb-xfixes0 \
        libgbm1 libegl1 libgl1 libglx-mesa0 libvulkan1 || \
    apt-get -yq install libsensors5 libzstd1 libexpat1 libdrm2 \
        libxcb1 libxcb-randr0 libxcb-dri3-0 libxcb-present0 libxcb-xfixes0 \
        libgbm1 libegl1 libgl1 libglx-mesa0 libvulkan1 || true
    local llvm_deb=/tmp/libllvm19_19.1.7-3+b1_arm64.deb
    local xml_deb=/tmp/libxml2_2.12.7+dfsg+really2.9.14-2.1+deb13u3_arm64.deb
    if [ ! -s "$llvm_deb" ]; then
        curl -fsSL --retry 3 --retry-delay 5 -o "$llvm_deb" \
            "http://deb.debian.org/debian/pool/main/l/llvm-toolchain-19/libllvm19_19.1.7-3+b1_arm64.deb" || return 0
    fi
    if [ ! -s "$xml_deb" ]; then
        curl -fsSL --retry 3 --retry-delay 5 -o "$xml_deb" \
            "http://deb.debian.org/debian/pool/main/libx/libxml2/libxml2_2.12.7+dfsg+really2.9.14-2.1+deb13u3_arm64.deb" || return 0
    fi
    echo "8a48e1a49f7fcc3be74e697767d72902f4b03041401d1529bcfad1849df39148  $llvm_deb" | sha256sum -c - >/dev/null 2>&1 \
        || { echo "WARN: libllvm19 SHA-256 mismatch; skipping trixie runtime libs"; return 0; }
    echo "a66b9c960acef8ed9653223cbd00b155a92ebb758ea13a788c41609246c23bc7  $xml_deb" | sha256sum -c - >/dev/null 2>&1 \
        || { echo "WARN: libxml2 SHA-256 mismatch; skipping trixie runtime libs"; return 0; }
    dpkg -i "$xml_deb" "$llvm_deb" >/dev/null 2>&1 || true
    apt-get -yq -f install || true
}

update_mesa() {
    echo "INFO: Installing Mesa 27.0 KGSL (Portal pinned build)"
    # Require non-empty core libs (a 0-byte file means a broken/partial extract).
    if [ -s /usr/lib/aarch64-linux-gnu/dri/kgsl_dri.so ] && \
       [ -s /usr/lib/aarch64-linux-gnu/libgallium-27.0.0-portal20261231.so ] && \
       [ -s /usr/lib/aarch64-linux-gnu/libEGL_mesa.so.0.0.0 ] && \
       [ -s /usr/lib/aarch64-linux-gnu/libgbm.so.1.0.0 ] && \
       [ -s /usr/lib/aarch64-linux-gnu/libvulkan_freedreno.so ] && \
       [ "$(stamp_read "$MESA_STAMP")" = "$MESA_SHA" ]; then
        echo "INFO: Mesa 27.0 already present (pinned build)"
        return 0
    fi
    if [ -s "$MESA_TAR" ] && ! echo "$MESA_SHA  $MESA_TAR" | sha256sum -c - >/dev/null 2>&1; then
        # Staged tarball is not the pinned build: discard it and let
        # the download below fetch the pinned one instead of giving up.
        echo "WARN: bundled Mesa tarball SHA-256 mismatch; discarding it and downloading the pinned build"
        rm -f "$MESA_TAR"
    fi
    if [ ! -s "$MESA_TAR" ]; then
        if command -v curl >/dev/null 2>&1; then
            curl -fsSL --retry 3 --retry-delay 5 "$MESA_URL" -o "$MESA_TAR" || echo "WARN: Mesa download failed"
        elif command -v wget >/dev/null 2>&1; then
            wget -q "$MESA_URL" -O "$MESA_TAR" || echo "WARN: Mesa download failed"
        fi
    fi
    if [ ! -s "$MESA_TAR" ]; then
        echo "WARN: Mesa 27.0 unavailable; continuing on software rendering"
        return 0
    fi
    if ! echo "$MESA_SHA  $MESA_TAR" | sha256sum -c - >/dev/null 2>&1; then
        echo "WARN: Mesa tarball SHA-256 mismatch; refusing to overlay"
        rm -f "$MESA_TAR"
        return 0
    fi
    # GNU tar only: setup always runs under proot (which translates
    # openat2), and python tarfile left the 28MB gallium core as a
    # 0-byte file in setup context.
    extracted=0
    tar -xzf "$MESA_TAR" -C / && extracted=1
    if [ "$extracted" != 1 ]; then
        # One retry: tar under proot/qemu occasionally aborts mid-extract
        # leaving a partial tree; a rerun overwrites cleanly.
        echo "WARN: Mesa extract failed; retrying once..."
        if tar -xzf "$MESA_TAR" -C /; then extracted=1; fi
    fi
    if [ "$extracted" != 1 ]; then
        echo "WARN: Mesa extract failed"
        return 0
    fi
    rm -f "$MESA_TAR"
    ldconfig || true
    mkdir -p /usr/local/lib/winland
    stamp_write "$MESA_STAMP" "$MESA_SHA"
    echo "INFO: Mesa 27.0 KGSL installed"
    if [ "$(stamp_read "$MESA_STAMP")" = "$MESA_SHA" ] && \
       [ -s /usr/lib/aarch64-linux-gnu/libgallium-27.0.0-portal20261231.so ]; then
        return 0
    fi
    echo "WARN: Mesa component not at pinned build (keeping whatever is installed)"
    UPDATE_FAILURES=$((UPDATE_FAILURES + 1))
    return 1
}

install_va_layer() {
    # termux-va: VA-API bridge to MediaCodec (H.264/HEVC/AV1).
    VA_URL="https://github.com/eirkkk/Winalnd/releases/download/va-layer-r1-winland1/termuxva_drv_video.so"
    VA_SHA="99772d5562e3341b18ec6715f3b84a17e5534c142eabbe31e95872e547263eb1"
    VA_DIR=/usr/local/lib/winland-va
    mkdir -p "$VA_DIR"
    [ -s "$VA_DIR/termuxva_drv_video.so" ] && return 0
    if command -v curl >/dev/null 2>&1; then
        curl -fsSL "$VA_URL" -o "$VA_DIR/termuxva_drv_video.so" || true
    elif command -v wget >/dev/null 2>&1; then
        wget -q "$VA_URL" -O "$VA_DIR/termuxva_drv_video.so" || true
    fi
    if [ -s "$VA_DIR/termuxva_drv_video.so" ] && \
       ! echo "$VA_SHA  $VA_DIR/termuxva_drv_video.so" | sha256sum -c - >/dev/null 2>&1; then
        echo "WARN: VA layer SHA-256 mismatch; removing"
        rm -f "$VA_DIR/termuxva_drv_video.so"
    fi
}

install_flatpak_gl() {
    # Flatpak GL extensions for org.freedesktop.Platform (24.08/25.08/26.08).
    command -v flatpak >/dev/null 2>&1 || return 0
    [ -e /dev/kgsl-3d0 ] || return 0
    BASE="https://github.com/eirkkk/Winalnd/releases/download/mesa-27.0.0-devel-portal-20261231"
    for branch in 24.08 25.08 26.08; do
        case "$branch" in
            24.08) sha=c1399ae6e76763229ad74802f6eaad172c715c97cb4857ac69f08e75d0416b87 ;;
            25.08) sha=06be1389ecacdc12ba612ce5b4e90eacf0205d8f97290aafca072d9fc1f9c9c2 ;;
            26.08) sha=56f37dbdbcfb1b2f7f0b0b361e1ccdbe4fd9809a2a04ffebe6761f4e7860dd68 ;;
        esac
        bundle=/tmp/gl-portal-$branch.flatpak
        if command -v curl >/dev/null 2>&1; then
            curl -fsSL "$BASE/org.freedesktop.Platform.GL.portal-$branch-aarch64.flatpak" -o "$bundle" || continue
        else
            wget -q "$BASE/org.freedesktop.Platform.GL.portal-$branch-aarch64.flatpak" -O "$bundle" || continue
        fi
        echo "$sha  $bundle" | sha256sum -c - >/dev/null 2>&1 || { rm -f "$bundle"; continue; }
        flatpak install --system -y --noninteractive --reinstall --bundle "$bundle" || true
        rm -f "$bundle"
    done
    flatpak override --system --env=FLATPAK_GL_DRIVERS=portal:default:host || true
}

install_kali_plasma() {
    echo "INFO: Installing KDE Plasma (Kali native) for the Anland session..."
    # Remove any leftover trixie pinning from earlier setups.
    rm -f /etc/apt/preferences.d/debian-trixie-qt-kde \
          /etc/apt/sources.list.d/debian-trixie.list \
          /etc/apt/preferences.d/hold-anland-package
    mkdir -p /etc/apt/preferences.d
    apt-get -yq update || true
    install_with_retry unzip curl ca-certificates kde-plasma-desktop plasma-workspace || true
}

write_kwin_variant_stock() {
    # The Kali-native libkwin is used directly ("stock" variant): the
    # Portal per-launch overlay lib is a 6.3.6 build and must not shadow it.
    mkdir -p /var/lib/localdesktop
    printf '%s\n' "stock" > /var/lib/localdesktop/kwin-variant
}

write_anland_pin() {
    printf '%s\n' \
        'Package: kwin-common kwin-data kwin-wayland libkwin6' \
        'Pin: release *' \
        'Pin-Priority: -1' \
        > /etc/apt/preferences.d/hold-anland-package
}

verify_and_hold_kwin() {
    if dpkg -s kwin-common >/dev/null 2>&1 && [ -x /usr/bin/kwin_wayland ]; then
        # Hold the Anland KWin packages so later apt transactions cannot
        # silently replace them with Kali's stock build.
        write_anland_pin
        return 0
    fi
    # The desktop batch can be interrupted mid-transaction (hundreds of
    # unpacked packages, no kwin) while this script carries on under
    # || true and would seal an unbootable runtime. Repair once, then
    # verify before sealing: a missing KWin fails provisioning loudly
    # instead of producing a black screen on first boot.
    echo "WARN: KWin missing after first pass; repairing the desktop transaction..."
    dpkg --configure -a || true
    apt-get -yq -f install || true
    install_with_retry kde-plasma-desktop plasma-workspace || true
    if ls /tmp/kali-kwin/*.deb >/dev/null 2>&1; then
        apt-get -yq install --allow-downgrades /tmp/kali-kwin/*.deb || true
    fi
    ldconfig || true
    if dpkg -s kwin-common >/dev/null 2>&1 && dpkg -s plasma-workspace >/dev/null 2>&1 \
        && [ -x /usr/bin/kwin_wayland ] && [ -e /usr/lib/aarch64-linux-gnu/libkwin.so.6 ]; then
        write_anland_pin
        echo "INFO: KWin recovered by repair pass."
    else
        echo "ERROR: KDE Plasma/KWin still missing after repair; refusing to seal an unbootable runtime."
        exit 1
    fi
}

# --- KWin (differential) ---------------------------------------------------
update_kwin() {
    echo "INFO: Checking Anland KWin (pinned winland1, 96kali3)..."
    write_kwin_variant_stock
    if [ "$(stamp_read "$KWIN_STAMP")" = "$KWIN_ZIP_SHA" ] && [ -x /usr/bin/kwin_wayland ]; then
        echo "INFO: Anland KWin already present (pinned build)"
        return 0
    fi
    rm -f /tmp/kali_kwin_anland.zip
    if ! curl -fL --retry 3 --retry-delay 5 -o /tmp/kali_kwin_anland.zip "$KWIN_ZIP_URL"; then
        echo "WARN: Anland KWin download failed; keeping existing install"
        UPDATE_FAILURES=$((UPDATE_FAILURES + 1))
        return 1
    fi
    if ! echo "$KWIN_ZIP_SHA  /tmp/kali_kwin_anland.zip" | sha256sum -c - >/dev/null 2>&1; then
        echo "WARN: Anland KWin zip SHA-256 mismatch; keeping existing install"
        rm -f /tmp/kali_kwin_anland.zip
        UPDATE_FAILURES=$((UPDATE_FAILURES + 1))
        return 1
    fi
    rm -rf /tmp/kali-kwin && mkdir -p /tmp/kali-kwin
    (cd /tmp/kali-kwin && unzip -o /tmp/kali_kwin_anland.zip)
    echo "INFO: Installing Anland KWin (Kali build)..."
    apt-get -yq install --allow-downgrades /tmp/kali-kwin/*.deb \
        || { for _deb in /tmp/kali-kwin/*.deb; do dpkg -i "$_deb" || true; done; apt-get -yq -f install || true; }
    ldconfig || true
    if [ -x /usr/bin/kwin_wayland ]; then
        stamp_write "$KWIN_STAMP" "$KWIN_ZIP_SHA"
        echo "INFO: Anland KWin updated to pinned winland1 build"
        return 0
    fi
    echo "WARN: Anland KWin install incomplete"
    UPDATE_FAILURES=$((UPDATE_FAILURES + 1))
    return 1
}

# --- Xwayland (differential, distro package) -------------------------------
update_xwayland() {
    echo "INFO: Checking Xwayland..."
    local candidate installed
    candidate=$(apt-cache policy xwayland 2>/dev/null | awk '/Candidate:/{print $2; exit}')
    installed=$(dpkg-query -W -f='${Version}' xwayland 2>/dev/null || true)
    if [ -n "$candidate" ] && [ "$candidate" != "(none)" ] \
       && [ "$(stamp_read "$XWAYLAND_STAMP")" = "$candidate" ] && [ "$installed" = "$candidate" ]; then
        echo "INFO: Xwayland already present ($candidate)"
        return 0
    fi
    if ! apt-get -yq install --only-upgrade xwayland; then
        echo "WARN: Xwayland upgrade failed; keeping installed version"
        UPDATE_FAILURES=$((UPDATE_FAILURES + 1))
        return 1
    fi
    installed=$(dpkg-query -W -f='${Version}' xwayland 2>/dev/null || true)
    if [ -n "$installed" ]; then
        stamp_write "$XWAYLAND_STAMP" "$installed"
        echo "INFO: Xwayland at $installed"
        return 0
    fi
    echo "WARN: Xwayland not installed"
    UPDATE_FAILURES=$((UPDATE_FAILURES + 1))
    return 1
}

# --- main flow -------------------------------------------------------------
if [ "$DESKTOP_READY" != "1" ]; then
    # Fresh provisioning basics Mesa/KWin depend on.
# Install udev explicitly first, then re-apply the stub over
# /usr/bin/udevadm: unpacking udev during the big batches below
# would otherwise restore the real binary and libfprint's ~400
# trigger calls would crawl through ptrace again. Once udev is
# installed at this version, later apt runs will not overwrite it.
apt-get -yq install udev || true
# Python/GStreamer bindings for the Winland camera app (GstApp typelib
# for appsink pull_sample); idempotent no-op once installed.
apt-get -yq install gir1.2-gst-plugins-base-1.0 || true
install_udev_stub
install_with_retry \
    sudo wget libwayland-client0 xwayland dbus-x11 \
    pulseaudio pulseaudio-utils wlr-randr \
    fonts-noto-core locales \
    xsel wl-clipboard flatpak unzip curl ca-certificates
    install_mesa_deps
    install_kali_plasma
fi

# Differential component updates (both fresh and already-provisioned runs;
# each is a stamp-checked no-op when already at the pinned build).
update_mesa || true
update_kwin || true
update_xwayland || true
verify_and_hold_kwin

if [ "$DESKTOP_READY" != "1" ]; then
    install_va_layer
    install_flatpak_gl
echo "INFO: Generating Arabic locale..."
locale-gen ar_SA.UTF-8 || true
grep -q '^LANG=ar_SA.UTF-8' /etc/default/locale 2>/dev/null || echo 'LANG=ar_SA.UTF-8' >> /etc/default/locale 2>/dev/null || true

echo "INFO: Installing Firefox from Mozilla official repo"
install -d /etc/apt/keyrings
wget -q https://packages.mozilla.org/apt/repo-signing-key.gpg -O- | gpg --dearmor > /etc/apt/keyrings/packages.mozilla.org.gpg
echo "deb [signed-by=/etc/apt/keyrings/packages.mozilla.org.gpg] https://packages.mozilla.org/apt mozilla main" | tee /etc/apt/sources.list.d/mozilla.list > /dev/null
cat > /etc/apt/preferences.d/mozilla <<'EOF'
Package: firefox*
Pin: origin packages.mozilla.org
Pin-Priority: 1001
EOF
apt-get -yq update || true
install_with_retry firefox || true

echo "INFO: Installing multimedia codecs for browser video (YouTube)..."
install_with_retry ffmpeg || true
extra_pkg=$(apt-cache search '^libavcodec-extra[0-9]+$' 2>/dev/null | awk '{print $1}' | sort -V | tail -1)
if [ -n "$extra_pkg" ]; then
    echo "INFO: Installing $extra_pkg ..."
    install_with_retry "$extra_pkg" || true
fi
ensure_desktop_user() {
    echo "INFO: Ensuring desktop account 'winland' with working sudo..."
    if ! getent passwd winland >/dev/null 2>&1; then
        useradd -m -u 1000 -s /bin/bash winland || useradd -m -s /bin/bash winland || true
    fi
    for g in sudo video render audio input plugdev netdev; do
        getent group "$g" >/dev/null 2>&1 && usermod -aG "$g" winland >/dev/null 2>&1 || true
    done
    echo 'winland:winland' | chpasswd || true
    mkdir -p /etc/sudoers.d
    printf '%s\n' 'winland ALL=(ALL:ALL) NOPASSWD: ALL' > /etc/sudoers.d/90-winland
    chmod 0440 /etc/sudoers.d/90-winland
    chmod 4755 /usr/bin/sudo 2>/dev/null || true
    if [ ! -f /etc/sudo.conf ] && [ -f /etc/sudoers ]; then
        printf '%s\n' '# Winland: the sudoers audit plugin cannot initialize under' '# proot/chroot (no audit netlink), so load only the policy and' '# I/O plugins.' 'Plugin sudoers_policy sudoers.so' 'Plugin sudoers_io sudoers.so' > /etc/sudo.conf
        chmod 0644 /etc/sudo.conf 2>/dev/null || true
    fi
    chown 0:0 /etc/sudo.conf /etc/sudoers /etc/sudoers.d 2>/dev/null || true
    chown -R 0:0 /etc/sudoers.d 2>/dev/null || true
    chmod 0440 /etc/sudoers 2>/dev/null || true
    chmod 0550 /etc/sudoers.d 2>/dev/null || true
    sed -i '/sudoers_audit/d' /etc/sudo.conf /etc/sudoers 2>/dev/null || true
    chmod 0644 /etc/profile /etc/bash.bashrc 2>/dev/null || true
    rm -f /etc/profile.d/im-config_wayland.sh 2>/dev/null || true
    mkdir -p /home/winland
    touch /home/winland/.hushlogin 2>/dev/null || true
    [ -e /home/winland/Storage ] || ln -sfn /external_storage /home/winland/Storage 2>/dev/null || true
    # sudo prints "unable to resolve host" when /etc/hosts has no localhost row.
    if ! grep -q '^127\.0\.0\.1[[:space:]]*localhost' /etc/hosts 2>/dev/null; then
        printf '127.0.0.1 localhost\n::1 localhost ip6-localhost ip6-loopback\n' >> /etc/hosts
    fi
    _hn=$(hostname 2>/dev/null || true)
    if [ -n "$_hn" ] && ! grep -qw "$_hn" /etc/hosts 2>/dev/null; then
        printf '127.0.1.1 %s\n' "$_hn" >> /etc/hosts
    fi
}

ensure_desktop_user

# Portal's engine expects a uid-1000 `desktop` account (its login
# preparation validates exactly that identity). Kali's setup created
# `winland` as uid 1000, so register the `desktop` alias on the same
# identity (same shape the Ubuntu launch path applies at runtime).
if [ "$(id -u winland 2>/dev/null)" = "1000" ] && ! grep -q '^desktop:' /etc/passwd; then
    printf 'desktop:x:1000:1000:desktop:/home/desktop:/bin/bash\n' >> /etc/passwd
    printf 'desktop:x:1000:\n' >> /etc/group
    mkdir -p /home/desktop
    chown 1000:1000 /home/desktop 2>/dev/null || true
    chmod 0755 /home/desktop || true
fi
# Winland: Dragon Player cannot play on the guest Wayland compositor —
# its QtQuick GL context fails on Wayland-EGL (the wl_shm fallback pools
# are then rejected, leaving a black hung window). Route it through
# XWayland. Hardware decode uses FFmpeg VAAPI on the termux-va bridge
# (the daemon runs in ByteBuffer output mode; ImageReader surface
# allocation fails on this KGSL gralloc). /usr/local/bin precedes
# /usr/bin in the session PATH, so the desktop file's `Exec=dragon`
# picks this wrapper up.
if [ -x /usr/bin/dragon ]; then
    cat > /usr/local/bin/dragon <<'EOF'
#!/bin/sh
# Winland Dragon wrapper: XWayland + VAAPI FFmpeg decode (termux-va
# bridge; see setup scripts). Local files are played from a temp copy on the rootfs tmpfs:
# EOS seeks on the FUSE-backed ~/Storage bind fail with EIO in
# QtMultimedia ("Input/output error" banner and a cleared frame).
file=""
count=0
for a in "$@"; do
  case "$a" in
    -*) ;;
    *) count=$((count + 1)); file="$a" ;;
  esac
done
if [ "$count" = "1" ] && [ -f "$file" ]; then
  tmpdir=$(mktemp -d /tmp/dragon-winland.XXXXXX 2>/dev/null) && cp "$file" "$tmpdir/$(basename "$file")" 2>/dev/null
  if [ -n "$tmpdir" ] && [ -f "$tmpdir/$(basename "$file")" ]; then
    env QT_QPA_PLATFORM=${QT_QPA_PLATFORM:-xcb} QT_FFMPEG_DECODING_HW_DEVICE_TYPES=vaapi /usr/bin/dragon "$tmpdir/$(basename "$file")"
    rc=$?
    rm -rf "$tmpdir"
    exit $rc
  fi
fi
exec env QT_QPA_PLATFORM=${QT_QPA_PLATFORM:-xcb} QT_FFMPEG_DECODING_HW_DEVICE_TYPES=vaapi /usr/bin/dragon "$@"
EOF
    chmod 0755 /usr/local/bin/dragon
fi
# --- Chromium wrapper (optional browser, same as Ubuntu) -------------------
# Chromium is not bundled (Firefox above is the shipped browser), but the
# wrapper + wayland-ime drop-in stay baked so a later user
# `apt-get install chromium` works immediately under proot/Wayland.
# Chromium's own sandbox needs user and PID namespaces. The kernel here lacks
# them, and the guest engine emulates them rather than providing them, so
# /proc/self/ns/user is missing and Chromium refuses to start unless
# --no-sandbox is passed. A wrapper in /usr/local/bin (higher PATH priority
# than /usr/bin) adds the flag only when the namespace really is absent, so a
# future image that does provide it keeps the sandbox.
cat > /usr/local/bin/chromium <<'EOF_CHROMIUM'
#!/bin/sh
[ -x /usr/bin/chromium ] || { echo "chromium is not installed" >&2; exit 127; }
# Winland: proot has no user/PID namespaces and no DRM render node, and
# Chromium's ProcessSingleton fails when TMPDIR points at the bind-mounted
# /tmp, so redirect temp files into the guest home.
export TMPDIR=/home/winland
export DISPLAY=:0
# Xwayland writes a fresh MIT cookie file on every boot. The alphabetically
# first match belongs to an old session and the server rejects it with
# "Authorization required" (which also killed ANGLE/GL init), so prefer the
# copy the session publishes, then the newest file.
if [ -f "$HOME/.Xauthority" ]; then
    export XAUTHORITY="$HOME/.Xauthority"
else
    newest=$(ls -t /tmp/winland-runtime/winland/xauth_* 2>/dev/null | head -1)
    [ -n "$newest" ] && export XAUTHORITY="$newest"
fi
# Winland: force X11 (Xwayland). /usr/bin/chromium is replaced per boot by
# the Winland wrapper, which adds --ozone-platform=x11 --disable-gpu-sandbox
# and keeps hardware WebGL on Mesa; only --no-sandbox is mandatory here.
set -- --no-sandbox --disable-dev-shm-usage "$@"
# A ProcessSingleton lock left by a crashed run is unreadable when it is
# owned by another user, and Chromium then refuses to start with
# "Failed to create .../SingletonLock: File exists". Drop it when its pid
# is no longer alive.
profile="${HOME:-/root}/.config/chromium"
if [ -L "$profile/SingletonLock" ]; then
    target=$(readlink "$profile/SingletonLock" 2>/dev/null) || target=
    pid=${target##*-}
    case "$pid" in ""|*[!0-9]*) pid= ;; esac
    if [ -z "$pid" ] || ! kill -0 "$pid" 2>/dev/null; then
        rm -f "$profile/SingletonLock" "$profile/SingletonCookie" "$profile/SingletonSocket" 2>/dev/null
    fi
fi
rm -rf "$profile/SingletonSocket"* 2>/dev/null
exec /usr/bin/chromium "$@"
EOF_CHROMIUM
chmod 0755 /usr/local/bin/chromium

# Debian's chromium launcher sources /etc/chromium.d. On Wayland Chromium
# reports text fields to the input method only with --enable-wayland-ime;
# without it no field ever opens the on-screen keyboard.
mkdir -p /etc/chromium.d
cat > /etc/chromium.d/90-winland-wayland-ime <<'EOF_CHROMIUM_IME'
# Winland: report text fields to the input method (Android keyboard) on Wayland.
export CHROMIUM_FLAGS="$CHROMIUM_FLAGS --enable-wayland-ime --wayland-text-input-version=3 --disable-dev-shm-usage"
EOF_CHROMIUM_IME
chmod 0644 /etc/chromium.d/90-winland-wayland-ime
    DESKTOP_READY=1
fi

# Portal's Rust engine only promotes a rootfs it can prove is an installed
# runtime. The bare Kali tarball does not carry these markers, so write
# them after all packages succeed (same shape as setup_ubuntu.sh).
PORTAL_VERSION="kali-arm64-$(date +%Y.%m.%d)"
PORTAL_DIGEST=$(sha256sum /etc/os-release | awk '{print $1}')
mkdir -p /etc
printf '%s\n' "$PORTAL_VERSION" > /etc/portal-runtime-version
printf '%s\n%s\nportal-installation-v1\n' "$PORTAL_VERSION" "$PORTAL_DIGEST" > /.portal-runtime-complete
chmod 0644 /etc/portal-runtime-version /.portal-runtime-complete
echo "INFO: Portal runtime markers written ($PORTAL_VERSION)"

if [ "$UPDATE_FAILURES" != "0" ]; then
    echo "WARN: $UPDATE_FAILURES component update(s) failed verification/download; previous builds kept where present (see above)."
fi
echo "Kali setup finished."
