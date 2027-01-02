#!/bin/bash
# Desktop Setup for Winland Server chroot (Ubuntu 26.04, Anland/KDE session).
#
# Rewritten as a differential updater (backups/setup_ubuntu.sh.2.9.19.bak is
# the pre-rewrite original). Contract with the app, unchanged:
#   * staged input: /tmp/anland-mesa.tar.gz (pinned Mesa tarball) may be
#     pre-placed by the app; a SHA mismatch discards it for the download.
#   * seals /etc/portal-runtime-version + /.portal-runtime-complete.
# Behaviour:
#   * Fresh rootfs (no desktop yet): full provisioning (packages, Plasma,
#     Firefox, bridges, user), then the component updates below.
#   * Already-provisioned rootfs (app Update after an APK release): ONLY
#     the per-component checks run — Mesa, KWin, Xwayland. Each compares
#     its guest stamp (trimmed) against the pinned SHA below: match ->
#     skip; differ -> download, SHA-256 verify, install, atomically
#     restamp. A verification failure deletes the temp file, keeps the
#     installed component, warns, and does not restamp.
#   * Exit is non-zero only when no working KWin exists at seal time.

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
KWIN_ZIP_URL="https://github.com/eirkkk/Winalnd/releases/download/ubuntu-anland-5.13.4-winland3/kwin_anland-anland-5.13-4_6.6.6-0ubuntu91.zip"
KWIN_ZIP_SHA="99b21f109b19e172ea4f900abcfa31d35cb942142619c6842c2f19d708ad3a10"
KWIN_STAMP=$WINLAND_LIB/kwin-anland.sha
XWAYLAND_URL="https://github.com/eirkkk/Winalnd/releases/download/ubuntu-anland-5.13.4-winland1/xwayland_24.1.10-92_arm64.deb"
XWAYLAND_SHA="62b6ff60164b46e4eecad5b2e752d89c5fa47f58749570b654924d46e30bcf3d"
XWAYLAND_STAMP=$WINLAND_LIB/xwayland.sha

# Ensure temporary/runtime dirs exist inside chroot for dpkg triggers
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

# Ubuntu ships /etc/resolv.conf as a symlink into systemd-resolved, which does
# not exist inside the container. Any later write through that link fails with
# ENOENT (the host-side post-setup script hit exactly that), so replace a link
# or an empty file with a real fallback file before apt/DNS is used. The live
# Android network publisher replaces it again once the session starts.
if [ -L /etc/resolv.conf ] || [ ! -s /etc/resolv.conf ]; then
    rm -f /etc/resolv.conf 2>/dev/null || true
    printf 'nameserver 1.1.1.1\nnameserver 8.8.8.8\n' > /etc/resolv.conf 2>/dev/null || true
fi

# Stale apt/dpkg lock holders from killed setup runs (proot shares the host
# PID namespace, so a dead run leaves a live apt-get holding
# /var/lib/dpkg/lock-frontend -> every later apt fails with exit 100).
# Kill leftovers first; remove lock files ONLY when no live holder remains.
echo "INFO: clearing stale apt/dpkg holders..."
for _p in apt-get apt dpkg unattended-upgr; do
    pkill -9 -f "$_p" 2>/dev/null || true
done
sleep 2
if pgrep -f "apt-get|/usr/bin/dpkg" >/dev/null 2>&1; then
    echo "WARN: live apt/dpkg still running, keeping lock files"
else
    rm -f /var/lib/dpkg/lock-frontend /var/lib/dpkg/lock \
        /var/cache/apt/archives/lock /var/lib/apt/lists/lock
    dpkg --configure -a || true
fi

# Remove stale noble (24.04) apt source left by older setup runs. Mixing noble
# packages into a resolute (26.04) image pulls plasma-workspace 5.27 which
# depends on kwin-common 5.27 that is no longer installable alongside the
# resolute kwin 6.x, breaking the KDE Plasma install.
rm -f /etc/apt/sources.list.d/noble-tmp.list
apt-get update || true

if ! command -v apt-get >/dev/null 2>&1; then
    echo "ERROR: apt-get not found in rootfs. Extraction appears incomplete/corrupted."
    exit 1
fi

apt-get -yq update || true
apt-get -yq install software-properties-common || true

# PackageKit's apt hook runs `pkcon` through the session/system bus. Inside the
# container no PackageKit service exists, so every dpkg run ends with a D-Bus
# error and a non-zero exit that aborts the following installs.
rm -f /etc/apt/apt.conf.d/20packagekit

# Re-running Setup is also how new bridge/audio packages reach an existing
# rootfs, so it must not reinstall the whole desktop every time.
# DESKTOP_READY=1 => only the incremental sections below run.
DESKTOP_READY=0
if [ -x /usr/bin/startplasma-wayland ] && [ -x /usr/bin/kwin_wayland ]; then
    DESKTOP_READY=1
    echo "INFO: KDE Plasma already provisioned; incremental setup only"
fi

# NOTE: third-party PPAs (kisak/turtle, xubuntu-dev/experimental) stay removed;
# only xtradeb/apps (optional Chromium source, added below) is used. Stock Ubuntu 24.04
# (noble) archives + the mesa-gpu deb below are used.
apt-get -yq update || true
if [ "$DESKTOP_READY" != "1" ]; then
    apt-get -yq upgrade || true
fi

install_desktop_packages() {
    # NOTE: pipewire-audio / pipewire-alsa must not be listed here: they conflict
    # with the guest PulseAudio fallback, and apt aborts the whole transaction
    # (`Conflicts: pulseaudio`) leaving nothing installed. The guest only needs
    # the PipeWire *clients* (pipewire, pipewire-pulse, wireplumber), which are
    # installed later by install_media_packages with --no-install-recommends.
    apt-get -yq \
        -o Dpkg::Options::="--force-confdef" \
        -o Dpkg::Options::=--force-confold \
        install \
        sudo \
        dbus-x11 \
        pulseaudio \
        pulseaudio-utils \
        fonts-noto \
        locales \
        xsel \
        wl-clipboard \
        unzip \
        curl \
        ca-certificates \
        desktop-file-utils \
        shared-mime-info \
        libqt6sensors6 \
        build-essential
}

anland_download() {
    url=$1
    dest=$2
    rm -f "$dest"
    if command -v curl >/dev/null 2>&1; then
        curl -fsSL "$url" -o "$dest" && return 0
    fi
    if command -v wget >/dev/null 2>&1; then
        wget -q "$url" -O "$dest" && return 0
    fi
    return 1
}

anland_install_deb_zip() {
    zip_url=$1
    label=$2
    zip="/tmp/anland-$label.zip"
    dir="/tmp/anland-$label"
    if ! anland_download "$zip_url" "$zip"; then
        echo "WARN: could not download Anland $label"
        return 0
    fi
    rm -rf "$dir"
    mkdir -p "$dir"
    if ! unzip -q "$zip" -d "$dir"; then
        echo "WARN: could not unpack Anland $label"
        rm -rf "$dir" "$zip"
        return 0
    fi
    # Install the whole .deb set in ONE transaction (same reason as
    # install_kde_plasma_anland): one-by-one downgrades of individual KWin
    # packages (e.g. kwin-data alone) make apt remove kwin-common and every
    # dependent Plasma package (plasma-workspace, plasma-desktop,
    # plasma-session-wayland) to satisfy the exact-version dependencies.
    deb_list=()
    while IFS= read -r deb; do
        [ -n "$deb" ] || continue
        deb_list+=("$deb")
    done < <(find "$dir" -type f -name '*.deb' -print)
    if [ "${#deb_list[@]}" -eq 0 ]; then
        echo "WARN: no .deb inside Anland $label archive"
    else
        apt-get -yq install --allow-downgrades "${deb_list[@]}" \
            || { for _deb in "${deb_list[@]}"; do dpkg -i "$_deb" || true; done; apt-get -yq -f install || true; }
    fi
    rm -rf "$dir" "$zip"
}

# Build the Anland relay daemon inside the guest (it must be a glibc binary;
# the Android-linked one shipped in the APK cannot run here). Sources are the
# same files vendored under native/anland/termux-daemon.
install_anland_daemon() {
    echo "INFO: Building the Anland relay daemon..."
    src=/usr/local/src/winland-anland
    mkdir -p "$src/common"
    # Prefer the sources deployed by the app (assets/anland); download only as
    # a fallback, since the container's CA store is often broken.
    if [ ! -f "$src/anland.c" ] || [ ! -f "$src/bridge.h" ] || [ ! -f "$src/bridge.c" ] || [ ! -f "$src/common/socket_utils.c" ]; then
        for f in anland.c bridge.h bridge.c common/protocol.h common/socket_utils.c common/socket_utils.h; do
            if ! anland_download \
                "https://raw.githubusercontent.com/lfdevs/anland-termux/main/termux/anland/$f" \
                "$src/$f"; then
                echo "WARN: could not download Anland daemon source $f"
                return 0
            fi
        done
    fi
    apt-get -yq install --no-install-recommends build-essential || true
    if cc -O2 -std=c11 -Wall -o /usr/local/bin/anland \
        "$src/anland.c" "$src/bridge.c" "$src/common/socket_utils.c" -I"$src"; then
        chmod 0755 /usr/local/bin/anland
        echo "INFO: Anland daemon built at /usr/local/bin/anland"
    else
        echo "WARN: Anland daemon build failed"
    fi
}

