package com.winland.server.engine

object ChrootScriptBuilder {
    private const val XDG_RUNTIME_DIR_VAL = "/run/user/0"
    private const val PULSE_SOCKET_PATH = "/tmp/pulse-runtime/native"
    private const val PULSE_SERVER_VAL = "unix:/tmp/pulse-runtime/native"

    fun buildExtractScript(
        filesDir: String,
        nativeLibDir: String,
        downloadsDir: String,
        rootfsDir: String,
        stagedRootfsDir: String,
        backupRootfsDir: String,
        tmpDir: String,
        profileInstalledDir: String,
        filename: String,
        extractedMarker: String,
        installedMarker: String
    ): String {
        return """
            #!/system/bin/sh
            set -e

            INTERNAL_BB="$nativeLibDir/libbusybox.so"
            if [ ! -x "${'$'}INTERNAL_BB" ]; then INTERNAL_BB="$filesDir/bin/busybox"; fi
            if [ -x "${'$'}INTERNAL_BB" ]; then
                BB="${'$'}INTERNAL_BB"
            else
                BB=$(command -v busybox || echo "busybox")
            fi
            # Busybox multicall dispatches on argv0: invoked as
            # libbusybox.so it finds no applet, so run it with argv0
            # forced to "busybox" (subshell exec preserves exit codes).
            bb() { (exec -a busybox "${'$'}BB" "${'$'}@"); }

            ensure_directory() {
                target="$1"
                if [ -e "${'$'}target" ] && [ ! -d "${'$'}target" ]; then
                    rm -f "${'$'}target"
                fi
                mkdir -p "${'$'}target"
            }

            unmount_safe() {
                target="$1"
                bb umount -l "${'$'}target" 2>/dev/null || true
            }

            unmount_all_under_rootfs() {
                BASE_DIR="$rootfsDir"
                cat /proc/mounts | grep "${'$'}BASE_DIR" | awk '{print ${'$'}2}' | sort -r | while read -r mnt; do
                    bb umount -l "${'$'}mnt" || true
                done
            }

            echo "PREPARING DIRECTORY LAYOUT..."
            ensure_directory $downloadsDir

            pkill -f startxfce4 2>/dev/null || true
            pkill -f xfce4-session 2>/dev/null || true
            pkill -f weston 2>/dev/null || true
            # Exact-name match ONLY: the compositor-owned xwayland-runner
            # child has comm libxwayland_ru* and cmdline "... Xwayland :0",
            # so `pkill -f Xwayland` would friendly-fire it (SIGTERM ->
            # clean exit 0). -x matches the distro Xwayland binary only.
            pkill -x Xwayland 2>/dev/null || true
            pkill -f pulseaudio 2>/dev/null || true
            pkill -f dbus-daemon 2>/dev/null || true

            unmount_all_under_rootfs
            unmount_safe $rootfsDir/dev/shm
            unmount_safe $rootfsDir/external_storage
            unmount_safe $rootfsDir/tmp
            unmount_safe $rootfsDir/dev/pts
            unmount_safe $rootfsDir/dev
            unmount_safe $rootfsDir/proc
            unmount_safe $rootfsDir/sys
            unmount_all_under_rootfs

            rm -rf $stagedRootfsDir
            ensure_directory $stagedRootfsDir
            ensure_directory $tmpDir
            ensure_directory $profileInstalledDir
            rm -f $profileInstalledDir/$extractedMarker $profileInstalledDir/$installedMarker || true

            echo "EXTRACTING ROOTFS WITH TAR..."
            ARCHIVE_PATH="$downloadsDir/$filename"
            extract_ok=0

            case "${'$'}filename" in
                *.xz)
                    echo "INFO: detected XZ archive, using -xJf..."
                    if bb tar -xJf "${'$'}ARCHIVE_PATH" -C "$stagedRootfsDir"; then
                        extract_ok=1
                    fi
                    ;;
                *.gz|*.tgz)
                    echo "INFO: detected GZIP archive, using -xzf..."
                    if bb tar -xzf "${'$'}ARCHIVE_PATH" -C "$stagedRootfsDir"; then
                        extract_ok=1
                    fi
                    ;;
                *)
                    echo "INFO: unknown extension, trying auto-detection..."
                    if bb tar -xf "${'$'}ARCHIVE_PATH" -C "$stagedRootfsDir"; then
                        extract_ok=1
                    fi
                    ;;
            esac

            if [ "${'$'}extract_ok" -ne 1 ]; then
                echo "WARN: extension-based extraction failed, trying broad fallbacks..."
                rm -rf "$stagedRootfsDir"/*
                if bb tar -xf "${'$'}ARCHIVE_PATH" -C "$stagedRootfsDir"; then
                    extract_ok=1
                fi
            fi

            if [ "${'$'}extract_ok" -ne 1 ]; then
                echo "ERROR: rootfs extraction failed; archive may be incomplete or invalid"
                rm -rf "$stagedRootfsDir" || true
                rm -f "${'$'}ARCHIVE_PATH" || true
                echo "ERROR: removed invalid archive; please download again"
                exit 1
            fi

            echo "CHECKING FOR WRAPPING DIRECTORY..."
            if [ -d "$stagedRootfsDir" ]; then
                dir_contents=$(bb ls -A "$stagedRootfsDir")
                first_entry=$(echo "${'$'}dir_contents" | head -1)
                entry_count=$(echo "${'$'}dir_contents" | bb wc -l)
                if [ "${'$'}entry_count" -eq 1 ] && [ -d "$stagedRootfsDir/${'$'}first_entry" ] && [ "${'$'}first_entry" != "." ] && [ "${'$'}first_entry" != ".." ]; then
                    echo "INFO: detected wrapping directory '${'$'}first_entry', relocating..."
                    tmp_move="${stagedRootfsDir}_inner"
                    mv "$stagedRootfsDir/${'$'}first_entry" "${'$'}tmp_move"
                    rm -rf "$stagedRootfsDir"
                    mv "${'$'}tmp_move" "$stagedRootfsDir"
                    echo "INFO: relocation complete"
                fi
            fi

            echo "VALIDATING EXTRACTED ROOTFS..."
            if [ -x "$stagedRootfsDir/bin/bash" ]; then
                :
            elif [ -x "$stagedRootfsDir/bin/dash" ]; then
                echo "INFO: /bin/bash not found, symlinking /bin/dash -> /bin/bash"
                ln -s dash "$stagedRootfsDir/bin/bash"
            elif [ -x "$stagedRootfsDir/bin/sh" ]; then
                echo "INFO: /bin/bash not found, symlinking /bin/sh -> /bin/bash"
                ln -s sh "$stagedRootfsDir/bin/bash"
            else
                echo "ERROR: rootfs invalid (missing /bin/bash, /bin/dash, or /bin/sh)"
                exit 1
            fi
            [ -x "$stagedRootfsDir/usr/bin/grep" ] || { echo "ERROR: rootfs invalid (missing /usr/bin/grep)"; exit 1; }
            [ -x "$stagedRootfsDir/usr/bin/apt-get" ] || { echo "ERROR: rootfs invalid (missing /usr/bin/apt-get)"; exit 1; }

            echo "FINALIZING ROOTFS SWAP..."
            rm -rf "$backupRootfsDir" || true
            if [ -d "$rootfsDir" ]; then
                mv "$rootfsDir" "$backupRootfsDir" || true
            fi
            mv "$stagedRootfsDir" "$rootfsDir"

            touch $profileInstalledDir/$extractedMarker
            echo "Extract Done."
        """.trimIndent()
    }

