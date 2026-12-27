package com.winland.server.engine

/**
 * Proot (rootless) session scripts — fully independent from
 * [ChrootScriptBuilder] (root/chroot path). Zero coupling by design:
 * the XDG/PULSE constants below are DUPLICATED from ChrootScriptBuilder
 * on purpose; if either copy changes, update both (sync obligation).
 */
object ProotScriptBuilder {
    // NOTE (sync obligation): duplicated from ChrootScriptBuilder — keep in sync.
    private const val XDG_RUNTIME_DIR_VAL = "/tmp/winland-runtime/root"
    private const val PULSE_SOCKET_PATH = "/tmp/pulse-runtime/native"
    private const val PULSE_SERVER_VAL = "unix:/tmp/pulse-runtime/native"

    /** Guest directory of the termux-va hardware-decoding driver layer. */
    private const val GUEST_VA_DIR = "/usr/local/lib/portal/va"
    private const val GUEST_VA_SOCKET = "/tmp/termux-va/termux-va.sock"

    // ------------------------------------------------------------------
    // PROOT (rootless) variants. Same guest behavior as the chroot versions
    // above, but entering the rootfs via the bundled proot binary instead of
    // chroot(2), and with no mount(2)/umount(2) calls (proot emulates binds
    // via ptrace). Everything runs as the app UID in app-private storage.
    // ------------------------------------------------------------------

    private fun prootPrelude(
        filesDir: String,
        tmpDir: String,
        nativeLibDir: String,
        noSeccomp: Boolean = false
    ): String {
        return """
            # Android's /system/bin/sh creates heredoc temp files under
            # /data/local/ (not /data/local/tmp), which an untrusted_app
            # cannot write. Without this the generated heredocs silently
            # fail and proot starts with a broken/empty command.
            export TMPDIR="$tmpDir"
            mkdir -p "${'$'}TMPDIR" 2>/dev/null || true

            # Prefer the native-library copy (exec-allowed under W^X on
            # targetSdk 29+); fall back to the legacy filesDir/bin copy.
            PROOT_BIN="$nativeLibDir/libproot.so"
            if [ ! -x "${'$'}PROOT_BIN" ]; then
                PROOT_BIN="$filesDir/bin/proot"
            fi
            if [ ! -x "${'$'}PROOT_BIN" ]; then
                echo "ERROR: proot binary missing or not executable: ${'$'}PROOT_BIN"
                exit 1
            fi

            PROOT_TMP_DIR="$tmpDir/proot-tmp"
            export PROOT_TMP_DIR
            mkdir -p "${'$'}PROOT_TMP_DIR" 2>/dev/null || true
            PROOT_LOADER="$nativeLibDir/libproot-loader.so"
            if [ ! -f "${'$'}PROOT_LOADER" ]; then
                PROOT_LOADER="$filesDir/bin/proot-loader"
            fi
            if [ -f "${'$'}PROOT_LOADER" ]; then
                export PROOT_LOADER
            fi
            PROOT_LOADER_32="$filesDir/bin/proot-loader32"
            if [ -f "${'$'}PROOT_LOADER_32" ]; then
                export PROOT_LOADER_32
            fi
            # Seccomp acceleration is PRoot's fast syscall path (it falls back
            # to ptrace-only by itself when the kernel or the app sandbox
            # refuses the filter), so PROOT_NO_SECCOMP=0 is the default here,
            # as it is in Portal. Settings can still force the old path.
            PROOT_NO_SECCOMP=${if (noSeccomp) "1" else "0"}
            export PROOT_NO_SECCOMP
            # PROOT_SPIN_US=50 (Portal's value): a short spin instead of an
            # immediate futex sleep on every trap. Portal's patched proot reads
            # it; this bundled proot ignores the variable, so the export is
            # inert here rather than harmful.
            export PROOT_SPIN_US=50

            # The desktop inherits the nice value of the app thread that
            # spawned this script; Android may run it at -10, which let a busy
            # guest starve SystemUI until ANR. Children cannot raise priority
            # back, only lower it, so start the session at the normal app
            # priority (Portal does the same with setpriority(0)).
            renice 0 $$ >/dev/null 2>&1 || true

            proot_enter() {
                PROOT_ROOTFS="$1"
                PROOT_EXT_SRC="$2"
                # --link2symlink keeps a hard link's data beside its first name,
                # so a tree that was linked (a local `git clone`) cannot be
                # removed while another link survives. One central directory,
                # hidden from listings by -H, keeps user trees removable; pairs
                # made before this still resolve by their absolute paths.
                PROOT_L2S_DIR="${'$'}PROOT_ROOTFS/.proot.l2s"
                export PROOT_L2S_DIR
                mkdir -p "${'$'}PROOT_L2S_DIR" 2>/dev/null || true

                # Hardware video decoding: the VA driver layer that
                # VideoDecodeBridge downloads into files/va-layer is bound over
                # the guest's VA path, where LIBVA_DRIVERS_PATH looks for it.
                # proot aborts on a missing bind source or target, so create
                # both sides even before the download has finished.
                VA_LAYER_DIR="$filesDir/va-layer"
                mkdir -p "${'$'}VA_LAYER_DIR" "${'$'}PROOT_ROOTFS$GUEST_VA_DIR" 2>/dev/null || true

                # Hardware GL: Mesa with the KGSL winsys (MesaKgslLayer). The
                # distro's Mesa has no kgsl winsys at all, so without this
                # overlay every GL/Vulkan client lands on llvmpipe no matter
                # what the environment says. Each entry is bound only when the
                # verified layer file exists, because proot aborts on a missing
                # bind source; an absent layer just leaves software rendering.
                MESA_DIR="$filesDir/mesa-kgsl-layer"
                MESA_LIB="${'$'}MESA_DIR/usr/lib/aarch64-linux-gnu"
                MESA_BINDS=""
                # Setup extraction writes into these very paths; a
                # single-file bind over e.g. libgallium makes tar/python
                # extraction collide with the bind (0-byte placeholder,
                # writes lost). Setup sets PROOT_SKIP_MESA_BINDS=1;
                # session runs keep the binds.
                if [ "${'$'}{PROOT_SKIP_MESA_BINDS:-0}" != "1" ] && [ -f "$filesDir/mesa-kgsl-layer.complete" ] && [ -d "${'$'}MESA_LIB/dri" ]; then
                    for _rel in \
                        usr/lib/aarch64-linux-gnu/dri \
                        usr/lib/aarch64-linux-gnu/gbm \
                        usr/lib/aarch64-linux-gnu/libvulkan_freedreno.so \
                        usr/lib/aarch64-linux-gnu/libLLVM.so.19.1 \
                        usr/lib/aarch64-linux-gnu/libz3.so.4 \
                        usr/lib/aarch64-linux-gnu/libEGL_mesa.so.0 \
                        usr/lib/aarch64-linux-gnu/libEGL_mesa.so.0.0.0 \
                        usr/lib/aarch64-linux-gnu/libGLX_mesa.so.0 \
                        usr/lib/aarch64-linux-gnu/libGLX_mesa.so.0.0.0 \
                        usr/lib/aarch64-linux-gnu/libgbm.so.1 \
                        usr/lib/aarch64-linux-gnu/libgbm.so.1.0.0 \
                        usr/share/vulkan/icd.d \
                        usr/share/drirc.d ; do
                        _src="${'$'}MESA_DIR/${'$'}_rel"
                        # Portal's patched Turnip replaces the layer's vanilla
                        # libvulkan_freedreno.so (higher KGSL priority, WSI
                        # wait-fences) — this is what unlocks GPU benchmark
                        # speed instead of compositor-stalled rendering.
                        if [ "${'$'}_rel" = "usr/lib/aarch64-linux-gnu/libvulkan_freedreno.so" ] \
                            && [ -f "$filesDir/portal-turnip/libvulkan_freedreno.so" ]; then
                            _src="$filesDir/portal-turnip/libvulkan_freedreno.so"
                        fi
                        [ -e "${'$'}_src" ] && MESA_BINDS="${'$'}MESA_BINDS -b ${'$'}_src:/${'$'}_rel"
                    done
                    for _gallium in "${'$'}MESA_LIB"/libgallium-*.so ; do
                        [ -f "${'$'}_gallium" ] && MESA_BINDS="${'$'}MESA_BINDS -b ${'$'}_gallium:/usr/lib/aarch64-linux-gnu/$(basename "${'$'}_gallium")"
                    done
                    echo "$(date '+%Y-%m-%d %H:%M:%S') GPU mesa-layer=kgsl binds=$(printf '%s' "${'$'}MESA_BINDS" | grep -c ' -b ')" >> "$tmpDir/chroot-run.log" 2>/dev/null || true
                else
                    echo "$(date '+%Y-%m-%d %H:%M:%S') GPU mesa-layer=MISSING (llvmpipe)" >> "$tmpDir/chroot-run.log" 2>/dev/null || true
                fi

                # Android denies unprivileged reads of /proc/version and of two
                # sysctls that Debian launchers and Chromium's sandbox probe.
                # Expose plausible copies through the same binds Portal uses.
                printf 'Linux version %s (winland) #1 SMP PREEMPT\n' \
                    "${'$'}(uname -r 2>/dev/null || echo 5.10.0)" > "$tmpDir/proc-version" 2>/dev/null || true
                printf '40\n' > "$tmpDir/cap_last_cap" 2>/dev/null || true
                printf '65536\n' > "$tmpDir/inotify_max_user_watches" 2>/dev/null || true
                chmod 644 "$tmpDir/proc-version" "$tmpDir/cap_last_cap" \
                    "$tmpDir/inotify_max_user_watches" 2>/dev/null || true
                # proot aborts if a bind source is missing; fall back to tmpDir
                # (setup phase does not need real external storage). The swap
                # used to be silent, which made a dead sdcard bind
                # indistinguishable from a working one. Log the verdict: guest
                # /external_storage == host filesDir/tmp means "fallback".
                PROOT_EXT_SRC_ORIG="${'$'}{PROOT_EXT_SRC:-unset}"
                if [ ! -e "${'$'}PROOT_EXT_SRC" ]; then
                    PROOT_EXT_SRC="$tmpDir"
                    echo "$(date '+%Y-%m-%d %H:%M:%S') STORAGE bind=MISSING-FALLBACK src=${'$'}PROOT_EXT_SRC_ORIG -> $tmpDir" >> "$tmpDir/chroot-run.log" 2>/dev/null || true
                else
                    echo "$(date '+%Y-%m-%d %H:%M:%S') STORAGE bind=real src=${'$'}PROOT_EXT_SRC_ORIG -> /external_storage" >> "$tmpDir/chroot-run.log" 2>/dev/null || true
                fi
                mkdir -p "${'$'}PROOT_ROOTFS/external_storage" 2>/dev/null || true
                # Binds host tmp ($filesDir/tmp, where the compositor
                # publishes wayland-0) to guest /tmp (${'$'}rootfsDir/tmp).
                # The guest therefore sees the socket at /tmp/wayland-0,
                # so WINLAND_SOCKET_DIR below is the guest /tmp path.
                # Explicit /dev/shm bind (after -b /dev, so it overrides it):
                # -b /dev shadows the guest's own /dev/shm and Android has
                # no shm node, which breaks wlroots shm allocation. The host
                # dir is app-private and writable, no privileges needed.
                mkdir -p "$tmpDir/dev/shm" 2>/dev/null || true
                chmod 1777 "$tmpDir/dev/shm" 2>/dev/null || true
                mkdir -p "${'$'}PROOT_ROOTFS/dev/shm" 2>/dev/null || true

                # --- Fake DRM render-node tree (Mesa/libdrm/Chromium) --------
                # Ported from Portal's src/core/drm_nodes.rs.
                #
                # Android's app sandbox denies /dev/dri, so libdrm clients find
                # no render node. Chromium/Electron bundle their own libdrm and
                # call drmGetDevices2(); with no node they log
                #   drmGetDevices2() has not found any devices: Permission denied
                # and fall back to software compositing (or abort outright).
                #
                # A bind of /dev/dri alone is NOT enough: after opening the node
                # libdrm reads the device's sysfs entry to learn the driver and
                # bus id, and that lookup fails too. So the fake tree also
                # provides `uevent` and `drm/` at /sys/dev/char/M:m/device, plus
                # /sys/class/drm for udev-style enumeration. renderD128 is a
                # symlink so stat() reports the kgsl device's real major:minor,
                # which is the number clients look up.
                FAKE_DRM="$tmpDir/fake-dri"
                FAKE_SYSFS="$tmpDir/fake-sysfs"
                FAKE_PCI="$tmpDir/fake-pci"
                # A tree left by an earlier run can be owned by another uid
                # (root, after a manual or test run); every write below then
                # fails with "Permission denied". Recreate just that subtree.
                if ! mkdir -p "${'$'}FAKE_DRM" "${'$'}FAKE_SYSFS/drm" "${'$'}FAKE_SYSFS/class-drm/renderD128" "${'$'}FAKE_PCI" 2>/dev/null; then
                    rm -rf "${'$'}FAKE_DRM" "${'$'}FAKE_SYSFS" "${'$'}FAKE_PCI" 2>/dev/null || true
                    mkdir -p "${'$'}FAKE_DRM" "${'$'}FAKE_SYSFS/drm" "${'$'}FAKE_SYSFS/class-drm/renderD128" "${'$'}FAKE_PCI" 2>/dev/null || true
                fi
                # libpci's default error handler calls exit(1) when
                # /proc/bus/pci/devices cannot be opened (the app sandbox
                # denies it), and Chromium's GPU info collection goes through
                # libpci. That is the "GPU process exited unexpectedly:
                # exit_code=256" fatal after "pcilib: Cannot open
                # /proc/bus/pci/devices". An empty device list makes libpci
                # find no devices and lets Chromium keep the ANGLE/GL path,
                # exactly as Portal's fake_pci_binds() does.
                : > "${'$'}FAKE_PCI/devices" 2>/dev/null || true
                DRM_MAJOR=226
                DRM_MINOR=128
                if [ -e /dev/kgsl-3d0 ]; then
                    ln -sfn /dev/kgsl-3d0 "${'$'}FAKE_DRM/renderD128" 2>/dev/null || true
                    # Real device number, so libdrm's stat() and the sysfs path
                    # below agree. Android's `stat` prints "MAJOR,MINOR".
                    _rdev=$(stat -c '%t:%T' /dev/kgsl-3d0 2>/dev/null)
                    if [ -n "${'$'}_rdev" ]; then
                        DRM_MAJOR=$((0x${'$'}{_rdev%%:*}))
                        DRM_MINOR=$((0x${'$'}{_rdev##*:}))
                    fi
                fi
                # uevent: libdrm's platform-bus parser needs OF_FULLNAME and
                # OF_COMPATIBLE_* to classify the device.
                printf 'DRIVER=kgsl\nOF_NAME=qcom,kgsl-3d0\nOF_FULLNAME=/soc/qcom,kgsl-3d0@3d00000\nOF_COMPATIBLE_0=qcom,kgsl-3d0\nOF_COMPATIBLE_N=1\n' \
                    > "${'$'}FAKE_SYSFS/uevent" 2>/dev/null || true
                ln -sfn "/sys/class/drm/renderD128" "${'$'}FAKE_SYSFS/drm/renderD128" 2>/dev/null || true
                printf 'drm 1.1.0 20060810\n' > "${'$'}FAKE_SYSFS/class-drm/version" 2>/dev/null || true
                printf 'MAJOR=%s\nMINOR=%s\nDEVNAME=dri/renderD128\nDEVTYPE=drm_minor\n' \
                    "${'$'}DRM_MAJOR" "${'$'}DRM_MINOR" > "${'$'}FAKE_SYSFS/class-drm/renderD128/uevent" 2>/dev/null || true
                printf '%s:%s\n' "${'$'}DRM_MAJOR" "${'$'}DRM_MINOR" > "${'$'}FAKE_SYSFS/class-drm/renderD128/dev" 2>/dev/null || true
                ln -sfn /sys/class/drm "${'$'}FAKE_SYSFS/class-drm/renderD128/subsystem" 2>/dev/null || true
                ln -sfn "/sys/dev/char/${'$'}DRM_MAJOR:${'$'}DRM_MINOR/device" \
                    "${'$'}FAKE_SYSFS/class-drm/renderD128/device" 2>/dev/null || true
                mkdir -p "${'$'}PROOT_ROOTFS/dev/dri" 2>/dev/null || true

                # SELinux mask: an empty dir over guest /sys/fs/selinux so
                # guest tools see SELinux as absent instead of erroring.
                mkdir -p "${'$'}PROOT_ROOTFS/sys/.empty" 2>/dev/null || true
                # Camera: the guest's lazy V4L2 front (portal-v4l2.so) realpath()s
                # the node before handing it to PipeWire, so /dev/videoN has to
                # exist. Binding /dev/null over the first four numbers also
                # keeps an app that probes a camera-less index from failing on
                # a missing path (it gets a character device that answers
                # ENOTTY instead).
                # DroidDeck fakes the guest utsname so browsers do not take an
                # Android-kernel path in their GPU/sandbox checks.
                "${'$'}PROOT_BIN" ${'$'}{PROOT_ID:--0} -r "${'$'}PROOT_ROOTFS" -w ${'$'}{PROOT_WORKDIR:-/root} \
                    --kernel-release="\\Linux\\winland\\6.6.0-desktop\\#1 SMP\\aarch64\\localdomain\\-1\\" \
                    --link2symlink -H --sysvipc --kill-on-exit \
                    -b /proc \
                    -b "$tmpDir/fake-pci/devices:/proc/bus/pci/devices" \
                    -b /sys \
                    -b /dev \
                    -b /dev/pts \
                    -b "$tmpDir/dev/shm:/dev/shm" \
                    -b "${'$'}PROOT_ROOTFS/sys/.empty:/sys/fs/selinux" \
                    -b /proc/self/fd:/dev/fd \
                    -b /proc/self/fd/0:/dev/stdin \
                    -b /proc/self/fd/1:/dev/stdout \
                    -b /proc/self/fd/2:/dev/stderr \
                    -b /dev/null:/dev/null \
                    -b /dev/null:/dev/video0 \
                    -b /dev/null:/dev/video1 \
                    -b /dev/null:/dev/video2 \
                    -b /dev/null:/dev/video3 \
                    -b /dev/zero:/dev/zero \
                    -b /dev/urandom:/dev/random \
                    -b /dev/urandom:/dev/urandom \
                    -b "$tmpDir/fake-dri:/dev/dri" \
                    -b "$tmpDir/fake-sysfs/uevent:/sys/dev/char/${'$'}DRM_MAJOR:${'$'}DRM_MINOR/device/uevent" \
                    -b "$tmpDir/fake-sysfs/drm:/sys/dev/char/${'$'}DRM_MAJOR:${'$'}DRM_MINOR/device/drm" \
                    -b "$tmpDir/fake-sysfs/class-drm:/sys/class/drm" \
                    -b "$tmpDir/proc-version:/proc/version" \
                    -b "$tmpDir/cap_last_cap:/proc/sys/kernel/cap_last_cap" \
                    -b "$tmpDir/inotify_max_user_watches:/proc/sys/fs/inotify/max_user_watches" \
                    -b "${'$'}VA_LAYER_DIR:$GUEST_VA_DIR" \
                    -b "$filesDir/guest-libs:/usr/local/lib/winland-guest" \
                    -b "$filesDir/anland:/tmp/anland" \
                    ${'$'}MESA_BINDS \
                    -b "$tmpDir:/tmp" \
                    -b "${'$'}PROOT_EXT_SRC:/external_storage" \
                    /usr/bin/env -i \
                        HOME=${'$'}{PROOT_HOME:-/root} \
                        TERM=xterm \
                        PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin \
                        WAYLAND_DISPLAY=wayland-0 \
                        XDG_RUNTIME_DIR=$XDG_RUNTIME_DIR_VAL \
                        WINLAND_SOCKET_DIR=/tmp \
                        TMPDIR=/tmp \
                        PULSE_SERVER=$PULSE_SERVER_VAL \
                        MESA_LOADER_DRIVER_OVERRIDE=zink \
                        XKB_DEFAULT_LAYOUT=us,ara \
                        XKB_DEFAULT_OPTIONS=grp:shift_caps_toggle,grp_led:scroll \
                        MOZ_ENABLE_WAYLAND=1 \
                        _JAVA_AWT_WM_NONREPARENTING=1 \
                        /bin/bash -l
            }

            # Same rootfs, same binds, but the process is given the identity of
            # the unprivileged desktop user (proot fakes uid/gid 1000; the
            # kernel uid stays the app's, which is what makes this work without
            # real privileges). Used for the desktop session only, so the
            # daemons that need root (system D-Bus, PackageKit, polkit) keep
            # running in the root-flavoured instance.
            proot_enter_winland() {
                PROOT_ID='-i 1000:1000'
                PROOT_HOME=/home/winland
                PROOT_WORKDIR=/home/winland
                proot_enter "$@"
                unset PROOT_ID PROOT_HOME PROOT_WORKDIR
            }
        """.trimIndent()
    }

