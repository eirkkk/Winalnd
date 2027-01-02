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
            url = "https://github.com/eirkkk/Winalnd/releases/download/distro-ubuntu-v2.9.20-20270102/winland-ubuntu-v2.9.20-20270102-arm64.tar.zst",
            sha256 = "78e83f0f6df188d921c85a8004650462589d4c3bd9999bb10fe2092831e352c6",
            sizeBytes = 1237500220L
        ),
        LinuxDistro(
            id = "kali",
            name = "Kali (Prebuilt)",
            description = "Prebuilt Kali ARM64 image: KDE Plasma, Kali-native Anland KWin, Mesa KGSL, Firefox",
            url = "https://github.com/eirkkk/Winalnd/releases/download/distro-kali-v2.9.20-20270102/winland-kali-v2.9.20-20270102-arm64.tar.zst",
            sha256 = "ab3b910721bcf1b7ec95d357d43d7d160d9a0c8d4075865e52fc0ab9f95d20c4",
            sizeBytes = 1398472680L
        )
    )
}