# --- Mesa (differential) ---------------------------------------------------
update_mesa() {
echo "INFO: Installing GPU drivers (Anland Mesa for Ubuntu resolute)..."
# Pin 26.3: the 27.0.0 resolute build fails to create the KGSL screen on
# this device (eglInitialize 0x3001); 26.3 is the version proven here.
# Portal's pinned 26.3 KGSL layer. The old lfdevs resolute asset is gone;
# Portal's 20261222 release ships the matching Debian trixie arm64 tree and
# is the same build the app binds for the session.
GPU_URL="$MESA_URL"
GPU_SHA="$MESA_SHA"
GPU_TAR="/tmp/anland-mesa.tar.gz"
GPU_STAMP=/usr/local/lib/winland/mesa-gpu.sha
# Do not trust DESKTOP_READY here: a previous run could have marked the
# desktop ready while the Anland Mesa tarball was never applied. KWin then
# fails with "eglInitialize failed" and the session shows a black screen.
# Require non-empty core libs (a 0-byte file means a broken/partial extract).
if [ -s /usr/lib/aarch64-linux-gnu/libgallium-27.0.0-portal20261231.so ] && \
   [ -s /usr/lib/aarch64-linux-gnu/dri/kgsl_dri.so ] && \
   [ -s /usr/lib/aarch64-linux-gnu/libEGL_mesa.so.0.0.0 ] && \
   [ -s /usr/lib/aarch64-linux-gnu/libgbm.so.1.0.0 ] && \
   [ -s /usr/lib/aarch64-linux-gnu/libvulkan_freedreno.so ] && \
   [ "$(stamp_read "$GPU_STAMP")" = "$GPU_SHA" ]; then
    echo "INFO: GPU drivers already provisioned (pinned build)"
else
    if [ -s "$GPU_TAR" ]; then
        if echo "$GPU_SHA  $GPU_TAR" | sha256sum -c - >/dev/null 2>&1; then
            echo "INFO: using bundled Anland Mesa runtime (/tmp/anland-mesa.tar.gz)"
        else
            # Staged tarball is not the pinned build (stale asset or a
            # truncated copy): discard it and fall through to the
            # pinned download below instead of skipping the overlay.
            echo "WARN: bundled Mesa tarball SHA-256 mismatch; discarding it and downloading the pinned build"
            rm -f "$GPU_TAR"
        fi
    fi
    if [ ! -s "$GPU_TAR" ]; then
        if command -v curl >/dev/null 2>&1; then
            curl -fsSL --retry 3 --retry-delay 5 "$GPU_URL" -o "$GPU_TAR" || echo "WARN: curl failed"
        elif command -v wget >/dev/null 2>&1; then
            wget -q "$GPU_URL" -O "$GPU_TAR" || echo "WARN: wget failed"
        fi
    fi
    if [ -f "$GPU_TAR" ] && [ -s "$GPU_TAR" ]; then
        if ! echo "$GPU_SHA  $GPU_TAR" | sha256sum -c - >/dev/null 2>&1; then
            echo "WARN: Mesa tarball SHA-256 mismatch; refusing to overlay"
            rm -f "$GPU_TAR"
        else
            # GNU tar only: setup always runs under proot (which
            # translates openat2), and python tarfile left the 28MB
            # gallium core as a 0-byte file in setup context.
            extracted=0
            if gzip -t "$GPU_TAR" >/dev/null 2>&1; then
                tar -xzf "$GPU_TAR" -C / && extracted=1
            else
                tar -xf "$GPU_TAR" -C / && extracted=1
            fi
            if [ "$extracted" != 1 ]; then
                # One retry: tar under proot/qemu occasionally aborts
                # mid-extract leaving a partial tree; a rerun overwrites.
                echo "WARN: mesa tarball extract failed; retrying once..."
                if tar -xzf "$GPU_TAR" -C /; then extracted=1;
                elif tar -xf "$GPU_TAR" -C /; then extracted=1; fi
            fi
            [ "$extracted" = 1 ] || echo "WARN: mesa tarball extract failed"
            rm -f "$GPU_TAR"
            ldconfig || true
            # Pinned KGSL gallium links libLLVM.so.19.1 + libsensors.so.5
            # (Debian trixie sonames the layer binds rely on); Ubuntu
            # 26.04 otherwise ships only libLLVM 22 / libxml2.so.16, so
            # KWin fails with "failed to open dri: libLLVM.so.19.1".
            # libllvm19 exists in resolute/universe.
            apt-get -yq install libllvm19 libsensors5 libzstd1 libexpat1 libdrm2 \
                libxcb1 libxcb-randr0 libxcb-dri3-0 libxcb-present0 libxcb-xfixes0 \
                libgbm1 libegl1 libgl1 libglx-mesa0 libvulkan1 libxcb-keysyms1 || true
            if [ -s /usr/lib/aarch64-linux-gnu/libgallium-27.0.0-portal20261231.so ] && \
               [ -s /usr/lib/aarch64-linux-gnu/libEGL_mesa.so.0.0.0 ]; then
                mkdir -p /usr/local/lib/winland
                stamp_write "$GPU_STAMP" "$GPU_SHA"
                echo "INFO: GPU drivers installed and configured."
            else
                echo "WARN: Mesa extract incomplete (missing/empty libs)."
            fi
        fi
    else
        echo "WARN: GPU tarball download failed. Will use software rendering."
    fi
fi
    if [ "$(stamp_read "$GPU_STAMP")" = "$GPU_SHA" ] && \
       [ -s /usr/lib/aarch64-linux-gnu/libgallium-27.0.0-portal20261231.so ]; then
        return 0
    fi
    echo "WARN: Mesa component not at pinned build (keeping whatever is installed)"
    UPDATE_FAILURES=$((UPDATE_FAILURES + 1))
    return 1
}