    fun buildProotPostSetupScript(
        filesDir: String,
        rootfsDir: String,
        tmpDir: String,
        nativeLibDir: String,
        profileInstalledDir: String,
        externalStoragePath: String,
        distroId: String,
        installedMarker: String,
        noSeccomp: Boolean = false
    ): String {
        // Host-side values that proot cannot fake (sudo mode, timezone).
        val guestTimezone = java.util.TimeZone.getDefault().id
        return """
            #!/system/bin/sh
            set -e

            ${prootPrelude(filesDir, tmpDir, nativeLibDir, noSeccomp)}

            # Setup extractions must target plain rootfs paths: mesa
            # layer binds over those paths (used by sessions) made tar
            # extraction collide with the bind (0-byte gallium).
            export PROOT_SKIP_MESA_BINDS=1

            # 1. DNS and APT fixes (host side, app-private storage: no privileges needed)
            mkdir -p $rootfsDir/etc/apt/apt.conf.d
            echo 'APT::Sandbox::User "root";' > $rootfsDir/etc/apt/apt.conf.d/01-android-nosandbox
            # Ubuntu ships /etc/resolv.conf as a symlink into systemd-resolved,
            # which does not exist in the container: replace the link itself.
            rm -f $rootfsDir/etc/resolv.conf 2>/dev/null || true
            echo 'nameserver 1.1.1.1' > $rootfsDir/etc/resolv.conf
            echo 'nameserver 8.8.8.8' >> $rootfsDir/etc/resolv.conf

             # 1b. Sudo policy/mode is set inside the guest (step 3
             # proot_enter below) so fakeown meta records it; host-side
             # real-file chmod bypassed that translation and was a
             # source of ownership/mode inconsistency.
             mkdir -p $rootfsDir/etc/profile.d 2>/dev/null || true
             # Timezone: Android owns the clock; Plasma needs the guest zone.
             echo '$guestTimezone' > $rootfsDir/etc/timezone 2>/dev/null || true
             ln -sfn /usr/share/zoneinfo/$guestTimezone $rootfsDir/etc/localtime 2>/dev/null || true
             # Login shells must show user@host, not "bash-5.2$".
             grep -q 'PS1=' $rootfsDir/etc/profile.d/00-winland-path.sh 2>/dev/null \
                 || printf "%s\n" "export PS1='\\u@\\h:\\w\\\$ '" >> $rootfsDir/etc/profile.d/00-winland-path.sh 2>/dev/null || true
             # The app writes rootfs files with umask 077; login shells run as
             # uid 1000 and must be able to read /etc/profile and its drop-ins.
             chmod 0644 $rootfsDir/etc/profile $rootfsDir/etc/bash.bashrc 2>/dev/null || true
             chmod 0644 $rootfsDir/etc/profile.d/*.sh 2>/dev/null || true

            # 2. Guest-side dirs must exist before proot binds them
            mkdir -p $rootfsDir/proc $rootfsDir/sys $rootfsDir/dev $rootfsDir/dev/pts $rootfsDir/dev/shm
            mkdir -p $rootfsDir/tmp $rootfsDir/external_storage

            # 3. Linux-level user management (inside proot, faked root via -0)
            proot_enter $rootfsDir "$externalStoragePath" <<'PROOT_EOF'
                export HOME=/root
                export PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
                /usr/bin/grep -q "^aid_inet:" /etc/group || /usr/sbin/groupadd -g 3003 aid_inet || true
                /usr/bin/id _apt >/dev/null 2>&1 && /usr/sbin/usermod -G nogroup -g aid_inet _apt || true
                # Map inherited Android supplementary GIDs (e.g. 9997=everybody
                # plus install-specific ones) so `groups`/`id` stop warning
                # "cannot find name for group ID". Idempotent: skips existing.
                /usr/bin/id -G 2>/dev/null | /usr/bin/tr ' ' '\n' | /usr/bin/xargs -I GID /usr/bin/sh -c '/usr/bin/getent group GID >/dev/null 2>&1 || echo android_gid_GID:x:GID: >> /etc/group'
                # Sudo policy + setuid mode, guest-side under proot so
                # fakeown meta carries the 4755 mode (tawcroot exec
                # honors virtual setuid from meta records).
                mkdir -p /etc/sudoers.d
                printf '%%sudo ALL=(ALL:ALL) NOPASSWD: ALL\n' > /etc/sudoers.d/90-winland 2>/dev/null || true
                chmod 0440 /etc/sudoers.d/90-winland 2>/dev/null || true
                chmod 0550 /etc/sudoers.d 2>/dev/null || true
                [ -f /etc/sudoers ] && chmod 0440 /etc/sudoers 2>/dev/null || true
                [ -x /usr/bin/sudo.ws ] && chmod 4755 /usr/bin/sudo.ws 2>/dev/null || true
                [ -x /usr/bin/sudo ] && chmod 4755 /usr/bin/sudo 2>/dev/null || true
PROOT_EOF

            # 4. Library permissions: run once, host-side, so the boot path
            # never has to walk /usr/lib through proot. Package files can keep
            # restrictive modes from extraction; the session user reads them
            # through proot's uid mapping.
            chmod -R a+rX $rootfsDir/usr/lib $rootfsDir/usr/bin $rootfsDir/usr/sbin $rootfsDir/lib 2>/dev/null || true

            # 5. Execution of distro-specific setup script
            chmod +x $rootfsDir/tmp/setup_$distroId.sh
            proot_enter $rootfsDir "$externalStoragePath" <<'PROOT_EOF'
                export HOME=/root
                export PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
                /bin/bash /tmp/setup_$distroId.sh
PROOT_EOF

            touch $profileInstalledDir/$installedMarker
        """.trimIndent()
    }

