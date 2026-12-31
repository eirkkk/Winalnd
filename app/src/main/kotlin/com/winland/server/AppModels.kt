package com.winland.server

data class LinuxDistro(
    val id: String,
    val name: String,
    val description: String,
    val url: String,
    /** Lowercase hex SHA-256 of the pinned archive; null = unverified legacy URL. */
    val sha256: String? = null,
    /** Expected archive size in bytes (0 = unknown). */
    val sizeBytes: Long = 0L
)

enum class DashboardTab {
    Home,
    Terminal,
    Settings
}