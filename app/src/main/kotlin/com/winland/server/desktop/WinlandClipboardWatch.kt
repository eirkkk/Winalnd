package com.winland.server.desktop

import android.content.ClipboardManager
import android.content.Context
import android.util.Log

/** Tells native code when Android's primary clip changes, so a copy made
 * while Winland stays focused reaches the guest without polling. */
object WinlandClipboardWatch {
    private const val TAG = "WinlandClipboard"

    @JvmStatic private external fun nativeClipChanged()

    private var attached = false

    /**
     * Re-read Android's clipboard after returning to the desktop.
     *
     * Android only delivers [addPrimaryClipChangedListener] changes to the
     * focused app, so a copy made in another app while Winland was backgrounded
     * is missed. Calling this on resume/focus regain wakes the native worker
     * for one prompt read (with retries while Android's focus bookkeeping
     * catches up).
     */
    fun resync() {
        try {
            nativeClipChanged()
        } catch (e: UnsatisfiedLinkError) {
            Log.w(TAG, "native clipboard bridge unavailable", e)
        }
    }

    fun attach(context: Context) {
        if (attached) return
        val manager = context.applicationContext
            .getSystemService(ClipboardManager::class.java) ?: return
        manager.addPrimaryClipChangedListener {
            try {
                nativeClipChanged()
            } catch (e: UnsatisfiedLinkError) {
                Log.w(TAG, "native clipboard bridge unavailable", e)
            }
        }
        attached = true
    }
}
