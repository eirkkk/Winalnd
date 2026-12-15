# Anland C sources (integration snapshot)

This directory vendors the C/native side of
[anland-termux](https://github.com/lfdevs/anland-termux) (branch `main`,
release line `5.13.4`) so the Winland session can run the Anland display
transport instead of, or next to, the Smithay compositor.

The original Rust/Smithay tree is preserved at `../../native-rust-backup/`
(source only, `target/` excluded).

## Layout

```
native/anland/
├── termux-daemon/        # termux/anland: the display relay daemon (C)
│   ├── anland.c          # epoll relay: consumer <-> producer, fd passing
│   ├── anland-compatible # Termux-side Binder bridge launcher
│   ├── common/           # protocol.h + socket_utils
│   └── Makefile
├── jni/                  # app/src/main/jni: Android consumer (C)
│   ├── CMakeLists.txt    # builds libanland_consumer.so, libfdhelper.so,
│   │                     #        libwinland_va_daemon.so
│   ├── native_consumer.c # JNI display consumer
│   ├── native_audio.c    # AAudio <-> PipeWire bridge
│   ├── winland_fifo_audio.c # AAudio <-> guest PulseAudio pipes
│   │                     # (playback drain + microphone writer)
│   ├── camera_service.c  # Camera2 NDK service
│   ├── fd_helper.c       # root helper (connect daemon, pass fd)
│   └── anland_core/      # common/ + libdisplay_consumer/
├── termux-va/            # vendored termux-va daemon (GPL-3.0, see its
│                         # README): MediaCodec decode over a Unix socket
├── scripts/              # startplasma/startgnome/startweston-anland.sh
├── images/               # upstream Dockerfiles + packages.json (artifact URLs)
└── android-java-ref/     # upstream Java reference (HUD, input, theme)
```

## Build

Relay daemon (host/Termux toolchain):

```sh
cd native/anland/termux-daemon
make            # -> ./anland
```

Android consumer (NDK, integrated with the app build once wired):

```sh
cd native/anland/jni
cmake -DCMAKE_TOOLCHAIN_FILE=$NDK/build/cmake/android.toolchain.cmake \
      -DANDROID_ABI=arm64-v8a -DANDROID_PLATFORM=android-31 .
ninja
```

The shipping build is `native/anland/jni/build-winland.sh`, which rebinds the
JNI symbols to `com.winland.server.AnlandNative` and copies the results into
`app/src/main/jniLibs/arm64-v8a`.

## Audio and hardware video (C only)

- `libanland_consumer.so:winland_fifo_audio.c` drains the guest's PulseAudio
  `module-pipe-sink` FIFO into an AAudio output stream, and feeds the guest's
  `module-pipe-source` FIFO from an AAudio input stream. Nothing in either path
  blocks: the guest can stop/restart PulseAudio without wedging playback, and
  samples are dropped (never queued forever) when no guest client is
  recording. Started from `WinlandService`.
- `libwinland_va_daemon.so` is the termux-va MediaCodec daemon; the app opens
  `<files>/tmp/termux-va` (or `<rootfs>/tmp/termux-va` in chroot mode) and the
  guest reaches it as `/tmp/termux-va/termux-va.sock` through
  `TERMUX_VA_SOCKET`. The pinned VA driver is installed into `files/va-layer`
  by `VideoDecodeBridge` and bound over `/usr/local/lib/portal/va`.

## Transport summary

1. `anland` listens on `$TMPDIR/anland/display_daemon.sock`
   (or `--socket <path>`).
2. The Android consumer connects, sends `CONSUMER_HELLO` plus its fd set
   (buf_ready, fence, data, shm, audio).
3. The Wayland producer (`kwin_wayland`, `weston`, `mutter`) is built with the
   Anland backend and connects as producer; the daemon relays screen info and
   fds.
4. Input, clipboard, camera and PCM flow over the same control/data channels.

## Artifacts used by `app/src/main/assets/setup_ubuntu.sh`

Ubuntu 26.04 (resolute) / arm64:

| Package  | URL |
| -------- | --- |
| Mesa     | `mesa-for-android-container_27.0.0-devel-20261025-r1_ubuntu_resolute_arm64.tar.gz` |
| XWayland | `xwayland_24.1.10-92_arm64.deb` |
| KWin     | `kwin_anland-5.13-4_6.6.6-0ubuntu91.zip` |
| Weston   | `weston_anland-5.13-ubuntu-14.0.2-92.zip` |
| Mutter   | `mutter_anland-5.13-50.1-0ubuntu91.zip` |

All five live under
`https://github.com/lfdevs/anland-termux/releases/download/5.13.4/` except Mesa,
which is published by `lfdevs/mesa-for-android-container`. See
`images/packages.json` for the authoritative list.

`setup_ubuntu.sh` installs Mesa + XWayland + KWin by default
(`WINLAND_INSTALL_ANLAND=1`) and installs the full KDE Plasma desktop when
`WINLAND_DESKTOP=kde` is set. It also mirrors upstream's apt pin file so a
later distro upgrade cannot replace the patched XWayland/Mesa/KWin.
