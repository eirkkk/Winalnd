#!/bin/bash
# Desktop Setup for Winland Server chroot

set -e

export PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
export DEBIAN_FRONTEND=noninteractive
export TMPDIR=/tmp
export TEMP=/tmp
export TMP=/tmp

# Ensure temporary/runtime dirs exist inside chroot for dpkg triggers
mkdir -p /tmp /var/tmp /run
chmod 1777 /tmp /var/tmp || true

# proot has no real udev daemon: "udevadm trigger" walks the whole host
# /sys through ptrace (~1-2 min per call), and some postinsts (e.g.
# libfprint-2-2, ~400 trigger calls) effectively hang Setup forever.
# Install a stub that silently succeeds for "trigger", delegating the rest.
if [ -x /usr/bin/udevadm ] && [ ! -x /usr/bin/udevadm.real-winland ]; then
    mv /usr/bin/udevadm /usr/bin/udevadm.real-winland 2>/dev/null || true
fi
if [ -x /usr/bin/udevadm.real-winland ]; then
    cat > /usr/bin/udevadm <<'UDEVSTUB'
#!/bin/sh
if [ "$1" = "trigger" ]; then exit 0; fi
exec /usr/bin/udevadm.real-winland "$@"
UDEVSTUB
    chmod 755 /usr/bin/udevadm
    cp /usr/bin/udevadm /usr/local/bin/udevadm 2>/dev/null || true
    chmod 755 /usr/local/bin/udevadm 2>/dev/null || true
fi

if ! command -v apt-get >/dev/null 2>&1; then
    echo "ERROR: apt-get not found in rootfs. Extraction appears incomplete/corrupted."
    exit 1
fi

apt-get -yq update

install_desktop_packages() {
    apt-get -yq \
        -o Dpkg::Options::="--force-confdef" \
        -o Dpkg::Options::="--force-confold" \
        install \
        sudo \
        libwayland-client0 \
        labwc \
        xwayland \
        dbus-x11 \
        pulseaudio \
        pulseaudio-utils \
        wlr-randr
}

enable_xfce_wayland_experimental() {
    echo "INFO: installing XFCE"
    apt-get -yq update || true
    apt-get -yq install software-properties-common || true
    apt-get -yq \
        -o Dpkg::Options::="--force-confdef" \
        -o Dpkg::Options::="--force-confold" \
        install \
        labwc xfce4* xfce4-goodies xfce4-terminal || true
}

if ! install_desktop_packages; then
    echo "WARN: apt install failed, attempting recovery..."
    dpkg --configure -a || true
    apt-get -yq -f install || true
    install_desktop_packages
fi

enable_xfce_wayland_experimental

mkdir -p /etc/xdg/labwc
cat > /etc/xdg/labwc/autostart <<'EOF_AUTOSTART'
#!/bin/bash
EOF_AUTOSTART
chmod +x /etc/xdg/labwc/autostart

RUNTIME_DIR="/tmp/xdg-runtime"
XDG_RUNTIME_DIR_VAL="/tmp"
PULSE_SERVER_VAL="unix:/tmp/pulse-socket"
mkdir -p "$RUNTIME_DIR"
chmod 700 "$RUNTIME_DIR"

export DISPLAY=:0
export WAYLAND_DISPLAY=wayland-0
export XDG_RUNTIME_DIR="$XDG_RUNTIME_DIR_VAL"
export XCURSOR_PATH=/usr/share/icons
export XCURSOR_THEME=default
export QT_QPA_PLATFORM=wayland
export GDK_BACKEND=wayland
export SDL_VIDEODRIVER=wayland
export PULSE_SERVER="$PULSE_SERVER_VAL"

# Idempotent profile install: guard appends so re-runs never duplicate.
PROFILE_BLOCK="winland-env-begin"
install_profile_block() {
    _file="$1"
    if grep -q "$PROFILE_BLOCK" "$_file" 2>/dev/null; then
        sed -i "/$PROFILE_BLOCK/,/winland-env-end/d" "$_file"
    fi
    cat >> "$_file" <<EOF_BLOCK
# $PROFILE_BLOCK
export DISPLAY=:0
export PULSE_SERVER=$PULSE_SERVER_VAL
export WAYLAND_DISPLAY=wayland-0
export XDG_RUNTIME_DIR=$XDG_RUNTIME_DIR_VAL
export XCURSOR_PATH=/usr/share/icons
export XCURSOR_THEME=default
export QT_QPA_PLATFORM=wayland
export GDK_BACKEND=wayland
export SDL_VIDEODRIVER=wayland
# winland-env-end
EOF_BLOCK
}
install_profile_block /root/.bashrc
install_profile_block /etc/profile

echo "Setup Finished. Xfce Wayland (LabWC) environment is ready natively."
