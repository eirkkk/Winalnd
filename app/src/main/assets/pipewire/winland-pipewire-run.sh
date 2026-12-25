#!/system/bin/sh
# winland-pipewire-run.sh — run the Android-native PipeWire stack that feeds
# the guest desktop's audio and cameras.
#
# Ported from Winland's `pipewire_standalone_aaudio.rs` orchestration and
# rewritten as a shell script so it needs no Rust rebuild to tweak.
#
# Layout (all paths are given by the app through the environment):
#   WINLAND_ROOTFS  guest rootfs
#   WINLAND_LIB     app native lib dir    -> our sink/capture clients live here
#   WINLAND_BIN     dir with pipewire/wireplumber/pipewire-pulse executables
#   WINLAND_STATE   app files dir         -> configs, logs and pid files
#   WINLAND_RUNTIME guest-visible /tmp    -> <filesDir>/tmp, bound as /tmp in
#                                           the session proot. Putting the
#                                           sockets in <rootfs>/tmp made KDE's
#                                           Sound KCM report "Connection to the
#                                           Sound Service Lost": the guest's
#                                           /tmp is the bind, not rootfs/tmp.
#
# Sockets the guest uses (inside its own /tmp):
#   /tmp/pipewire-0     PipeWire native socket
#   /tmp/pulse/native   PulseAudio-protocol socket (pipewire-pulse)
#
# Usage: winland-pipewire-run.sh start|stop|status
set -u

ROOTFS="${WINLAND_ROOTFS:?WINLAND_ROOTFS is required}"
LIBDIR="${WINLAND_LIB:?WINLAND_LIB is required}"
BINDIR="${WINLAND_BIN:-}"
STATE="${WINLAND_STATE:?WINLAND_STATE is required}"

# Default kept for standalone/manual runs; the app always passes filesDir/tmp,
# which is the directory the guest sees mounted at /tmp.
RUNTIME="${WINLAND_RUNTIME:-$ROOTFS/tmp}"
CONFIG="$STATE/config"
SPA="$STATE/spa-0.2"
LOG="$STATE/pipewire.log"
PULSE_DIR="$RUNTIME/pulse"
SINK="$LIBDIR/libwinland-pipewire-aaudio-sink.so"
CAPTURE="$LIBDIR/libwinland-pipewire-capture.so"

say() { echo "winland-pipewire: $*" >>"$LOG"; }

alive() {
    [ -f "$1" ] || return 1
    pid="$(cat "$1" 2>/dev/null)"
    [ -n "$pid" ] && kill -0 "$pid" 2>/dev/null
}

find_bin() {
    # Winland packages the daemons as flat `lib*_exec.so` files: Android only
    # extracts *.so from the APK into nativeLibraryDir, and that is the one
    # directory the app may execute from without a world-readable prefix.
    case "$1" in
        pipewire)       exec_name=libpipewire_exec.so ;;
        pipewire-pulse) exec_name=libpipewire_pulse_exec.so ;;
        wireplumber)    exec_name=libwireplumber_exec.so ;;
        *)              exec_name="$1" ;;
    esac
    PREFIX="${WINLAND_PREFIX:-/data/data/com.termux/files/usr}"
    for candidate in "$LIBDIR/$exec_name" "$BINDIR/$1" "$BINDIR/$exec_name" "$PREFIX/bin/$1"; do
        [ -n "$candidate" ] && [ -x "$candidate" ] && { echo "$candidate"; return 0; }
    done
    FOUND="$(command -v "$1" 2>/dev/null)"
    [ -n "$FOUND" ] && { echo "$FOUND"; return 0; }
    return 1
}

# WirePlumber needs its policy/script share tree. The app copies the tar out
# of the APK into STATE; unpack it once.
prepare_wireplumber() {
    [ -f "$STATE/wireplumber-share.tar" ] || return 0
    if [ ! -f "$STATE/share/wireplumber/wireplumber.conf" ]; then
        mkdir -p "$STATE/share" || return 1
        tar -xf "$STATE/wireplumber-share.tar" -C "$STATE/share" >/dev/null 2>&1 || return 1
    fi
    return 0
}

