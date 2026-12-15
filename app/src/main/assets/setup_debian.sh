#!/bin/bash
# Winland setup for the Portal Debian 13 ARM64 runtime.
#
# Unlike the Ubuntu minimal rootfs, this tarball is already a complete Portal
# desktop: patched Anland KWin, KDE Plasma, guest services, Mesa/Turnip,
# PackageKit/polkit and the `desktop` account are inside it. We therefore only
# add Winland's compatibility layer instead of reinstalling a desktop (which
# would overwrite the Portal-patched binaries). NetworkManager/BlueZ are not
# part of Portal's image: Winland installs its own D-Bus shims for them.

export PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
export DEBIAN_FRONTEND=noninteractive
set +e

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

DESKTOP_USER=winland
DESKTOP_PASS=123456

echo "INFO: Portal Debian runtime detected - applying Winland compatibility layer"

# Portal's pre-launch check requires its session state to be private to uid 1000.
mkdir -p /var/lib/localdesktop/session 2>/dev/null || true
chown -R 1000:1000 /var/lib/localdesktop 2>/dev/null || true
chmod 0700 /var/lib/localdesktop/session 2>/dev/null || true

# The session always runs uid 1000 as `winland`. Portal ships `desktop` as uid
# 1000; rename it so our session script finds the expected account and home.
if id desktop >/dev/null 2>&1 && ! id "$DESKTOP_USER" >/dev/null 2>&1; then
    groupmod -n "$DESKTOP_USER" desktop 2>/dev/null || true
    # -l/-d without -m: proot's usermod cannot move directories reliably, and
    # prepareGuestDirs has already created an empty /home/winland. Rename the
    # account, then move the Portal home into place ourselves.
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
    useradd -m -u 1000 -s /bin/bash -G sudo,audio,video,plugdev,input,netdev "$DESKTOP_USER" 2>/dev/null \
        || useradd -m -s /bin/bash "$DESKTOP_USER" 2>/dev/null || true
fi
# Keep the desktop account in the administrative/graphics groups even when it
# was renamed from Portal's `desktop` user (usermod keeps them, but an older
# rootfs may lack some).
for _g in sudo audio video plugdev input netdev; do
    getent group "$_g" >/dev/null 2>&1 && usermod -aG "$_g" "$DESKTOP_USER" 2>/dev/null || true
done
printf '%s:%s\n' "$DESKTOP_USER" "$DESKTOP_PASS" | chpasswd 2>/dev/null || true
echo "root:$DESKTOP_PASS" | chpasswd 2>/dev/null || true
# Portal's own setup stage 11 calls getpwnam("desktop"); keep the legacy
# account as a uid-1000 alias while our session still logs in as winland.
grep -q '^desktop:' /etc/passwd || printf 'desktop:x:1000:1000:desktop:/home/desktop:/bin/bash\n' >> /etc/passwd
grep -q '^desktop:' /etc/group || printf 'desktop:x:1000:\n' >> /etc/group
[ -d /home/desktop ] || mkdir -p /home/desktop 2>/dev/null || true
chmod 0644 /etc/passwd /etc/group 2>/dev/null || true

# Portal runs pam-auth-update on every repaired install: the image ships
# /etc/pam.d/sudo but not the common-* stack, so sudo dies with
# "unable to initialize PAM: Critical error".
if [ ! -f /etc/pam.d/common-auth ] && [ -x /usr/sbin/pam-auth-update ]; then
    DEBIAN_FRONTEND=noninteractive /usr/sbin/pam-auth-update --package --force >/dev/null 2>&1 || true
fi

# sudo setuid bit and /etc/sudoers.d/90-winland are installed HOST-SIDE by
# ProotScriptBuilder (chmod/chown inside proot are faked and leave sudo
# complaining "must be owned by uid 0 and have the setuid bit set").

# Polkit rule: the desktop account may administer the machine without a prompt.
mkdir -p /usr/share/polkit-1/rules.d
cat > /usr/share/polkit-1/rules.d/50-winland.rules <<'EOF_POL'
polkit.addRule(function(action, subject) {
    if (subject.isInGroup("sudo"))
        return polkit.Result.YES;
});
EOF_POL
chmod 0644 /usr/share/polkit-1/rules.d/50-winland.rules

# Winland device bridges (NetworkManager + BlueZ over D-Bus). Portal's image
# ships neither daemon: the app publishes Android state as JSON and these
# guest shims expose it as the real org.freedesktop.NetworkManager / org.bluez
# so nm-applet, nmcli, bluetoothctl and Blueman just work.
mkdir -p /usr/local/share /usr/share/winland/system-services /run/dbus /etc
cat > /usr/local/share/winland-system-bus.conf <<'EOF_BUS'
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
EOF_BUS
chmod 0644 /usr/local/share/winland-system-bus.conf

