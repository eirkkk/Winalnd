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

## Portal tawcroot sync (2026-12-24)

The staging tree under `portal/third_party/tawcroot/` was advanced from
the 9ed18fd baseline to Portal `main` as of 2026-12-24 by a per-file
three-way merge (base 9ed18fd / Winland / Portal main) covering
Portal's 32 tawcroot commits in that window (filter charging rework,
crash-report freeze, huge-reservation relocation, fakeown owners +
rtnl network discovery, symlink/`..` resolve rework, bind-anchor
exec carry, SysV shm counting, mount table, identity caps retention,
script-interpreter parents, Flatpak documents/USB drives/hostname
support files). GPL-3.0 attribution: Retrorerr/Portal contributors.

Winland-local pieces deliberately kept on top of the merged tree:

- `syscalls_control.c`: pidfd_open/waitid(P_PIDFD) emulation block
  and the union of includes + Portal's `handle_mmap`/`handle_rttime_limit`/
  `handle_ptrace` block (brace restored at the merge seam).
- `syscalls_control.c` + `identity.c/h`: `PR_GET_NO_NEW_PRIVS` guest
  shadow (`tawcroot_identity_{set_,}no_new_privs`, struct field kept).
- `syscalls_exec.c`: Winland Chromium-family `--no-sandbox` exec policy.
- `path_fold.c`/`path_orchestrate.c`/`path.h`: local
  `tawcroot_path_fold_preserve_dotdot` kept for the memo-rewrite
  re-fold call site (Portal superseded it in the resolver).
- `exec_handler.c`: ELF setuid probe adapted to Portal's newer
  fakeown API (`tawcroot_fakeown_lookup` record mode replaces the
  removed `mode_out`/`FAKEOWN_MODE_KEEP` decorate output).

This `syscalls_control.c` copy is kept byte-identical to the staging
tree's file, as before.
