package com.winland.server.desktop

/** JNI bridge for Winland's keyboard / session-control entry points. */
object WinlandSessionControls {
    /** Bits for the bar's one-shot modifiers, mirrored from WinlandDesktopActivity. */
    const val MOD_CTRL = 1
    const val MOD_ALT = 2
    const val MOD_SHIFT = 4

    @Volatile @JvmStatic var activeMods: Int = 0
    @Volatile @JvmStatic var onModifiersReleased: (() -> Unit)? = null

    @JvmStatic fun commitWithModifiers(text: String): Boolean {
        val mods = activeMods
        if (mods == 0) return false
        val handled = nativeModifierText(text, mods)
        // The bar's modifiers are one-shot: consume them after this commit
        // even when the text had no synthesizable key edge (for example a
        // non-ASCII character). The activity releases the guest key edges and
        // clears the lit buttons through this callback.
        activeMods = 0
        onModifiersReleased?.invoke()
        return handled
    }

    @JvmStatic external fun nativeModifierText(text: String, mods: Int): Boolean
    @JvmStatic external fun nativeDesktopKey(code: Int, down: Boolean)
    @JvmStatic external fun nativeDirectKey(code: Int, down: Boolean)
    @JvmStatic external fun nativePowerAction(action: Int)
    @JvmStatic external fun nativeDesktopFrames(): Long
    @JvmStatic external fun nativeOpen(): Boolean
    @JvmStatic external fun nativeTextInputActive(): Boolean
    @JvmStatic external fun nativeKeyboardWanted(): Boolean
    @JvmStatic external fun nativeUtilityInput(open: Boolean): Boolean
    @JvmStatic external fun nativeUtilityKeyboard(active: Boolean)
    @JvmStatic external fun nativeUtilityKeyboardInput(): Boolean

    // Called by Winland's original Java bridge classes (WinlandSoftKeyboardBridge and
    // WinlandKeyboardAccessibilityService) — keep the exact signatures.
    @JvmStatic fun refreshTextInput() {}
    @JvmStatic fun showWinlandKeyboard(): Boolean = false
    @JvmStatic fun isUtilityVisible(): Boolean = false
    @JvmStatic fun onShortcut(event: android.view.KeyEvent): Boolean = false
}
