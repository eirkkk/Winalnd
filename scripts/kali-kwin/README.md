# Kali Anland KWin package build

Builds the Kali-native Anland KWin `.deb` set shipped in
`app/src/main/assets/anland-kali/`:

| Package | Version |
|---------|---------|
| kwin-common | 4:6.7.4-96kali1 |
| kwin-data | 4:6.7.4-96kali1 |
| kwin-wayland | 4:6.7.4-96kali1 |
| libkwin6 | 4:6.7.4-96kali1 |

## How it is built

GitHub Actions (`.github/workflows/build-kali-kwin.yml`, adapted from
Winland's `kwin-anland-arm64.yml` pattern) runs on a native ARM64 runner
inside a `kalilinux/kali-rolling` container and executes
`guest-build.sh` from this directory:

1. Enable `deb-src`, fetch Kali's `kwin` source (6.7.4 at time of writing).
2. Overlay the adapted packaging from `debian/` here (lfdevs Ubuntu
   packaging; its `patches/` series is the reference form of the port).
3. Apply `patches/0001-anland-port-6.7.4.patch` — the lfdevs Anland patch
   set ported to KWin 6.7.4 / Qt 6.11, including the 6.7 API adaptations
   (RenderBackend/RenderDevice, `FormatModifierMap`, `OutputModeline`)
   and the forced renderable-texture import in the Anland EGL layer.
4. `apt-get build-dep` + `dpkg-buildpackage -b -uc -us`.
5. Smoke-test: extract the debs and require
   `LD_BIND_NOW=1 kwin_wayland --version` to resolve every symbol.

The four runtime packages are uploaded as the `kali-kwin-6.7.4-anland`
artifact together with `SHA256SUMS`. Debug-symbol and `-dev` packages
are intentionally not shipped in the APK assets.

## Local build

The same `guest-build.sh` runs in any Kali rolling userspace (container
or chroot on an ARM64 machine):

```bash
scripts/kali-kwin/guest-build.sh <repo-checkout> <out-dir>
```

The procedure was originally proven on-device inside a `rootfs_kali`
chroot on the phone; the clean-container variant above drops the
download/force-install workarounds that the leftover Debian-trixie
toolchain on that rootfs required.

## Docker builder image

On any host with Docker, build the cached Kali builder image and run
the same build in it — the workflow does exactly this:

```bash
docker build -f docker/Dockerfile.kali-builder -t winland-kali-builder .
docker run --rm \
  -v "$PWD:/winland" -v "$PWD/out:/out" \
  winland-kali-builder \
  /winland/scripts/kali-kwin/guest-build.sh /winland /out
```

On Android/Termux Docker is unavailable; use the chroot variant of
`guest-build.sh` there instead (identical build steps).