# PipeWire/SPA resolve factory names through subdirectories of SPA_PLUGIN_DIR.
prepare_spa() {
    mkdir -p "$SPA/support" "$SPA/audioconvert" "$SPA/audiomixer" || return 1
    for pair in "support:libspa-support.so" \
                "audioconvert:libspa-audioconvert.so" \
                "audiomixer:libspa-audiomixer.so"; do
        sub="${pair%%:*}"; lib="${pair#*:}"
        [ -f "$LIBDIR/$lib" ] || continue
        rm -f "$SPA/$sub/$lib"
        ln -s "$LIBDIR/$lib" "$SPA/$sub/$lib" 2>/dev/null || true
    done
    return 0
}

write_configs() {
    mkdir -p "$CONFIG" "$PULSE_DIR" "$RUNTIME" || return 1
    chmod 700 "$RUNTIME" 2>/dev/null || true

    if [ -n "${WIREPLUMBER:-}" ]; then
        POLICY=""
    else
        POLICY='    { name = libpipewire-module-session-manager flags = [ ifexists nofail ] }'
    fi

    cat >"$CONFIG/winland-pipewire.conf" <<EOF
# Winland PipeWire daemon config (standalone, no system session manager).
context.properties = {
    core.daemon = true
    core.name = pipewire-0
    mem.warn-mlock = false
    default.clock.rate = 48000
    default.clock.allowed-rates = [ 48000 ]
    default.clock.quantum = 256
    link.max-buffers = 16
}
context.spa-libs = {
    support.* = support/libspa-support
    audio.convert.* = audioconvert/libspa-audioconvert
    audio.adapt = audioconvert/libspa-audioconvert
    audio.mixer.* = audiomixer/libspa-audiomixer
}
context.modules = [
    { name = libpipewire-module-rt flags = [ ifexists nofail ] }
    { name = libpipewire-module-protocol-native }
    { name = libpipewire-module-profiler flags = [ ifexists nofail ] }
    { name = libpipewire-module-metadata }
    { name = libpipewire-module-spa-device-factory }
    { name = libpipewire-module-spa-node-factory }
    { name = libpipewire-module-client-node }
    { name = libpipewire-module-client-device }
    { name = libpipewire-module-access args = {
        access.socket = {
            pipewire-0 = "unrestricted"
            pipewire-0-manager = "unrestricted"
        }
    } }
    { name = libpipewire-module-adapter }
    { name = libpipewire-module-link-factory }
$POLICY
]
context.objects = [
    # Dummy driver keeps the graph alive while the AAudio sink restarts.
    { factory = spa-node-factory
      args = { factory.name = support.node.driver node.name = Winland-Dummy
               priority.driver = 200000 node.group = pipewire.dummy
               node.sync-group = sync.dummy } }
    # Silent standby sink: while the Android-side AAudio sink is being
    # restarted (route change, background), open streams wait here instead of
    # failing with "no target node available" and disconnecting.
    { factory = adapter
      args = { factory.name = support.null-audio-sink
               node.name = winland-audio-standby
               node.description = "Winland Audio (standby)"
               media.class = Audio/Sink
               audio.position = [ FL FR ]
               audio.rate = 48000
               priority.session = -1
               priority.driver = -1 } }
]
EOF

    cat >"$CONFIG/winland-pipewire-pulse.conf" <<EOF
# PipeWire's PulseAudio-protocol front door: the guest's PULSE_SERVER target.
context.properties = { mem.warn-mlock = false }
context.spa-libs = {
    support.* = support/libspa-support
    audio.convert.* = audioconvert/libspa-audioconvert
    audio.adapt = audioconvert/libspa-audioconvert
    audio.mixer.* = audiomixer/libspa-audiomixer
}
context.modules = [
    { name = libpipewire-module-rt flags = [ ifexists nofail ] }
    { name = libpipewire-module-protocol-native }
    { name = libpipewire-module-client-node }
    { name = libpipewire-module-adapter }
    { name = libpipewire-module-metadata }
    { name = libpipewire-module-protocol-pulse }
]
pulse.properties = {
    server.address = [ "unix:$PULSE_DIR/native" ]
    pulse.allow-module-loading = false
    pulse.min.req = 256/48000
    pulse.default.req = 960/48000
    pulse.min.quantum = 256/48000
    pulse.idle.timeout = 0
}
stream.properties = { node.autoconnect = true resample.quality = 4 }

# Peak meters (Plasma's volume applet, pavucontrol) follow the default
# source, which is the microphone. Passive: they read it while something
# else records but never keep Android's mic indicator on by themselves.
stream.rules = [
    { matches = [ { stream.monitor = true } ]
      actions = { update-props = { node.passive = true } } }
]
pulse.cmd = [ ]
pulse.rules = [ ]
EOF

    cat >"$CONFIG/client.conf" <<EOF
# Client config handed to our own sink/capture processes.
context.properties = { application.name = winland-pipewire }
context.spa-libs = {
    support.* = support/libspa-support
    audio.convert.* = audioconvert/libspa-audioconvert
}
context.modules = [
    { name = libpipewire-module-protocol-native }
    { name = libpipewire-module-client-node }
    { name = libpipewire-module-adapter }
]
EOF
    return 0
}