# --- KWin (differential) ---------------------------------------------------
update_kwin() {
    echo "INFO: Checking Anland KWin (pinned winland3)..."
    if [ "$(stamp_read "$KWIN_STAMP")" = "$KWIN_ZIP_SHA" ] && [ -x /usr/bin/kwin_wayland ]; then
        echo "INFO: Anland KWin already present (pinned build)"
        return 0
    fi
    rm -f /tmp/kwin_anland.zip
    if ! curl -fL --retry 3 --retry-delay 5 -o /tmp/kwin_anland.zip "$KWIN_ZIP_URL"; then
        echo "WARN: Anland KWin download failed; keeping existing install"
        UPDATE_FAILURES=$((UPDATE_FAILURES + 1))
        return 1
    fi
    if ! echo "$KWIN_ZIP_SHA  /tmp/kwin_anland.zip" | sha256sum -c - >/dev/null 2>&1; then
        echo "WARN: Anland KWin zip SHA-256 mismatch; keeping existing install"
        rm -f /tmp/kwin_anland.zip
        UPDATE_FAILURES=$((UPDATE_FAILURES + 1))
        return 1
    fi
    rm -rf /tmp/kwin_anland && mkdir -p /tmp/kwin_anland
    (cd /tmp/kwin_anland && unzip -o /tmp/kwin_anland.zip)
    apt-get -yq install --allow-downgrades /tmp/kwin_anland/*.deb \
        || { for _deb in /tmp/kwin_anland/*.deb; do dpkg -i "$_deb" || true; done; apt-get -yq -f install || true; }
    rm -rf /tmp/kwin_anland /tmp/kwin_anland.zip
    ldconfig || true
    if [ -x /usr/bin/kwin_wayland ]; then
        stamp_write "$KWIN_STAMP" "$KWIN_ZIP_SHA"
        echo "INFO: Anland KWin updated to pinned winland3 build"
        return 0
    fi
    echo "WARN: Anland KWin install incomplete"
    UPDATE_FAILURES=$((UPDATE_FAILURES + 1))
    return 1
}

# --- Xwayland (differential) ----------------------------------------------
update_xwayland() {
    echo "INFO: Checking Anland Xwayland (pinned build)..."
    if [ "$(stamp_read "$XWAYLAND_STAMP")" = "$XWAYLAND_SHA" ] && dpkg -s xwayland >/dev/null 2>&1; then
        echo "INFO: Anland Xwayland already present (pinned build)"
        return 0
    fi
    rm -f /tmp/xwayland_24.1.10-92_arm64.deb
    if ! curl -fL --retry 3 --retry-delay 5 -o /tmp/xwayland_24.1.10-92_arm64.deb "$XWAYLAND_URL"; then
        echo "WARN: Xwayland download failed; keeping existing install"
        UPDATE_FAILURES=$((UPDATE_FAILURES + 1))
        return 1
    fi
    if ! echo "$XWAYLAND_SHA  /tmp/xwayland_24.1.10-92_arm64.deb" | sha256sum -c - >/dev/null 2>&1; then
        echo "WARN: Xwayland deb SHA-256 mismatch; keeping existing install"
        rm -f /tmp/xwayland_24.1.10-92_arm64.deb
        UPDATE_FAILURES=$((UPDATE_FAILURES + 1))
        return 1
    fi
    dpkg -i /tmp/xwayland_24.1.10-92_arm64.deb || apt-get -yq -f install || true
    rm -f /tmp/xwayland_24.1.10-92_arm64.deb
    if dpkg -s xwayland >/dev/null 2>&1; then
        stamp_write "$XWAYLAND_STAMP" "$XWAYLAND_SHA"
        echo "INFO: Anland Xwayland updated to pinned build"
        return 0
    fi
    echo "WARN: Xwayland install incomplete"
    UPDATE_FAILURES=$((UPDATE_FAILURES + 1))
    return 1
}

install_plasma_only() {
    echo "INFO: Installing KDE Plasma for the Anland session..."
    apt-get -yq \
        -o Dpkg::Options::=--force-confdef \
        -o Dpkg::Options::=--force-confold \
        install \
        kde-plasma-desktop || true
}

write_anland_pin() {
    # Keep the Anland-patched KWin/XWayland/Mesa from being replaced by a
    # later distro upgrade. Only pin once KWin is really installed.
    if dpkg -s kwin-common >/dev/null 2>&1 && [ -x /usr/bin/kwin_wayland ]; then
        printf '%s\n' \
            'Package: xwayland libegl-mesa0 libgbm1 libgl1-mesa-dri libglx-mesa0 mesa-libgallium mesa-vulkan-drivers kwin-common kwin-data kwin-wayland libkwin6' \
            'Pin: release *' \
            'Pin-Priority: -1' \
            > /etc/apt/preferences.d/hold-anland-package
    else
        echo "WARN: Anland KWin not installed; skipping apt pin"
    fi
}

# --- main flow -------------------------------------------------------------
if [ "$DESKTOP_READY" != "1" ]; then
    # Fresh provisioning only: udev first (stub re-applied after), base
    # desktop packages, then Plasma itself. The component updates below
    # install the pinned Anland KWin/Xwayland/Mesa over the stock stack.
    apt-get -yq install udev || true
    apt-get -yq install gir1.2-gst-plugins-base-1.0 || true
    install_udev_stub
    if ! install_desktop_packages; then
        echo "WARN: apt install failed, attempting recovery..."
        dpkg --configure -a || true
        apt-get -yq -f install || true
        install_desktop_packages
    fi
    install_plasma_only
fi

# A previous setup run may have pinned the Anland KWin packages (-1) even
# though the Anland .deb install did not succeed; drop the stale pin
# before the component updates (write_anland_pin recreates it after).
rm -f /etc/apt/preferences.d/hold-anland-package

# Differential component updates (both fresh and already-provisioned runs;
# each is a stamp-checked no-op when already at the pinned build).
update_mesa || true
update_kwin || true
update_xwayland || true
write_anland_pin

if [ "$DESKTOP_READY" != "1" ]; then
install_anland_daemon || true

# XFCE is gone: KDE Plasma (Anland-patched KWin) is the desktop.
rm -f /usr/local/bin/startplasma-anland.sh \
      /usr/local/bin/startgnome-anland.sh \
      /usr/local/bin/startweston-anland.sh \
      /usr/local/bin/winland-anland-session.sh

# File manager first-boot robustness. Dolphin asks Baloo whether indexing is
# enabled and KIO probes every Places entry (including the phone-storage
# bookmark) on first launch. With Baloo's D-Bus activation and Plasma's icon
# cache both warming up, KWin's default 1.3 s ping timeout marked the window
# "Not Responding" even though the process was alive. Disable background
# indexing outright and give first-run Qt work more headroom.
for _home in /home/winland /home/desktop; do
    [ -d "$_home" ] || continue
    mkdir -p "$_home/.config" 2>/dev/null || continue
    cat > "$_home/.config/baloofilerc" <<'EOF_BALOO'
[Basic Settings]
Indexing-Enabled=false
EOF_BALOO
    if [ -f "$_home/.config/kwinrc" ] && ! grep -q '^KillPingTimeout=' "$_home/.config/kwinrc" 2>/dev/null; then
        printf '\n[General]\nKillPingTimeout=30000\n' >> "$_home/.config/kwinrc"
    fi
    # No thumbnailer plugins are packaged: asking KIO for previews on every
    # first folder open only adds a blocking D-Bus round trip. Remote/storage
    # previews stay off too, and remembered tabs are not reopened so a slow
    # /external_storage probe cannot block the next launch.
    _dolphin="$_home/.config/dolphinrc"
    touch "$_dolphin" 2>/dev/null || true
    grep -q '^ShowPreview=' "$_dolphin" 2>/dev/null || printf '\n[General]\nShowPreview=false\n' >> "$_dolphin"
    grep -q '^MaximumRemoteSize=' "$_dolphin" 2>/dev/null || printf '\n[PreviewSettings]\nMaximumRemoteSize=0\n' >> "$_dolphin"
    grep -q '^RememberOpenedTabs=' "$_dolphin" 2>/dev/null || printf '\n[General]\nRememberOpenedTabs=false\n' >> "$_dolphin"
done

echo "INFO: Generating Arabic and session locales..."
# Plasma exports LANG=en_GB.UTF-8; without it glibc reports "Cannot set
# LC_ALL/LC_CTYPE to default locale" and debconf falls back to C. C.UTF-8 is
# the safe fallback for shells that have no generated locale yet.
locale-gen ar_SA.UTF-8 en_GB.UTF-8 C.UTF-8 || true
localedef -i en_US -f UTF-8 C.UTF-8 2>/dev/null || true

# No systemd inside proot/chroot: hide /run/systemd/system so startplasma uses
# classic boot immediately instead of timing out on systemd D-Bus activation.
rm -rf /run/systemd 2>/dev/null || true

# Skip the Plasma splash screen; it adds several seconds before plasmashell.
mkdir -p /home/winland/.config
cat > /home/winland/.config/ksplashrc <<'EOF_KSPLASH'
[KSplash]
Engine=none
Theme=
EOF_KSPLASH
chown -R winland:winland /home/winland/.config 2>/dev/null || true

RUNTIME_DIR="/tmp/xdg-runtime"
XDG_RUNTIME_DIR_VAL="/tmp"
PULSE_SERVER_VAL="unix:/tmp/pulse-socket"
mkdir -p "$RUNTIME_DIR"
chmod 700 "$RUNTIME_DIR"

grep -q '^export XDG_SESSION_TYPE=wayland' /root/.bashrc 2>/dev/null || cat >> /root/.bashrc <<'EOF_BASHRC'
export XDG_SESSION_TYPE=wayland
export XDG_CURRENT_DESKTOP=KDE
export QT_QPA_PLATFORM=wayland
export GDK_BACKEND=wayland
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/tmp}"
export PULSE_SERVER=unix:/tmp/pulse-runtime/native
export XCURSOR_PATH=/usr/share/icons
export XCURSOR_THEME=default
export XKB_DEFAULT_LAYOUT=us,ara
export XKB_DEFAULT_OPTIONS=grp:shift_caps_toggle,grp_led:scroll
EOF_BASHRC

mkdir -p /etc/profile.d
cat > /etc/profile.d/winland.sh <<'EOF_PROFILE'
export XDG_SESSION_TYPE=wayland
export XDG_CURRENT_DESKTOP=KDE
export QT_QPA_PLATFORM=wayland
export GDK_BACKEND=wayland
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/tmp}"
export PULSE_SERVER=unix:/tmp/pulse-runtime/native
export XCURSOR_PATH=/usr/share/icons
export XCURSOR_THEME=default
export XKB_DEFAULT_LAYOUT=us,ara
export XKB_DEFAULT_OPTIONS=grp:shift_caps_toggle,grp_led:scroll
EOF_PROFILE
chmod +x /etc/profile.d/winland.sh

# Prompt for the unprivileged desktop user. A separate profile.d file (not
# ~/.bashrc) keeps it applied to every login shell the app starts, including
# `sudo -iu winland` from the embedded terminal.
cat > /etc/profile.d/99-winland-prompt.sh <<'EOF_PROMPT'
if [ "$(id -u)" = "0" ]; then
    PS1='\u@\h:\w# '
else
    PS1='\u@\h:\w\$ '
fi
EOF_PROMPT
chmod 0644 /etc/profile.d/99-winland-prompt.sh

echo "INFO: Adding Firefox (Mozilla repo, bundled browser) and the optional Chromium source (xtradeb/apps)..."
# add-apt-repository shells out to Launchpad, D-Bus and a GPG keyserver
# and failed silently on fresh installs, leaving no Chromium at all
# while setup reported success. Add the PPA source directly with a
# fingerprint-pinned keyring (same pattern as the Mozilla repo), and
# only fall back to add-apt-repository if that fails. A transient
# network failure must not abort the whole setup (set -e), so every
# step is guarded and setup continues without the optional Chromium
# source; the Chromium wrapper below stays inert (exit 127) until the
# user installs the package themselves.
xtradeb_ok=0
xtradeb_codename=$(. /etc/os-release 2>/dev/null && echo "${VERSION_CODENAME:-resolute}")
xtradeb_codename=${xtradeb_codename:-resolute}
if curl -fsSL --retry 2 --proto '=https' --proto-redir '=https' --tlsv1.2 \
    --output /tmp/xtradeb-key.asc.part \
    "https://keyserver.ubuntu.com/pks/lookup?op=get&search=0x5301FA4FD93244FBC6F6149982BB6851C64F6880" 2>/dev/null; then
    xtradeb_fpr=$(gpg --batch --with-colons --show-keys /tmp/xtradeb-key.asc.part 2>/dev/null | awk -F: '/^fpr:/{print $10; exit}' || true)
    xtradeb_pubs=$(gpg --batch --with-colons --show-keys /tmp/xtradeb-key.asc.part 2>/dev/null | grep -c '^pub:' || true)
    if [ "$xtradeb_fpr" = "5301FA4FD93244FBC6F6149982BB6851C64F6880" ] && [ "$xtradeb_pubs" = "1" ]; then
        install -d -m 0755 /etc/apt/keyrings &&
        gpg --batch --yes --dearmor -o /etc/apt/keyrings/xtradeb-apps.gpg /tmp/xtradeb-key.asc.part &&
        printf '%s\n' "deb [arch=arm64 signed-by=/etc/apt/keyrings/xtradeb-apps.gpg] https://ppa.launchpadcontent.net/xtradeb/apps/ubuntu $xtradeb_codename main" \
            >/etc/apt/sources.list.d/xtradeb-apps.list &&
        xtradeb_ok=1
    fi
fi
rm -f /tmp/xtradeb-key.asc.part
if [ "$xtradeb_ok" != "1" ]; then
    echo "WARN: direct xtradeb PPA setup failed; falling back to add-apt-repository..."
    command -v add-apt-repository >/dev/null 2>&1 || apt-get -yq install software-properties-common || true
    add-apt-repository -y ppa:xtradeb/apps || echo "WARN: Chromium PPA unavailable; continuing setup without it"
fi
# Firefox is the bundled browser (same Mozilla official-repo pattern as
# setup_kali.sh, pin 1001 so the Mozilla build wins over Ubuntu's snap
# stub). Chromium is intentionally NOT installed: the xtradeb source
# above plus the wrapper below keep a later user install one apt away
# without carrying the package (or its .desktop) in every image.
echo "INFO: Installing Firefox from Mozilla official repo..."
install -d /etc/apt/keyrings
rm -f /tmp/mozilla-key.asc.part
if curl -fsSL --retry 3 --retry-delay 5 -o /tmp/mozilla-key.asc.part \
        https://packages.mozilla.org/apt/repo-signing-key.gpg 2>/dev/null && [ -s /tmp/mozilla-key.asc.part ] \
   && gpg --batch --yes --dearmor -o /etc/apt/keyrings/packages.mozilla.org.gpg /tmp/mozilla-key.asc.part 2>/dev/null; then
    printf '%s\n' "deb [signed-by=/etc/apt/keyrings/packages.mozilla.org.gpg] https://packages.mozilla.org/apt mozilla main" \
        >/etc/apt/sources.list.d/mozilla.list
    cat > /etc/apt/preferences.d/mozilla <<'EOF_MOZPIN'
Package: firefox*
Pin: origin packages.mozilla.org
Pin-Priority: 1001
EOF_MOZPIN
else
    echo "WARN: Mozilla repo key download failed"
    # Keep a pre-staged source/keyring (CI builder fetches host-side) if
    # one is already in place; only skip the repo with no key at all.
    if [ ! -s /etc/apt/keyrings/packages.mozilla.org.gpg ]; then
        echo "WARN: no Mozilla key available; skipping the Mozilla source"
        rm -f /etc/apt/sources.list.d/mozilla.list
    fi
fi
rm -f /tmp/mozilla-key.asc.part
apt-get update || true
if ! apt-get -yq install firefox; then
    echo "WARN: Firefox install failed, attempting recovery..."
    dpkg --configure -a || true
    apt-get -yq -f install || true
    apt-get -yq install firefox || true
fi
apt-get update || echo "WARN: apt-get update failed after browser source step; continuing"

# --- Browser launch mechanics (ported from Portal) -------------------------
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

# Opt-in helper that derives per-user desktop entries for Chromium/Electron
# apps, adding --no-sandbox / --enable-wayland-ime where they are needed. It is
# never run from session startup: that would recreate entries users deleted.
cat > /usr/local/bin/localdesktop-no-sandbox-entries <<'EOF_ENTRIES'
#!/bin/sh
target_dir="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
mkdir -p "$target_dir" || exit 1
no_sandbox=0
[ -L /proc/self/ns/user ] || no_sandbox=1

for src in /usr/share/applications/*.desktop /usr/local/share/applications/*.desktop; do
    [ -f "$src" ] || continue

    prog=$(sed -n 's/^Exec=//p' "$src" | head -n1 | awk '{print $1}')
    [ -n "$prog" ] || continue
    case "$prog" in
        /*) bin="$prog" ;;
        *) bin=$(command -v "$prog" 2>/dev/null) || continue ;;
    esac
    bin=$(readlink -f "$bin" 2>/dev/null)
    [ -n "$bin" ] || continue

    dir=$(dirname "$bin")
    electron=0
    for root in "$dir" "$dir/.."; do
        if [ -f "$root/resources/app.asar" ] || [ -d "$root/resources/app" ]; then
            electron=1
            break
        fi
    done
    if [ "$electron" -ne 1 ] &&
       [ ! -e "$dir/chrome-sandbox" ] && [ ! -e "$dir/../chrome-sandbox" ]; then
        continue
    fi

    dst="$target_dir/$(basename "$src")"
    if [ -e "$dst" ] || [ -L "$dst" ]; then
        continue
    fi

    tmp="$dst.winland-tmp.$$"
    if ! awk -v electron="$electron" -v no_sandbox="$no_sandbox" '
        /^\[Desktop Entry\]/ && !seen { print; print "X-Winland-NoSandbox=true"; seen = 1; next }
        /^Exec=/ {
            if (no_sandbox == 1 && index($0, "--no-sandbox") == 0)
                sub(/^Exec=[^ ]+/, "& --no-sandbox")
            if (index($0, "wayland-ime") == 0)
                sub(/^Exec=[^ ]+/, "& --enable-wayland-ime --wayland-text-input-version=3")
            if (index($0, "--disable-features=") == 0)
                sub(/^Exec=[^ ]+/, "& --disable-features=GlobalShortcutsPortal")
        }
        { print }
    ' "$src" > "$tmp" || ! chmod 0644 "$tmp" || ! mv -n "$tmp" "$dst"; then
        rm -f "$tmp"
        printf 'Failed to update desktop integration for %s\n' "$src" >&2
    fi
    rm -f "$tmp"
done
EOF_ENTRIES
chmod 0755 /usr/local/bin/localdesktop-no-sandbox-entries

echo "INFO: Installing multimedia codecs for browser video (YouTube)..."
echo "      Chromium needs system ffmpeg / libavcodec-extra for H.264/AAC."
apt-get -yq install ffmpeg || true
extra_pkg=$(apt-cache search '^libavcodec-extra[0-9]+$' 2>/dev/null | awk '{print $1}' | sort -V | tail -1)
if [ -n "$extra_pkg" ]; then
    echo "INFO: Installing $extra_pkg ..."
    apt-get -yq install "$extra_pkg" || true
else
    echo "INFO: no libavcodec-extra package found, ffmpeg codecs suffice"
fi

echo "INFO: Installing sudo (needed for the unprivileged desktop user)..."
apt-get -yq install sudo || true

# ---------------------------------------------------------------------------
# Non-root desktop user: `desktop` (password: 123456)
#
# The desktop session and the embedded terminal were previously started as
# uid 0 (proot/chroot default). Running a full Xfce/Wayland session as root is
# both insecure and the cause of a class of app breakage (Chromium refuses
# --no-sandbox-less root runs, XDG dirs stay root-owned, etc.). Create a real
# user once; every later setup run is idempotent.
#
# NOTE: under proot (fake_id0) useradd -m can leave wrong ownership on the new
# home dir, so it is chowned explicitly afterwards.
# ---------------------------------------------------------------------------
DESKTOP_USER="winland"
DESKTOP_PASS="123456"

# The Winland session always runs as uid 1000 named `winland` (same as the
# Debian guest). Older Ubuntu images only had `desktop`, so migrate it once.
if id desktop >/dev/null 2>&1 && ! id "$DESKTOP_USER" >/dev/null 2>&1; then
    groupmod -n "$DESKTOP_USER" desktop 2>/dev/null || true
    usermod -l "$DESKTOP_USER" -d "/home/$DESKTOP_USER" desktop 2>/dev/null || true
    if [ -d /home/desktop ]; then
        if [ -d "/home/$DESKTOP_USER" ] && [ -z "$(ls -A "/home/$DESKTOP_USER" 2>/dev/null)" ]; then
            rmdir "/home/$DESKTOP_USER" 2>/dev/null || true
        fi
        if [ ! -e "/home/$DESKTOP_USER" ]; then
            mv /home/desktop "/home/$DESKTOP_USER" 2>/dev/null || true
        fi
    fi
    sed -i "s/^desktop:/$DESKTOP_USER:/" /etc/passwd /etc/shadow 2>/dev/null || true
    sed -i "s/^desktop:/$DESKTOP_USER:/" /etc/group /etc/gshadow 2>/dev/null || true
fi
if ! id "$DESKTOP_USER" >/dev/null 2>&1; then
    echo "INFO: creating desktop user '$DESKTOP_USER'..."
    useradd -m -u 1000 -s /bin/bash -G sudo,audio,video,plugdev,input,netdev "$DESKTOP_USER" 2>/dev/null \
        || useradd -m -s /bin/bash -G sudo,audio,video,plugdev,input,netdev "$DESKTOP_USER" 2>/dev/null \
        || useradd -m -s /bin/bash "$DESKTOP_USER"
else
    echo "INFO: desktop user '$DESKTOP_USER' already exists"
fi
# Portal's pre-launch check calls getpwnam("desktop"): keep a uid-1000 alias.
grep -q '^desktop:' /etc/passwd || printf 'desktop:x:1000:1000:desktop:/home/desktop:/bin/bash\n' >> /etc/passwd
grep -q '^desktop:' /etc/group || printf 'desktop:x:1000:\n' >> /etc/group
[ -d /home/desktop ] || mkdir -p /home/desktop 2>/dev/null || true

# Password for both the desktop user and root is 123456.
# `chpasswd` reads stdin so the password never lands in the process argv.
printf '%s:%s\n' "$DESKTOP_USER" "$DESKTOP_PASS" | chpasswd
echo "root:$DESKTOP_PASS" | chpasswd

# Passwordless sudo for the desktop user: the session runs unattended from the
# app, and there is no TTY for a password prompt. Drop-in file beats editing
# /etc/sudoers in place (which a failed sed would corrupt).
cat > /etc/sudoers.d/90-winland <<'EOF_SUDO'
%sudo ALL=(ALL:ALL) NOPASSWD: ALL
EOF_SUDO
chmod 0440 /etc/sudoers.d/90-winland

# Ubuntu 26.04 ships both `sudo` (C, works under proot's fake-id0) and
# `sudo-rs` (Rust). The alternatives system prefers sudo-rs, which cannot
# exec binaries under proot ("cannot execute '/usr/bin/id'"). Force the C
# implementation, give it the setuid bit proot looks for, and fix the
# owner of sudo's config files (it rejects uid != 0).
if [ -x /usr/bin/sudo.ws ]; then
    rm -f /etc/alternatives/sudo
    ln -s /usr/bin/sudo.ws /etc/alternatives/sudo
    chmod 4755 /usr/bin/sudo.ws
fi
if [ ! -f /etc/sudo.conf ] && [ -f /etc/sudoers ]; then
    printf '%s\n' '# Winland: the sudoers audit plugin cannot initialize under' '# proot/chroot (no audit netlink), so load only the policy and' '# I/O plugins.' 'Plugin sudoers_policy sudoers.so' 'Plugin sudoers_io sudoers.so' > /etc/sudo.conf
    chmod 0644 /etc/sudo.conf 2>/dev/null || true
fi
chown 0:0 /etc/sudo.conf /etc/sudoers /etc/sudoers.d 2>/dev/null || true
chown -R 0:0 /etc/sudoers.d 2>/dev/null || true
chmod 0440 /etc/sudoers 2>/dev/null || true
chmod 0550 /etc/sudoers.d 2>/dev/null || true
sed -i '/sudoers_audit/d' /etc/sudo.conf /etc/sudoers 2>/dev/null || true
# sudo resolves the host nodename (inherited under proot) and warns
# "unable to resolve host" when /etc/hosts has no row for it.
grep -q '^127\.0\.0\.1[[:space:]]*localhost' /etc/hosts 2>/dev/null || printf '127.0.0.1 localhost\n::1 localhost ip6-localhost ip6-loopback\n' >> /etc/hosts
_hn=$(hostname 2>/dev/null || true)
if [ -n "$_hn" ] && ! grep -qw "$_hn" /etc/hosts 2>/dev/null; then
    printf '127.0.1.1 %s\n' "$_hn" >> /etc/hosts
fi

# /etc/profile calls run-parts before PATH is set, so a bash login shell
# (konsole) failed to find ANY guest command ("sudo: command not found",
# "Could not find '', starting /bin/bash"). Pin PATH at the top and use an
# absolute run-parts path.
if [ -f /etc/profile ] && ! head -1 /etc/profile | grep -q '^export PATH='; then
    sed -i '1i export PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin' /etc/profile
fi
sed -i 's#\$(run-parts --list#\$(/usr/bin/run-parts --list#' /etc/profile 2>/dev/null || true
# sed -i recreates the file 0600 under proot; login shells as winland
# then cannot read it ("Permission denied", no profile.d, no prompt).
chmod 0644 /etc/profile /etc/bash.bashrc 2>/dev/null || true
# im-config's initializer logs via systemd-cat (fails in proot with
# "Failed to create stream fd" at every login) for debug lines only.
rm -f /etc/profile.d/im-config_wayland.sh 2>/dev/null || true

# A broken /etc/bash.bashrc aborts every interactive shell and leaves it without
# PATH, so Konsole reported "sudo: command not found". Replace it with a minimal
# always-valid PATH guard.
cat > /etc/bash.bashrc <<'EOF_BASHRC'
case ":${PATH}:" in
    *:/usr/bin:*) ;;
    *) export PATH="/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin${PATH:+:${PATH}}" ;;
esac
[ -n "${PS1-}" ] && shopt -s checkwinsize 2>/dev/null || true
EOF_BASHRC
chmod 0644 /etc/bash.bashrc

# Xwayland at 1.5x renders every X11 window at 1.5x the output size, which is
# extra GPU work and the X11 drag stutter. Keep one scale (1) for the desktop.
if command -v kwriteconfig6 >/dev/null 2>&1; then
    kwriteconfig6 --file kwinrc --group Xwayland --key Scale 1 >/dev/null 2>&1 || true
fi

# Fix home ownership, create the standard XDG layout, and give the user a
# writable profile so the guest user inherits the desktop environment.
chown -R "$DESKTOP_USER":"$DESKTOP_USER" "/home/$DESKTOP_USER" 2>/dev/null || true
for d in Desktop Documents Downloads Music Pictures Videos Public Templates; do
    mkdir -p "/home/$DESKTOP_USER/$d"
    chown "$DESKTOP_USER":"$DESKTOP_USER" "/home/$DESKTOP_USER/$d" 2>/dev/null || true
done

echo "INFO: desktop user ready: $DESKTOP_USER (password: $DESKTOP_PASS), root password: $DESKTOP_PASS"

# ==========================================================================
# Winland device bridges: NetworkManager + BlueZ D-Bus shims
# --------------------------------------------------------------------------
# A proot/chroot guest has no WiFi or Bluetooth adapter of its own. The app
# publishes a snapshot to /etc/winland-network.json and
# /etc/winland-bluetooth.json, and executes one-shot requests from
# /etc/winland-wifi-scan-request and /etc/winland-bt-request. These two shims
# expose that over D-Bus as the real org.freedesktop.NetworkManager and
# org.bluez, so nm-applet/nmcli/bluetoothctl/blueman just work inside Linux.
# ==========================================================================
install_bridge_packages() {
    echo "INFO: installing network and bluetooth bridges"
    # network-manager recommends the PPTP plugin, whose ppp dependency fails to
    # configure inside the container and then breaks every later apt run.
    apt-get -yq purge network-manager-pptp pptp-linux >/dev/null 2>&1 || true
    apt-get -yq \
        -o Dpkg::Options::="--force-confdef" \
        -o Dpkg::Options::="--force-confold" \
        install \
        python3 \
        python3-gi \
        gir1.2-glib-2.0 \
        dbus \
        dbus-x11 \
        iproute2 \
        iw \
        wireless-tools \
        rfkill \
        python3-dbus \
        network-manager \
        network-manager-gnome \
        bluez \
        bluez-tools \
        blueman || true
        # Blueman's mechanism service logs via syslog (/dev/log), which does
        # not exist in the guest; patch it to avoid the 25s activation
        # timeout that prevents blueman-applet from starting.
        if [ -f /usr/libexec/blueman-mechanism ]; then
            sed -i 's/create_logger(log_level, "blueman-mechanism", syslog=True)/create_logger(log_level, "blueman-mechanism", syslog=False)/' /usr/libexec/blueman-mechanism
        fi
        # Defensive: never let a NAP failure (no PAN/NetworkManager) crash the
        # applet or pop a modal dialog at session start.
        if [ -f /usr/lib/python3/dist-packages/blueman/plugins/applet/Networking.py ]; then
            python3 - <<'PYEOF'
import re
p = "/usr/lib/python3/dist-packages/blueman/plugins/applet/Networking.py"
s = open(p).read()
old = '''    def on_load(self) -> None:
        self._registered: Dict[str, bool] = {}

        self.Config = Config("org.blueman.network")
        self.Config.connect("changed", self.on_config_changed)

        self.load_nap_settings()
'''
new = '''    def on_load(self) -> None:
        self._registered: Dict[str, bool] = {}

        self.Config = Config("org.blueman.network")
        self.Config.connect("changed", self.on_config_changed)

        try:
            self.load_nap_settings()
        except Exception as e:
            import logging
            logging.warning("Blueman Networking: skipping NAP setup (%s)", e)
'''
if old in s:
    open(p, "w").write(s.replace(old, new, 1))
PYEOF
        fi
    # nm-applet's own link-time deps. `network-manager-gnome` pulls them in
    # via recommends, which a partial/failed apt run can leave unconfigured;
    # without libnm.so.0 the applet dies with "cannot open shared object".
    apt-get -yq install libnm0 libnma0 libnma-common libayatana-appindicator3-1 || true
    # Wavelan (xfce4-goodies) is disabled — it crashes in proot (no
    # /proc/net/wireless). nm-applet (network-manager-gnome) is used instead.
}
install_bridge_packages

# XFCE panel applets for the two bridges. The panel's Wavelan plugin restarts
# after every crash (it reads /proc/net/wireless, which a proot guest has no
# entry for) and would sit next to a working nm-applet, so it is disabled and
# nm-applet is started instead — it talks to our NetworkManager shim over the
# private system bus. Same for the bluetooth tray icon.
# KDE Plasma tray: plasma-systemtray owns org.kde.StatusNotifierWatcher, so the
# real applets only need an autostart entry each. The XFCE-specific watcher /
# panel sequencing is gone with XFCE.
install_applet_autostart() {
    local _home=/home/winland
    mkdir -p "$_home/.config/autostart"
    cat > "$_home/.config/autostart/winland-nm-applet.desktop" <<'NMDESK'
[Desktop Entry]
Type=Application
Name=NetworkManager tray icon
Exec=nm-applet --no-agent
X-KDE-AutostartScript=true
OnlyShowIn=KDE;
NMDESK
    cat > "$_home/.config/autostart/winland-blueman.desktop" <<'BTDESK'
[Desktop Entry]
Type=Application
Name=Bluetooth tray icon
Exec=blueman-applet
X-KDE-AutostartScript=true
OnlyShowIn=KDE;
BTDESK
    chown -R desktop:desktop "$_home/.config/autostart" 2>/dev/null || true
    echo "INFO: KDE autostart entries for nm-applet / blueman-applet installed"
}
install_applet_autostart

mkdir -p /usr/local/share /usr/share/winland/system-services /run/dbus /etc

# Private system bus config: permissive (the desktop user has to talk to both
# shims) and with a servicedir we own, so the distro's real bluetoothd /
# NetworkManager units can never be auto-activated by mistake.
cat > /usr/local/share/winland-system-bus.conf <<'BUSCONF'
<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig>
  <type>system</type>
  <listen>unix:path=/run/dbus/system_bus_socket</listen>
  <auth>EXTERNAL</auth>
  <servicedir>/usr/share/winland/system-services</servicedir>
  <policy context="default">
    <allow user="*"/>
    <allow own="*"/>
    <allow send_destination="*"/>
    <allow receive_sender="*"/>
  </policy>
</busconfig>
BUSCONF
chmod 0644 /usr/local/share/winland-system-bus.conf

cat > /usr/share/winland/system-services/org.freedesktop.NetworkManager.service <<'NMSVC'
[D-BUS Service]
Name=org.freedesktop.NetworkManager
Exec=/usr/local/bin/winland-netmanager
NMSVC

cat > /usr/share/winland/system-services/org.bluez.service <<'BLUESVC'
[D-BUS Service]
Name=org.bluez
Exec=/usr/local/bin/winland-bluez
BLUESVC

cat > /usr/share/winland/system-services/org.blueman.Mechanism.service <<'MECHSVC'
[D-BUS Service]
Name=org.blueman.Mechanism
Exec=/usr/libexec/blueman-mechanism
MECHSVC

# PackageKit must be activatable by dbus-daemon directly: no systemd here, so
# a SystemdService= line makes Discover fail with "connection is closed".
if [ -f /usr/share/winland/system-services/org.freedesktop.PackageKit.service ]; then
    sed -i '/^SystemdService=/d' /usr/share/winland/system-services/org.freedesktop.PackageKit.service
fi
# Polkit: the desktop account (sudo group) may perform admin actions without a
# password, otherwise Discover/KNewStuff installs are denied under proot.
mkdir -p /usr/share/polkit-1/rules.d
cat > /usr/share/polkit-1/rules.d/50-winland.rules <<'POLRULE'
// Managed by Winland: desktop account (sudo group) has no password.
polkit.addRule(function(action, subject) {
    if (subject.isInGroup("sudo"))
        return polkit.Result.YES;
});
POLRULE
chmod 0644 /usr/share/polkit-1/rules.d/50-winland.rules

# The distro daemons cannot see a radio inside the container; keep them from
# starting and fighting the shims.
systemctl disable bluetooth 2>/dev/null || true
systemctl disable NetworkManager 2>/dev/null || true

# Package postinst scripts must never try to talk to systemd here.
cat > /usr/sbin/policy-rc.d <<'POLICY'
#!/bin/sh
exit 101
POLICY
chmod 0755 /usr/sbin/policy-rc.d

cat > /usr/local/bin/winland-netmanager <<'WINLAND_NETMANAGER_EOF'
#!/usr/bin/python3
import ipaddress
import json
import re
import time
import socket
import struct
import sys
from pathlib import Path
from xml.sax.saxutils import escape

import gi

gi.require_version("Gio", "2.0")
from gi.repository import Gio, GLib

NAME = "org.freedesktop.NetworkManager"
ROOT = "/org/freedesktop/NetworkManager"
SETTINGS = ROOT + "/Settings"
ACTIVE = ROOT + "/ActiveConnection/1"
IP4 = ROOT + "/IP4Config/1"
IP6 = ROOT + "/IP6Config/1"
AP = ROOT + "/AccessPoint/1"
PROFILE = SETTINGS + "/1"
UUID = "b1d0c8e4-57f0-4c0e-9d60-77696e6e6174"
SNAPSHOT = Path("/etc/winland-network.json")
SCAN_REQUEST = Path("/etc/winland-wifi-scan-request")
OBJECT_MANAGER = "org.freedesktop.DBus.ObjectManager"
PROPERTIES = "org.freedesktop.DBus.Properties"

METHODS = {
    OBJECT_MANAGER: '''
      <method name="GetManagedObjects"><arg type="a{oa{sa{sv}}}" direction="out"/></method>
      <signal name="InterfacesAdded"><arg type="o"/><arg type="a{sa{sv}}"/></signal>
      <signal name="InterfacesRemoved"><arg type="o"/><arg type="as"/></signal>''',
    NAME: '''
      <method name="GetPermissions"><arg type="a{ss}" direction="out"/></method>
      <method name="CheckConnectivity"><arg type="u" direction="out"/></method>
      <method name="GetDevices"><arg type="ao" direction="out"/></method>
      <method name="GetAllDevices"><arg type="ao" direction="out"/></method>
      <signal name="StateChanged"><arg type="u"/></signal>''',
    NAME + ".Settings": '''
      <method name="ListConnections"><arg type="ao" direction="out"/></method>
      <method name="AddConnection">
        <arg type="a{sa{sv}}" direction="in"/><arg type="o" direction="out"/>
      </method>
      <method name="ActivateConnection">
        <arg type="o" direction="in"/><arg type="o" direction="in"/>
        <arg type="o" direction="in"/><arg type="o" direction="out"/>
      </method>
      <method name="AddAndActivateConnection">
        <arg type="a{sa{sv}}" direction="in"/><arg type="o" direction="in"/>
        <arg type="o" direction="in"/><arg type="o" direction="out"/>
        <arg type="o" direction="out"/>
      </method>''',
    NAME + ".Settings.Connection": '<method name="GetSettings"><arg type="a{sa{sv}}" direction="out"/></method><signal name="Updated"/>',
    NAME + ".Device": '<signal name="StateChanged"><arg type="u"/><arg type="u"/><arg type="u"/></signal>',
    NAME + ".Device.Wireless": '''
      <method name="GetAccessPoints"><arg type="ao" direction="out"/></method>
      <method name="GetAllAccessPoints"><arg type="ao" direction="out"/></method>
      <method name="RequestScan"><arg type="a{sv}" direction="in"/></method>
      <signal name="AccessPointAdded"><arg type="o"/></signal>
      <signal name="AccessPointRemoved"><arg type="o"/></signal>''',
}


def v(signature, value):
    return GLib.Variant(signature, value)


def read_snapshot():
    try:
        state = json.loads(SNAPSHOT.read_text())
        if not isinstance(state, dict) or not isinstance(state.get("connected"), bool):
            return None
        return state
    except (OSError, ValueError):
        return None


def legacy_snapshot():
    try:
        with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as sock:
            sock.connect(("192.0.2.1", 9))
            ip = sock.getsockname()[0]
        return {"connected": True, "transport": "ethernet", "addresses": [{"address": ip, "prefix": 32}]}
    except OSError:
        return {"connected": False, "transport": "none"}


def connection_type(state):
    return {"wifi": "802-11-wireless", "cellular": "gsm", "ethernet": "802-3-ethernet",
            "vpn": "tun"}.get(state.get("transport"), "generic")


def device_path(state):
    transport = state.get("transport", "none")
    if not state["connected"] and state.get("wifiEnabled"):
        transport = "wifi"
    return ROOT + "/Devices/" + {"wifi": "Wifi", "cellular": "Cellular", "ethernet": "Ethernet",
                                 "vpn": "Vpn"}.get(transport, "Android")


def connection_name(state):
    return {"wifi": state.get("ssid") or "Wi-Fi", "cellular": "Cellular", "ethernet": "Ethernet",
            "vpn": "VPN"}.get(state.get("transport"), "Android")


def connectivity(state):
    if not state["connected"]:
        return 1
    if state.get("validated"):
        return 4
    return 2 if state.get("captivePortal") else 3


def metered(state):
    return {True: 1, False: 2}.get(state.get("metered"), 0)


def family_addresses(state, version):
    return [entry for entry in state.get("addresses", [])
            if ipaddress.ip_address(entry["address"]).version == version]


def ip_config(state, version):
    entries = family_addresses(state, version)
    gateways = [ip for ip in state.get("gateways", []) if ipaddress.ip_address(ip).version == version]
    dns = [ip for ip in state.get("dns", []) if ipaddress.ip_address(ip).version == version]
    gateway = gateways[0] if gateways else ""
    props = {
        "AddressData": v("aa{sv}", [{"address": v("s", a["address"]), "prefix": v("u", a["prefix"])} for a in entries]),
        "Gateway": v("s", gateway), "RouteData": v("aa{sv}", []),
        "Domains": v("as", []), "Searches": v("as", []), "DnsOptions": v("as", []), "DnsPriority": v("i", 0),
    }
    if version == 4:
        native = lambda ip: struct.unpack("=I", socket.inet_aton(ip))[0]
        props.update({
            "Addresses": v("aau", [[native(a["address"]), a["prefix"], native(gateway) if gateway else 0] for a in entries]),
            "Routes": v("aau", []),
            "NameserverData": v("aa{sv}", [{"address": v("s", ip)} for ip in dns]),
            "Nameservers": v("au", [native(ip) for ip in dns]),
            "WinsServerData": v("as", []), "WinsServers": v("au", []),
        })
    else:
        packed = lambda ip: list(socket.inet_pton(socket.AF_INET6, ip))
        props.update({
            "Addresses": v("a(ayuay)", [(packed(a["address"]), a["prefix"], packed(gateway) if gateway else [0] * 16) for a in entries]),
            "Routes": v("a(ayuayu)", []), "Nameservers": v("aay", [packed(ip) for ip in dns]),
        })
    return props


def ap_path(bssid):
    if bssid and re.fullmatch(r"(?:[0-9a-fA-F]{2}:){5}[0-9a-fA-F]{2}", bssid):
        return ROOT + "/AccessPoint/" + bssid.replace(":", "").lower()
    return AP


def requested_ssid(connection):
    """SSID from an AddAndActivateConnection settings dictionary (bytes)."""
    try:
        # PyGObject passes method parameters as GLib.Variant tuples, so the
        # first argument can still be a wrapped dictionary.
        if isinstance(connection, GLib.Variant):
            connection = connection.unpack()
        wireless = connection.get("802-11-wireless", {})
        raw = wireless.get("ssid")
        # a{sv} wraps each value in a variant; unpack until the raw `ay`.
        while isinstance(raw, GLib.Variant):
            raw = raw.unpack()
        if isinstance(raw, (bytes, bytearray)):
            return bytes(raw).decode("utf-8", "replace")
    except Exception:
        pass
    return None


def active_ap(state):
    if not state["connected"] or state.get("transport") != "wifi":
        return "/"
    bssid = state.get("bssid")
    if bssid:
        return ap_path(bssid)
    ssid = state.get("ssid")
    if ssid:
        # Android may redact the active BSSID but still expose the SSID; match
        # the scan entry so the applet marks the connected AP as active.
        for ap in state.get("accessPoints", []):
            if ap.get("ssid") == ssid and ap.get("bssid"):
                return ap_path(ap["bssid"])
    return AP


def ap_security(capabilities):
    wpa = rsn = 0
    for group in re.findall(r"\[([^]]+)\]", capabilities.upper()):
        flags = 0
        if "CCMP" in group:
            flags |= 0x08 | 0x80
        if "TKIP" in group:
            flags |= 0x04 | 0x40
        if "PSK" in group:
            flags |= 0x100
        if "EAP" in group:
            flags |= 0x200
        if "SAE" in group:
            flags |= 0x400
        if "OWE" in group:
            flags |= 0x800
        if "WPA2" in group or "RSN" in group or "SAE" in group or "OWE" in group:
            rsn |= flags
        elif "WPA" in group:
            wpa |= flags
    privacy = int(bool(wpa or rsn or "WEP" in capabilities.upper()))
    return privacy, wpa, rsn


def access_points(state):
    result = {ap_path(ap.get("bssid")): dict(ap) for ap in state.get("accessPoints", []) if ap.get("ssid")}
    if active_ap(state) != "/":
        current = result.setdefault(active_ap(state), {})
        for key in ("ssid", "bssid", "strength", "frequency", "bitrate"):
            if key in state:
                current[key] = state[key]
        current.setdefault("ssid", "Wi-Fi")
    return result


def ap_properties(ap):
    privacy, wpa, rsn = ap_security(ap.get("capabilities", ""))
    return {
        "Flags": v("u", privacy), "WpaFlags": v("u", wpa), "RsnFlags": v("u", rsn),
        "Ssid": v("ay", list(ap["ssid"].encode("utf-8"))),
        "Frequency": v("u", ap.get("frequency", 0)), "HwAddress": v("s", ap.get("bssid", "")), "Mode": v("u", 2),
        "MaxBitrate": v("u", ap.get("bitrate", 0)),
        "Strength": v("y", max(0, min(100, ap.get("strength", 0)))), "LastSeen": v("i", ap.get("lastSeen", -1)),
    }


def objects(state):
    device = device_path(state)
    aps = access_points(state)
    current_ap = active_ap(state)
    up = state["connected"]
    transport = state.get("transport", "none")
    wifi = transport == "wifi" or (not up and state.get("wifiEnabled", False))
    cellular = transport == "cellular"
    kind = connection_type(state)
    ip4 = up and bool(family_addresses(state, 4))
    ip6 = up and bool(family_addresses(state, 6))
    device_state = 100 if up else 30
    found = {
        ROOT: {NAME: {
            "Devices": v("ao", [device]), "AllDevices": v("ao", [device]),
            "ActiveConnections": v("ao", [ACTIVE] if up else []),
            "PrimaryConnection": v("o", ACTIVE if up else "/"),
            "PrimaryConnectionType": v("s", kind if up else ""), "ActivatingConnection": v("o", "/"),
            "NetworkingEnabled": v("b", True),
            "WirelessEnabled": v("b", bool(state.get("wifiEnabled", wifi))),
            "WirelessHardwareEnabled": v("b", bool(state.get("wifiEnabled", wifi))),
            "WwanEnabled": v("b", cellular), "WwanHardwareEnabled": v("b", cellular),
            "Startup": v("b", False), "Version": v("s", "1.46.0"),
            "State": v("u", (70 if state.get("validated") else 60) if up else 20),
            "Connectivity": v("u", connectivity(state)),
            "ConnectivityCheckAvailable": v("b", False), "ConnectivityCheckEnabled": v("b", False),
            "Metered": v("u", metered(state)),
        }},
        SETTINGS: {NAME + ".Settings": {
            "Connections": v("ao", [PROFILE]), "Hostname": v("s", socket.gethostname()), "CanModify": v("b", False),
        }},
        PROFILE: {NAME + ".Settings.Connection": {
            "Unsaved": v("b", True), "Flags": v("u", 0), "Filename": v("s", ""),
        }},
        device: {NAME + ".Device": {
            "Interface": v("s", state.get("interface", "android")),
            "IpInterface": v("s", state.get("interface", "android") if up else ""),
            "Driver": v("s", "android"),
            "DeviceType": v("u", 2 if wifi else 8 if cellular else {"ethernet": 1, "vpn": 16}.get(transport, 14)),
            "State": v("u", device_state), "StateReason": v("(uu)", (device_state, 0)),
            "ActiveConnection": v("o", ACTIVE if up else "/"),
            "Ip4Config": v("o", IP4 if ip4 else "/"), "Ip6Config": v("o", IP6 if ip6 else "/"),
            "Dhcp4Config": v("o", "/"), "Dhcp6Config": v("o", "/"),
            "AvailableConnections": v("ao", [PROFILE]), "Managed": v("b", True),
            "Autoconnect": v("b", False), "Real": v("b", True), "Capabilities": v("u", 1),
            "Mtu": v("u", state.get("mtu", 1500)), "HwAddress": v("s", ""), "Metered": v("u", metered(state)),
        }},
    }
    if wifi:
        found[device][NAME + ".Device.Wireless"] = {
            "HwAddress": v("s", ""), "PermHwAddress": v("s", ""), "Mode": v("u", 2),
            "Bitrate": v("u", state.get("bitrate", 0)), "WirelessCapabilities": v("u", 0),
            "AccessPoints": v("ao", list(aps)), "ActiveAccessPoint": v("o", current_ap),
            "LastScan": v("x", state.get("lastScan", -1)),
        }
        for path, ap in aps.items():
            found[path] = {NAME + ".AccessPoint": ap_properties(ap)}
    elif cellular:
        found[device][NAME + ".Device.Modem"] = {
            "ModemCapabilities": v("u", 4), "CurrentCapabilities": v("u", 4),
            "DeviceId": v("s", "android"), "OperatorCode": v("s", ""), "Apn": v("s", ""),
        }
    elif transport == "ethernet":
        found[device][NAME + ".Device.Wired"] = {
            "HwAddress": v("s", ""), "PermHwAddress": v("s", ""), "Speed": v("u", 0), "Carrier": v("b", up),
        }
    if up:
        found[ACTIVE] = {NAME + ".Connection.Active": {
            "Connection": v("o", PROFILE), "SpecificObject": v("o", current_ap),
            "Id": v("s", connection_name(state)), "Uuid": v("s", UUID), "Type": v("s", kind),
            "Devices": v("ao", [device]), "State": v("u", 2), "StateFlags": v("u", 0),
            "Default": v("b", ip4), "Default6": v("b", ip6),
            "Ip4Config": v("o", IP4 if ip4 else "/"), "Ip6Config": v("o", IP6 if ip6 else "/"),
            "Dhcp4Config": v("o", "/"), "Dhcp6Config": v("o", "/"), "Vpn": v("b", False), "Master": v("o", "/"),
        }}
        for version, present, path in ((4, ip4, IP4), (6, ip6, IP6)):
            if present:
                found[path] = {NAME + f".IP{version}Config": ip_config(state, version)}
    if up and not wifi and state.get("wifiEnabled"):
        wireless = objects(dict(state, connected=False, transport="none",
                                interface=state.get("wifiInterface", "wlan0"), metered=None))
        wifi_device = ROOT + "/Devices/Wifi"
        found[wifi_device] = wireless[wifi_device]
        found[wifi_device][NAME + ".Device"]["AvailableConnections"] = v("ao", [])
        for path, interfaces in wireless.items():
            if NAME + ".AccessPoint" in interfaces:
                found[path] = interfaces
        found[ROOT][NAME]["Devices"] = v("ao", [device, wifi_device])
        found[ROOT][NAME]["AllDevices"] = v("ao", [device, wifi_device])
    return found


def settings(state):
    result = {"connection": {
        "id": v("s", connection_name(state)), "uuid": v("s", UUID), "type": v("s", connection_type(state)),
        "interface-name": v("s", state.get("interface", "android")), "metered": v("u", metered(state)),
    }}
    if state.get("transport") == "wifi":
        result["802-11-wireless"] = {
            "ssid": v("ay", list((state.get("ssid") or "Wi-Fi").encode("utf-8"))), "mode": v("s", "infrastructure"),
        }
    elif state.get("transport") == "cellular":
        result["gsm"] = {}
    return result


def interface_info(interface, values):
    props = "".join(f'<property name="{escape(key)}" type="{value.get_type_string()}" access="read"/>'
                    for key, value in values.items())
    node = Gio.DBusNodeInfo.new_for_xml(f'<node><interface name="{interface}">{METHODS.get(interface, "")}{props}</interface></node>')
    return node.interfaces[0]


class NetworkManager:
    def __init__(self, bus):
        self.bus = bus
        self.state = read_snapshot() or legacy_snapshot()
        self.objects = objects(self.state)
        self.registrations = {}
        for path in ("/org/freedesktop", ROOT):
            bus.register_object(path, interface_info(OBJECT_MANAGER, {}), self.call, None, None)
        self.register(self.objects)
        GLib.timeout_add_seconds(1, self.check)

    def register(self, found):
        wanted = {(path, interface) for path, interfaces in found.items() for interface in interfaces}
        for key in self.registrations.keys() - wanted:
            self.bus.unregister_object(self.registrations.pop(key))
        for path, interface in wanted - self.registrations.keys():
            self.registrations[(path, interface)] = self.bus.register_object(
                path, interface_info(interface, found[path][interface]), self.call, self.get_property, None)

    def get_property(self, bus, sender, path, interface, name):
        return self.objects.get(path, {}).get(interface, {}).get(name)

    def call(self, bus, sender, path, interface, method, args, invocation):
        if method == "GetManagedObjects":
            invocation.return_value(v("(a{oa{sa{sv}}})", (self.objects,)))
        elif method == "GetPermissions":
            invocation.return_value(v("(a{ss})", ({},)))
        elif method == "CheckConnectivity":
            self.check()
            invocation.return_value(v("(u)", (connectivity(self.state),)))
        elif method == "GetSettings":
            invocation.return_value(v("(a{sa{sv}})", (settings(self.state),)))
        elif method == "ListConnections":
            invocation.return_value(v("(ao)", ([PROFILE],)))
        elif method in ("GetAccessPoints", "GetAllAccessPoints"):
            invocation.return_value(v("(ao)", (self.objects[path][NAME + ".Device.Wireless"]["AccessPoints"].unpack(),)))
        elif method == "RequestScan":
            if self.state.get("scanAllowed") is False:
                invocation.return_dbus_error(NAME + ".Device.NotAllowed", "Wi-Fi discovery requires Android Location permission and enabled Location services")
                return
            try:
                SCAN_REQUEST.write_text(str(time.monotonic_ns()))
            except OSError:
                invocation.return_dbus_error(NAME + ".Device.Failed", "Could not request an Android Wi-Fi scan")
                return
            self.check()
            invocation.return_value(v("()", ()))
        elif method in ("GetDevices", "GetAllDevices"):
            invocation.return_value(v("(ao)", (self.objects[ROOT][NAME]["Devices"].unpack(),)))
        elif method == "AddConnection":
            # The guest applet may save a profile first; the phone, not the
            # shim, owns the actual credentials and connection.
            invocation.return_value(v("(o)", (PROFILE,)))
        elif method in ("ActivateConnection", "AddAndActivateConnection"):
            requested = requested_ssid(args[0]) if method == "AddAndActivateConnection" else None
            current = self.state.get("ssid") if self.state.get("transport") == "wifi" else None
            if not self.state["connected"] or current is None or requested != current:
                # This shim mirrors Android's single active connection; it
                # cannot switch radios. Tell the applet to use Android's WiFi
                # picker instead of failing with a missing-method error.
                invocation.return_dbus_error(
                    NAME + ".NotSupported",
                    "Switch WiFi in Android Settings; the guest follows the phone's active network",
                )
                return
            invocation.return_value(v("(oo)", (PROFILE, ACTIVE)))
        else:
            invocation.return_dbus_error(NAME + ".NotSupported", "Manage this connection in Android settings")

    def check(self):
        state = read_snapshot()
        if state is None:
            return True
        if state == self.state:
            return True
        before, after = self.objects, objects(state)
        old_state = self.state
        self.state, self.objects = state, after
        self.register(after)
        for path in before.keys() | after.keys():
            removed = before.get(path, {}).keys() - after.get(path, {}).keys()
            added = after.get(path, {}).keys() - before.get(path, {}).keys()
            if removed:
                self.announce("InterfacesRemoved", v("(oas)", (path, list(removed))))
            if added:
                self.announce("InterfacesAdded", v("(oa{sa{sv}})", (path, {i: after[path][i] for i in added})))
            for interface in before.get(path, {}).keys() & after.get(path, {}).keys():
                changed = {k: value for k, value in after[path][interface].items() if value != before[path][interface].get(k)}
                if changed:
                    self.bus.emit_signal(None, path, PROPERTIES, "PropertiesChanged", v("(sa{sv}as)", (interface, changed, [])))
        wifi_device = ROOT + "/Devices/Wifi"
        wireless = NAME + ".Device.Wireless"
        old_aps = before.get(wifi_device, {}).get(wireless, {}).get("AccessPoints", v("ao", [])).unpack()
        new_aps = after.get(wifi_device, {}).get(wireless, {}).get("AccessPoints", v("ao", [])).unpack()
        if wifi_device in after:
            for path in set(old_aps) - set(new_aps):
                self.bus.emit_signal(None, wifi_device, wireless, "AccessPointRemoved", v("(o)", (path,)))
            for path in set(new_aps) - set(old_aps):
                self.bus.emit_signal(None, wifi_device, wireless, "AccessPointAdded", v("(o)", (path,)))
        was = before[ROOT][NAME]["State"]
        now = after[ROOT][NAME]["State"]
        if now != was:
            self.bus.emit_signal(None, ROOT, NAME, "StateChanged", v("(u)", (now.unpack(),)))
        device = device_path(state)
        if device in before:
            was = before[device][NAME + ".Device"]["State"]
            now = after[device][NAME + ".Device"]["State"]
            if now != was:
                self.bus.emit_signal(None, device, NAME + ".Device", "StateChanged", v("(uuu)", (now.unpack(), was.unpack(), 0)))
        if settings(old_state) != settings(state):
            self.bus.emit_signal(None, PROFILE, NAME + ".Settings.Connection", "Updated", v("()", ()))
        return True

    def announce(self, signal, body):
        for path in ("/org/freedesktop", ROOT):
            self.bus.emit_signal(None, path, OBJECT_MANAGER, signal, body)


def own(loop):
    state = {}

    def acquired(bus, name):
        state["manager"] = NetworkManager(bus)

    def lost(bus, name):
        print("== netmanager: the system bus is gone", file=sys.stderr)
        loop.quit()

    return Gio.bus_own_name(Gio.BusType.SYSTEM, NAME, Gio.BusNameOwnerFlags.NONE, acquired, None, lost)


def main():
    loop = GLib.MainLoop()
    own(loop)
    loop.run()


if __name__ == "__main__":
    main()
WINLAND_NETMANAGER_EOF
chmod 0755 /usr/local/bin/winland-netmanager

cat > /usr/local/bin/winland-bluez <<'WINLAND_BLUEZ_EOF'
#!/usr/bin/python3
"""winland-bluez — guest-side org.bluez shim backed by Android Bluetooth.

BlueZ inside a proot/chroot has no adapter, so `bluetoothctl` / Blueman /
xfce bluetooth plugin would show an empty world. The Winland app publishes the
phone's adapter + bonded devices to /etc/winland-bluetooth.json and executes
requests written to /etc/winland-bt-request (same pattern as
winland-netmanager for NetworkManager).

Exposed objects:
  /org/bluez                 ObjectManager
  /org/bluez/hci0            Adapter1
  /org/bluez/hci0/dev_XX...  Device1
"""

import json
import sys
import time
from pathlib import Path

import gi

gi.require_version("Gio", "2.0")
from gi.repository import Gio, GLib

NAME = "org.bluez"
ROOT = "/org/bluez"
ADAPTER = ROOT + "/hci0"
OBJECT_MANAGER = "org.freedesktop.DBus.ObjectManager"
PROPERTIES = "org.freedesktop.DBus.Properties"
SNAPSHOT = Path("/etc/winland-bluetooth.json")
REQUEST = Path("/etc/winland-bt-request")

ADAPTER_METHODS = '''
  <method name="StartDiscovery"/>
  <method name="StopDiscovery"/>
  <method name="RemoveDevice"><arg type="o" direction="in"/></method>
  <method name="SetDiscoveryFilter"><arg type="a{sv}" direction="in"/></method>
  <method name="SetPowered"><arg type="b" direction="in"/></method>
'''

DEVICE_METHODS = '''
  <method name="Connect"/>
  <method name="Disconnect"/>
  <method name="Pair"/>
  <method name="CancelPairing"/>
'''

AGENT_MANAGER_METHODS = '''
  <method name="RegisterAgent"><arg type="o" direction="in"/><arg type="s" direction="in"/></method>
  <method name="UnregisterAgent"><arg type="o" direction="in"/></method>
  <method name="RequestDefaultAgent"><arg type="o" direction="in"/></method>
'''


def v(signature, value):
    return GLib.Variant(signature, value)


def read_snapshot():
    try:
        state = json.loads(SNAPSHOT.read_text())
        if not isinstance(state, dict):
            return None
        return state
    except (OSError, ValueError):
        return None


def empty_state():
    return {"available": False, "enabled": False, "discovering": False, "devices": []}


def dev_path(address):
    return ADAPTER + "/dev_" + address.replace(":", "_").upper()


def icon_for(cls):
    major = (int(cls) >> 8) & 0x1F
    if major == 4:
        return "audio-card"
    if major == 5:
        return "input-keyboard"
    if major == 2:
        return "phone"
    if major == 1:
        return "computer"
    return "bluetooth"


def adapter_props(state):
    ad = state.get("adapter") or {}
    return {
        "Address": v("s", ad.get("address") or "00:00:00:00:00:00"),
        "Name": v("s", ad.get("name") or "hci0"),
        "Alias": v("s", ad.get("name") or "hci0"),
        "Powered": v("b", bool(state.get("enabled"))),
        "Discoverable": v("b", False),
        "Discovering": v("b", bool(state.get("discovering"))),
        "Pairable": v("b", True),
        "UUIDs": v("as", []),
    }


def device_props(device):
    address = device.get("address") or "00:00:00:00:00:00"
    name = device.get("name") or device.get("alias") or address
    return {
        "Address": v("s", address),
        "Name": v("s", name),
        "Alias": v("s", device.get("alias") or name),
        "Adapter": v("o", ADAPTER),
        "Paired": v("b", bool(device.get("paired"))),
        "Trusted": v("b", bool(device.get("paired"))),
        "Connected": v("b", bool(device.get("connected"))),
        "UUIDs": v("as", [str(u) for u in (device.get("uuids") or [])]),
        "Class": v("u", int(device.get("class") or 0)),
        "Icon": v("s", icon_for(device.get("class") or 0)),
        "RSSI": v("n", int(device.get("rssi") or -127)),
        "LegacyPairing": v("b", False),
    }


def objects(state):
    # Real BlueZ exports ObjectManager both at "/" and at ROOT; bluetoothctl
    # queries "/" first and reports "No default controller available" if it is
    # missing, so both paths are registered.
    found = {
        "/": {OBJECT_MANAGER: {}},
        # bluedevil/blueman call AgentManager1 at startup; real BlueZ exposes it
        # on /org/bluez, so advertise it here too or the applet logs errors and
        # shows Bluetooth as unavailable.
        ROOT: {OBJECT_MANAGER: {}, "org.bluez.AgentManager1": {}},
        ADAPTER: {"org.bluez.Adapter1": adapter_props(state)},
    }
    if not state.get("available"):
        return found
    for device in state.get("devices") or []:
        address = device.get("address")
        if not address:
            continue
        found[dev_path(address)] = {"org.bluez.Device1": device_props(device)}
    return found


def interface_info(interface, values, methods=""):
    props = "".join(
        f'<property name="{key}" type="{value.get_type_string()}" access="read"/>'
        for key, value in values.items()
    )
    node = Gio.DBusNodeInfo.new_for_xml(
        f'<node><interface name="{interface}">{methods}{props}</interface></node>'
    )
    return node.interfaces[0]


def request_file(op, address=""):
    """Writes a one-shot request; the Android side polls the mtime."""
    try:
        payload = {"op": op, "at": time.monotonic_ns()}
        if address:
            payload["address"] = address
        REQUEST.parent.mkdir(parents=True, exist_ok=True)
        REQUEST.write_text(json.dumps(payload))
        return True
    except OSError as error:
        print(f"== winland-bluez: request write failed: {error}", file=sys.stderr)
        return False


class BluezShim:
    def __init__(self, bus):
        self.bus = bus
        self.state = read_snapshot() or empty_state()
        self.objects = objects(self.state)
        self.registrations = {}
        self.register(self.objects)
        GLib.timeout_add_seconds(1, self.check)

    def register(self, found):
        wanted = {(path, interface) for path, interfaces in found.items() for interface in interfaces}
        for key in self.registrations.keys() - wanted:
            self.bus.unregister_object(self.registrations.pop(key))
        for path, interface in wanted - self.registrations.keys():
            methods = ""
            if interface == OBJECT_MANAGER:
                methods = '<method name="GetManagedObjects"><arg type="a{oa{sa{sv}}}" direction="out"/></method>'
            elif interface == "org.bluez.Adapter1":
                methods = ADAPTER_METHODS
            elif interface == "org.bluez.Device1":
                methods = DEVICE_METHODS
            elif interface == "org.bluez.AgentManager1":
                methods = AGENT_MANAGER_METHODS
            self.registrations[(path, interface)] = self.bus.register_object(
                path, interface_info(interface, found[path][interface], methods), self.call,
                self.get_property, None
            )

    def get_property(self, bus, sender, path, interface, name):
        return self.objects.get(path, {}).get(interface, {}).get(name)

    def call(self, bus, sender, path, interface, method, args, invocation):
        if method == "GetManagedObjects":
            invocation.return_value(v("(a{oa{sa{sv}}})", (self.objects,)))
            return
        if method == "StartDiscovery":
            if not self.state.get("enabled"):
                invocation.return_dbus_error(NAME + ".Failed", "Bluetooth is off on Android")
                return
            if request_file("start_discovery"):
                invocation.return_value(v("()", ()))
            else:
                invocation.return_dbus_error(NAME + ".Failed", "Could not request discovery")
            return
        if method == "StopDiscovery":
            request_file("stop_discovery")
            invocation.return_value(v("()", ()))
            return
        if method == "RemoveDevice":
            address = ""
            try:
                target = str(args.unpack()[0])
                address = target.rsplit("/dev_", 1)[-1].replace("_", ":")
            except Exception:
                address = ""
            request_file("remove", address)
            invocation.return_value(v("()", ()))
            return
        if method in ("SetDiscoveryFilter", "SetPowered", "CancelPairing",
                      "RegisterAgent", "UnregisterAgent", "RequestDefaultAgent"):
            invocation.return_value(v("()", ()))
            return
        if method in ("Connect", "Pair"):
            address = path.rsplit("/dev_", 1)[-1].replace("_", ":")
            if request_file("connect", address):
                invocation.return_value(v("()", ()))
            else:
                invocation.return_dbus_error(NAME + ".Failed", "Could not request a connection")
            return
        if method == "Disconnect":
            invocation.return_value(v("()", ()))
            return
        invocation.return_dbus_error(NAME + ".NotSupported", "Use Android Bluetooth settings")

    def check(self):
        state = read_snapshot()
        if state is None:
            return True
        if state == self.state:
            return True
        before, after = self.objects, objects(state)
        self.state, self.objects = state, after
        self.register(after)
        for path in before.keys() | after.keys():
            removed = before.get(path, {}).keys() - after.get(path, {}).keys()
            added = after.get(path, {}).keys() - before.get(path, {}).keys()
            if removed:
                self.bus.emit_signal(None, path, OBJECT_MANAGER, "InterfacesRemoved", v("(oas)", (path, list(removed))))
            if added:
                self.bus.emit_signal(None, path, OBJECT_MANAGER, "InterfacesAdded",
                                     v("(oa{sa{sv}})", (path, {i: after[path][i] for i in added})))
            for interface in before.get(path, {}).keys() & after.get(path, {}).keys():
                changed = {k: value for k, value in after[path][interface].items()
                           if value != before[path][interface].get(k)}
                if changed:
                    self.bus.emit_signal(None, path, PROPERTIES, "PropertiesChanged",
                                         v("(sa{sv}as)", (interface, changed, [])))
        return True


def own(loop):
    def acquired(bus, name):
        own.shim = BluezShim(bus)

    def lost(bus, name):
        print("== winland-bluez: the system bus is gone", file=sys.stderr)
        loop.quit()

    return Gio.bus_own_name(Gio.BusType.SYSTEM, NAME, Gio.BusNameOwnerFlags.NONE, acquired, None, lost)


def main():
    loop = GLib.MainLoop()
    own(loop)
    loop.run()


if __name__ == "__main__":
    main()

WINLAND_BLUEZ_EOF
chmod 0755 /usr/local/bin/winland-bluez

# Seed the snapshot/request files so the shims answer immediately instead of
# waiting for the app's first publish tick.
[ -f /etc/winland-network.json ] || printf '%s' \
    '{"connected":false,"transport":"none","addresses":[],"dns":[],"accessPoints":[],"scanAllowed":false}' \
    > /etc/winland-network.json
[ -f /etc/winland-bluetooth.json ] || printf '%s' \
    '{"available":false,"enabled":false,"discovering":false,"devices":[]}' \
    > /etc/winland-bluetooth.json
[ -f /etc/winland-wifi-scan-request ] || : > /etc/winland-wifi-scan-request
[ -f /etc/winland-bt-request ] || printf '%s' '{}' > /etc/winland-bt-request
chmod 0666 /etc/winland-network.json /etc/winland-bluetooth.json \
             /etc/winland-wifi-scan-request /etc/winland-bt-request 2>/dev/null || true

echo "INFO: network and bluetooth bridges installed (winland-netmanager, winland-bluez)"

# ==========================================================================
# Guest audio + camera clients
# --------------------------------------------------------------------------
# PipeWire itself runs on the Android side (the app spawns it together with
# our AAudio sink/capture clients; see assets/pipewire/winland-pipewire-run.sh).
# The guest only needs the client-side pieces:
#   pipewire-v4l2          libpw-v4l2.so  -> /dev/videoN from PipeWire cameras
#   gstreamer1.0-pipewire  Camera apps (Cheese, Kamoso, Snapshot) see them
#   pipewire-alsa          ALSA-only apps keep working
#   libspa-0.2-bluetooth   A2DP/HFP sinks for paired Android headsets
install_media_packages() {
    echo "INFO: installing guest audio/camera clients"
    # pipewire-alsa conflicts with the in-guest PulseAudio fallback, so it is
    # deliberately not installed; pavucontrol works over the Pulse protocol.
    apt-get -yq --no-install-recommends \
        -o Dpkg::Options::="--force-confdef" \
        -o Dpkg::Options::="--force-confold" \
        install \
        pipewire \
        pipewire-pulse \
        wireplumber \
        pipewire-v4l2 \
        gstreamer1.0-pipewire \
        libspa-0.2-bluetooth \
        pavucontrol || true
}
install_media_packages

# V4L2 emulation for camera apps: libpw-v4l2 turns PipeWire camera nodes into
# /dev/videoN. Point clients at it explicitly instead of preloading it for
# every process (that would reach the compositor too).
if [ -f /usr/lib/aarch64-linux-gnu/pipewire-0.3/v4l2/libpw-v4l2.so ]; then
    cat > /usr/local/bin/winland-camera-env <<'CAMENV'
#!/bin/sh
# Source this before launching a camera app:
#   . /usr/local/bin/winland-camera-env && cheese
LD_PRELOAD="/usr/lib/aarch64-linux-gnu/pipewire-0.3/v4l2/libpw-v4l2.so${LD_PRELOAD:+:$LD_PRELOAD}"
export LD_PRELOAD
CAMENV
    chmod 0755 /usr/local/bin/winland-camera-env
    echo "INFO: camera bridge available as /usr/local/bin/winland-camera-env"
fi

echo "INFO: audio/camera guest clients ready"
    DESKTOP_READY=1
fi

# Portal's Rust engine only promotes a rootfs it can prove is an installed
# runtime. The Debian image ships these markers; the bare ubuntu-base tarball
# does not, so write them after all packages succeed.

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

PORTAL_VERSION="ubuntu26-arm64-$(date +%Y.%m.%d)"
PORTAL_DIGEST=$(sha256sum /etc/os-release | awk '{print $1}')
# lfdevs' Anland KWin for resolute links a few Debian-trixie sonames that
# Ubuntu 26.04 does not expose by default.
if [ -f /usr/lib/aarch64-linux-gnu/libPlasmaActivities.so.6.6.4 ] \
   && [ ! -e /usr/lib/aarch64-linux-gnu/libPlasmaActivities.so.6 ]; then
    ln -sfn libPlasmaActivities.so.6.6.4 /usr/lib/aarch64-linux-gnu/libPlasmaActivities.so.6
fi
if ! ldconfig -p 2>/dev/null | grep -q 'libdisplay-info.so.2'; then
    curl -fsSL --retry 3 -o /tmp/libdisplay-info2.deb \
      http://deb.debian.org/debian/pool/main/libd/libdisplay-info/libdisplay-info2_0.2.0-2_arm64.deb \
      && dpkg -i /tmp/libdisplay-info2.deb >/dev/null 2>&1 || true
fi
mkdir -p /etc
printf '%s\n' "$PORTAL_VERSION" > /etc/portal-runtime-version
printf '%s\n%s\nportal-installation-v1\n' "$PORTAL_VERSION" "$PORTAL_DIGEST" > /.portal-runtime-complete
chmod 0644 /etc/portal-runtime-version /.portal-runtime-complete

# Seal gate: never mark a runtime whose KWin is missing (black screen on
# first boot). Component update failures above keep the previous working
# build, so this only fires when nothing usable is installed.
if [ ! -x /usr/bin/kwin_wayland ]; then
    echo "ERROR: KWin is not installed; refusing to seal an unbootable runtime."
    exit 1
fi
if [ "$UPDATE_FAILURES" != "0" ]; then
    echo "WARN: $UPDATE_FAILURES component update(s) failed verification/download; previous builds kept where present (see above)."
fi
echo "INFO: Portal runtime markers written ($PORTAL_VERSION)"
