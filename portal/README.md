# Portal patches -> Winland usage

Ubuntu now boots through Portal's own desktop boot code: `startplasma-localdesktop`
(Portal's launcher), `localdesktop-plasmashell-supervisor` and
`input-method-env.sh` are installed into the rootfs every launch by
`ProotScriptBuilder`, and the session script runs
`exec /usr/local/bin/startplasma-localdesktop`. Ubuntu and Debian share the
same Portal setup/boot path. Portal's guest preloads are NOT duplicated here
(our session already LD_PRELOADs portal-v4l2/qt-anim-rate); adding both copies
kills KWin on startup.

All 13 Portal patch trees are staged in `portal/patches/`:
`android-activity`, `build-libxkbcommon`, `build-proot-android`, `glew`,
`kiconthemes`, `kpackage`, `kwin`, `mesa`, `qtwayland`, `smithay`, `winit`,
`xbuild`, `xwayland`.

Applied / built in our project:
- `mesa` -> files/mesa-kgsl-layer (Mesa 26.3 KGSL + Turnip)
- `kwin` -> legacy/anland-c/kwin-backend (KWin 6.6.7 AnlandBackend + Portal 0009/0011)
- `xwayland` -> files/xwayland (Portal-patched, SHA f94c8d20...)
- `kiconthemes` -> libKF6IconThemes.so.6.24.0 in rootfs (Portal patch)
- `kpackage` -> libKF6Package.so.6.24.0 in rootfs (Portal patch)
- `smithay` / `winit` / `android-activity` -> native/patches (Portal engine build)
- `glew` / `qtwayland` -> skipped (not applicable to Qt 6.10.2 / glew 2.2.0)
- `build-libxkbcommon` / `build-proot-android` / `xbuild` -> build tooling, retained

# Native libraries

All Portal Android libs from `assets/libs/arm64-v8a` are in jniLibs.
Portal's PipeWire clients replaced our old ones:
- liblocaldesktop_pipewire_aaudio_sink.so -> libwinland-pipewire-aaudio-sink.so
- liblocaldesktop_pipewire_capture.so -> libwinland-pipewire-capture.so

# Remaining old component

`libuniffi_winland_core.so` is the only binary still from our deleted old core.
It is still required by NativeBridge functions used in the active flow
(ensureSocketRuntime, releaseWaylandConnection, startRecording/stopRecording,
closeAudioBridge, startXwayland, setScaleSafe, ...). Removing it before those
are reimplemented on Portal's engine would crash the app at startup.
