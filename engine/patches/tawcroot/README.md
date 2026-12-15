# Patched tawcroot / launcher sources (Winland)

Upstream build source:
https://github.com/Retrorerr/Portal/tree/9ed18fd847c45602c57bd039048e7fd5d9620a9c/third_party/tawcroot

These are the exact, modified sources used to rebuild the two native
binaries shipped in `app/src/main/jniLibs/arm64-v8a/`. They are kept here
because the upstream staging tree under `portal/` is **untracked** in this
repository; without this copy a clean checkout would lose the fixes and a
future rebuild would silently reintroduce the Ubuntu sudo bug.

## What is patched

### `syscalls_control.c`
`handle_prctl()` answers `PR_GET_NO_NEW_PRIVS` (op 39) with `0`.

tawcroot sets `PR_SET_NO_NEW_PRIVS` on itself for its own seccomp filter;
the flag is sticky and inherited by every guest process. Guest `sudo` (C
sudo / `sudo.ws`) refuses to gain setuid when `prctl(PR_GET_NO_NEW_PRIVS)`
returns 1. The flag is an engine implementation detail — the guest never
set it — so the getter reports the guest's own value (0), exactly as the
older proot engine does. The real `PR_SET_NO_NEW_PRIVS` on the engine is
left untouched.

### `localdesktop-startplasma.sh`
Launcher used by the native tawcroot desktop path
(`native/src/android/proot/setup.rs` embeds it with `include_str!`).

- `XDG_RUNTIME_DIR=/run/user/1000`, `WAYLAND_DISPLAY=/tmp/wayland-0`.
  KWin publishes its socket at `/tmp/wayland-0`; a symlink under
  `XDG_RUNTIME_DIR` would point outside the guest rootfs and make KWin
  fail with "Could not create wayland socket".
- Creates/chowns `XDG_RUNTIME_DIR` to uid 1000 with mode 0700 from inside
  the fake-root guest (host-side `chmod` cannot set the real mode on
  app-private files).

## Rebuild

```bash
# tawcroot (systrap engine) -> libtawcroot.so
cp native/patches/tawcroot/syscalls_control.c \
   portal/third_party/tawcroot/src/syscalls_control.c
TAWCROOT_STAGE_DIR="$PWD/app/src/main/jniLibs" \
ANDROID_NDK_HOME="$HOME/Android/Sdk/ndk/android-ndk-r29" \
  bash portal/third_party/tawcroot/build.sh --abi=aarch64

# launcher is embedded into liblocaldesktop.so via include_str!
cp native/patches/tawcroot/localdesktop-startplasma.sh \
   native/assets/localdesktop-startplasma.sh     # native/assets -> ../portal/assets
cd native && cargo build --release --lib --target aarch64-linux-android --jobs 4 && cd ..
cp native/target/aarch64-linux-android/release/liblocaldesktop.so \
   app/src/main/jniLibs/arm64-v8a/liblocaldesktop.so
```

Note: `native/assets` is a symlink to `../portal/assets`, which lives in
the untracked `portal/` tree. On a clean checkout these paths do not exist;
restore the `portal/` staging tree first (or vendor these two files into
the locations above).