    fun buildProotRunScript(
        filesDir: String,
        rootfsDir: String,
        tmpDir: String,
        nativeLibDir: String,
        externalStoragePath: String,
        density: Float,
        distroId: String,
        noSeccomp: Boolean = false
    ): String {
        // Portal keeps one scale for the whole desktop (1.0). Density-derived
        // scaling (a 417dpi phone clamped to 1.5) made Qt's UI 1.5x while
        // KWin's Xwayland followed it to 1.5x as well, so every X11 window was
        // rendered at 1.5x the output size: pure extra GPU work and the source
        // of the X11 drag stutter. One scale, no upscaling.
        val desktopScale = 1f
        return """
            #!/system/bin/sh
            set +e
            set -x

            ${prootPrelude(filesDir, tmpDir, nativeLibDir, noSeccomp)}

            # Keep login shells readable: the app's umask creates rootfs files
            # 0600, and the engine's post-setup (which fixes this) only runs on
            # a freshly installed rootfs. Also seed the prompt here so a
            # rootfs installed before the port still greets the user by name.
            chmod 0644 $rootfsDir/etc/profile $rootfsDir/etc/bash.bashrc 2>/dev/null || true
            chmod 0644 $rootfsDir/etc/profile.d/*.sh 2>/dev/null || true
            grep -q 'PS1=' $rootfsDir/etc/profile.d/00-winland-path.sh 2>/dev/null \
                || printf "%s\n" "export PS1='\\u@localhost:\\w\\\$ '" >> $rootfsDir/etc/profile.d/00-winland-path.sh 2>/dev/null || true
            chmod 0644 $rootfsDir/etc/profile.d/00-winland-path.sh 2>/dev/null || true

            # Winland's own KWin settings may still carry a 1.5 scale from an
            # older session; the guest-side kwriteconfig6 above runs as root
            # and cannot fix the winland user's file. Pin one scale for the
            # whole desktop, as Portal runs it, before KWin starts.
            WINLAND_CFG=$rootfsDir/home/winland/.config
            mkdir -p "${'$'}WINLAND_CFG" 2>/dev/null || true
            if [ -f "${'$'}WINLAND_CFG/kwinrc" ]; then
                sed -i '/^\[Xwayland\]/{n;s/^Scale=.*/Scale=1/;}' "${'$'}WINLAND_CFG/kwinrc" 2>/dev/null || true
                grep -q '^\[Xwayland\]' "${'$'}WINLAND_CFG/kwinrc" 2>/dev/null \
                    || printf '\n[Xwayland]\nScale=1\n' >> "${'$'}WINLAND_CFG/kwinrc" 2>/dev/null || true
            else
                printf '[Xwayland]\nScale=1\n' > "${'$'}WINLAND_CFG/kwinrc" 2>/dev/null || true
            fi
            if [ -f "${'$'}WINLAND_CFG/kwinoutputconfig.json" ]; then
                sed -i 's/"scale": *[0-9][0-9.]*/"scale": 1/' "${'$'}WINLAND_CFG/kwinoutputconfig.json" 2>/dev/null || true
            fi
            chown --reference=$rootfsDir/home/winland "${'$'}WINLAND_CFG/kwinrc" "${'$'}WINLAND_CFG/kwinoutputconfig.json" 2>/dev/null || true
            chmod 0644 "${'$'}WINLAND_CFG/kwinrc" "${'$'}WINLAND_CFG/kwinoutputconfig.json" 2>/dev/null || true

            # sudo refuses policy files owned by the app uid (the guest sees
            # the host owner, not root). The root runner chowns them; 0444
            # keeps them readable for the app uid so sudo can load the rule.
            [ -w "$rootfsDir/etc/sudoers.d" ] && printf 'winland ALL=(ALL:ALL) NOPASSWD: ALL\n' 2>/dev/null > $rootfsDir/etc/sudoers.d/90-winland || true
            chmod 0444 $rootfsDir/etc/sudoers $rootfsDir/etc/sudoers.d/90-winland 2>/dev/null || true
            chmod 0755 $rootfsDir/etc/sudoers.d 2>/dev/null || true

            # Ubuntu's sudo package ships /etc/sudo.conf with no fake-ownership
            # record, so guest sudo reports "owned by uid 1000". It is optional;
            # sudo uses built-in defaults when it is absent. Remove it on every
            # Run so an apt upgrade cannot bring the warning back.
            rm -f $rootfsDir/etc/sudo.conf 2>/dev/null || true

            # The session always runs as uid 1000 named `winland`. Ubuntu's
            # setup creates `desktop`; migrate it idempotently (same shape as
            # setup_debian.sh) and keep a uid-1000 `desktop` alias for Portal's
            # pre-launch checks.
            if grep -q '^desktop:' $rootfsDir/etc/passwd 2>/dev/null \
               && ! grep -q '^winland:' $rootfsDir/etc/passwd 2>/dev/null; then
                sed -i 's/^desktop:/winland:/' $rootfsDir/etc/passwd $rootfsDir/etc/shadow \
                    $rootfsDir/etc/group $rootfsDir/etc/gshadow 2>/dev/null || true
                if [ -d $rootfsDir/home/desktop ] && [ ! -e $rootfsDir/home/winland ]; then
                    mv $rootfsDir/home/desktop $rootfsDir/home/winland 2>/dev/null || true
                fi
                mkdir -p $rootfsDir/home/desktop 2>/dev/null || true
                printf 'desktop:x:1000:1000:desktop:/home/desktop:/bin/bash\n' >> $rootfsDir/etc/passwd 2>/dev/null || true
                printf 'desktop:x:1000:\n' >> $rootfsDir/etc/group 2>/dev/null || true
            fi
            # Login shells must agree with the compositor: Ubuntu's profile.d
            # points at /tmp/desktop-runtime/desktop, which has no wayland-0
            # socket, so Wayland clients silently fall back to X11.
            for _prof in $rootfsDir/etc/profile.d/*.sh; do
                [ -f "${'$'}_prof" ] || continue
                sed -i 's#/tmp/desktop-runtime/desktop#/tmp/winland-runtime/winland#g' "${'$'}_prof" 2>/dev/null || true
                grep -q 'WAYLAND_DISPLAY=' "${'$'}_prof" 2>/dev/null \
                    || printf '%s\n' 'export WAYLAND_DISPLAY=wayland-0' >> "${'$'}_prof" 2>/dev/null || true
            done
            mkdir -p $rootfsDir/tmp/winland-runtime/winland 2>/dev/null || true
            ln -sfn /tmp/wayland-0 $rootfsDir/tmp/winland-runtime/winland/wayland-0 2>/dev/null || true

            RUNTIME_LOG=$tmpDir/chroot-run.log
            echo "-----------------------------------" >> "${'$'}RUNTIME_LOG"
            echo "RUN START (proot): $(date)" >> "${'$'}RUNTIME_LOG"
            exec 2>>"${'$'}RUNTIME_LOG"

            log_runtime() {
                echo "$(date '+%Y-%m-%d %H:%M:%S') ${'$'}1" >> "$tmpDir/chroot-run.log"
            }

            log_runtime "RUN(proot): preparing guest directories (no mounts needed)"
            SHARED_SOCKET_DIR="$filesDir/tmp"
            GUEST_SHARED_SOCKET_DIR="$rootfsDir/tmp"
            mkdir -p "$tmpDir" "${'$'}SHARED_SOCKET_DIR" "${'$'}GUEST_SHARED_SOCKET_DIR" 2>/dev/null || true
            mkdir -p $rootfsDir/proc $rootfsDir/sys $rootfsDir/dev $rootfsDir/dev/pts 2>/dev/null || true
            mkdir -p $rootfsDir/external_storage $rootfsDir/tmp $rootfsDir/dev/shm $rootfsDir/sys/.empty 2>/dev/null || true
            mkdir -p $rootfsDir/tmp/pulse-runtime $rootfsDir/tmp/audio_bridge 2>/dev/null || true
            # Portal's sync_guest_session_directories(): no systemd-tmpfiles
            # under proot, so KDE's ksmserver has no /tmp/.ICE-unix and
            # plasma_session exits before autostart (plasmashell never runs).
            mkdir -p $tmpDir/.ICE-unix $tmpDir/.X11-unix $tmpDir/var/tmp $rootfsDir/var/tmp 2>/dev/null || true
            chmod 1777 $tmpDir $tmpDir/.ICE-unix $tmpDir/.X11-unix $tmpDir/var/tmp $rootfsDir/var/tmp 2>/dev/null || true
            chmod 777 $rootfsDir/tmp/pulse-runtime 2>/dev/null || true
            # Home dir must be traversable/writable by the guest `winland`
            # user (real uid differs from the app uid). Apply on the HOST side
            # because proot's fake root may not propagate chmod to the host.
            mkdir -p $rootfsDir/home/winland/.config $rootfsDir/home/winland/.cache 2>/dev/null || true
            chmod -R u+rwX,o+rwX $rootfsDir/home/winland 2>/dev/null || true
            chmod 0777 $rootfsDir/home/winland $rootfsDir/home/winland/.config $rootfsDir/home/winland/.cache 2>/dev/null || true
            rm -f $rootfsDir/home/winland/.config/chromium/SingletonLock \
                  $rootfsDir/home/winland/.config/chromium/SingletonSocket \
                  $rootfsDir/home/winland/.config/chromium/SingletonCookie 2>/dev/null || true
            rm -rf $rootfsDir/home/winland/.config/chromium/SingletonSocket* 2>/dev/null || true

            # KWin render-node shim. It MUST be created and chmod'ed on the
            # HOST: chmod inside proot only fakes the mode, which left a
            # 0600 wrapper that the session user could not execute and Plasma
            # died with "/usr/local/bin/kwin_wayland: Permission denied".
            # Only our own wrapper is ever overwritten (a distro/portal binary
            # placed there is left alone).
            mkdir -p $rootfsDir/usr/local/bin 2>/dev/null || true
            if [ ! -e $rootfsDir/usr/local/bin/kwin_wayland ] \
                || grep -q WINLAND_KWIN_SHIM $rootfsDir/usr/local/bin/kwin_wayland 2>/dev/null; then
                cat > $rootfsDir/usr/local/bin/kwin_wayland <<'WINLAND_KWIN_HOST'
#!/bin/sh
# WINLAND_KWIN_SHIM
# /usr/local/bin precedes /usr/bin, so startplasma's kwin_wayland resolves
# here: preload the render-node shim, then run the real compositor.
LD_PRELOAD=/usr/local/lib/drmshim.so${'$'}{LD_PRELOAD:+:${'$'}LD_PRELOAD}
export LD_PRELOAD
exec /usr/bin/kwin_wayland "${'$'}@"
WINLAND_KWIN_HOST
                chmod 0755 $rootfsDir/usr/local/bin/kwin_wayland 2>/dev/null || true
            fi

            # Rewrite DNS every launch (DHCP/network changes invalidate the
            # setup-time resolv.conf; guest has no DHCP client under proot).
            mkdir -p $rootfsDir/etc 2>/dev/null || true
            rm -f $rootfsDir/etc/resolv.conf 2>/dev/null || true
            echo 'nameserver 1.1.1.1' > $rootfsDir/etc/resolv.conf 2>/dev/null || true
            echo 'nameserver 8.8.8.8' >> $rootfsDir/etc/resolv.conf 2>/dev/null || true
            # Ubuntu's sudo package ships sudo.conf with no fake-ownership
            # record, so guest sudo reports "owned by uid 1000". It is optional
            # (sudo uses built-in defaults when absent). Drop it on every Run
            # so an apt upgrade cannot bring the warning back.
            rm -f $rootfsDir/etc/sudo.conf 2>/dev/null || true

            if [ -S "${'$'}SHARED_SOCKET_DIR/wayland-0" ]; then
                chmod 777 "${'$'}SHARED_SOCKET_DIR/wayland-0" 2>/dev/null || true
            fi

            install_storage_discovery() {
                # Same as the chroot path: a proot bind never shows up in
                # /proc/mounts, so Thunar's Computer stays empty and GTK
                # dialogs open in the home directory. A home alias plus a
                # GTK3 sidebar bookmark make the mount clickable. Plain host
                # files, no guest code, idempotent, non-destructive.
                mkdir -p $rootfsDir/root/.config/gtk-3.0 2>/dev/null || true
                if [ ! -e $rootfsDir/root/Storage ] && [ ! -L $rootfsDir/root/Storage ]; then
                    ln -s /external_storage $rootfsDir/root/Storage 2>/dev/null || true
                fi
                BM=$rootfsDir/root/.config/gtk-3.0/bookmarks
                touch "${'$'}BM" 2>/dev/null || true
                if ! grep -q 'file:///external_storage' "${'$'}BM" 2>/dev/null; then
                    echo 'file:///external_storage Phone Storage' >> "${'$'}BM"
                fi
            }
            install_storage_discovery

            cleanup_shared_runtime() {
                # Targeted stale-lock sweep (allowlist ONLY). Runs UNPRIVILEGED
                # here: can only remove app-owned files; root-owned leftovers
                # are reported (the root-mode run handles them). NEVER touches
                # wayland-0 or the shared tmp dir itself.
                for _lock in $tmpDir/.X*-lock; do
                    [ -e "${'$'}_lock" ] || continue
                    _disp=$(basename "${'$'}_lock" | sed 's/^\.X\(.*\)-lock$/\1/')
                    if [ "${'$'}_disp" = "0" ]; then continue; fi
                    if [ ! -S "$tmpDir/.X11-unix/X${'$'}_disp" ]; then
                        rm -f "${'$'}_lock" 2>/dev/null || true
                    fi
                done
                if [ -d $rootfsDir/root/.cache/mesa_shader_cache ]; then
                    if touch $rootfsDir/root/.cache/mesa_shader_cache/.winland_wtest 2>/dev/null; then
                        rm -f $rootfsDir/root/.cache/mesa_shader_cache/.winland_wtest
                    else
                        log_runtime "WARN: mesa_shader_cache not writable (root-owned?) — needs root-mode cleanup"
                    fi
                fi
            }
            cleanup_shared_runtime

            log_runtime "RUN(proot): starting desktop session"
            echo "$(date): Starting proot environment..." >> "${'$'}RUNTIME_LOG"

            # Two proot instances share this rootfs:
            #   1. a privileged one (fake uid 0) that owns the services the
            #      guest still needs as root -- system D-Bus, polkit/PackageKit,
            #      PulseAudio, the Anland relay -- and then idles forever;
            #   2. a user one (fake uid/gid 1000 == winland) that runs KDE.
            # A single instance cannot do both: proot refuses setuid, so the
            # session could never drop root inside it.
            rm -f "$tmpDir/winland-prep.done" 2>/dev/null || true
            (
            proot_enter $rootfsDir "$externalStoragePath" <<'CHROOT_EOF'

                log_runtime_guest() {
                    echo "$(date '+%Y-%m-%d %H:%M:%S') ${'$'}1" >> /tmp/chroot-run.log
                }

                storage_probe() {
                    # One line that classifies sdcard state for the next log
                    # read, replacing the four manual commands:
                    #   kind=tmpdir-fallback -> bind source was missing (host side)
                    #   root_entries=0 on a real bind -> Android redacted the listing
                    #   write=denied -> scoped storage blocks writes even if reads work
                    if [ ! -d /external_storage ]; then
                        log_runtime_guest "STORAGE missing /external_storage"
                        return 0
                    fi
                    _se=$(ls -A /external_storage 2>/dev/null | wc -l | tr -d ' ')
                    if [ -f /external_storage/chroot-run.log ]; then
                        _sk=tmpdir-fallback
                    else
                        _sk=real
                    fi
                    _sw=denied
                    if touch /external_storage/.winland_probe 2>/dev/null; then
                        _sw=ok
                        rm -f /external_storage/.winland_probe 2>/dev/null
                    fi
                    _sd=n/a
                    if [ -d /external_storage/DCIM ]; then
                        _sd=$(ls -A /external_storage/DCIM 2>/dev/null | wc -l | tr -d ' ')
                    fi
                    log_runtime_guest "STORAGE kind=${'$'}_sk root_entries=${'$'}_se dcim_entries=${'$'}_sd write=${'$'}_sw"
                }
                storage_probe

                run_in_dbus_session() {
                    if command -v dbus-run-session >/dev/null 2>&1; then
                        dbus-run-session -- "$@"
                    else
                        eval "$@"
                    fi
                }

                export PRIVATE_RUNTIME_DIR=/tmp/winland-runtime/root
                export HOME=/root
                export USER=root
                export LOGNAME=root

                [ ! -s /etc/machine-id ] && dbus-uuidgen > /etc/machine-id 2>/dev/null || true

                mkdir -p "${'$'}PRIVATE_RUNTIME_DIR"
                chmod 700 "${'$'}PRIVATE_RUNTIME_DIR" || true
                export XDG_RUNTIME_DIR="${'$'}PRIVATE_RUNTIME_DIR"

                # Converge login shells with the Wayland session (idempotent):
                # hand-launched GTK apps must see WAYLAND_DISPLAY or they
                # fall back to X11 and configure outputs XWayland never owns
                # (split session: native-Wayland panel vs XRandR settings).
                # GDK_BACKEND is deliberately NOT forced: with the session
                # down, apps must still fall back instead of failing to start.
                if ! grep -q 'WINLAND_WAYLAND_SESSION' /etc/profile 2>/dev/null; then
                    printf '%s\n' '# WINLAND_WAYLAND_SESSION - join manual shells to the Wayland session.' 'export WAYLAND_DISPLAY=wayland-0' 'export XDG_SESSION_TYPE=wayland' 'export XDG_CURRENT_DESKTOP=KDE' >> /etc/profile
                fi
                # Legacy setup wrote DISPLAY=:1 but XWayland serves :0.
                if grep -q '^export DISPLAY=:1${'$'}' /etc/profile 2>/dev/null; then
                    sed -i 's/^export DISPLAY=:1${'$'}/export DISPLAY=:0/' /etc/profile
                fi

                if ! grep -q 'WINLAND_DBUS_SYSTEM' /etc/profile 2>/dev/null; then
                    printf '%s\n' '# WINLAND_DBUS_SYSTEM - join manual shells to the bridge system bus.' 'export DBUS_SYSTEM_BUS_ADDRESS=unix:path=/run/dbus/system_bus_socket' >> /etc/profile
                fi

                echo "Starting D-Bus System Bus (WiFi/Bluetooth bridges)..."
                if command -v dbus-daemon >/dev/null 2>&1 && [ -f /usr/local/share/winland-system-bus.conf ]; then
                    mkdir -p /run/dbus
                    chmod 755 /run/dbus 2>/dev/null || true
                    # Discover installs and updates through PackageKit, but the
                    # private system bus only published Winland's own shims, so
                    # Discover reported "org.freedesktop.PackageKit was not
                    # provided by any .service files". Publish the distro's
                    # PackageKit/polkit service files before the bus starts.
                    for _svc in org.freedesktop.PolicyKit1 org.freedesktop.PackageKit; do
                        if [ -f /usr/share/dbus-1/system-services/${'$'}_svc.service ] && [ ! -f /usr/share/winland/system-services/${'$'}_svc.service ]; then
                            mkdir -p /usr/share/winland/system-services 2>/dev/null || true
                            cp /usr/share/dbus-1/system-services/${'$'}_svc.service /usr/share/winland/system-services/${'$'}_svc.service 2>/dev/null || true
                        fi
                    done
                    rm -f /run/dbus/system_bus_socket
                    dbus-daemon --config-file=/usr/local/share/winland-system-bus.conf --nofork --nopidfile >/tmp/winland-system-bus.log 2>&1 &
                    for _ in $(seq 1 50); do
                        [ -S /run/dbus/system_bus_socket ] && break
                        sleep 0.1
                    done
                    export DBUS_SYSTEM_BUS_ADDRESS=unix:path=/run/dbus/system_bus_socket
                    # Activate both bridge services up front: libnm/bluetoothctl
                    # do not retry when the very first connection races the
                    # shim's startup ("NetworkManager is not running").
                    for _svc in org.freedesktop.NetworkManager org.bluez; do
                        dbus-send --system --dest=org.freedesktop.DBus / org.freedesktop.DBus.StartServiceByName "string:${'$'}_svc" uint32:0 >/dev/null 2>&1 || true
                    done
                    # No systemd here, so the store's backend has to be started
                    # explicitly. polkitd first: PackageKit refuses privileged
                    # transactions when org.freedesktop.PolicyKit1 is absent.
                    if [ -x /usr/lib/polkit-1/polkitd ] && ! pgrep -x polkitd >/dev/null 2>&1; then
                        ( /usr/lib/polkit-1/polkitd --no-debug >/tmp/polkitd.log 2>&1 & ) || true
                    fi
                    if [ -x /usr/libexec/packagekitd ] && ! pgrep -x packagekitd >/dev/null 2>&1; then
                        ( /usr/libexec/packagekitd >/tmp/packagekitd.log 2>&1 & ) || true
                    fi
                    log_runtime_guest "D-Bus system bus: ${'$'}DBUS_SYSTEM_BUS_ADDRESS (services: /usr/share/winland/system-services)"
                fi

                echo "Starting D-Bus Session Bus..."
                if command -v dbus-launch >/dev/null 2>&1; then
                    eval $(dbus-launch --sh-syntax)
                    log_runtime_guest "D-Bus session bus started: DBUS_SESSION_BUS_ADDRESS=${'$'}DBUS_SESSION_BUS_ADDRESS"
                fi

                echo "Starting PulseAudio..."
                WINLAND_AUDIO_MODE="$(cat /etc/winland-audio 2>/dev/null || echo pulse)"
                if [ "${'$'}WINLAND_AUDIO_MODE" = "pipewire" ]; then
                    # The app runs PipeWire + our AAudio sink on the Android side
                    # (see app/src/main/assets/pipewire/winland-pipewire-run.sh);
                    # its PulseAudio-protocol socket is <rootfs>/tmp/pulse/native,
                    # which the guest sees as /tmp/pulse/native. Starting the
                    # in-guest PulseAudio here would steal the default device.
                    echo "Audio: PipeWire host sink enabled (guest PulseAudio skipped)"
                    mkdir -p /tmp/pulse
                    chmod 777 /tmp/pulse 2>/dev/null || true
                    export PULSE_SERVER=unix:/tmp/pulse/native
                    # Clients that rebuild their environment (sudo -u, env -i,
                    # KDE helpers) must land on pipewire-pulse, never on an
                    # autospawned silent PulseAudio.
                    mkdir -p /etc/pulse/client.conf.d
                    cat > /etc/pulse/client.conf.d/00-winland.conf <<CLIENT_EOF
autospawn = no
default-server = unix:/tmp/pulse/native
enable-shm = no
CLIENT_EOF
                    if [ -f /etc/profile.d/winland.sh ]; then
                        sed -i 's#^export PULSE_SERVER=.*#export PULSE_SERVER=unix:/tmp/pulse/native#' /etc/profile.d/winland.sh 2>/dev/null || true
                        grep -q '^export PIPEWIRE_RUNTIME_DIR=' /etc/profile.d/winland.sh 2>/dev/null \
                            || echo 'export PIPEWIRE_RUNTIME_DIR=/tmp' >> /etc/profile.d/winland.sh 2>/dev/null || true
                    fi
                    # pipewire-pulse is started by the app before the session,
                    # but wait briefly so Plasma's first client does not race it.
                    _pa=0
                    while [ "${'$'}_pa" -lt 40 ] && [ ! -S /tmp/pulse/native ]; do
                        sleep 0.1
                        _pa=${'$'}((_pa + 1))
                    done
                    # The Anland compositor also publishes a virtual
                    # "anland-speaker" sink once it starts. Pin our AAudio
                    # sink as the default so KDE's Sound panel and every app
                    # play through PipeWire -> AAudio -> phone speaker.
                    if command -v pactl >/dev/null 2>&1; then
                        pactl set-default-sink winland-audio-output 2>/dev/null || true
                    fi
                    log_runtime_guest "RUN: audio=PipeWire, PULSE_SERVER=unix:/tmp/pulse/native"
                else
                if [ -f /etc/profile.d/winland.sh ]; then
                    sed -i 's#^export PULSE_SERVER=.*#export PULSE_SERVER=$PULSE_SERVER_VAL#' /etc/profile.d/winland.sh 2>/dev/null || true
                fi
                chmod 1777 /tmp 2>/dev/null || true
                mkdir -p /tmp/pulse-runtime
                chmod 777 /tmp/pulse-runtime 2>/dev/null || true
                rm -rf /tmp/pulse-verbose.log $PULSE_SOCKET_PATH /tmp/pulse.pa
                mkdir -p /root/.config/pulse
                cat <<CLIENT_EOF > /root/.config/pulse/client.conf
                autospawn = no
                default-server = $PULSE_SERVER_VAL
CLIENT_EOF
                # Global (not just root's) client config: a guest process that
                # rebuilds its environment (sudo -u, env -i, a KDE helper, a
                # Flatpak launcher) must still find this session's server.
                # Without it, such clients autospawn a second PulseAudio with
                # only a null sink, so the desktop "plays" audio that never
                # reaches Android.
                mkdir -p /etc/pulse/client.conf.d
                cat <<CLIENT_EOF > /etc/pulse/client.conf.d/00-winland.conf
                autospawn = no
                default-server = $PULSE_SERVER_VAL
                enable-shm = no
CLIENT_EOF
                mkdir -p /tmp/audio_bridge
                chmod 777 /tmp/audio_bridge
                mkfifo -m 666 /tmp/audio_bridge/fifo 2>/dev/null || true
                # Do NOT pre-create mic_fifo: module-pipe-source calls mkfifo()
                # itself and treats EEXIST as fatal ("Source AndroidMic does
                # not exist"). Drop any stale FIFO so PulseAudio creates it.
                rm -f /tmp/audio_bridge/mic_fifo
                exec 3<>/tmp/audio_bridge/fifo
                cat <<PULSE_EOF > /tmp/pulse.pa
                load-module module-native-protocol-unix auth-anonymous=1 socket=$PULSE_SOCKET_PATH
                load-module module-pipe-sink sink_name=AndroidSink file=/tmp/audio_bridge/fifo format=s16le channels=2 rate=44100
                set-default-sink AndroidSink
                load-module module-pipe-source source_name=AndroidMic file=/tmp/audio_bridge/mic_fifo format=s16le channels=1 rate=44100
                # module-pipe-source only drains its FIFO while the source is
                # RUNNING, and a source only runs while some client records
                # from it. Loop it into a muted null sink so the microphone
                # FIFO is always drained; otherwise the app's non-blocking
                # writes fill the pipe and return EAGAIN, and recording never
                # produces a sample.
                load-module module-null-sink sink_name=MicDrain rate=44100 channels=1
                load-module module-loopback source=AndroidMic sink=MicDrain latency_msec=50
                set-default-source AndroidMic
PULSE_EOF

                chmod 755 /run 2>/dev/null || true
                mkdir -p /var/run/pulse
                unset PULSE_SERVER
                rm -f /run/user/0/pulse/pid 2>/dev/null || true
                pulseaudio -n -F /tmp/pulse.pa --daemonize --realtime=no --disallow-exit --exit-idle-time=-1 --disable-shm=yes --use-pid-file=false --log-target=file:/tmp/pulse-verbose.log -vvvv || true
                pulse_wait_ok=0
                j=0
                while [ "${'$'}j" -lt 10 ]; do
                    if [ -S $PULSE_SOCKET_PATH ]; then
                        chmod 777 $PULSE_SOCKET_PATH 2>/dev/null || true
                        pulse_wait_ok=1
                        log_runtime_guest "RUN: confirmed pulse socket at $PULSE_SOCKET_PATH"
                        break
                    fi
                    sleep 1
                    j=${'$'}((j + 1))
                done
                export PULSE_SERVER=$PULSE_SERVER_VAL
                if [ "${'$'}pulse_wait_ok" -ne 1 ]; then
                    log_runtime_guest "WARN: pulse socket missing at $PULSE_SOCKET_PATH"
                fi
                fi

                export WAYLAND_DISPLAY=wayland-0

                # There is no in-process compositor any more: the compositor
                # (Anland-patched KWin) runs inside the guest and creates its
                # own Wayland socket, so there is no host socket to wait for.
                mkdir -p "${'$'}XDG_RUNTIME_DIR"
                log_runtime_guest 'RUN: parent runtime dir ready'

                # /etc/bash.bashrc shipped by the distro can be left syntactically
                # broken by a partial upgrade; a broken file makes every
                # interactive shell lose PATH, so Konsole reported
                # "sudo: command not found" even though sudo was installed and
                # setuid. Replace it with a minimal, always-valid PATH guard.
                cat > /etc/bash.bashrc <<'WINLAND_BASHRC_EOF'
case ":${'$'}{PATH}:" in
    *:/usr/bin:*) ;;
    *) export PATH="/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin${'$'}{PATH:+:${'$'}{PATH}}" ;;
esac
[ -n "${'$'}{PS1-}" ] && shopt -s checkwinsize 2>/dev/null || true
WINLAND_BASHRC_EOF
                chmod 0644 /etc/bash.bashrc 2>/dev/null || true

                unset SESSION_MANAGER

                export DISPLAY=:0
                export WAYLAND_DISPLAY=wayland-0
                export XDG_SESSION_TYPE=wayland
                export XDG_CURRENT_DESKTOP=KDE
                export XCURSOR_PATH=/usr/share/icons
                export XCURSOR_THEME=default
                export QT_QPA_PLATFORM=xcb
                export GDK_BACKEND=wayland
                export SDL_VIDEODRIVER=wayland
                export PULSE_SERVER=$PULSE_SERVER_VAL
                export GDK_SCALE=1
                export GDK_DPI_SCALE=$desktopScale
                export ELM_SCALE=$desktopScale
                export QT_AUTO_SCREEN_SCALE_FACTOR=1
                export QT_SCALE_FACTOR=$desktopScale
                export XKB_DEFAULT_LAYOUT=us,ara
                export XKB_DEFAULT_OPTIONS=grp:shift_caps_toggle,grp_led:scroll
                export MOZ_ENABLE_WAYLAND=1
                # Firefox under proot: no real namespaces/seccomp, so the
                # sandbox and the socket process break networking entirely.
                # Disabling them restores connectivity (apt/wget unaffected).
                export MOZ_DISABLE_SANDBOX=1
                export MOZ_DISABLE_CONTENT_SANDBOX=1
                export MOZ_DISABLE_GMP_SANDBOX=1
                export MOZ_DISABLE_RDD_SANDBOX=1
                export MOZ_DISABLE_SOCKET_PROCESS=1
                export no_proxy=localhost,127.0.0.1
                export NO_PROXY=localhost,127.0.0.1
                export _JAVA_AWT_WM_NONREPARENTING=1

                # GPU / zero-copy: KGSL render node + Mesa freedreno. drmshim
                # (deployed by ProotManager from assets/gpu/drmshim.so)
                # presents the sandbox-denied DRM render node backed by
                # /dev/kgsl-3d0 and answers the DRM version probe, so
                # libdrm/Mesa select the kgsl winsys instead of falling back
                # to llvmpipe. FD_KGSL_ENABLE_DMABUF=1 makes KGSL allocate
                # dma-bufs; the host Smithay compositor imports them through
                # EGL_EXT_image_dma_buf_import, giving the zero-copy display
                # path rather than a CPU upload of every frame.
                # The distro Mesa cannot do KGSL, so the device node alone is
                # not enough: the driver that ships the kgsl winsys has to be
                # present too (MesaKgslLayer binds it over /usr/lib).
                GPU_READY=0
                if [ -e /dev/kgsl-3d0 ] && [ -f /usr/local/lib/drmshim.so ] \
                    && [ -f /usr/lib/aarch64-linux-gnu/dri/kgsl_dri.so ]; then
                    GPU_READY=1
                fi
                if [ "${'$'}GPU_READY" -eq 1 ]; then
                    # The guest compositor and its clients talk to the KGSL
                    # render node through Anland's patched Mesa, so no DRM shim
                    # preload is needed (and it would hide /dev/kgsl-3d0).
                    export MESA_LOADER_DRIVER_OVERRIDE=kgsl
                    export GALLIUM_DRIVER=freedreno
                    export FD_FORCE_KGSL=1
                    export TURNIP_KMD=kgsl
                    export XWAYLAND_FORCE_KGSL_SURFACELESS=1
                    unset LIBGL_ALWAYS_SOFTWARE
                    log_runtime_guest 'RUN: GPU path enabled (kgsl/freedreno)'
                else
                    export GALLIUM_DRIVER=llvmpipe
                    export LIBGL_ALWAYS_SOFTWARE=1
                    export WLR_RENDERER=pixman
                    log_runtime_guest 'RUN: no KGSL render node; software rendering'
                fi

                # Silence "groups: cannot find name for group ID" for Android
                # supplementary GIDs inherited by proot (idempotent, runs at
                # every boot so already-installed systems are covered too).
                /usr/bin/id -G 2>/dev/null | /usr/bin/tr ' ' '\n' | /usr/bin/xargs -I GID /usr/bin/sh -c '/usr/bin/getent group GID >/dev/null 2>&1 || echo android_gid_GID:x:GID: >> /etc/group'

                # Chromium + proot: libdrm needs a DRM render node. The real
                # /dev/dri/renderD128 is not openable from the Android app
                # sandbox, and the fake node is KGSL (not a DRM device), so
                # without the shim drmGetDevices2() returns no devices and
                # Chromium aborts with SIGTRAP ("Trace/breakpoint trap").
                # proot also cannot provide the namespaces/seccomp Chromium's
                # sandbox needs.
                #
                # Replace /usr/bin/chromium (the distro launcher script) with
                # a wrapper and keep the original as chromium.dist. Writing the
                # wrapper in-place, rather than only in /usr/local/bin, is
                # required because bash caches the resolved path of a command
                # already run in the current shell (`hash`), so a plain
                # `chromium` keeps hitting the old /usr/bin path. Rewrite on
                # every boot so a GPU/software switch or an apt upgrade that
                # restores the launcher is handled too.
                # Older rootfs images carried a /usr/local/bin/chromium shim. It hard-codes DISPLAY=:0 and
                # --ozone-platform=x11, and because /usr/local/bin precedes
                # /usr/bin in PATH it shadows the per-boot wrapper below and
                # pins the browser to software X11 even when the GPU path is
                # available. The wrapper below supersedes it, so drop ours.
                if [ -f /usr/local/bin/chromium ] && ! [ -L /usr/local/bin/chromium ] \
                    && grep -q 'Winland: proot has no user/PID namespaces' /usr/local/bin/chromium 2>/dev/null; then
                    rm -f /usr/local/bin/chromium 2>/dev/null || true
                fi
                # Chromium runs native Wayland + GPU first (Portal runs it
                # with no GL flags at all on the same stack: native Wayland
                # + defaults gives GPU rasterisation and WebGL on Mesa).
                # If that dies during startup the wrapper retries once on
                # Xwayland with the same GPU flags; software rendering is
                # only the explicit opt-in escape hatch in the wrapper.
                #
                # The wrapper is written with a quoted heredoc, not printf: a
                # printf arg is expanded by the shell that generates the file,
                # and an earlier version expanded the profile variable there
                # (where it is unset), producing an empty --user-data-dir --
                # Chromium then failed on its own empty profile path.
                # Preserve the distro launcher as .dist BEFORE touching
                # /usr/bin/chromium. A stale wrapper from an older build
                # must be replaced, but the .dist copy must exist first:
                # deleting the wrapper without .dist leaves no launcher
                # to wrap (observed on-device: chromium.dist missing,
                # wrapper never rewritten, GPU path dead).
                if [ -x /usr/bin/chromium ] && ! grep -q WINLAND_CHROMIUM_WRAPPER /usr/bin/chromium 2>/dev/null; then
                    cp -af /usr/bin/chromium /usr/bin/chromium.dist 2>/dev/null || true
                fi
                # A wrapper written by an older build (Wayland-first, software
                # X11 only) must be replaced too, otherwise the GPU path never
                # takes effect. Only delete it when .dist already exists;
                # otherwise keep the wrapper rather than breaking launch.
                if grep -q 'WINLAND_CHROMIUM_WRAPPER' /usr/bin/chromium 2>/dev/null \
                    && ! grep -q 'WINLAND_CHROMIUM_GPU_WAYLAND' /usr/bin/chromium 2>/dev/null \
                    && [ -x /usr/bin/chromium.dist ]; then
                    rm -f /usr/bin/chromium 2>/dev/null || true
                fi
                if [ -x /usr/bin/chromium.dist ]; then
cat > /usr/bin/chromium <<'WINLAND_CHROMIUM'
#!/bin/sh
# WINLAND_CHROMIUM_WRAPPER
# Clear a stale ProcessSingleton lock before starting.
# A rootful session leaves a root-owned lock inside a profile directory
# owned by the desktop user; SELinux then denies stat/readlink on it, and
# Chromium aborts with "Failed to create .../SingletonLock: File exists"
# instead of starting. Directory listings are still allowed, so detect it
# that way and fall back to a user-owned profile when the lock cannot be
# removed.
profile="${'$'}{HOME:-/home/winland}/.config/chromium"
stale=0
if ls -a "${'$'}profile" 2>/dev/null | grep -qx SingletonLock; then
    target=${'$'}(readlink "${'$'}profile/SingletonLock" 2>/dev/null) || target=
    pid=${'$'}{target##*-}
    case "${'$'}pid" in
        ""|*[!0-9]*) stale=1 ;;
        *) kill -0 "${'$'}pid" 2>/dev/null || stale=1 ;;
    esac
fi
if [ "${'$'}stale" -eq 1 ]; then
    rm -f "${'$'}profile/SingletonLock" "${'$'}profile/SingletonCookie" "${'$'}profile/SingletonSocket" 2>/dev/null
    if ls -a "${'$'}profile" 2>/dev/null | grep -qx SingletonLock; then
        profile="${'$'}{HOME:-/home/winland}/.config/chromium-winland"
    fi
fi
rm -rf "${'$'}profile/SingletonSocket"* 2>/dev/null
mkdir -p "${'$'}profile" 2>/dev/null || true
# Shared options. --no-sandbox is mandatory (proot has no user/PID
# namespaces for Chromium's sandbox); text input goes through the Android IME
# on Wayland.
COMMON="--no-sandbox --disable-dev-shm-usage --password-store=basic --enable-wayland-ime --wayland-text-input-version=3 --user-data-dir=${'$'}profile"

# Software escape hatch: WINLAND_CHROMIUM_SOFTWARE=1, or the same marker file
# the compositor uses.
if [ "${'$'}{WINLAND_CHROMIUM_SOFTWARE:-0}" = "1" ] \
    || [ "$(cat /var/lib/winland/chromium-glmode 2>/dev/null || echo hw)" = "sw" ]; then
    export DISPLAY="${'$'}{DISPLAY:-:0}"
    exec /usr/bin/chromium.dist ${'$'}COMMON --ozone-platform=x11 --disable-gpu \
        --disable-gpu-compositing --enable-unsafe-swiftshader "${'$'}@"
fi

# WINLAND_CHROMIUM_GPU_WAYLAND
# Primary path: native Wayland + GPU rasterisation/WebGL on Mesa with
# no GL-disabling flags at all, the same way Portal runs Chromium.
# Watch the first minute: a Wayland GPU crash at startup (shm pool /
# dmabuf rejection by the compositor) retries once on Xwayland with
# GPU flags (sandbox off there -- its GPU sandbox cannot open the X
# socket under proot). A clean exit (user quit) never relaunches, and
# software rendering remains only the explicit escape hatch above.
export DISPLAY="${'$'}{DISPLAY:-:0}"
/usr/bin/chromium.dist ${'$'}COMMON --ozone-platform=wayland \
    --ignore-gpu-blocklist --enable-gpu-rasterization --enable-zero-copy \
    --enable-unsafe-swiftshader "${'$'}@" &
pid=${'$'}!
_poll=0
while [ ${'$'}_poll -lt 30 ]; do
    kill -0 "${'$'}pid" 2>/dev/null || break
    sleep 2
    _poll=${'$'}((_poll + 1))
done
if kill -0 "${'$'}pid" 2>/dev/null; then
    wait "${'$'}pid"
    exit ${'$'}?
fi
wait "${'$'}pid"
_code=${'$'}?
if [ ${'$'}_code -eq 0 ]; then
    exit 0
fi
rm -f "${'$'}profile/SingletonLock" "${'$'}profile/SingletonCookie" "${'$'}profile/SingletonSocket" 2>/dev/null
exec /usr/bin/chromium.dist ${'$'}COMMON --ozone-platform=x11 --disable-gpu-sandbox \
    --ignore-gpu-blocklist --enable-gpu-rasterization --enable-zero-copy \
    --enable-unsafe-swiftshader "${'$'}@"
WINLAND_CHROMIUM
                    chmod 0755 /usr/bin/chromium 2>/dev/null || true
                fi

                # The setup-time chromium.d fragment also forced --disable-gpu,
                # which overrode the GPU decision above and kept the browser on
                # software rendering even when kgsl/freedreno was available.
                # Rewrite it every boot so the wrapper stays the only place that
                # decides GPU flags; this fragment only turns the IME on.
                if [ -x /usr/bin/chromium.dist ] || [ -x /usr/bin/chromium ]; then
                    mkdir -p /etc/chromium.d 2>/dev/null || true
                    printf '%s\n' \
                        '# Winland: report text fields to the input method (Android keyboard) on Wayland.' \
                        'export CHROMIUM_FLAGS="${'$'}CHROMIUM_FLAGS --enable-wayland-ime --wayland-text-input-version=3"' \
                        > /etc/chromium.d/90-winland-wayland-ime 2>/dev/null || true
                fi

                # Hand the whole home to `winland` on EVERY run (see the
                # post-setup note): the rootfs is app-owned, so winland only
                # has access through the "other" bits. Also clear stale
                # Chromium singleton locks left by a previous failed run.
                # (Applied on the host side above; nothing to do here.)

                # Portal desktop boot scripts: install the exact launcher,
                # plasmashell supervisor and input-method env Portal uses, so
                # the guest boots through Portal's own code path.
                if [ -d /usr/local/lib/winland-guest ]; then
                    mkdir -p /usr/local/bin /usr/local/lib/portal 2>/dev/null || true
                    if [ -f /usr/local/lib/winland-guest/startplasma-localdesktop.sh ]; then
                        cp /usr/local/lib/winland-guest/startplasma-localdesktop.sh /usr/local/bin/startplasma-localdesktop
                        chmod 0755 /usr/local/bin/startplasma-localdesktop
                    fi
                    if [ -f /usr/local/lib/winland-guest/localdesktop-plasmashell-supervisor.sh ]; then
                        cp /usr/local/lib/winland-guest/localdesktop-plasmashell-supervisor.sh /usr/local/bin/localdesktop-plasmashell-supervisor
                        chmod 0755 /usr/local/bin/localdesktop-plasmashell-supervisor
                    fi
                    if [ -f /usr/local/lib/winland-guest/portal-input-method-env.sh ]; then
                        cp /usr/local/lib/winland-guest/portal-input-method-env.sh /usr/local/lib/portal/input-method-env.sh
                        chmod 0644 /usr/local/lib/portal/input-method-env.sh
                    fi
                    # Rootless USB front: the session and terminal preload this
                    # from /usr/local/lib/portal; keep it in sync with the APK.
                    if [ -f /usr/local/lib/winland-guest/libwinland-usb.so ]; then
                        cp /usr/local/lib/winland-guest/libwinland-usb.so /usr/local/lib/portal/libwinland-usb.so
                        chmod 0755 /usr/local/lib/portal/libwinland-usb.so
                    fi
                    # The Debian runtime already ships Portal's preloads in
                    # /usr/local/lib/portal. Keep them: the launcher below
                    # manages that set itself. Only a rootfs without them falls
                    # back to the APK-bound copies (winland-guest).
                    # Portal supervises plasmashell so a GPU hiccup cannot kill
                    # the shell for the rest of the session.
                    if [ -f /etc/xdg/autostart/org.kde.plasmashell.desktop ]; then
                        sed -i 's#^Exec=/usr/bin/plasmashell#Exec=/usr/local/bin/localdesktop-plasmashell-supervisor#' /etc/xdg/autostart/org.kde.plasmashell.desktop 2>/dev/null || true
                        # Many rootfs files are 600 app-owned; the guest user
                        # cannot read the .desktop, so plasma_session silently
                        # skips the shell and no window ever appears.
                        chmod 0644 /etc/xdg/autostart/org.kde.plasmashell.desktop 2>/dev/null || true
                    fi
                    # apt lists written as fake-root are 0700; make them
                    # readable so Discover/apt/distro-release-notifier work.
                    chmod -R a+rX /var/lib/apt/lists 2>/dev/null || true
                    log_runtime_guest 'RUN: Portal desktop launcher + supervisor installed'
                fi

                log_runtime_guest 'RUN: launching Plasma desktop session (proot)'

                # Compositor-owned XWayland serves :0 (guest must NOT start
                # its own — the socket is pre-bound by the compositor).
                x11_wait_ok=0
                k=0
                # KWin starts its own XWayland once the guest compositor is up,
                # i.e. after this script, so there is nothing to probe yet.
                x11_wait_ok=1
                k=20
                log_runtime_guest 'RUN: XWayland is owned by the guest compositor'
                while [ "${'$'}k" -lt 20 ]; do
                    # -S alone is not enough: a socket left behind by a
                    # previous run is a dead inode, and xfce4-session dies with
                    # "xrdb: Invalid argument / Cannot open display" when it
                    # connects to nothing. Probe the protocol with xdpyinfo
                    # (or xset) so only a LIVE server counts.
                    if [ -S /tmp/.X11-unix/X0 ]; then
                        if command -v xdpyinfo >/dev/null 2>&1; then
                            DISPLAY=:0 xdpyinfo >/dev/null 2>&1 && x11_wait_ok=1
                        elif command -v xset >/dev/null 2>&1; then
                            DISPLAY=:0 xset q >/dev/null 2>&1 && x11_wait_ok=1
                        else
                            x11_wait_ok=1
                        fi
                        if [ "${'$'}x11_wait_ok" -eq 1 ]; then
                            log_runtime_guest "RUN: confirmed live compositor X11 socket /tmp/.X11-unix/X0"
                            break
                        fi
                    fi
                    sleep 1
                    k=${'$'}((k + 1))
                done
                if [ "${'$'}x11_wait_ok" -ne 1 ]; then
                    log_runtime_guest "WARN: /tmp/.X11-unix/X0 missing after 20s; X11 apps may fail"
                else
                    # The compositor creates .X11-unix as 0700 and X0 as
                    # srwx------ owned by the app's uid. `winland` runs as uid
                    # 1000, so without relaxing these it cannot open :0 at all
                    # and xfce4-session dies with "Cannot open display: ."
                    # while xrdb reports "Authorization required". The socket is
                    # already inside the app's private files dir, and PRoot maps
                    # every guest client onto the same kernel uid, so widening
                    # the mode does not expose X to any other app.
                    chmod 1777 /tmp/.X11-unix 2>/dev/null || true
                    chmod 0777 /tmp/.X11-unix/X0 2>/dev/null || true
                    chown winland:winland /tmp/.X11-unix/X0 2>/dev/null || true
                fi

                if command -v startplasma-wayland >/dev/null 2>&1; then
                    # Run the desktop session as the unprivileged `winland` user
                    # instead of uid 0. The user is created by setup_debian.sh;
                    # if an older rootfs predates it we create it here too so a
                    # run never fails on a missing account.
                    if ! id winland >/dev/null 2>&1; then
                        log_runtime_guest 'RUN: winland user missing, creating it now'
                        /usr/sbin/useradd -m -s /bin/bash -G sudo,audio,video,plugdev,input,netdev winland >/dev/null 2>&1 \
                            || /usr/sbin/useradd -m -s /bin/bash winland >/dev/null 2>&1 || true
                        printf 'winland:%s\n' "123456" | /usr/sbin/chpasswd 2>/dev/null || true
                    fi
                    # Android grants socket() only to members of the aid_inet
                    # group (gid 3003). The guest `winland` user must be in it or
                    # any in-guest server (including our Chromium WebGL probe)
                    # fails with EACCES on socket().
                    /usr/bin/grep -q '^aid_inet:' /etc/group || /usr/sbin/groupadd -g 3003 aid_inet 2>/dev/null || true
                    /usr/sbin/usermod -aG aid_inet winland 2>/dev/null || true

                    # Hand the whole home to `winland` on EVERY run, not only
                    # when the account was just created. The rootfs itself is
                    # owned by the app's uid, so a home left with that owner is
                    # writable only through the fake-root mapping: XFCE then
                    # fails with 'Can't save user-dirs.dirs' and cannot create
                    # ~/.config/xfce4 on first start.
                    #
                    # The home must stay app-owned (chown inside proot would
                    # change host ownership and break the app's own access), so
                    # grant access to the guest user through the "other" bits:
                    # winland runs with a different real uid than the app, and
                    # `u+rwX` alone leaves it locked out. Also clear stale
                    # Chromium singleton locks left by a previous failed run;
                    # Chromium's ProcessSingleton cannot replace a lock it
                    # cannot readlink.
                    mkdir -p /home/winland/.config /home/winland/.cache 2>/dev/null || true
                    # The recursive chmod over the home already ran host-side
                    # before proot started; repeating it here costs ~10s per
                    # boot (every inode is a ptrace stop). Only the top-level
                    # dirs need relaxing after the guest may have recreated
                    # them.
                    chmod 0777 /home/winland /home/winland/.config /home/winland/.cache 2>/dev/null || true
                    rm -f /home/winland/.config/chromium/SingletonLock \
                          /home/winland/.config/chromium/SingletonSocket \
                          /home/winland/.config/chromium/SingletonCookie 2>/dev/null || true
                    rm -rf /home/winland/.config/chromium/SingletonSocket* 2>/dev/null || true

                    # The PARENT runtime dir (XDG_RUNTIME_DIR, /run/user/0)
                    # belongs to root and must stay root's: chowning it to
                    # `winland` is what produced
                    # 'XDG_RUNTIME_DIR "/run/user/0" is owned by uid 1000, not
                    # our uid 0' from the parent D-Bus and PulseAudio. Only the
                    # session's own dir below is handed to winland.
                    chmod 0700 "${'$'}XDG_RUNTIME_DIR" 2>/dev/null || true

                    # Launch as winland. `runuser` is in util-linux but is not
                    # guaranteed on every rootfs, so fall back to `su`. Both start
                    # a login shell that re-reads /etc/profile.d/winland.sh, which
                    # restores the session env (WAYLAND_DISPLAY, PULSE_SERVER,
                    # GDK/QT scales) under the new uid -- so none of it is passed
                    # here explicitly.
                    # The D-Bus session bus must belong to `winland`, not root:
                    # `dbus-run-session -- runuser -u winland ...` creates the bus
                    # as uid 0, and xfce4-session (running as winland) is then
                    # denied every reply -- "Unable to connect to dbus: The
                    # connection is closed" followed by a cascade of
                    # GLib-GIO-CRITICAL assertions. So the order is reversed:
                    # drop privileges first, then open the bus inside.
                    #
                    # The launch command is plain `startxfce4` (no --wayland
                    # flag). The session type is chosen purely through the
                    # environment below: WAYLAND_DISPLAY points at the socket the
                    # compositor publishes, XDG_SESSION_TYPE says wayland, and
                    # DISPLAY is cleared so startxfce4 does not short-circuit with
                    # "X server already running on display :0" and take the X11
                    # branch. X11 clients still work afterwards because the
                    # compositor owns XWayland on :0.
                    # XDG_RUNTIME_DIR must belong to the uid that owns the
                    # session. The parent script sets it to /run/user/0 (root),
                    # so `winland` inherits a directory it does not own and both
                    # D-Bus ("XDG_RUNTIME_DIR is owned by uid X, not our uid Y")
                    # and XWayland ("/tmp/.X11-unix not owned by root or us")
                    # refuse to work. Hand the session its own runtime dir and
                    # a Wayland socket symlink inside it.
                    WUID=$(id -u winland 2>/dev/null || echo 1000)
                    # The per-user /run/user path is rootfs state that may be owned by a
                    # different uid from an earlier root run. Use an app-owned
                    # tmp path so the host kernel (real uid) can always write.
                    WRUNTIME=/tmp/winland-runtime/winland
                    # -R, not just the directory: leftover children from an
                    # earlier run (dbus-1/, pulse/, wayland-0) keep the app's
                    # uid and then fail with
                    # 'Failed to create directory /run/user/1000/dbus-1:
                    # Permission denied'.
                    mkdir -p "${'$'}WRUNTIME" 2>/dev/null || true
                    chmod 700 "${'$'}WRUNTIME" 2>/dev/null || true
                    ln -sfn /tmp/wayland-0 "${'$'}WRUNTIME/wayland-0" 2>/dev/null || true

                    # ---- KDE Plasma on the Anland transport -----------------
                    # The complete launch sequence lives here rather than in a
                    # guest-side helper script: start the relay daemon, then
                    # hand the session to startplasma-wayland. Anland's patched
                    # KWin connects to the daemon socket the app's consumer
                    # listens on, so the compositor runs *in the guest* and the
                    # app only presents its frames.
                    WUID=$(id -u winland 2>/dev/null || echo 1000)
                    WRUNTIME=/tmp/winland-runtime/winland
                    # Portal's Rust core owns the Anland broker listener on the
                    # host at <files>/anland/display.sock, bound into the guest
                    # at /tmp/anland/display.sock. No guest relay daemon.
                    ANLAND_SOCKET=/tmp/anland/display.sock
                    mkdir -p "${'$'}WRUNTIME" /tmp/anland /tmp/.X11-unix 2>/dev/null || true
                    chmod 700 "${'$'}WRUNTIME" 2>/dev/null || true
                    chmod 1777 /tmp/.X11-unix 2>/dev/null || true
                    chown winland:winland "${'$'}WRUNTIME" 2>/dev/null || true
                    _i=0
                    while [ ! -S "${'$'}ANLAND_SOCKET" ] && [ "${'$'}_i" -lt 100 ]; do
                        sleep 0.1
                        _i=${'$'}((_i + 1))
                    done
                    [ -S "${'$'}ANLAND_SOCKET" ] \
                        && log_runtime_guest 'RUN: Portal Anland broker socket ready' \
                        || log_runtime_guest 'WARN: Portal Anland broker socket missing'

                    # startplasma treats the presence of /run/systemd/system as
                    # "booted with systemd". Inside proot no systemd is running,
                    # so it spends tens of seconds retrying systemd D-Bus
                    # activation before falling back to classic boot. Remove the
                    # stale runtime dir (recreated on a real boot) so classic
                    # boot is used immediately and the desktop appears faster.
                    rm -rf /run/systemd 2>/dev/null || true

                    # Password policy: both root and the desktop user are
                    # `123456`. Re-applied every boot so a rootfs whose shadow
                    # entry was never written (setup ran before the user
                    # existed) still gets one, and so a changed password does
                    # not lock the user out of the in-guest terminal.
                    #
                    # chpasswd without -e rewrites the shadow database through
                    # pwconv: ~52 s per call under proot, because every file
                    # operation is a ptrace stop. Feeding the precomputed
                    # SHA-512 crypt hash to `chpasswd -e` takes ~1 s.
                    WINLAND_PW_HASH='${'$'}6${'$'}ftAAgyiCNNNErtDd${'$'}BMuBDLa28StmIYy3mRAAmOSOWhYqYJrMn3NUNuJnsEWEJmlkjmO2tOX/igNvYY7uQU5vLaALuYc7g1y0OVzoQ.'
                    printf 'root:%s\n' "${'$'}WINLAND_PW_HASH" | /usr/sbin/chpasswd -e 2>/dev/null || true
                    if /usr/bin/id winland >/dev/null 2>&1; then
                        printf 'winland:%s\n' "${'$'}WINLAND_PW_HASH" | /usr/sbin/chpasswd -e 2>/dev/null || true
                    fi
                    # chpasswd rewrites /etc/passwd and /etc/group as 0600 root.
                    # The session's fake uid 1000 must be able to read them:
                    # dbus-daemon calls getpwuid() on startup and aborts Plasma
                    # with "Could not get password database information ...
                    # Memory allocation failure in message bus" otherwise.
                    chmod 0644 /etc/passwd /etc/group 2>/dev/null || true

                    # The session runs in a second proot instance (uid 1000), so
                    # this one only has to publish readiness and stay alive: the
                    # services it started (D-Bus system bus, PulseAudio,
                    # PackageKit, polkit, Anland) are tracees of THIS proot and
                    # stop working the moment it detaches.
                    env > /tmp/session-env-full.txt 2>/dev/null || true
                    touch /tmp/winland-prep.done
                    log_runtime_guest 'RUN: services ready; desktop starts as winland (uid 1000) in a second proot'
                    exec sleep 1000000
                else
                    log_runtime_guest "FATAL: startplasma-wayland is missing from the guest (install plasma-workspace)"
                    exit 1
                fi
CHROOT_EOF
            ) >> "${'$'}RUNTIME_LOG" 2>&1 &
            PREP_PID=${'$'}!

            # Wait (bounded) for the service instance to signal readiness, then
            # run the desktop as the plain user. No shell-interpolated command
            # string this time: the environment is set explicitly, and
            # PULSE_SERVER is the real socket (it used to be expanded to an
            # empty string here, which left the whole KDE session with no audio
            # server).
            PREP_OK=0
            _w=0
            while [ "${'$'}_w" -lt 180 ]; do
                if [ -f "$tmpDir/winland-prep.done" ]; then PREP_OK=1; break; fi
                sleep 1
                _w=${'$'}((_w + 1))
            done
            rm -f "$tmpDir/winland-prep.done" 2>/dev/null || true
            if [ "${'$'}PREP_OK" -ne 1 ]; then
                echo "$(date '+%Y-%m-%d %H:%M:%S') WARN: services not ready after 180s; starting the session anyway" >> "$tmpDir/chroot-run.log"
            fi

            proot_enter_winland $rootfsDir "$externalStoragePath" <<'WINLAND_EOF' >"$tmpDir/session.log" 2>&1
                export HOME=/home/winland
                export USER=winland
                export LOGNAME=winland
                cd /home/winland 2>/dev/null || true
                export XDG_RUNTIME_DIR=/tmp/winland-runtime/winland
                export ANLAND_SOCKET=/tmp/anland/display.sock
                export DBUS_SYSTEM_BUS_ADDRESS=unix:path=/run/dbus/system_bus_socket
                export XDG_SESSION_TYPE=wayland
                export XDG_CURRENT_DESKTOP=KDE
                export XDG_SESSION_DESKTOP=KDE
                export ANLAND=1
                export QT_QPA_PLATFORM=wayland
                export GDK_BACKEND=wayland
                # GPU path, ported from Portal (src/android/anland/mod.rs
                # guest_mesa_env). EGL_PLATFORM must NOT be set: surfaceless
                # forces QtQuick onto software. ANLAND_NO_DRM_DEVICE=1 hides
                # the compositor's DRM advertisement (dmabuf main device 0:0)
                # so Chrome does not abort on KGSL's missing DRM version.
                unset EGL_PLATFORM LIBGL_ALWAYS_SOFTWARE
                export ANLAND_NO_DRM_DEVICE=1
                export ANLAND_SKIP_IMPLICIT_SYNC_WAIT=1
                # Firefox: native Wayland + forced WebRender. Gecko's gfxInfo
                # cannot identify the Adreno (there is no real DRM device) and
                # silently falls back to software WebRender without these, and
                # MOZ_DRM_DEVICE is the only way it learns the render node, so
                # DMABUF (and therefore VA-API) stays off without it.
                export MOZ_ENABLE_WAYLAND=1
                export MOZ_WEBRENDER=1
                export MOZ_ACCELERATED=1
                export MOZ_SHM_NO_SEALS=1
                export MOZ_FAKE_NO_SANDBOX=1
                export MOZ_DISABLE_CONTENT_SANDBOX=1
                export MOZ_USE_XINPUT2=1
                export MOZ_DRM_DEVICE=/dev/dri/renderD128
                # SDL2 prefers X11 even under Wayland; through Xwayland that
                # costs a full extra hop per frame.
                export SDL_VIDEODRIVER=wayland,x11
                # The Android panel is a tablet: let KWin hand pens/touch to
                # clients without zwp_tablet_v2, and stop Qt 5 from offsetting
                # pen strokes under high-DPI scaling.
                export KWIN_WAYLAND_EMULATE_TABLET=1
                export QT_XCB_TABLET_LEGACY_COORDINATES=1
                # Flatpak apps get the KGSL Mesa from Portal's GL extension.
                export FLATPAK_GL_DRIVERS=portal:default:host
                # Hardware video decoding (termux-va): the app's MediaCodec
                # daemon serves this socket, and libva loads the `termuxva`
                # driver from the bound layer. Without either, clients decode
                # in software and nothing breaks.
                export LIBVA_DRIVER_NAME=termuxva
                export LIBVA_DRIVERS_PATH=$GUEST_VA_DIR
                export TERMUX_VA_BRIDGE=1
                export TERMUX_VA_GPU_BACKEND=kgsl
                export TERMUX_VA_SOCKET=$GUEST_VA_SOCKET
                WINLAND_AUDIO_MODE="$(cat /etc/winland-audio 2>/dev/null || echo pulse)"
                if [ "${'$'}WINLAND_AUDIO_MODE" = "pipewire" ]; then
                    export PULSE_SERVER=unix:/tmp/pulse/native
                    export PIPEWIRE_REMOTE=pipewire-0
                    # The compositor's virtual "anland-speaker" shows up a few
                    # seconds after this point; re-pin our AAudio sink once it
                    # has appeared so it cannot become the default device.
                    ( sleep 10; pactl set-default-sink winland-audio-output >/dev/null 2>&1 ) &
                else
                    export PULSE_SERVER=$PULSE_SERVER_VAL
                fi
                unset DISPLAY WAYLAND_DISPLAY LD_PRELOAD
                # Disable the automatic screen lock: the guest has no real
                # authentication agent and the password prompt cannot be
                # reliably driven with the Android IME. Also make /etc/passwd
                # readable (dbus getpwuid) after any chpasswd rewrite.
                mkdir -p "${'$'}HOME/.config" 2>/dev/null || true
                rm -f "${'$'}HOME/.config/kscreenlockerrc" 2>/dev/null || true
                cat > "${'$'}HOME/.config/kscreenlockerrc" <<'WINLAND_LOCK_EOF' 2>/dev/null || true
[Daemon]
Timeout=0
Autolock=false
LockOnResume=false
WINLAND_LOCK_EOF
                chmod 0644 "${'$'}HOME/.config/kscreenlockerrc" 2>/dev/null || true
                chmod 0644 /etc/passwd /etc/group 2>/dev/null || true
                # Xwayland at 1.5x renders every X11 window at 1.5x the output
                # size: extra GPU work and the X11 drag stutter. One scale for
                # the whole desktop, as Portal runs it.
                if command -v kwriteconfig6 >/dev/null 2>&1; then
                    kwriteconfig6 --file kwinrc --group Xwayland --key Scale 1 >/dev/null 2>&1 || true
                fi
                # Interactive shells must always find guest commands even when
                # the inherited environment has no /usr/bin (Konsole).
                cat > "${'$'}HOME/.bashrc" <<'WINLAND_BASHRC2_EOF'
case ":${'$'}{PATH}:" in
    *:/usr/bin:*) ;;
    *) export PATH="/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin${'$'}{PATH:+:${'$'}{PATH}}" ;;
esac
PS1='\u@localhost:\w\${'$'} '
WINLAND_BASHRC2_EOF
                chmod 0644 "${'$'}HOME/.bashrc" 2>/dev/null || true
                # Guest-side helpers bound in from the APK:
                #  - portal-v4l2: lazy V4L2 front, only opens of /dev/videoN
                #    reach PipeWire's camera emulation (must come first);
                #  - qt-anim-rate: Qt widget animations tick at the display
                #    rate instead of Qt's fixed 60 Hz, which removes the
                #    stutter from Plasma's scroll/animation paths.
                # Portal's Debian runtime manages its own preload set through
                # startplasma-localdesktop. Loading the same libs from
                # winland-guest as well made every process map two copies and
                # killed KWin on startup. Only use the APK copies when the
                # runtime has no Portal preloads at all.
                if [ -f /usr/local/lib/portal/portal-v4l2.so ]; then
                    :
                else
                    WINLAND_PRELOAD=
                    for _lib in portal-v4l2 qt-anim-rate; do
                        if [ -f "/usr/local/lib/winland-guest/${'$'}_lib.so" ]; then
                            WINLAND_PRELOAD="${'$'}{WINLAND_PRELOAD:+${'$'}WINLAND_PRELOAD:}/usr/local/lib/winland-guest/${'$'}_lib.so"
                        fi
                    done
                    [ -n "${'$'}WINLAND_PRELOAD" ] && export LD_PRELOAD="${'$'}WINLAND_PRELOAD"
                fi
                # USB shim is always safe to preload: it only touches paths
                # under /dev/bus/usb and silently falls back to the real open
                # when no broker socket/device is present.
                if [ -r /usr/local/lib/portal/libwinland-usb.so ]; then
                    case ":${'$'}{LD_PRELOAD:-}:" in
                        *:/usr/local/lib/portal/libwinland-usb.so:*) ;;
                        *) export LD_PRELOAD="/usr/local/lib/portal/libwinland-usb.so${'$'}{LD_PRELOAD:+:${'$'}LD_PRELOAD}" ;;
                    esac
                fi
                export LD_LIBRARY_PATH=/usr/local/lib:/usr/lib/aarch64-linux-gnu:/lib/aarch64-linux-gnu
                export LC_ALL=C.UTF-8
                export LANG=C.UTF-8
                export XKB_DEFAULT_LAYOUT=us,ara
                export XKB_DEFAULT_OPTIONS=grp:shift_caps_toggle,grp_led:scroll
                # Portal-compatible session flags. KDE_USE_SYSTEMD=0 stops
                # startplasma from spending its retry budget on a systemd user
                # instance that cannot exist under proot, and the xdg-shell
                # hint stops Qt apps from failing shell-integration
                # negotiation ("Loading shell integration failed").
                export KDE_USE_SYSTEMD=0
                export PLASMA_USE_SYSTEMD=0
                export QT_WAYLAND_SHELL_INTEGRATION=xdg-shell
                export QT_XCB_TABLET_LEGACY_COORDINATES=1
                export PIPEWIRE_RUNTIME_DIR=/tmp
                export SDL_JOYSTICK_DISABLE_UDEV=1
                # Portal's full GPU session contract. The first four select
                # the KGSL winsys and the patched Turnip; the MOZ_* group
                # keeps Firefox on the same hardware path instead of its
                # software fallback, and SDL gets both Wayland and X11.
                export MESA_LOADER_DRIVER_OVERRIDE=kgsl
                export GALLIUM_DRIVER=freedreno
                export FD_FORCE_KGSL=1
                export FD_KGSL_ENABLE_DMABUF=1
                export TURNIP_KMD=kgsl
                export FLATPAK_GL_DRIVERS=portal:default:host
                export MOZ_ENABLE_WAYLAND=1
                export MOZ_DRM_DEVICE=/dev/dri/renderD128
                export MOZ_WEBRENDER=1
                export MOZ_ACCELERATED=1
                export MOZ_SHM_NO_SEALS=1
                export MOZ_FAKE_NO_SANDBOX=1
                export MOZ_DISABLE_CONTENT_SANDBOX=1
                export MOZ_USE_XINPUT2=1
                export SDL_VIDEODRIVER=wayland,x11
                export ANLAND=1
                # Portal disables KWin's Anland audio engine: audio goes through
                # the host PipeWire/AAudio bridge, otherwise KWin keeps probing
                # for an "anland-speaker" sink and floods the session log.
                export ANLAND_DISABLE_AUDIO=1
                # Clients that rebuild their environment look for the
                # PulseAudio socket under XDG_RUNTIME_DIR.
                if [ "${'$'}WINLAND_AUDIO_MODE" = "pipewire" ]; then
                    _pulse_target=/tmp/pulse/native
                else
                    _pulse_target=/tmp/pulse-runtime/native
                fi
                mkdir -p "${'$'}XDG_RUNTIME_DIR/pulse" 2>/dev/null || true
                ln -sfn "${'$'}_pulse_target" "${'$'}XDG_RUNTIME_DIR/pulse/native" 2>/dev/null || true
                # Xwayland runs with a per-boot MIT cookie file that nothing
                # hands to desktop apps, so every X11 client (and Chromium's
                # GPU process) failed with "Authorization required". Publish
                # the newest cookie as ~/.Xauthority, which libXau reads by
                # default. XAUTHORITY itself is deliberately NOT exported:
                # KWin would then place its own Xwayland cookie at that path
                # and our copier could overwrite it with a stale session's.
                (
                    _i=0
                    _xhost_ok=0
                    while [ "${'$'}_i" -lt 120 ]; do
                        _xa=${'$'}(ls -t /tmp/winland-runtime/winland/xauth_* 2>/dev/null | head -1)
                        if [ -n "${'$'}_xa" ]; then
                            cp -f "${'$'}_xa" "${'$'}HOME/.Xauthority" 2>/dev/null \
                                && chmod 600 "${'$'}HOME/.Xauthority" 2>/dev/null
                            # Chromium's ANGLE/GPU helper still hit
                            # "Authorization required" with a valid cookie;
                            # allow local (unix-socket) clients. Everything in
                            # the proot is the same app uid, so this opens no
                            # cross-app path.
                            if [ "${'$'}_xhost_ok" -eq 0 ] \
                                && DISPLAY=:0 XAUTHORITY="${'$'}HOME/.Xauthority" \
                                    xhost +local: >/dev/null 2>&1; then
                                _xhost_ok=1
                            fi
                        fi
                        sleep 0.5
                        _i=${'$'}((_i + 1))
                    done
                ) >/dev/null 2>&1 &
                if [ -e /dev/kgsl-3d0 ] && [ -f /usr/local/lib/drmshim.so ] \
                    && [ -f /usr/lib/aarch64-linux-gnu/dri/kgsl_dri.so ]; then
                    export MESA_LOADER_DRIVER_OVERRIDE=kgsl
                    export TURNIP_KMD=kgsl
                    export GALLIUM_DRIVER=freedreno
                    export FD_FORCE_KGSL=1
                    # dma-buf import/export on KGSL: the zero-copy path the
                    # display consumer imports directly, instead of a CPU
                    # upload of every frame.
                    export FD_KGSL_ENABLE_DMABUF=1
                    export XWAYLAND_FORCE_KGSL_SURFACELESS=1

                    # drmshim presents the sandbox-denied render node backed by
                    # /dev/kgsl-3d0 and answers the DRM version probe, which is
                    # how Mesa selects the kgsl winsys instead of llvmpipe.
                    # Portal preloads it into the compositor only — a global
                    # LD_PRELOAD would hide the real /dev/kgsl-3d0 from every
                    # client. Escape hatch: /var/lib/winland/kwin-glmode with
                    # "sw" keeps the compositor on software rendering.
                    # Portal's patched Xwayland (KGSL frame-callback recovery
                    # leak fix + opaque depth-24 windows). KWin finds Xwayland
                    # through PATH, so prepending this dir selects it without
                    # touching /usr/bin/Xwayland. SHA-gated: a partial copy
                    # falls back to the stock binary instead of hanging drags.
                    XWAYLAND_PORTAL=/usr/local/lib/winland-xwayland
                    XWAYLAND_SHA=f94c8d208efbe2690c21130feda006de9fe54bf673e662ff07629b885a189179
                    if [ -x "${'$'}XWAYLAND_PORTAL/Xwayland" ] \
                        && [ "$(sha256sum "${'$'}XWAYLAND_PORTAL/Xwayland" 2>/dev/null | cut -d' ' -f1)" = "${'$'}XWAYLAND_SHA" ]; then
                        export PATH="${'$'}XWAYLAND_PORTAL:${'$'}PATH"
                        echo "$(date '+%Y-%m-%d %H:%M:%S') RUN: Xwayland=portal-patched" >> /tmp/chroot-run.log 2>/dev/null || true
                    else
                        echo "$(date '+%Y-%m-%d %H:%M:%S') RUN: Xwayland=stock (patched binary missing/bad sha)" >> /tmp/chroot-run.log 2>/dev/null || true
                    fi

                    _glmode=$(cat /var/lib/winland/kwin-glmode 2>/dev/null || echo hw)
                    if [ "${'$'}_glmode" != "sw" ] \
                        && LD_PRELOAD=/usr/local/lib/drmshim.so /bin/true >/dev/null 2>&1; then
                        # The wrapper is created host-side (above) with a real
                        # 0755 mode; chmod inside proot only fakes permissions.
                        echo "$(date '+%Y-%m-%d %H:%M:%S') RUN: GPU compositor shim enabled" >> /tmp/chroot-run.log 2>/dev/null || true
                    else
                        echo "$(date '+%Y-%m-%d %H:%M:%S') RUN: GPU shim skipped (glmode=${'$'}_glmode)" >> /tmp/chroot-run.log 2>/dev/null || true
                    fi
                fi
                # Firefox / Thunderbird: force the GPU path on (Portal's
                # core::guest_browser prefs). Gecko's gfxInfo cannot identify
                # the Adreno without a real DRM render node, concludes
                # SOFTWARE_GL and blocklists hardware compositing even though
                # real Adreno contexts work. syspref.js covers a first start,
                # before any profile exists; the user.js block covers profiles
                # created by an earlier run.
                mkdir -p /etc/firefox 2>/dev/null || true
                cat > /etc/firefox/syspref.js <<'WINLAND_FIREFOX'
// Winland: GPU compositing, WebGL and VA-API; rewritten on every boot.
pref("gfx.webrender.all", true);
pref("layers.acceleration.force-enabled", true);
pref("webgl.force-enabled", true);
pref("widget.wayland.fractional-scale.enabled", true);
pref("dom.webgpu.enabled", true);
pref("media.ffmpeg.vaapi.enabled", true);
pref("media.hardware-video-decoding.enabled", true);
pref("browser.sessionstore.max_resumed_crashes", -1);
pref("toolkit.startup.max_resumed_crashes", -1);
pref("dom.pointer-lock.unadjusted-movement.enabled", false);
WINLAND_FIREFOX
                for _prof in "${'$'}HOME"/.mozilla/firefox/*/; do
                    [ -d "${'$'}_prof" ] || continue
                    if ! grep -q 'BEGIN Winland preferences' "${'$'}_prof/user.js" 2>/dev/null; then
                        {
                            echo '// BEGIN Winland preferences'
                            echo 'user_pref("gfx.webrender.all", true);'
                            echo 'user_pref("layers.acceleration.force-enabled", true);'
                            echo 'user_pref("webgl.force-enabled", true);'
                            echo 'user_pref("widget.wayland.fractional-scale.enabled", true);'
                            echo 'user_pref("dom.webgpu.enabled", true);'
                            echo 'user_pref("media.ffmpeg.vaapi.enabled", true);'
                            echo 'user_pref("media.hardware-video-decoding.enabled", true);'
                            echo 'user_pref("dom.pointer-lock.unadjusted-movement.enabled", false);'
                            echo '// END Winland preferences'
                        } >> "${'$'}_prof/user.js" 2>/dev/null || true
                    fi
                done

                mkdir -p "${'$'}XDG_RUNTIME_DIR" 2>/dev/null || true
                # The staged APK copy is authoritative: an app upgrade must not
                # keep running the previous version of the D-Bus device shims.
                for shim in winland-netmanager winland-bluez; do
                    if [ -f "/usr/local/lib/winland-guest/${'$'}shim" ]; then
                        cp "/usr/local/lib/winland-guest/${'$'}shim" "/usr/local/bin/${'$'}shim" 2>/dev/null || true
                        chmod 0755 "/usr/local/bin/${'$'}shim" 2>/dev/null || true
                    fi
                done
                if [ -x /usr/local/bin/winland-netmanager ]; then
                    ( sleep 2; exec nohup /usr/local/bin/winland-netmanager >/tmp/netmanager.log 2>&1 ) &
                fi
                if [ -x /usr/local/bin/winland-bluez ]; then
                    ( sleep 8; exec nohup /usr/local/bin/winland-bluez >/tmp/bluez.log 2>&1 ) &
                fi
                if command -v nm-applet >/dev/null 2>&1; then
                    ( sleep 20; exec nohup nm-applet --no-agent >/tmp/nm-applet.log 2>&1 ) &
                fi
                if command -v blueman-applet >/dev/null 2>&1; then
                    ( sleep 24; exec nohup blueman-applet >/tmp/blueman.log 2>&1 ) &
                fi
                echo "LD_LIBRARY_PATH=${'$'}LD_LIBRARY_PATH" >/tmp/session-env.txt
                # Portal's own desktop boot path (the launcher and supervisor
                # Portal's Debian runtime uses). It runs
                # `dbus-run-session -- /usr/bin/startplasma-wayland` internally.
                if [ -x /usr/local/bin/startplasma-localdesktop ]; then
                    exec /usr/local/bin/startplasma-localdesktop
                fi
                exec dbus-run-session -- startplasma-wayland
WINLAND_EOF

            echo "$(date '+%Y-%m-%d %H:%M:%S') RUN: desktop session ended" >> "$tmpDir/chroot-run.log"
            kill "${'$'}PREP_PID" 2>/dev/null || true
        """.trimIndent()
    }

