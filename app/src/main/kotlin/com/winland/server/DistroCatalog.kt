package com.winland.server

/**
 * Pinned prebuilt rootfs images. Each URL is a dedicated GitHub Release
 * (tag `distro-<id>-<imageVersion>`) produced by
 * `.github/workflows/build-distro-images.yml`: KDE Plasma + Anland
 * KWin/XWayland + Mesa KGSL + Firefox-only browser, sealed with every
 * setup fix baked in. The app verifies [LinuxDistro.sha256] (pinned at
 * image build time), extracts, promotes the sealed image, and boots
 * directly — no first-run apt/setup on device.
 */
object DistroCatalog {
    val supportedDistros = listOf(
        LinuxDistro(
            id = "ubuntu",
            name = "Ubuntu 26.04 (Prebuilt)",
            description = "Prebuilt Ubuntu 26.04 ARM64 image: KDE Plasma, Anland KWin/XWayland, Mesa KGSL, Firefox",
            url = "https://github.com/eirkkk/Winalnd/releases/download/distro-ubuntu-v2.9.15-20261231/winland-ubuntu-v2.9.15-20261231-arm64.tar.zst",
            sha256 = "c639980e6d584377b020cff072adb6505158112ce89d5639c1cee3e565bb9410",
            sizeBytes = 1237547950L
        ),
        LinuxDistro(
            id = "kali",
            name = "Kali (Prebuilt)",
            description = "Prebuilt Kali ARM64 image: KDE Plasma, Kali-native Anland KWin, Mesa KGSL, Firefox",
            url = "https://github.com/eirkkk/Winalnd/releases/download/distro-kali-v2.9.15-20261231/winland-kali-v2.9.15-20261231-arm64.tar.zst",
            sha256 = "22e5f8e99cbf883fa115990653594b381e3be26111c4c80db13596679b47de49",
            sizeBytes = 1313271660L
        )
    )
}
