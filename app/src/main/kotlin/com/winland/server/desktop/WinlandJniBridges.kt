package com.winland.server.desktop

import android.app.Activity

/**
 * Minimal JNI surface required by the Winland desktop Rust engine.
 *
 * Gradle compiles these classes and they provide the exact class/method names
 * that the engine's `Java_com_winland_server_desktop_*` symbols bind to.
 * Methods called FROM native have safe no-op/empty implementations until the
 * corresponding desktop features are implemented.
 */

object WinlandWinlandReport {
    @JvmStatic external fun nativeSummary(): String?
    @JvmStatic fun hardwareCodecs(): String = ""
}

object WinlandComposeOverlay {
    @JvmStatic external fun nativeOnRevealCommitted()
    @JvmStatic external fun nativeOnOverlayRemoved()
    @JvmStatic external fun nativeOnOverlayShown()
    @JvmStatic external fun nativeOnOverlayShowFailed(reason: String)
    @JvmStatic external fun nativeBeginInstall(planJson: String): Boolean
    @JvmStatic external fun nativeRetryInstall(): Boolean
    @JvmStatic external fun nativeRepairEnableAnland(): Boolean
    @JvmStatic external fun nativeRequestAnlandRepairRecovery(): Boolean
    @JvmStatic external fun nativeBeginSystemUpdate(includeApp: Boolean): Boolean
    @JvmStatic external fun nativeOnAppInstallResult(code: Int, message: String)
    @JvmStatic external fun nativeOptionalAppCatalog(): String?
    @JvmStatic external fun nativeRequestOptionalApp(appId: String, install: Boolean): Boolean
    @JvmStatic external fun nativeExportDiagnostics(): Boolean

    @JvmStatic fun isFirstFrameReady(): Boolean = true
    @JvmStatic fun isShowing(): Boolean = false
    @JvmStatic fun updateAnlandRepairState(a: Int, b: Int, c: String?, d: String?) {}
    @JvmStatic fun updateInstallState(
        phase: String?, progress: Int, message: String?, error: String?, complete: Boolean
    ) {}
    @JvmStatic fun updateState(value: String) {}
    @JvmStatic fun updateDesktopReady(ready: Boolean) {}
    @JvmStatic fun updateOptionalAppsState(value: String) {}
    @JvmStatic fun updateSystemUpdateState(
        status: Int, progress: Int, a: String?, b: Int, c: Int,
        complete: Boolean, d: String?, e: String?, f: String?
    ) {}
    @JvmStatic fun show(activity: android.app.Activity) {
        // Winland draws its own control bar, not Winland's setup veil. Report
        // the overlay as removed so the native state machine returns to
        // Hidden; otherwise `compose_overlay::input_is_blocked()` stays true
        // and drops every touch/mouse/wheel event before it reaches KWin.
        android.os.Handler(android.os.Looper.getMainLooper()).post {
            nativeOnOverlayRemoved()
        }
    }
    @JvmStatic fun showReturn(activity: android.app.Activity) = show(activity)
}

object WinlandFileTransfers {
    @JvmStatic external fun nativeRun(request: String, input: Int, output: Int, job: String): String
    @JvmStatic external fun nativeCancel(job: String)
    @JvmStatic external fun nativeForget(job: String)
}

object WinlandGamepadBridge {
    @JvmStatic external fun nativeKey(deviceId: Int, keyCode: Int, down: Boolean): Boolean
    @JvmStatic external fun nativeAxes(deviceId: Int, axes: FloatArray)
    @JvmStatic external fun nativeTouchPad(buttons: Int, axes: FloatArray)
    @JvmStatic external fun nativeRemoved(deviceId: Int)
}

object WinlandRecoveryScreen {
    @JvmStatic external fun nativeRetryPlasma()
    @JvmStatic external fun nativeExportDiagnostics()
    @JvmStatic fun show(activity: android.app.Activity, kind: Int, reason: String) {}
    @JvmStatic fun hide(activity: android.app.Activity) {}
}

object WinlandTouchControls {
    @JvmStatic external fun nativeScanSteam(): String?
}