    fun buildSetupScript(
        filesDir: String,
        nativeLibDir: String,
        rootfsDir: String,
        tmpDir: String,
        profileInstalledDir: String,
        externalStoragePath: String,
        installedMarker: String
    ): String {
        return """
            #!/system/bin/sh
            set -e
            set -x

            INTERNAL_BB="$nativeLibDir/libbusybox.so"
            if [ ! -x "${'$'}INTERNAL_BB" ]; then INTERNAL_BB="$filesDir/bin/busybox"; fi
            if [ -x "${'$'}INTERNAL_BB" ]; then
                BB="${'$'}INTERNAL_BB"
            else
                BB=$(command -v busybox || echo "busybox")
            fi
            # Busybox multicall dispatches on argv0: invoked as
            # libbusybox.so it finds no applet, so run it with argv0
            # forced to "busybox" (subshell exec preserves exit codes).
            bb() { (exec -a busybox "${'$'}BB" "${'$'}@"); }

            LOG_FILE="$tmpDir/setup.log"
            echo "SETUP START: $(date)" > "${'$'}LOG_FILE"
            exec 2>>"${'$'}LOG_FILE"

            ensure_directory() {
                target="$1"
                if [ -e "${'$'}target" ] && [ ! -d "${'$'}target" ]; then
                    rm -f "${'$'}target"
                fi
                mkdir -p "${'$'}target"
            }

            mount_safe() {
                if ! grep -q " ${'$'}2 " /proc/mounts; then
                    bb mount -t "${'$'}3" "${'$'}2" "${'$'}2" 2>/dev/null || bb mount -o bind "${'$'}2" "${'$'}2" 2>/dev/null || echo "Warning: mount ${'$'}3 on ${'$'}2 failed"
                fi
            }

            echo "SETUP: preparing mounts"
            bb mount -o remount,dev,suid /data 2>/dev/null || true

            ensure_directory $profileInstalledDir
            ensure_directory $tmpDir
            chmod 1777 $tmpDir

            mkdir -p $rootfsDir/proc $rootfsDir/sys $rootfsDir/dev $rootfsDir/dev/pts $rootfsDir/external_storage

            bb mount -o bind $tmpDir $rootfsDir/tmp || echo "Warning: failed to bind mount /tmp" >> "${'$'}LOG_FILE"

            echo "$(date): Starting critical mounts..." >> "${'$'}LOG_FILE"
            bb mount -t proc proc $rootfsDir/proc || echo "proc mount failed" >> "${'$'}LOG_FILE"
            bb mount -t sysfs sys $rootfsDir/sys || echo "sys mount failed" >> "${'$'}LOG_FILE"
            bb mount -o bind /dev $rootfsDir/dev || echo "dev mount failed" >> "${'$'}LOG_FILE"
            bb mount -o bind /dev/pts $rootfsDir/dev/pts || echo "pts mount failed" >> "${'$'}LOG_FILE"
            bb mount -o bind $externalStoragePath $rootfsDir/external_storage || true

            mkdir -p $rootfsDir/dev/shm
            bb mount -t tmpfs -o nosuid,nodev tmpfs $rootfsDir/dev/shm || echo "shm mount failed" >> "${'$'}LOG_FILE"
            chmod 1777 $rootfsDir/dev/shm || true

            echo "SETUP: fixing GPU permissions"
            chmod 666 $rootfsDir/dev/dri/* 2>/dev/null || true
            chmod 666 $rootfsDir/dev/kgsl-3d0 2>/dev/null || true
            chmod 666 $rootfsDir/dev/ion 2>/dev/null || true

            # --- Fake DRM render-node tree (Mesa/libdrm/Chromium) ------------
            # Same technique as the proot path / Winland's drm_nodes.rs.
            # Android names the GPU node /dev/kgsl-3d0, but every libdrm client
            # asks for /dev/dri/renderD128 and then reads the matching sysfs
            # entry, so both have to be created inside the rootfs.
            echo "SETUP: creating fake DRM render node" >> "${'$'}LOG_FILE"
            mkdir -p $rootfsDir/dev/dri
            if [ -e /dev/kgsl-3d0 ]; then
                ln -sfn /dev/kgsl-3d0 $rootfsDir/dev/dri/renderD128 2>/dev/null || true
                chmod 666 /dev/kgsl-3d0 2>/dev/null || true
            fi
            _rdev=$(stat -c '%t:%T' /dev/kgsl-3d0 2>/dev/null)
            _dmaj=226
            _dmin=128
            if [ -n "${'$'}_rdev" ]; then
                _dmaj=$((0x${'$'}{_rdev%%:*}))
                _dmin=$((0x${'$'}{_rdev##*:}))
            fi
            # The tree is built OUTSIDE the rootfs and then bind-mounted on
            # top: `mount -t sysfs` (above) replaces everything under
            # $rootfsDir/sys, so writing there first would be lost.
            _fake=$tmpDir/fake-sysfs
            mkdir -p "${'$'}_fake/drm" "${'$'}_fake/class-drm/renderD128" 2>/dev/null || true
            printf 'DRIVER=kgsl\nOF_NAME=qcom,kgsl-3d0\nOF_FULLNAME=/soc/qcom,kgsl-3d0@3d00000\nOF_COMPATIBLE_0=qcom,kgsl-3d0\nOF_COMPATIBLE_N=1\n' \
                > "${'$'}_fake/uevent" 2>/dev/null || true
            ln -sfn /sys/class/drm/renderD128 "${'$'}_fake/drm/renderD128" 2>/dev/null || true
            printf 'drm 1.1.0 20060810\n' > "${'$'}_fake/class-drm/version" 2>/dev/null || true
            printf 'MAJOR=%s\nMINOR=%s\nDEVNAME=dri/renderD128\nDEVTYPE=drm_minor\n' \
                "${'$'}_dmaj" "${'$'}_dmin" > "${'$'}_fake/class-drm/renderD128/uevent" 2>/dev/null || true
            printf '%s:%s\n' "${'$'}_dmaj" "${'$'}_dmin" > "${'$'}_fake/class-drm/renderD128/dev" 2>/dev/null || true
            ln -sfn /sys/class/drm "${'$'}_fake/class-drm/renderD128/subsystem" 2>/dev/null || true
            ln -sfn "/sys/dev/char/${'$'}_dmaj:${'$'}_dmin/device" "${'$'}_fake/class-drm/renderD128/device" 2>/dev/null || true

            _fsys=$rootfsDir/sys/dev/char/${'$'}_dmaj:${'$'}_dmin/device
            mkdir -p "${'$'}_fsys" 2>/dev/null || true
            bb mount -o bind "${'$'}_fake/uevent" "${'$'}_fsys/uevent" 2>/dev/null \
                || echo "drm uevent bind failed" >> "${'$'}LOG_FILE"
            bb mount -o bind "${'$'}_fake/drm" "${'$'}_fsys/drm" 2>/dev/null \
                || echo "drm dir bind failed" >> "${'$'}LOG_FILE"
            bb mount -o bind "${'$'}_fake/class-drm" $rootfsDir/sys/class/drm 2>/dev/null \
                || echo "class/drm bind failed" >> "${'$'}LOG_FILE"

            echo "SETUP: fixing apt and dns"
            mkdir -p $rootfsDir/etc/apt/apt.conf.d
            cat > $rootfsDir/etc/apt/apt.conf.d/01-android-nosandbox << 'EOF'
APT::Sandbox::User "root";
EOF
            cat > $rootfsDir/etc/resolv.conf << 'EOF'
nameserver 1.1.1.1
nameserver 8.8.8.8
options timeout:2 attempts:3
EOF

            bb chroot $rootfsDir /bin/bash -c '
                export HOME=/root
                export USER=root
                export LOGNAME=root
                export PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
                /usr/bin/grep -q "^aid_inet:" /etc/group || /usr/sbin/groupadd -g 3003 aid_inet || true
                /usr/bin/id _apt >/dev/null 2>&1 && /usr/sbin/usermod -G nogroup -g aid_inet _apt || true

                echo "SETUP: spoofing battery for upower/xfce"
                mkdir -p /etc/UPower
                cat <<UP_EOF > /etc/UPower/UPower.conf
[UPower]
EnableEloy=false
UsePercentageForPolicy=true
ShortTermHistory=true
LongTermHistory=true
UP_EOF
                mkdir -p /var/lib/upower
            '

            echo "SETUP: configuring profile"
            touch $rootfsDir/etc/profile
            echo 'export DISPLAY=:0' >> $rootfsDir/etc/profile
            echo 'export XDG_RUNTIME_DIR=$XDG_RUNTIME_DIR_VAL' >> $rootfsDir/etc/profile

            echo "SETUP: executing setup.sh"
            chmod +x $rootfsDir/tmp/setup.sh
            bb chroot $rootfsDir /bin/bash -c '
                export HOME=/root
                export USER=root
                export LOGNAME=root
                export PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
                setenforce 0 >/dev/null 2>&1 || true
                /bin/bash /tmp/setup.sh
            '

            touch $profileInstalledDir/$installedMarker
            echo "SETUP: done"
        """.trimIndent()
    }