exports() {
    export HOME="$STATE"
    export XDG_RUNTIME_DIR="$RUNTIME"
    export PIPEWIRE_RUNTIME_DIR="$RUNTIME"
    export PIPEWIRE_CONFIG_DIR="$CONFIG"
    export PIPEWIRE_MODULE_DIR="$LIBDIR"
    export SPA_PLUGIN_DIR="$SPA"
    export LD_LIBRARY_PATH="$LIBDIR"
    export PIPEWIRE_LOG_SYSTEMD_JOURNAL=0
    # WirePlumber 0.5: modules are flat libs in nativeLibraryDir, policy and
    # Lua scripts come from the share tar the app copies out of the APK.
    export WIREPLUMBER_MODULE_DIR="$LIBDIR"
    # WirePlumber's GSettings backend pulls in dconf, whose GIO module aborts
    # with "g_io_module_unload: code should not be reached" on unload and
    # kills the session manager. The memory backend needs no GIO module, so
    # point GIO at an empty dir instead of the Termux prefix it was compiled
    # with (which this app cannot even read).
    export GSETTINGS_BACKEND=memory
    GIO_MODULE_DIR="$STATE/gio-modules"
    mkdir -p "$GIO_MODULE_DIR" 2>/dev/null || true
    export GIO_MODULE_DIR
    if [ -f "$STATE/share/wireplumber/wireplumber.conf" ]; then
        export WIREPLUMBER_CONFIG_DIR="$STATE/share/wireplumber"
        export XDG_DATA_DIRS="$STATE/share${XDG_DATA_DIRS:+:$XDG_DATA_DIRS}"
    fi
}

