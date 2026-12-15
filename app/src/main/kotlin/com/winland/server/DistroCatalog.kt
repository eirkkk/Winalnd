package com.winland.server

object DistroCatalog {
    val supportedDistros = listOf(
        LinuxDistro(
            id = "ubuntu",
            name = "Ubuntu 26.04 (Anland)",
            description = "Ubuntu 26.04 ARM64 + Anland KWin/XWayland and Mesa 26.3 KGSL",
            url = "https://cdimage.ubuntu.com/ubuntu-base/resolute/daily/current/resolute-base-arm64.tar.gz"
        ),
        LinuxDistro(
            id = "kali",
            name = "Kali Nethunter (Anland)",
            description = "Kali ARM64 + Kali-native Anland KWin/XWayland and Mesa 26.3 KGSL",
            url = "https://kali.download/nethunter-images/current/rootfs/kali-nethunter-rootfs-minimal-arm64.tar.xz"
        )
    )
}