    fun buildRunScript(
        filesDir: String,
        nativeLibDir: String,
        rootfsDir: String,
        tmpDir: String,
        externalStoragePath: String,
        density: Float,
        distroId: String
    ): String {
        // Debian is the only supported guest now; keep the legacy id here so a
        // rootfs left behind by an older install is unmounted cleanly.
        val otherDistroId = if (distroId == "debian") "ubuntu" else "debian"
        val otherRootfsDir = "$filesDir/rootfs_$otherDistroId"
        val desktopScale = density.coerceIn(0.5f, 1.5f)
        return """
            #!/system/bin/sh
            set +e
            set -x

            INTERNAL_BB="$nativeLibDir/libbusybox.so"
            if [ ! -x "${'$'}INTERNAL_BB" ]; then INTERNAL_BB="$filesDir/bin/busybox"; fi
            if [ -x "${'$'}INTERNAL_BB" ]; then
                BB="${'$'}INTERNAL_BB"
            else
                BB=$(command -v busybox || echo "busybox")
            fi
            # Busybox multicall dispatches on argv0: invoked as
            # libbusybox.so it finds no applet, so run it with argv0
            # forced to "busybox" (subshell exec preserves exit codes).
            bb() { (exec -a busybox "${'$'}BB" "${'$'}@"); }

            setenforce 0 > /dev/null 2>&1 || true

            RUNTIME_LOG=$tmpDir/chroot-run.log
            echo "-----------------------------------" >> "${'$'}RUNTIME_LOG"
            echo "RUN START: $(date)" >> "${'$'}RUNTIME_LOG"
            exec 2>>"${'$'}RUNTIME_LOG"

            on_exit() {
                rc=${'$'}?
                echo "$(date '+%Y-%m-%d %H:%M:%S') SCRIPT_EXIT rc=${'$'}{rc}" >> "${'$'}RUNTIME_LOG" || true
            }
            trap on_exit EXIT

            log_runtime() {
                echo "$(date '+%Y-%m-%d %H:%M:%S') ${'$'}1" >> "$tmpDir/chroot-run.log"
            }

            ensure_directory() {
                target="${'$'}1"
                if [ -e "${'$'}target" ] && [ ! -d "${'$'}target" ]; then
                    rm -f "${'$'}target"
                fi
                mkdir -p "${'$'}target"
            }

            mount_bind_if_needed() {
                source="${'$'}1"
                target="${'$'}2"
                ensure_directory "${'$'}target"
                if ! grep -q " ${'$'}target " /proc/mounts; then
                    bb mount -o bind "${'$'}source" "${'$'}target" 2>/dev/null || true
                fi
            }

            mount_fs_if_needed() {
                fs_type="${'$'}1"
                source="${'$'}2"
                target="${'$'}3"
                options="${'$'}4"
                ensure_directory "${'$'}target"
                if ! grep -q " ${'$'}target " /proc/mounts; then
                    if [ -n "${'$'}options" ]; then
                        bb mount -t "${'$'}fs_type" -o "${'$'}options" "${'$'}source" "${'$'}target" 2>/dev/null || true
                    else
                        bb mount -t "${'$'}fs_type" "${'$'}source" "${'$'}target" 2>/dev/null || true
                    fi
                fi
            }

            log_runtime "RUN: mutally unmounting other distro"
            OTHER_ROOTFS="$otherRootfsDir"
            if [ -d "${'$'}OTHER_ROOTFS" ]; then
                cat /proc/mounts | grep "${'$'}OTHER_ROOTFS" | awk '{print ${'$'}2}' | sort -r | while read -r mnt; do
                    bb umount -l "${'$'}mnt" 2>/dev/null || true
                done
            fi

            log_runtime "RUN: preparing runtime mounts"
            bb mount -o remount,dev,suid /data 2>/dev/null || true
            SHARED_SOCKET_DIR="$filesDir/tmp"
            GUEST_SHARED_SOCKET_DIR="$rootfsDir$filesDir/tmp"
            ensure_directory "$tmpDir"
            ensure_directory "${'$'}SHARED_SOCKET_DIR"

            if [ -S "${'$'}SHARED_SOCKET_DIR/wayland-0" ]; then
                chmod 777 "${'$'}SHARED_SOCKET_DIR/wayland-0" 2>/dev/null || true
            fi

            ensure_directory $rootfsDir/proc
            ensure_directory $rootfsDir/sys
            ensure_directory $rootfsDir/dev
            ensure_directory $rootfsDir/dev/pts
            ensure_directory $rootfsDir/external_storage

            mount_fs_if_needed proc proc "$rootfsDir/proc"
            mount_fs_if_needed sysfs sys "$rootfsDir/sys"
            mount_bind_if_needed /dev "$rootfsDir/dev"
            mount_bind_if_needed /dev/pts "$rootfsDir/dev/pts"
            mount_bind_if_needed $externalStoragePath "$rootfsDir/external_storage"
            # mount_bind_if_needed swallows failures with || true; a dead bind
            # then looks like an empty but existing directory. Record it.
            if ! grep -q " $rootfsDir/external_storage " /proc/mounts; then
                log_runtime "RUN storage bind=FAILED src=$externalStoragePath (guest /external_storage stays empty)"
            else
                log_runtime "RUN storage bind=ok src=$externalStoragePath"
            fi

            ensure_directory $rootfsDir/dev/shm
            mount_fs_if_needed tmpfs tmpfs "$rootfsDir/dev/shm" "nosuid,nodev"
            chmod 1777 $rootfsDir/dev/shm || true
            ensure_directory $rootfsDir/tmp
            mount_bind_if_needed $tmpDir "$rootfsDir/tmp"
            ensure_directory "${'$'}GUEST_SHARED_SOCKET_DIR"
            mount_bind_if_needed $tmpDir "${'$'}GUEST_SHARED_SOCKET_DIR"

            ensure_directory $rootfsDir/tmp/pulse-runtime
            chmod 777 $rootfsDir/tmp/pulse-runtime

            install_storage_discovery() {
                # gvfs/udisks never lists bind mounts, so Thunar's Computer is
                # empty and GTK file dialogs open in the home directory: the
                # mount is invisible even when it works. Add a home alias plus
                # a GTK3 sidebar bookmark (both are plain files, no guest code
                # and no gvfs needed). Idempotent and never destructive: a
                # real directory already at ~/Storage is left alone.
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

            cleanup_shared_runtime_privileged() {
                # PRIVILEGED (root-mode run only): may remove root-owned
                # debris that unprivileged proot runs cannot touch. Allowlist
                # ONLY — never wayland-0, never the shared tmp dir itself.
                for _lock in $tmpDir/.X*-lock; do
                    [ -e "${'$'}_lock" ] || continue
                    _disp=$(basename "${'$'}_lock" | sed 's/^\.X\(.*\)-lock$/\1/')
                    if [ "${'$'}_disp" = "0" ]; then continue; fi
                    if [ ! -S "$tmpDir/.X11-unix/X${'$'}_disp" ]; then
                        rm -f "${'$'}_lock" 2>/dev/null || true
                    fi
                done
                # Shader cache is regenerable: drop root-owned entries so a
                # later proot run can write again (perf cost on next start).
                if [ -d $rootfsDir/root/.cache/mesa_shader_cache ]; then
                    rm -rf $rootfsDir/root/.cache/mesa_shader_cache 2>/dev/null || true
                    log_runtime "RUN: dropped root-owned mesa_shader_cache (will regenerate)"
                fi
                mkdir -p $tmpDir/.X11-unix 2>/dev/null || true
            }
            cleanup_shared_runtime_privileged

            log_runtime "RUN: starting desktop session"
            echo "$(date): Starting chroot environment..." >> "${'$'}RUNTIME_LOG"

            bb chroot $rootfsDir /usr/bin/env -i \
                HOME=/root \
                TERM=xterm \
                PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin \
                WAYLAND_DISPLAY=wayland-0 \
                XDG_RUNTIME_DIR=$XDG_RUNTIME_DIR_VAL \
                WINLAND_SOCKET_DIR=$filesDir/tmp \
                PULSE_SERVER=$PULSE_SERVER_VAL \
                XKB_DEFAULT_LAYOUT=us,ara \
                XKB_DEFAULT_OPTIONS=grp:shift_caps_toggle,grp_led:scroll \
                MOZ_ENABLE_WAYLAND=1 \
                _JAVA_AWT_WM_NONREPARENTING=1 \
                /bin/bash -l <<'CHROOT_EOF'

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

                export PRIVATE_RUNTIME_DIR=$XDG_RUNTIME_DIR_VAL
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
                    printf '%s\n' '# WINLAND_WAYLAND_SESSION - join manual shells to the Wayland session.' 'export WAYLAND_DISPLAY=wayland-0' 'export XDG_SESSION_TYPE=wayland' 'export XDG_CURRENT_DESKTOP=XFCE' >> /etc/profile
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
                chmod 1777 /tmp 2>/dev/null || true
                mkdir -p /tmp/pulse-runtime
                chmod 777 /tmp/pulse-runtime 2>/dev/null || true
                rm -rf /tmp/pulse-verbose.log $PULSE_SOCKET_PATH /tmp/pulse.pa
                mkdir -p /root/.config/pulse
                cat <<CLIENT_EOF > /root/.config/pulse/client.conf
                autospawn = no
                default-server = $PULSE_SERVER_VAL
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
                chown pulse:pulse /var/run/pulse 2>/dev/null || chown 101:102 /var/run/pulse 2>/dev/null || true
                unset PULSE_SERVER
                rm -f /run/user/0/pulse/pid 2>/dev/null || true
                pulseaudio -n -F /tmp/pulse.pa --daemonize --system --realtime=no --disallow-exit --exit-idle-time=-1 --disable-shm=yes --use-pid-file=false --log-target=file:/tmp/pulse-verbose.log -vvvv || true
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

                export WAYLAND_DISPLAY=wayland-0

                wayland_wait_ok=0
                i=0
                log_runtime_guest "Waiting for ${'$'}WINLAND_SOCKET_DIR/wayland-0 (max 30s)..."
                while [ "${'$'}i" -lt 30 ]; do
                    if [ -S "${'$'}WINLAND_SOCKET_DIR/wayland-0" ]; then
                        wayland_wait_ok=1
                        log_runtime_guest "RUN: confirmed native ${'$'}WINLAND_SOCKET_DIR/wayland-0 socket"
                        break
                    fi
                    sleep 1
                    i=${'$'}((i + 1))
                done

                if [ "${'$'}wayland_wait_ok" -ne 1 ]; then
                    log_runtime_guest "FATAL: ${'$'}WINLAND_SOCKET_DIR/wayland-0 missing. Native bridge failed."
                    exit 1
                fi

                mkdir -p "${'$'}XDG_RUNTIME_DIR"
                ln -sfn "${'$'}WINLAND_SOCKET_DIR/wayland-0" "${'$'}XDG_RUNTIME_DIR/wayland-0"
                log_runtime_guest 'RUN: linked wayland socket into private runtime dir'

                unset SESSION_MANAGER

                export DISPLAY=:0
                export WAYLAND_DISPLAY=wayland-0
                export XDG_SESSION_TYPE=wayland
                export XDG_CURRENT_DESKTOP=XFCE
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
                export _JAVA_AWT_WM_NONREPARENTING=1
                export GALLIUM_DRIVER=llvmpipe
                export LIBGL_ALWAYS_SOFTWARE=1
                export WLR_RENDERER=pixman

                log_runtime_guest 'RUN: launching XFCE desktop session (native Wayland)'

                # Compositor-owned XWayland serves :0 (guest must NOT start
                # its own — the socket is pre-bound by the compositor).
                # Wait for it before the first X11 app starts.
                x11_wait_ok=0
                k=0
                while [ "${'$'}k" -lt 20 ]; do
                    if [ -S /tmp/.X11-unix/X0 ]; then
                        x11_wait_ok=1
                        log_runtime_guest "RUN: confirmed compositor X11 socket /tmp/.X11-unix/X0"
                        break
                    fi
                    sleep 1
                    k=${'$'}((k + 1))
                done
                if [ "${'$'}x11_wait_ok" -ne 1 ]; then
                    log_runtime_guest "WARN: /tmp/.X11-unix/X0 missing after 20s; X11 apps may fail"
                fi

                if command -v startxfce4 >/dev/null 2>&1; then
                    # Desktop runs as the unprivileged `winland` user (created by
                    # setup_debian.sh). Create on demand so a rootfs from before
                    # this change still boots.
                    if ! id winland >/dev/null 2>&1; then
                        log_runtime_guest 'RUN: winland user missing, creating it now'
                        /usr/sbin/useradd -m -s /bin/bash -G sudo,audio,video,plugdev,input,netdev winland >/dev/null 2>&1 \
                            || /usr/sbin/useradd -m -s /bin/bash winland >/dev/null 2>&1 || true
                        printf 'winland:%s\n' "123456" | /usr/sbin/chpasswd 2>/dev/null || true
                    fi

                    # Hand the whole home to winland on EVERY run (the rootfs
                    # is owned by the app uid, so XFCE otherwise fails with
                    # 'Can't save user-dirs.dirs' and cannot create ~/.config).
                    mkdir -p /home/winland/.config /home/winland/.cache 2>/dev/null || true
                    chown -R winland:winland /home/winland 2>/dev/null || true
                    chmod 0750 /home/winland 2>/dev/null || true

                    # The parent runtime dir (/run/user/0) must stay root's:
                    # chowning it to winland breaks the parent D-Bus and
                    # PulseAudio with 'XDG_RUNTIME_DIR "/run/user/0" is owned by
                    # uid 1000, not our uid 0'.
                    chmod 0700 "${'$'}XDG_RUNTIME_DIR" 2>/dev/null || true

                    # Same fallback as the proot path: runuser may be absent.
                    # The session env is restored by /etc/profile.d/winland.sh
                    # once the login shell belongs to `winland`.
                    # Same ordering rule as the proot path: the D-Bus session bus
                    # must be owned by `winland`, so privileges are dropped first
                    # and dbus-run-session runs inside the user. The launch
                    # command is plain `startxfce4`; the Wayland session is
                    # selected by the environment (WAYLAND_DISPLAY +
                    # XDG_SESSION_TYPE=wayland) with DISPLAY cleared.
                    # GDK_BACKEND=wayland is what actually puts the session on
                    # Wayland: without it GTK clients (xfce4-session, xfwm,
                    # the panel) open X11 through the compositor's XWayland and
                    # the session runs as an X session on top of a Wayland
                    # compositor. DISPLAY stays set so X11-only apps keep
                    # working, and `startxfce4` is invoked plain (no --wayland).
                    # `-c`, not `-lc`: a login shell re-reads
                    # /etc/profile.d/winland.sh, which hardcodes
                    # XDG_RUNTIME_DIR=/tmp and would override the per-user dir.
                    # The per-user /run/user/<uid> path lives in rootfs state and
                    # may be owned by a foreign uid from an earlier root run; an
                    # app-owned /tmp path is always writable by the real uid and
                    # needs no chown through the chroot.
                    WRUNTIME=/tmp/winland-runtime/winland
                    mkdir -p "${'$'}WRUNTIME" 2>/dev/null || true
                    chmod 700 "${'$'}WRUNTIME" 2>/dev/null || true
                    ln -sfn /tmp/wayland-0 "${'$'}WRUNTIME/wayland-0" 2>/dev/null || true

                    # Expanded here, not deferred: SESSION_CMD runs as
                    # `winland`, which has no WRUNTIME in its environment, so a
                    # deferred reference became the empty string and D-Bus
                    # reported 'XDG_RUNTIME_DIR "" not available'.
                    SESSION_CMD="export HOME=/home/winland; cd /home/winland; export XDG_RUNTIME_DIR='${'$'}WRUNTIME'; export DBUS_SYSTEM_BUS_ADDRESS=unix:path=/run/dbus/system_bus_socket; export XDG_SESSION_TYPE=wayland; export WAYLAND_DISPLAY=wayland-0; export GDK_BACKEND=wayland;
                        exec dbus-run-session -- startxfce4"
                    if command -v runuser >/dev/null 2>&1; then
                        log_runtime_guest 'RUN: launching startxfce4 as winland (Wayland-native, dbus inside user)...'
                        runuser -u winland -- bash -c "${'$'}SESSION_CMD" >/tmp/xfce.log 2>&1
                    else
                        log_runtime_guest 'RUN: runuser missing, launching startxfce4 as winland (Wayland-native, dbus inside user)...'
                        su - winland -c "${'$'}SESSION_CMD" >/tmp/xfce.log 2>&1
                    fi
                else
                    log_runtime_guest "FATAL: startxfce4 not found in guest PATH"
                    exit 1
                fi
CHROOT_EOF
        """.trimIndent()
    }