    fun buildProotStopScript(filesDir: String, rootfsDir: String): String {
        return """
            #!/system/bin/sh
            # proot sessions share the host PID namespace, so plain pkill
            # from the app UID is enough. No umount needed (no real mounts).
            # Tolerant by design: always exits 0 (even with nothing to kill)
            # so Restart never aborts on "failed to stop before restart".
            PKILL_BIN=$(command -v pkill 2>/dev/null || echo /system/bin/pkill)
            PGREP_BIN=$(command -v pgrep 2>/dev/null || echo /system/bin/pgrep)
            stop_pattern() {
                pat="$1"
                # No unconditional sleep: a boot with no stale session used to
                # spend 8s here per runner for nothing. Only wait when a
                # process actually matched, and only briefly.
                if "${'$'}PKILL_BIN" -f "${'$'}pat" 2>/dev/null; then
                    sleep 0.2
                    if "${'$'}PGREP_BIN" -f "${'$'}pat" >/dev/null 2>&1; then
                        "${'$'}PKILL_BIN" -9 -f "${'$'}pat" 2>/dev/null || true
                    fi
                fi
            }
            # Exact-name match for Xwayland (see prelude note): never
            # friendly-fire the compositor-owned xwayland-runner child.
            stop_exact() {
                pat="$1"
                if "${'$'}PKILL_BIN" -x "${'$'}pat" 2>/dev/null; then
                    sleep 0.2
                    if "${'$'}PGREP_BIN" -x "${'$'}pat" >/dev/null 2>&1; then
                        "${'$'}PKILL_BIN" -9 -x "${'$'}pat" 2>/dev/null || true
                    fi
                fi
            }
            stop_pattern kwin_wayland
            stop_pattern plasmashell
            stop_pattern ksmserver
            # The host relay daemon (libanland_daemon.so, plus the
            # files/anland/*.sock path) shares this PID namespace. Match only
            # the guest relay path: a bare `anland` pattern kills the host
            # daemon the session is about to connect to.
            stop_pattern 'anland-static'
            stop_pattern '/usr/local/bin/anland( |$)'
            stop_pattern labwc
            stop_exact Xwayland
            stop_pattern pulseaudio
            stop_pattern dbus-daemon
            # Post-kill stale-lock sweep (allowlist ONLY, unprivileged:
            # app-owned only; root-owned reported). Never touches wayland-0.
            for _lock in $filesDir/tmp/.X*-lock; do
                [ -e "${'$'}_lock" ] || continue
                _disp=$(basename "${'$'}_lock" | sed 's/^\.X\(.*\)-lock$/\1/')
                if [ "${'$'}_disp" = "0" ]; then continue; fi
                if [ ! -S "$filesDir/tmp/.X11-unix/X${'$'}_disp" ]; then
                    rm -f "${'$'}_lock" 2>/dev/null || true
                fi
            done
            if [ -d $rootfsDir/root/.cache/mesa_shader_cache ]; then
                if ! touch $rootfsDir/root/.cache/mesa_shader_cache/.winland_wtest 2>/dev/null; then
                    echo "$(date '+%Y-%m-%d %H:%M:%S') WARN: mesa_shader_cache not writable after stop (root-owned?) — needs root-mode cleanup" >> "$filesDir/tmp/chroot-run.log" 2>/dev/null || true
                else
                    rm -f $rootfsDir/root/.cache/mesa_shader_cache/.winland_wtest
                fi
            fi
            echo "proot session processes signalled"
            exit 0
        """.trimIndent()
    }

}
