# Winland Server

**Full Linux desktops (Ubuntu & Kali) running natively on Android — no emulator, no streaming.**

Winland Server installs complete ARM64 Linux root filesystems on the device and runs a
real KDE Plasma desktop on them. The guest's KWin (with the Anland backend) renders
directly into shared buffers that the Android-side Rust engine presents on the display
surface, GPU-accelerated by a pinned Mesa KGSL/Turnip stack on Adreno hardware.

<p align="center">
  <img src="docs/screenshots/dashboard.png" width="240" alt="Winland dashboard with Ubuntu and Kali cards">
  <img src="docs/screenshots/desktop-ubuntu.png" width="240" alt="KDE Plasma desktop on Ubuntu 26.04">
  <img src="docs/screenshots/desktop-kali.png" width="240" alt="KDE Plasma desktop on Kali Linux">
</p>
<p align="center">
  <sub>Dashboard &nbsp;·&nbsp; Ubuntu 26.04 desktop &nbsp;·&nbsp; Kali desktop — captured on-device</sub>
</p>

[![Platform](https://img.shields.io/badge/platform-Android%20API%2026%2B-green.svg?logo=android&logoColor=white)](app/build.gradle.kts)
[![Architecture](https://img.shields.io/badge/arch-ARM64-red.svg?logo=linux&logoColor=white)](build-arm64.sh)
[![Build](https://img.shields.io/badge/build-Termux%20on--device-blue.svg?logo=termux&logoColor=white)](build-arm64.sh)
[![Kotlin](https://img.shields.io/badge/Kotlin-7F52FF.svg?logo=kotlin&logoColor=white)](app/build.gradle.kts)
[![Jetpack Compose](https://img.shields.io/badge/Jetpack%20Compose-4285F4.svg?logo=jetpackcompose&logoColor=white)](app/src/main/kotlin/com/winland/server/ui)
[![Rust](https://img.shields.io/badge/Rust-000000.svg?logo=rust&logoColor=white)](engine/Cargo.toml)
[![KDE Plasma](https://img.shields.io/badge/KDE%20Plasma-1D99F3.svg?logo=kde&logoColor=white)](https://kde.org)
[![Mesa KGSL](https://img.shields.io/badge/Mesa%2027.0-KGSL%20Turnip-orange.svg)](app/src/main/kotlin/com/winland/server/engine/MesaKgslLayer.kt)

---

## Table of Contents

- [Features](#features)
- [Supported Distributions](#supported-distributions)
- [Requirements](#requirements)
- [Quick Start](#quick-start)
- [Building from Source](#building-from-source)
- [How It Works & Architecture](#how-it-works--architecture)
- [Project Layout](#project-layout)
- [Configuration](#configuration)
- [Troubleshooting](#troubleshooting)
- [Development Notes](#development-notes)
- [License](#license)
- [Acknowledgements](#acknowledgements)

---

## Features

- **Real Linux desktops on-device** — Ubuntu 26.04 and Kali NetHunter root filesystems
  with KDE Plasma, installed and run entirely from the dashboard.
- **Prebuilt sealed images** — *Install* downloads a ready-made, SHA-256-pinned image
  (~1.2 GB), verifies it, extracts it, and promotes it straight to **Run** — no
  multi-hour on-device setup pass. The downloaded archive is then deleted to reclaim
  space.
- **Resumable, background downloads** — interrupted rootfs downloads resume via HTTP
  `Range` instead of restarting from zero. A foreground download service keeps the
  transfer alive when you leave the app, shows live progress in a notification, and
  offers **Stop** (the partial file is kept for the next attempt).
- **Anland direct-to-surface rendering** — the guest KWin's Anland backend renders into
  DMA-BUFs owned by the Android consumer; frames are presented on the `SurfaceView`
  with no VNC/RDP/screen-capture overhead.
- **GPU acceleration** — a pinned Mesa 27.0 KGSL build (Turnip/Adreno) is provisioned
  per distro and SHA-256-verified; devices without a KGSL-capable GPU fall back to
  software rendering.
- **Differential updates** — after an app update, the dashboard's **Update** action runs
  a fast, component-wise refresher inside the guest: it compares per-component stamps
  and touches only what changed (Mesa, KWin, Xwayland). Matching components are skipped
  without any download; a failed verification keeps the installed build.
- **Distro switching without restarting the app** — press `Run`/`Resume` on either card:
  the live session resumes instantly, and switching distros cleanly stops the current
  guest and boots the selected one from its preserved root filesystem. Only one guest
  is live at a time; the other's data, apps, and settings are untouched.
- **Two execution modes** — *Rootless* (proot, no privileges needed) and *Root*
  (tawcroot/chroot on rooted devices), selectable in Settings. See
  [docs/PROOT_MODE.md](docs/PROOT_MODE.md).
- **Audio** — PipeWire inside the guest bridged to Android via AAudio (playback and
  microphone), plus a PulseAudio compatibility path.
- **Video decoding** — VA-API bridge (`termux-va`) to Android MediaCodec
  (H.264/HEVC/AV1) for in-guest browser/media playback.
- **Camera & USB bridges** — guest access to the Android camera (V4L2/PipeWire) and
  USB devices via host brokers.
- **Clipboard sync** — Android ↔ guest clipboard, both directions.
- **Input** — touch, trackpad (relative motion, two-finger tap/scroll), physical
  keyboard/mouse, and a soft keyboard with guest IME support (Arabic locale is
  configured during distro setup).
- **Embedded terminal** — multi-session terminal tabs running shells in the guest.
- **Dashboard** — per-distro Install / Update / Setup / Run / Stop / Restart, live logs
  with search, copy and pause, and engine diagnostics
  (`files/diagnostics/host.log`, `files/diagnostics/guest.log`).

## Supported Distributions

| ID | Distribution | Desktop session | Notes |
|----|--------------|-----------------|-------|
| `ubuntu` | Ubuntu 26.04 ARM64 (`resolute` base) | KDE Plasma + Anland KWin | Sealed prebuilt image; Firefox is the bundled browser, Chromium stays an optional `apt` install (wrapper pre-baked) |
| `kali` | Kali NetHunter ARM64 (minimal rootfs) | KDE Plasma + **Kali-native** Anland KWin 6.7.4 | Sealed prebuilt image; KWin `.deb` set is built in CI, published as a pinned release, and fetched by `setup_kali.sh` |

Both distros run the same Portal/engine session stack. A legacy Debian Portal
runtime (`runtime-B`) is still recognised by the engine's root selection.

## Requirements

**Device**

| Requirement | Minimum | Recommended |
|-------------|---------|-------------|
| Android | 8.0 (API 26) | 10+ |
| Architecture | ARM64 (`arm64-v8a`) | ARM64 |
| RAM | 4 GB | 6 GB+ |
| Free storage | ~7 GB per distro | 16 GB+ total |
| GPU | Any (software fallback) | Adreno with KGSL/Turnip for hardware rendering |
| Root | Not required (Rootless mode) | — |

> The app needs the **all-files access** grant before a session can start — without it
> the guest sees empty storage folders. Grant it from the dashboard's storage prompt.

**Building (on an ARM64 device with Termux)**

- Termux packages: `rust ninja cmake aria2 p7zip file bison gperf`, plus Meson via pip
  (`pip install meson`)
- JDK 21, Android SDK (aarch64 bundle), Android NDK **r30** (`30.0.16248370`)
- The build script (`build-arm64.sh`) expects the Termux layout below and checks the
  paths up front; adjust the variables at the top of the script for other layouts:

  ```
  JAVA_HOME=/data/data/com.termux/files/usr/lib/jvm/java-21-openjdk
  ANDROID_SDK_ROOT=~/Android/Sdk
  ANDROID_NDK_HOME=~/Android/Sdk/ndk/android-ndk-r30
  ```

## Quick Start

1. Download the latest APK from
   [GitHub Releases](https://github.com/eirkkk/Winalnd/releases/latest/download/Winland.apk)
   and install it (installing over a previous version preserves your distros):
   ```bash
   adb install -r Winland.apk
   ```
2. Launch **Winland Server** and grant all-files access when prompted.
3. On a distro card, tap **Install**. The sealed prebuilt image downloads in the
   background (resumable, with a progress notification you can stop), is SHA-256
   verified and extracted, and the card goes straight to **Run** — no Setup pass needed.
4. Tap **Run** to start the desktop. Press **Back** to return to the dashboard —
   the session keeps running in the background.
5. Tap **Resume** to return to the live desktop, **Run** on the other card to switch
   distros, **Stop** to halt a distro, or **Restart** to rebuild its session.
   Switching never restarts the app and never deletes the other distro's data.
6. After an app update, a card showing **Update** refreshes only its Mesa/KWin/Xwayland
   components (see [Features](#features)) — a few seconds instead of a full re-setup.

## Building from Source

```bash
git clone https://github.com/eirkkk/Winalnd.git
cd Winalnd
./build-arm64.sh
```

`build-arm64.sh` builds the Rust engine (`libwinland_desktop.so`), the native
helpers, and the APK, then copies the APK to `/sdcard/app-debug.apk`
(also at `app/build/outputs/apk/debug/app-debug.apk`).

Notes:

- The Rust engine is built for `aarch64-linux-android`; with a Termux `rust`
  package the `aarch64-linux-android` stdlib ships in
  `rust-std-aarch64-linux-android`.
- The NDK is pinned to r30 (`30.0.16248370`) and `buildToolsVersion` to `37.0.0`
  in the Gradle modules — keep them in sync with your SDK/NDK installation.
- Signing is the standard debug signing of the `debug` build variant. Tagged
  releases are built and signed by GitHub Actions (`android.yml`).

The graphics stack — Mesa KGSL layer and both Anland KWin variants — is also
built in CI: dispatch **`Graphics stack (Mesa + KWin)`** once to build all three
in a single run and publish their pinned release assets.

## How It Works & Architecture

```
┌────────────────────────────────────────────────────────────────┐
│ Android app (single process)                                   │
│                                                                │
│  Kotlin/Compose UI                                             │
│   Dashboard (Home · Terminal · Settings)                       │
│        │                                                       │
│   WinlandService ──► WinlandDesktopActivity (GameActivity)     │
│        │                      │ loads libwinland_desktop.so   │
│        ├──────────► DownloadService (foreground, dataSync)     │
│        │                      │ resumable rootfs downloads    │
│        └──────────► Rust engine (engine/, android_main)        │
│                      ├─ Anland broker/consumer (display.sock)  │
│                      ├─ guest session launch/stop (proot)      │
│                      ├─ PipeWire↔AAudio, VA/MediaCodec,        │
│                      │  camera/USB bridges, clipboard, IME     │
│                      └─ diagnostics (host.log / guest.log)     │
└───────────────────────────────┬────────────────────────────────┘
                                │ shared DMA-BUFs + control socket
┌───────────────────────────────▼────────────────────────────────┐
│ Guest (proot/chroot, per-distro rootfs)                        │
│   KWin (Anland backend) + KDE Plasma + XWayland                │
│   Mesa 27.0 KGSL/Turnip ──► Adreno GPU                         │
└────────────────────────────────────────────────────────────────┘
```

Key points:

- **No compositor-in-app for the main path.** The in-app Smithay path is legacy;
  the production path is the Portal engine presenting Anland frames directly.
- **Guest KWin renders into consumer buffers.** The Android consumer allocates
  the DMA-BUF ring (including UBWC-capable buffers when the GPU supports them),
  the producer-side KWin imports each buffer as a renderable texture, renders,
  and signals presentation back over the control socket.
- **Root selection is live.** The engine re-reads `files/runtime-root`
  (`rootfs_ubuntu` / `rootfs_kali` / `runtime-B`) on every resolution, so a
  distro switch inside the running app boots the newly selected rootfs.
- **Session lifecycle is generation-guarded.** Dashboard actions, the service,
  and the native switch request coordinate through a single-flight flow:
  resume live → switch (stop old, rebuild) → cold boot, always with a resumed
  Android surface before creating the Anland window.
- **Downloads are resumable and cancellable.** The download service adopts an
  existing partial archive (guarded by a sidecar with URL + size + SHA-256),
  resumes it with HTTP `Range`, and never splices bytes from different assets.
  The catalog-pinned SHA-256 is verified before extraction either way.

### Key components

| Layer | Technology | Purpose |
|-------|-----------|---------|
| UI | Kotlin + Jetpack Compose (Material 3) | Dashboard, terminal, settings |
| Host activity | GameActivity + Rust `android_main` | Surface, input, engine event loop |
| Engine | Rust (`engine/`) | Anland broker/consumer, guest launch, bridges, diagnostics |
| Downloads | Foreground service (`dataSync`) | Resumable rootfs downloads with progress notification |
| Guest desktop | KDE Plasma / KWin (Anland backend) + XWayland | The actual Linux desktop |
| Graphics | Mesa 27.0 KGSL/Turnip (pinned, SHA-verified) | GPU rendering on Adreno |
| Isolation | proot (rootless) or tawcroot/chroot (root) | Running the guest rootfs |

## Project Layout

```
app/                  Android app (Kotlin/Compose UI, service, assets incl. setup scripts)
engine/               Rust engine (libwinland_desktop.so): Anland transport, guest runtime
native/               Native libraries used by the legacy display path
portal/               Upstream Portal reference sources (incl. the Mesa patch series)
proot/                Vendored proot sources (Termux fork)
libxkbcommon/         Vendored libxkbcommon build
terminal-view/        Embedded terminal widget (Termux-derived)
terminal-emulator/    Terminal emulator core (Termux-derived)
xwayland/             XWayland build assets
scripts/              Helper build/runtime scripts (KWin packaging, image builder)
backups/              Pre-rewrite setup script originals (reference only, not packaged)
docs/                 PROOT_MODE.md, TROUBLESHOOTING.md, screenshots/
.github/workflows/    CI: app builds, graphics stack, distro images, checks
legacy/               Legacy (Smithay) display path
tests/                Test assets
```

Distro setup lives in `app/src/main/assets/setup_*.sh` (`setup_ubuntu.sh`,
`setup_kali.sh`, `setup_debian.sh`). The scripts are differential updaters:
on an already-provisioned rootfs they run only the Mesa/KWin/Xwayland
stamp checks and download-and-verify steps whose pinned build differs —
the heavy fresh-install sections (Plasma, Firefox, bridges, user creation)
run only when the desktop is not yet provisioned. All component artifacts
(KWin sets, the Mesa layer) are built by GitHub Actions, published as
SHA-256-pinned releases, and downloaded by the scripts at setup/update
time — no KWin/Mesa binaries are embedded in the APK.

## Configuration

User-facing settings live on the dashboard **Settings** tab: appearance
(dark/light, follow-system, dynamic colour), display resolution, input mode
(touch/trackpad), execution mode (Rootless/Root), and runtime controls.

Internal state files (advanced; managed by the app — don't edit while a session
is running):

| File | Meaning |
|------|---------|
| `files/runtime-root` | Currently selected rootfs directory name |
| `files/active-distro` | Last distro chosen from the dashboard |
| `files/renderer-mode` | `anland` for the Portal transport |
| `files/anland-tuning` | Consumer tuning, e.g. `ubwc=1` |
| `files/mesa-kgsl-layer.complete` | Marker (`version` + `sha256`) of the provisioned Mesa KGSL layer |
| `files/rootfs_<distro>/usr/local/lib/winland/*.sha` | Guest-side component stamps (`mesa-gpu`, `kwin-anland`, `xwayland`) |
| `files/rootfs_<distro>/var/lib/localdesktop/session/` | Guest session logs (`kwin.log`, `plasma.log`) and `kwin-variant` (`stock` = use the distro's own libkwin) |
| `files/diagnostics/host.log`, `guest.log` | Engine/host and guest diagnostics |

## Troubleshooting

| Symptom | First checks |
|---------|--------------|
| Black screen after Run | Guest log: `files/rootfs_<distro>/var/lib/localdesktop/session/kwin.log`; host log: `files/diagnostics/host.log`; `adb logcat -s WinlandService WinlandDiag` |
| Desktop shows but storage is empty | Grant all-files access, then restart the session |
| Session won't reattach after leaving | Use the card's **Resume** (or Stop → Run); a stale session is rebuilt automatically |
| Slow / software rendering | Confirm the Mesa KGSL layer staged (`files/mesa-kgsl-layer` marker matches the app pin); non-Adreno GPUs fall back to llvmpipe |
| Distro switch appears to do nothing | Check `files/runtime-root` matches the pressed card and look for `switch_session requested` in logcat |
| Interrupted download restarts anyway | It shouldn't: partials are resumed by `Range`. Check the `.part.meta` sidecar next to the `.part` file matches the catalog URL/size/SHA |
| **Update** keeps being offered after updating | The setup pass must finish successfully to restamp the setup version; see the live log for the failing component (its previous build is kept) |

See also [docs/TROUBLESHOOTING.md](docs/TROUBLESHOOTING.md).

## Development Notes

- **Distro switching** is coordinated in `MainActionCoordinator` (resume vs.
  rebuild decision from the live-session probe), delivered through
  `WinlandService` (`switch_session` extra) into the engine event loop, which
  stops the old Anland session, waits for the guest worker to exit, then
  rebuilds the backend for the newly selected rootfs. The engine resolves the
  rootfs path live from `runtime-root` (`engine/src/core/config.rs`).
- **Graphics stack in one run** — `build-graphics-stack.yml` calls the Mesa,
  KWin-Ubuntu, and KWin-Kali workflows as reusable workflows; with
  `publish=true` each cuts its own pinned release. KWin patch series:
  Ubuntu (`patches/kwin/ubuntu-6.6.6/`, lfdevs 6.6.6) and Kali
  (`scripts/kali-kwin/patches/`, Debian 6.7.4) carry the Winland/Portal
  rotation, clipboard, udev/QPA-hardening, and performance ports
  (fence elision, early frame callbacks, damage clipping/limits).
  Portal's cursor-cache and background-contrast patches target the 6.3.x
  compositor architecture and are intentionally not ported to 6.6/6.7.
- **Prebuilt distro images** are built by `build-distro-images.yml` (sealed
  rootfs archives published as `distro-<id>-v*` releases). The catalog in
  `DistroCatalog.kt` pins each image's URL, size, and SHA-256; the app
  verifies the download, extracts it, and promotes sealed images directly
  to *installed*.
- **On-device builds** are the supported path for this tree: `./build-arm64.sh`
  from Termux. A full build takes several minutes (Rust + Gradle).

## License

No `LICENSE` file has been added to this repository yet — all rights reserved by
the contributors until a license is chosen. Binaries and assets of third-party
projects keep their own licenses (see `licenses/`).

## Acknowledgements

- [KDE KWin](https://kde.org) — the guest compositor (with the lfdevs Anland backend)
- [lfdevs](https://github.com/lfdevs) — Anland KWin/XWayland work this project builds on
- [Portal](https://github.com/Retrorerr/Portal) — engine/transport design reference
- [Mesa / Turnip](https://www.mesa3d.org/) — KGSL GPU acceleration
- [Smithay](https://github.com/Smithay/smithay) — legacy in-app compositor path
- [proot (Termux fork)](https://github.com/termux/proot) — rootless guest execution
- [Termux](https://termux.com/) — terminal emulator/view components

---

<p align="center">
  Made with ❤️ for the Linux-on-Android community
</p>