    fun buildStopScript(filesDir: String, nativeLibDir: String, rootfsDir: String): String {
        return """
            #!/system/bin/sh
            INTERNAL_BB="$nativeLibDir/libbusybox.so"
            if [ ! -x "${'$'}INTERNAL_BB" ]; then INTERNAL_BB="$filesDir/bin/busybox"; fi
            if [ -x "${'$'}INTERNAL_BB" ]; then
                BB="${'$'}INTERNAL_BB"
            else
                BB=$(command -v busybox || echo "busybox")
            fi
            # Busybox multicall dispatches on argv0: invoked as
            # libbusybox.so it finds no applet, so run it with argv0
            # forced to "busybox" (subshell exec preserves exit codes).
            bb() { (exec -a busybox "${'$'}BB" "${'$'}@"); }

            unmount_safe() {
                target="$1"
                bb umount -l "${'$'}target" 2>/dev/null || true
            }

            bb chroot $rootfsDir /bin/bash -c '
                export HOME=/root
                export USER=root
                export LOGNAME=root
                export PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
                command -v pkill >/dev/null 2>&1 && pkill -f startxfce4 || true
                command -v pkill >/dev/null 2>&1 && pkill -f xfce4-session || true
                command -v pkill >/dev/null 2>&1 && pkill -f labwc || true
                command -v pkill >/dev/null 2>&1 && pkill -f pulseaudio || true
                command -v pkill >/dev/null 2>&1 && pkill -f dbus-daemon || true
            ' || true

            pkill -f startxfce4 2>/dev/null || true
            pkill -f xfce4-session 2>/dev/null || true
            pkill -f labwc 2>/dev/null || true
            pkill -f pulseaudio 2>/dev/null || true
            pkill -f dbus-daemon 2>/dev/null || true

            unmount_safe $rootfsDir/dev/shm
            unmount_safe $rootfsDir/external_storage
            unmount_safe $rootfsDir/tmp
            unmount_safe $rootfsDir/dev/pts
            unmount_safe $rootfsDir/dev
            unmount_safe $rootfsDir/proc
            unmount_safe $rootfsDir/sys
            # PRIVILEGED post-stop sweep (root): stale locks + root-owned
            # shader cache. Allowlist ONLY — never wayland-0.
            for _lock in $filesDir/tmp/.X*-lock; do
                [ -e "${'$'}_lock" ] || continue
                _disp=$(basename "${'$'}_lock" | sed 's/^\.X\(.*\)-lock$/\1/')
                if [ "${'$'}_disp" = "0" ]; then continue; fi
                if [ ! -S "$filesDir/tmp/.X11-unix/X${'$'}_disp" ]; then
                    rm -f "${'$'}_lock" 2>/dev/null || true
                fi
            done
            rm -rf $rootfsDir/root/.cache/mesa_shader_cache 2>/dev/null || true
            mkdir -p $filesDir/tmp/.X11-unix 2>/dev/null || true
        """.trimIndent()
    }
}