# Shims are bound into the guest by the app (guest-libs). Install them where
# the private system bus can activate them.
for _shim in winland-netmanager winland-bluez; do
    if [ -f "/usr/local/lib/winland-guest/$_shim" ]; then
        cp "/usr/local/lib/winland-guest/$_shim" "/usr/local/bin/$_shim"
        chmod 0755 "/usr/local/bin/$_shim"
    fi
done
cat > /usr/share/winland/system-services/org.freedesktop.NetworkManager.service <<'EOF_NMSVC'
[D-BUS Service]
Name=org.freedesktop.NetworkManager
Exec=/usr/local/bin/winland-netmanager
EOF_NMSVC
cat > /usr/share/winland/system-services/org.bluez.service <<'EOF_BLUESVC'
[D-BUS Service]
Name=org.bluez
Exec=/usr/local/bin/winland-bluez
EOF_BLUESVC
cat > /usr/share/winland/system-services/org.blueman.Mechanism.service <<'EOF_MECHSVC'
[D-BUS Service]
Name=org.blueman.Mechanism
Exec=/usr/libexec/blueman-mechanism
EOF_MECHSVC

# PackageKit/PolicyKit: publish the distro service files on our private bus and
# strip SystemdService= (dbus-daemon has to activate them directly).
for _svc in org.freedesktop.PolicyKit1 org.freedesktop.PackageKit; do
    if [ -f "/usr/share/dbus-1/system-services/$_svc.service" ] \
        && [ ! -f "/usr/share/winland/system-services/$_svc.service" ]; then
        cp "/usr/share/dbus-1/system-services/$_svc.service" "/usr/share/winland/system-services/$_svc.service" 2>/dev/null || true
    fi
    if [ -f "/usr/share/winland/system-services/$_svc.service" ]; then
        sed -i '/^SystemdService=/d' "/usr/share/winland/system-services/$_svc.service"
    fi
done

# No systemd in the guest: package postinst scripts must not try to start
# services (policy-rc.d 101 means "do not start").
cat > /usr/sbin/policy-rc.d <<'EOF_POLICY'
#!/bin/sh
exit 101
EOF_POLICY
chmod 0755 /usr/sbin/policy-rc.d

# The shims are Python/GObject, and the tray applets are separate packages.
# Portal's minimal image omits them; install once from Debian. apt update is
# mandatory: the image ships only partial lists, and without it every
# `apt install` reports "Unable to locate package".
rm -f /var/lib/dpkg/lock /var/lib/dpkg/lock-frontend \
      /var/lib/apt/lists/lock /var/cache/apt/archives/lock 2>/dev/null || true
echo "INFO: apt update (NetworkManager/BlueZ bridge packages)"
apt-get -yq -o Acquire::http::Timeout=25 -o Acquire::Retries=1 update >/dev/null 2>&1 || \
    echo "WARN: apt update failed; trying cached package lists"
apt-get -yq --fix-broken install >/dev/null 2>&1 || true
# Keep Portal's pinned libc: the live trixie repo has a newer revision and
# apt otherwise tries to upgrade it, which breaks the pinned KWin stack.
LIBC_VERSION=$(dpkg-query -W -f='${Version}' libc6 2>/dev/null || true)
APT_PINS=""
[ -n "$LIBC_VERSION" ] && APT_PINS="libc6=$LIBC_VERSION"
apt-get -yq -o Dpkg::Options::="--force-confdef" -o Dpkg::Options::="--force-confold" \
    install --no-install-recommends --allow-downgrades $APT_PINS \
    python3-gi gir1.2-glib-2.0 \
    network-manager network-manager-gnome libnm0 libnma0 \
    bluez bluez-tools blueman >/dev/null 2>&1 || \
    echo "WARN: bridge package install failed; shims stay installed but inactive"
# Blueman's mechanism logs through syslog (/dev/log), which does not exist in
# the guest; keep it from stalling activation.
if [ -f /usr/libexec/blueman-mechanism ]; then
    sed -i 's/create_logger(log_level, "blueman-mechanism", syslog=True)/create_logger(log_level, "blueman-mechanism", syslog=False)/' /usr/libexec/blueman-mechanism 2>/dev/null || true
fi

# Anland relay daemon. Portal's Debian image has the patched KWin backend but
# no guest daemon; our host-side consumer needs a listener at the shared
# socket. Build it from the sources staged by the app (glibc binary).
if ! command -v anland >/dev/null 2>&1; then
    # Preferred: the APK ships a statically linked daemon so Setup never
    # depends on apt/gcc (Portal's pinned Debian packages conflict with the
    # current trixie repo, so `apt-get install gcc` fails on a fresh image).
    if [ -f /usr/local/lib/winland-guest/anland-static ]; then
        cp /usr/local/lib/winland-guest/anland-static /usr/local/bin/anland 2>/dev/null || true
        chmod 0755 /usr/local/bin/anland 2>/dev/null || true
        [ -x /usr/local/bin/anland ] && echo "INFO: installed bundled Anland daemon"
    fi