start() {
    : >"$LOG"
    say "start (rootfs=$ROOTFS lib=$LIBDIR bin=$BINDIR)"

    PIPE="$(find_bin pipewire)" || { say "no pipewire executable; aborting"; return 3; }
    WIREPLUMBER="$(find_bin wireplumber)" || WIREPLUMBER=""
    PULSE="$(find_bin pipewire-pulse)" || { say "no pipewire-pulse executable; aborting"; return 3; }
    [ -x "$SINK" ] || { say "missing AAudio sink client: $SINK"; return 4; }

    prepare_wireplumber || say "wireplumber share unpack failed"
    exports
    prepare_spa || { say "SPA layout failed"; return 5; }
    write_configs || { say "config writing failed"; return 5; }

    rm -f "$RUNTIME/pipewire-0" "$RUNTIME/pipewire-0.lock" "$PULSE_DIR/native"

    "$PIPE" -c "$CONFIG/winland-pipewire.conf" >>"$LOG" 2>&1 &
    echo $! >"$STATE/pipewire.pid"
    for _ in $(seq 1 50); do
        [ -S "$RUNTIME/pipewire-0" ] && break
        sleep 0.1
    done
    [ -S "$RUNTIME/pipewire-0" ] || { say "pipewire socket never appeared"; stop; return 6; }
    say "pipewire up (pid $(cat "$STATE/pipewire.pid"))"

    if [ -n "$WIREPLUMBER" ]; then
        "$WIREPLUMBER" >>"$LOG" 2>&1 &
        echo $! >"$STATE/wireplumber.pid"
        say "wireplumber up (pid $!)"
    else
        say "wireplumber not found; links stay unmanaged"
    fi

    "$PULSE" -c "$CONFIG/winland-pipewire-pulse.conf" >>"$LOG" 2>&1 &
    echo $! >"$STATE/pipewire-pulse.pid"
    for _ in $(seq 1 50); do
        [ -S "$PULSE_DIR/native" ] && break
        sleep 0.1
    done
    if [ -S "$PULSE_DIR/native" ]; then
        say "pipewire-pulse up (pid $(cat "$STATE/pipewire-pulse.pid"))"
    else
        say "warning: pulse socket never appeared"
    fi

    "$SINK" --node-name winland-audio-output >>"$LOG" 2>&1 &
    echo $! >"$STATE/aaudio-sink.pid"
    say "AAudio sink up (pid $!)"

    if [ -x "$CAPTURE" ]; then
        # One process per mode: microphone and the phone's cameras.
        #
        # The helpers read control commands on stdin and exit when it closes,
        # and they keep the Android device closed (silence / black frames)
        # until they are granted permission. Give each one a FIFO and keep a
        # long-lived writer open for the lifetime of the stack: `grant` opens
        # RECORD_AUDIO/CAMERA (the app already holds both runtime grants).
        for _role in mic camera; do
            rm -f "$STATE/$_role.in"
            if mkfifo "$STATE/$_role.in" 2>/dev/null; then
                "$CAPTURE" "--$_role" <"$STATE/$_role.in" >>"$LOG" 2>&1 &
                echo $! >"$STATE/capture-$_role.pid"
            else
                say "could not create control fifo for $_role"
            fi
        done
        (
            exec 3>"$STATE/mic.in" 4>"$STATE/camera.in"
            echo grant >&3
            echo grant >&4
            while :; do sleep 60; done
        ) >>"$LOG" 2>&1 &
        echo $! >"$STATE/capture-control.pid"
        say "capture helpers up (mic, camera; granted)"
    else
        say "capture client not built; microphone/camera nodes unavailable"
    fi

    # Only report success when the guest really has a working socket and the
    # AAudio sink survived its first second. A half-started stack would make
    # the app switch the desktop to PipeWire and leave it silent, which is
    # worse than the PulseAudio fallback.
    sleep 1
    _ok=1
    [ -S "$RUNTIME/pipewire-0" ] || { say "ERROR: pipewire-0 socket missing"; _ok=0; }
    [ -S "$PULSE_DIR/native" ] || { say "ERROR: pulse socket missing"; _ok=0; }
    alive "$STATE/aaudio-sink.pid" || { say "ERROR: AAudio sink exited"; _ok=0; }
    if [ "$_ok" -ne 1 ]; then
        say "start failed; stopping partial stack"
        tail -20 "$LOG" >&2
        stop
        return 6
    fi
    say "stack ready (pipewire-0 + pulse/native + AAudio sink)"
    return 0
}

stop() {
    for name in aaudio-sink capture-control capture-camera capture-mic pipewire-pulse wireplumber pipewire; do
        pidfile="$STATE/$name.pid"
        if alive "$pidfile"; then
            pid="$(cat "$pidfile")"
            kill "$pid" 2>/dev/null
            say "stopped $name (pid $pid)"
        fi
        rm -f "$pidfile"
    done
    rm -f "$STATE/mic.in" "$STATE/camera.in"
    rm -f "$RUNTIME/pipewire-0" "$RUNTIME/pipewire-0.lock" "$PULSE_DIR/native"
    return 0
}

status() {
    for name in pipewire wireplumber pipewire-pulse aaudio-sink capture-mic capture-camera; do
        if alive "$STATE/$name.pid"; then
            echo "$name: running ($(cat "$STATE/$name.pid"))"
        else
            echo "$name: stopped"
        fi
    done
}

case "${1:-start}" in
    start) start ;;
    stop) stop ;;
    restart) stop; sleep 0.5; start ;;
    status) status ;;
    *) echo "usage: $0 start|stop|restart|status" >&2; exit 2 ;;
esac
