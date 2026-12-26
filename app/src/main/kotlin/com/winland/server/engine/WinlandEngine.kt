package com.winland.server.engine

/**
 * Loads the Winland desktop Rust engine built from `engine/`.
 *
 * Winland keeps its own Compose UI, package name and Anland transport. The
 * engine's JNI entry points are exported by the locally built library and are
 * bound to the bridge classes in the `com.winland.server.desktop` package.
 */
object WinlandEngine {
    private var loaded = false

    @JvmStatic
    fun load(): Boolean {
        if (loaded) return true
        return try {
            System.loadLibrary("winland_desktop")
            loaded = true
            true
        } catch (t: Throwable) {
            false
        }
    }

    @JvmStatic
    fun isLoaded(): Boolean = loaded
}