fi
if ! command -v anland >/dev/null 2>&1; then
    echo "INFO: building the Anland relay daemon in the guest"
    src=/usr/local/src/winland-anland
    mkdir -p "$src/common" "$src/libdisplay_daemon"
    for f in anland.c common/protocol.h common/socket_utils.c common/socket_utils.h \
             libdisplay_daemon/display_daemon.c libdisplay_daemon/display_daemon.h; do
        _base=$(basename "$f")
        case "$f" in
            common/*) _dest="$src/common/$_base" ;;
            libdisplay_daemon/*) _dest="$src/libdisplay_daemon/$_base" ;;
            *) _dest="$src/$_base" ;;
        esac
        if [ "$f" = "anland.c" ]; then _asset="anland.c"; else _asset="anland-${_base}"; fi
        [ -f "$_dest" ] || cp "/usr/local/lib/winland-guest/${_asset}" "$_dest" 2>/dev/null || true
    done
    if [ -f "$src/anland.c" ] && [ -f "$src/libdisplay_daemon/display_daemon.c" ]; then
        ( cd "$src" && cc -O2 -std=c11 -Wall -o /usr/local/bin/anland \
            anland.c libdisplay_daemon/display_daemon.c common/socket_utils.c \
            -I. ) >/tmp/anland-build.log 2>&1 || true
        if [ -x /usr/local/bin/anland ]; then
            chmod 0755 /usr/local/bin/anland
            echo "INFO: Anland daemon built at /usr/local/bin/anland"
        else
            echo "WARN: Anland daemon build failed; see /tmp/anland-build.log"
        fi
    fi
fi

# Tray applets for both bridges (Plasma's StatusNotifier host picks them up).
mkdir -p "/home/$DESKTOP_USER/.config/autostart"
cat > "/home/$DESKTOP_USER/.config/autostart/winland-nm-applet.desktop" <<'EOF_NMDESK'
[Desktop Entry]
Type=Application
Name=NetworkManager tray icon
Exec=nm-applet --no-agent
X-KDE-AutostartScript=true
OnlyShowIn=KDE;
EOF_NMDESK
cat > "/home/$DESKTOP_USER/.config/autostart/winland-blueman.desktop" <<'EOF_BTDESK'
[Desktop Entry]
Type=Application
Name=Bluetooth tray icon
Exec=blueman-applet
X-KDE-AutostartScript=true
OnlyShowIn=KDE;
EOF_BTDESK
chmod 0644 "/home/$DESKTOP_USER/.config/autostart/"*.desktop 2>/dev/null || true
[ -f /etc/winland-network.json ] || printf '%s' \
    '{"state":"disconnected","connectivity":0,"wifi_enabled":false,"wifi_devices":[],"access_points":[]}' \
    > /etc/winland-network.json
[ -f /etc/winland-bluetooth.json ] || printf '%s' \
    '{"enabled":false,"adapter":null,"devices":[]}' > /etc/winland-bluetooth.json
chmod 0666 /etc/winland-network.json /etc/winland-bluetooth.json 2>/dev/null || true

# PackageKit has no systemd here: let dbus-daemon activate it directly.
if [ -f /usr/share/winland/system-services/org.freedesktop.PackageKit.service ]; then
    sed -i '/^SystemdService=/d' /usr/share/winland/system-services/org.freedesktop.PackageKit.service
fi
for f in /usr/share/dbus-1/services/org.bluez.obex.service \
         /usr/share/dbus-1/services/org.gnome.evolution.dataserver.Sources5.service; do
    [ -f "$f" ] && mv "$f" "$f.disabled" 2>/dev/null
done

# PATH and shell startup: a broken bashrc must never hide guest commands again.
cat > /etc/bash.bashrc <<'EOF_BASHRC'
case ":${PATH}:" in
    *:/usr/bin:*) ;;
    *) export PATH="/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin${PATH:+:${PATH}}" ;;
esac
[ -n "${PS1-}" ] && shopt -s checkwinsize 2>/dev/null || true
EOF_BASHRC
chmod 0644 /etc/bash.bashrc
if [ -f /etc/profile ] && ! head -1 /etc/profile | grep -q '^export PATH='; then
    sed -i '1i export PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin' /etc/profile
fi
mkdir -p "/home/$DESKTOP_USER/.config" "/home/$DESKTOP_USER/.local/share/konsole"
cat > "/home/$DESKTOP_USER/.bashrc" <<'EOF_USERBASH'
case ":${PATH}:" in
    *:/usr/bin:*) ;;
    *) export PATH="/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin${PATH:+:${PATH}}" ;;
esac
EOF_USERBASH
chmod 0644 "/home/$DESKTOP_USER/.bashrc"
chown -R "$DESKTOP_USER":"$DESKTOP_USER" "/home/$DESKTOP_USER" 2>/dev/null || true

# Screen must never auto-lock (no authentication agent in this container).
cat > "/home/$DESKTOP_USER/.config/kscreenlockerrc" <<'EOF_LOCK'
[Daemon]
Timeout=0
Autolock=false
LockOnResume=false
EOF_LOCK
chmod 0644 "/home/$DESKTOP_USER/.config/kscreenlockerrc"

# Portal's pinned KGSL Mesa (same 26.3 build the app binds at session start).
# A stock Debian trixie rootfs has no kgsl winsys, so keep the rootfs fallback
# in sync with the Kotlin/Rust pin. The app normally binds its verified layer;
# this only repairs a rootfs that lost it.
PORTAL_MESA_URL="https://github.com/Retrorerr/Portal/releases/download/mesa-26.3.0-devel-portal-20261126/mesa-for-android-container_26.3.0-devel-20260824_debian_trixie_arm64.tar.gz"
PORTAL_MESA_TAR=/tmp/portal-mesa.tar.gz
if [ ! -f /usr/lib/aarch64-linux-gnu/libgallium-26.3.0-devel.so ] || \
   [ ! -f /usr/lib/aarch64-linux-gnu/dri/kgsl_dri.so ]; then
    if [ -s "$PORTAL_MESA_TAR" ]; then
        echo "INFO: using bundled Portal Mesa runtime ($PORTAL_MESA_TAR)"
    elif command -v curl >/dev/null 2>&1; then
        curl -fsSL "$PORTAL_MESA_URL" -o "$PORTAL_MESA_TAR" || echo "WARN: curl failed"
    elif command -v wget >/dev/null 2>&1; then
        wget -q "$PORTAL_MESA_URL" -O "$PORTAL_MESA_TAR" || echo "WARN: wget failed"
    fi
    if [ -s "$PORTAL_MESA_TAR" ]; then
        if gzip -t "$PORTAL_MESA_TAR" >/dev/null 2>&1; then
            tar -xzf "$PORTAL_MESA_TAR" -C / || echo "WARN: Portal Mesa extract failed"
        else
            tar -xf "$PORTAL_MESA_TAR" -C / || echo "WARN: Portal Mesa extract failed"
        fi
        rm -f "$PORTAL_MESA_TAR"
        ldconfig >/dev/null 2>&1 || true
        echo "INFO: Portal KGSL Mesa provisioned"
    else
        echo "WARN: Portal Mesa download failed - session uses the bound layer"
    fi
fi

# File manager: avoid Baloo's D-Bus activation on Dolphin's first launch and
# give first-run Qt/Plasma work more headroom before KWin calls it hung.
mkdir -p "/home/$DESKTOP_USER/.config"
cat > "/home/$DESKTOP_USER/.config/baloofilerc" <<'EOF_BALOO'
[Basic Settings]
Indexing-Enabled=false
EOF_BALOO
if [ -f "/home/$DESKTOP_USER/.config/kwinrc" ] && \
   ! grep -q '^KillPingTimeout=' "/home/$DESKTOP_USER/.config/kwinrc" 2>/dev/null; then
    printf '\n[General]\nKillPingTimeout=30000\n' >> "/home/$DESKTOP_USER/.config/kwinrc"
fi
# Dolphin: no blocking preview/KIO probes on first launch or on the slow
# phone-storage Places entry.
_DOLPHIN="/home/$DESKTOP_USER/.config/dolphinrc"
touch "$_DOLPHIN" 2>/dev/null || true
grep -q '^ShowPreview=' "$_DOLPHIN" 2>/dev/null || printf '\n[General]\nShowPreview=false\n' >> "$_DOLPHIN"
grep -q '^MaximumRemoteSize=' "$_DOLPHIN" 2>/dev/null || printf '\n[PreviewSettings]\nMaximumRemoteSize=0\n' >> "$_DOLPHIN"
grep -q '^RememberOpenedTabs=' "$_DOLPHIN" 2>/dev/null || printf '\n[General]\nRememberOpenedTabs=false\n' >> "$_DOLPHIN"

# One scale for X11 and Wayland clients.
if command -v kwriteconfig6 >/dev/null 2>&1; then
    kwriteconfig6 --file kwinrc --group Xwayland --key Scale 1 >/dev/null 2>&1 || true
fi

# AppStream metadata (Discover) - Debian's DEP-11 data lives in apt lists.
if command -v appstreamcli >/dev/null 2>&1; then
    appstreamcli refresh --source=os --force >/dev/null 2>&1 &
fi

echo "INFO: Portal Debian runtime compatibility layer applied"
