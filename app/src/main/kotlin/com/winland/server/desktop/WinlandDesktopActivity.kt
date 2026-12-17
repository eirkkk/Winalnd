package com.winland.server.desktop

import android.content.Intent
import android.graphics.PixelFormat
import android.os.Bundle
import android.util.Log
import android.graphics.Bitmap
import android.os.Build
import android.view.WindowManager
import android.view.MotionEvent
import android.view.InputDevice
import android.view.KeyEvent
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import com.google.androidgamesdk.GameActivity
import androidx.compose.ui.platform.ComposeView
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInWindow
import com.winland.server.ui.DashboardSnapshotHolder
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.tween
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.material3.Icon
import com.winland.server.R
import kotlin.math.sqrt
import androidx.activity.OnBackPressedCallback
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.view.ViewCompat
import com.winland.server.MainActivity
import com.winland.server.anland.AnlandKeyMap
import com.winland.server.ui.theme.WinlandServerTheme

/**
 * Native display host for the Winland desktop Rust engine.
 *
 * GameActivity owns the SurfaceView and loads `libwinland_desktop.so` through
 * the `android.app.lib_name` manifest metadata. The Rust `android_main()`
 * then creates the Anland broker, runs the guest session and presents every
 * compositor frame directly on our Surface — replacing the old C consumer.
 *
 * The engine is rebuilt from source in `engine/`; the JNI entry points use
 * the `com.winland.server.desktop` package and the `Winland*` class names.
 */
open class WinlandDesktopActivity : GameActivity() {

    override fun onCreate(savedInstanceState: Bundle?) {
        // Populate the fake UPower sysfs before GameActivity starts the guest,
        // so upowerd sees a battery on its first scan.
        WinlandBatteryBridge.start(this)
        // GameActivity's native side serves one Activity per process. A
        // second Run after leaving the desktop would otherwise abort the
        // engine; restart the process to get a clean native host.
        if (hosted) {
            android.os.Process.killProcess(android.os.Process.myPid())
            return
        }
        hosted = true
        liveActivity = this
        WinlandSessionControls.onModifiersReleased = {
            window.decorView.post { releaseOneShotModifiers() }
        }
        // Input mode is chosen in the dashboard: 1 touch, 2 trackpad.
        // A reused activity may arrive without the extra; fall back to the
        // saved preference so a dashboard change survives process recreation.
        val mode = intent?.getIntExtra("input_mode", 0)?.takeIf { it != 0 }
            ?: getSharedPreferences("winland_prefs", MODE_PRIVATE).getInt("input_mode_mask", 1)
        trackpadActive = mode != 1
        exitCxPx = intent?.getFloatExtra("bubble_cx", -1f) ?: -1f
        exitCyPx = intent?.getFloatExtra("bubble_cy", -1f) ?: -1f
        exitDistroId = intent?.getStringExtra("distro_id") ?: "ubuntu"
        // Fresh launch from the dashboard bubble: reveal the surface
        // through an expanding circle from the pressed button instead
        // of popping a rectangular window over the completed bubble.
        if (exitCxPx >= 0f && exitCyPx >= 0f) {
            enterCxPx = exitCxPx
            enterCyPx = exitCyPx
            enterRevealActive.value = true
        }
        super.onCreate(savedInstanceState)
        // Push Android clipboard changes to the guest (native clipboard.rs).
        WinlandClipboardWatch.attach(this)
        window.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE)
        applyImmersive("create")
        // Back hides the keyboard first; a second Back leaves the desktop.
        onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
            override fun handleOnBackPressed() {
                if (imeVisible.value) hideIme() else startExitShrink()
            }
        })
        // Winland's original Compose control bar lives INSIDE WinlandDesktopActivity so
        // no second window/ghost layer is created during gesture navigation.
        window.decorView.post { installInActivityOverlay(); installExitOverlay() }
    }

    // The native capture helper asks the Activity for RECORD_AUDIO/CAMERA the
    // first time a guest app records or opens a camera. Without this method
    // (and the resume refresh below) the engine's JNI call fails and the
    // microphone/camera stay silent/black.
    fun requestCapturePermission(kind: Int) {
        runOnUiThread { WinlandCapturePermissions.request(this, kind) }
    }

    override fun onRequestPermissionsResult(
        requestCode: Int,
        permissions: Array<out String>,
        grantResults: IntArray,
    ) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        WinlandCapturePermissions.onResult(this, requestCode, grantResults)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        // Reused via REORDER_TO_FRONT on later Runs: refresh the exit
        // bubble target instead of keeping the first launch's values.
        setIntent(intent)
        intent.getFloatExtra("bubble_cx", -1f).takeIf { it >= 0f }?.let { exitCxPx = it }
        intent.getFloatExtra("bubble_cy", -1f).takeIf { it >= 0f }?.let { exitCyPx = it }
        intent.getStringExtra("distro_id")?.let { exitDistroId = it }
        // A fresh Run/Resume against the reused activity replays the
        // circular enter reveal from the newly pressed button.
        if (intent.hasExtra("bubble_cx")) {
            enterCxPx = exitCxPx
            enterCyPx = exitCyPx
            enterRevealActive.value = true
        }
    }

    override fun onResume() {
        super.onResume()
        exitShrinkActive.value = false
        WinlandBatteryBridge.refresh(this)
        // Already-granted mic/camera must reach the native side every resume;
        // this is also where the rotation used for camera frames is reported.
        WinlandCapturePermissions.refresh(this)
        // Never restore the keyboard on a dashboard round-trip: the user may
        // have dismissed it before leaving, and an unexpected IME covers the
        // desktop. It opens only from the keyboard button or a guest text field.
        // A copy made in another Android app is invisible to the clip-changed
        // listener while we are backgrounded; re-read it now that we are back.
        // Skip the first resume: Android 13's clipboard privacy preview would
        // otherwise appear over Plasma during every cold start.
        if (clipboardResyncArmed) WinlandClipboardWatch.resync()
    }

    override fun onPause() {
        // Arm the resume resync only after the desktop has actually been
        // backgrounded. The initial launch must not read Android's clipboard.
        clipboardResyncArmed = true
        super.onPause()
    }

    override fun onConfigurationChanged(newConfig: android.content.res.Configuration) {
        super.onConfigurationChanged(newConfig)
        WinlandCapturePermissions.reportRotation(this)
    }

    private val imeVisible = mutableStateOf(false)
    private val exitShrinkActive = mutableStateOf(false)
    private val enterRevealActive = mutableStateOf(false)
    private var exitOverlayView: android.view.View? = null
    private var exitCxPx = -1f
    private var exitCyPx = -1f
    private var enterCxPx = -1f
    private var enterCyPx = -1f
    private var exitDistroId = "ubuntu"
    private var overlayView: android.view.View? = null
    private var pointerX = 540f
    private var pointerY = 1200f
    private var ctrlActive by mutableStateOf(false)
    private var altActive by mutableStateOf(false)
    private var shiftActive by mutableStateOf(false)
    private var trackpadActive by mutableStateOf(false)
    private var clipboardResyncArmed = false

    // Trackpad-mode gesture state. The guest cursor is moved with relative
    // motion (the same pointer sink Portal uses for captured mice), so KWin
    // draws and moves its own cursor.
    private var tpLastX = 0f
    private var tpLastY = 0f
    private var tpDownTime = 0L
    private var tpMoved = false
    private var tpDragging = false
    private var tpScrolling = false
    private var tpScrollLastY = 0f
    private var tpTwoFingerMoved = false
    private var tpTwoFingerDownTime = 0L

    private fun installInActivityOverlay() {
        fun fixSurface(v: android.view.View) {
            if (v is android.view.SurfaceView) {
                v.setZOrderOnTop(false)
                v.setZOrderMediaOverlay(false)
            }
            if (v is android.view.ViewGroup) {
                for (i in 0 until v.childCount) fixSurface(v.getChildAt(i))
            }
        }
        fixSurface(window.decorView)

        val overlay = ComposeView(this).apply {
            elevation = 10_000f
            setContent {
                WinlandServerTheme {
                    WinlandOverlay(
                        keyboardVisible = imeVisible.value,
                        ctrlActive = ctrlActive,
                        altActive = altActive,
                        shiftActive = shiftActive,
                        onModifierToggle = { key, active ->
                            if (key == "CTRL") {
                                ctrlActive = active
                                setModBit(WinlandSessionControls.MOD_CTRL, active)
                                WinlandSessionControls.nativeDirectKey(29, active)
                            } else {
                                altActive = active
                                setModBit(WinlandSessionControls.MOD_ALT, active)
                                WinlandSessionControls.nativeDirectKey(56, active)
                            }
                        },
                        onShiftToggle = { active ->
                            shiftActive = active
                            setModBit(WinlandSessionControls.MOD_SHIFT, active)
                            WinlandSessionControls.nativeDirectKey(42, active)
                        },
                        onKey = { key -> simulateKey(key) },
                        onToggleKeyboard = { toggleKeyboard() },
                        onHideKeyboard = { hideIme() },
                    )
                }
            }
        }
        // Overlay only wraps its content and sits at the bottom, so touches
        // on the desktop reach Portal's SurfaceView instead of being consumed
        // by the Compose layer.
        val params = android.widget.FrameLayout.LayoutParams(
            android.view.ViewGroup.LayoutParams.WRAP_CONTENT,
            android.view.ViewGroup.LayoutParams.WRAP_CONTENT,
            android.view.Gravity.BOTTOM or android.view.Gravity.END
        )
        addContentView(overlay, params)
        overlay.bringToFront()
        overlayView = overlay

        // Same stable 300 ms IME polling as the reference app.
        val check = object : Runnable {
            override fun run() {
                val shown = ViewCompat.getRootWindowInsets(window.decorView)
                    ?.isVisible(WindowInsetsCompat.Type.ime()) == true
                if (shown != imeVisible.value) {
                    imeVisible.value = shown
                    // Track the real state in both directions. Hiding the IME
                    // (Back, the bar's X, or leaving to the dashboard) must not
                    // leave a stale "was visible" flag that reopens it later.
                    keyboardWasVisible = shown
                }
                window.decorView.postDelayed(this, 50)
            }
        }
        window.decorView.postDelayed(check, 50)
    }


    // GameActivity's android_native_app_glue filters volume keys out of the
    // native input queue (they stay reserved for the Java activity). Forward
    // them to KWin here; other hardware keys already reach the engine through
    // winit's KeyboardInput event.
    override fun onKeyDown(keyCode: Int, event: KeyEvent): Boolean {
        if (forwardReservedKey(keyCode, true)) return true
        return super.onKeyDown(keyCode, event)
    }

    override fun onKeyUp(keyCode: Int, event: KeyEvent): Boolean {
        if (forwardReservedKey(keyCode, false)) return true
        return super.onKeyUp(keyCode, event)
    }

    private fun forwardReservedKey(keyCode: Int, down: Boolean): Boolean {
        val scan = when (keyCode) {
            KeyEvent.KEYCODE_VOLUME_UP,
            KeyEvent.KEYCODE_VOLUME_DOWN,
            KeyEvent.KEYCODE_VOLUME_MUTE -> AnlandKeyMap.scanCode(keyCode)
            else -> -1
        }
        if (scan < 0) return false
        WinlandSessionControls.nativeDirectKey(scan, down)
        return true
    }

    private fun simulateKey(key: String) {
        val code = when (key) {
            "ESC" -> 1
            "TAB" -> 15
            "↑" -> 103
            "↓" -> 108
            "←" -> 105
            "→" -> 106
            else -> 0
        }
        if (code != 0) {
            WinlandSessionControls.nativeDirectKey(code, true)
            WinlandSessionControls.nativeDirectKey(code, false)
            // One-shot, like the IME path: Ctrl+Tab / Ctrl+arrow consumes the
            // armed modifier and returns the button to its original state.
            releaseOneShotModifiers()
        }
    }

    private fun setModBit(bit: Int, on: Boolean) {
        WinlandSessionControls.activeMods = if (on) WinlandSessionControls.activeMods or bit
        else WinlandSessionControls.activeMods and bit.inv()
    }

    /** Release armed modifiers when the input mode changes. */
    private fun releaseOneShotModifiers() {
        WinlandSessionControls.activeMods = 0
        if (ctrlActive) {
            ctrlActive = false
            WinlandSessionControls.nativeDirectKey(29, false)
        }
        if (altActive) {
            altActive = false
            WinlandSessionControls.nativeDirectKey(56, false)
        }
        if (shiftActive) {
            shiftActive = false
            WinlandSessionControls.nativeDirectKey(42, false)
        }
    }

    private fun setTrackpadMode(enabled: Boolean) {
        trackpadActive = enabled
        if (enabled) {
            // A tiny relative nudge makes KWin un-hide and redraw its cursor
            // immediately, without visibly jumping across the desktop.
            window.decorView.postDelayed({
                nativeCapturedMotion(1f, 0f)
                nativeCapturedMotion(-1f, 0f)
            }, 80)
        }
        releaseOneShotModifiers()
    }

    private fun toggleKeyboard() {
        val shown = WinlandSoftKeyboardBridge.isImeVisible() ||
            ViewCompat.getRootWindowInsets(window.decorView)
                ?.isVisible(WindowInsetsCompat.Type.ime()) == true
        if (shown) {
            WinlandSoftKeyboardBridge.hide(this)
            keyboardWasVisible = false
        } else {
            WinlandSoftKeyboardBridge.showForced(this)
            keyboardWasVisible = true
        }
    }

    @Suppress("DEPRECATION")
    private fun forceShowKeyboard() {
        // An explicit button press must always open the keyboard. The bridge owns the
        // transparent editor with a real InputConnection, so every character the IME
        // produces (Arabic, symbols, emoji — no hardcoded list) is committed as text.
        WinlandSoftKeyboardBridge.showForced(this)
        keyboardWasVisible = true
    }

    private fun hideIme() {
        keyboardWasVisible = false
        WinlandSoftKeyboardBridge.hide(this)
    }

    /**
     * Reverse of the dashboard launch bubble: the desktop shrinks as a
     * circle into the pressed Run button (coordinates passed via extras),
     * then the dashboard returns. The guest session keeps running.
     */
    private fun startExitShrink() {
        if (exitShrinkActive.value) return
        // Prefer the button centre the dashboard measured last (live
        // layout); the intent extras only freeze the launch-time spot.
        var source = "intent"
        DashboardSnapshotHolder.buttonCenter(exitDistroId)?.let { (cx, cy) ->
            exitCxPx = cx
            exitCyPx = cy
            source = "live-holder"
        }
        if (exitCxPx < 0f || exitCyPx < 0f) {
            val dm = resources.displayMetrics
            exitCxPx = dm.widthPixels / 2f
            exitCyPx = dm.heightPixels * 0.85f
            source = "fallback"
        }
        Log.i("WinlandDiag", "exit shrink start cx=$exitCxPx cy=$exitCyPx source=$source distro=$exitDistroId")
        exitShrinkActive.value = true
    }

    private fun installExitOverlay() {
        val overlay = ComposeView(this).apply {
            elevation = 20_000f
            setContent {
                WinlandServerTheme {
                    if (exitShrinkActive.value) {
                        ExitShrinkOverlay(
                            cxPx = exitCxPx,
                            cyPx = exitCyPx,
                            distroId = exitDistroId,
                            snapshot = DashboardSnapshotHolder.bitmap,
                            snapOriginXPx = DashboardSnapshotHolder.bitmapOriginX,
                            snapOriginYPx = DashboardSnapshotHolder.bitmapOriginY,
                            onFinished = { goToDashboard() }
                        )
                    } else if (enterRevealActive.value) {
                        EnterRevealOverlay(
                            cxPx = enterCxPx,
                            cyPx = enterCyPx,
                            distroId = exitDistroId,
                            onFinished = { enterRevealActive.value = false }
                        )
                    }
                }
            }
        }
        val params = android.widget.FrameLayout.LayoutParams(
            android.view.ViewGroup.LayoutParams.MATCH_PARENT,
            android.view.ViewGroup.LayoutParams.MATCH_PARENT
        )
        addContentView(overlay, params)
        overlay.bringToFront()
        exitOverlayView = overlay
    }

    /** Go back to the dashboard without ending the guest session. */
    private fun goToDashboard() {
        // No system window slide: the shrink animation already landed on
        // the Run button; the dashboard simply takes over there.
        if (Build.VERSION.SDK_INT >= 34) {
            // OVERRIDE_TRANSIT_OPEN=0, OVERRIDE_TRANSIT_CLOSE=1 (Activity API 34 literals).
            overrideActivityTransition(0, 0, 0)
            overrideActivityTransition(1, 0, 0)
        }
        startActivity(
            Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_REORDER_TO_FRONT)
        )
    }

    fun setDesktopSessionActive(owner: Long, active: Boolean) {}

    fun setAudioEffectSession(session: Int) {}

    // Portal's native core calls these on the Activity for 120 Hz switching
    // and pointer capture. Without them every input event throws a JNI
    // exception, which shows up as a stuck/hanging desktop.
    fun highRefreshTargetMillihz(): Int = 120_000

    fun setHighRefreshPreferred(enabled: Boolean) {}

    fun setPointerCaptureWanted(wanted: Boolean) {}

    override fun onDestroy() {
        WinlandBatteryBridge.stop(this)
        // Portal reference: GameActivity's native onDestroy blocks until
        // android_main returns (it never does), so end the process instead
        // and let the next Run start a clean native host.
        hosted = false
        if (liveActivity === this) liveActivity = null
        android.os.Process.killProcess(android.os.Process.myPid())
        super.onDestroy()
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) {
            applyImmersive("focus")
            if (clipboardResyncArmed) WinlandClipboardWatch.resync()
        }
    }

    private fun applyImmersive(reason: String) {
        try {
            WindowCompat.setDecorFitsSystemWindows(window, false)
            if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.P) {
                window.attributes = window.attributes.apply {
                    // Keep the desktop out of the camera cutout: the guest
                    // output is 1080x2296 and now maps 1:1 to the surface.
                    layoutInDisplayCutoutMode =
                        WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_NEVER
                }
            }
            WindowInsetsControllerCompat(window, window.decorView).apply {
                hide(
                    WindowInsetsCompat.Type.statusBars() or
                        WindowInsetsCompat.Type.navigationBars()
                )
                systemBarsBehavior =
                    WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            }
        } catch (e: Exception) {
            android.util.Log.e("WinlandDesktopActivity", "immersive apply failed ($reason)", e)
        }
    }


    /**
     * Trackpad mode: one finger moves KWin's cursor, tap = click, long-press
     * (then move) = drag, two fingers = scroll, two-finger tap = right click.
     * Touches on the Compose bar/FAB are still routed to Compose.
     */
    override fun dispatchTouchEvent(event: MotionEvent): Boolean {
        if (!trackpadActive) return super.dispatchTouchEvent(event)
        val overlay = overlayView
        if (overlay != null && overlay.isShown) {
            val loc = IntArray(2)
            overlay.getLocationOnScreen(loc)
            if (event.rawX >= loc[0] && event.rawX <= loc[0] + overlay.width &&
                event.rawY >= loc[1] && event.rawY <= loc[1] + overlay.height
            ) {
                return super.dispatchTouchEvent(event)
            }
        }
        val now = event.eventTime
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                tpLastX = event.x
                tpLastY = event.y
                tpDownTime = now
                tpMoved = false
                tpDragging = false
                tpScrolling = false
                tpTwoFingerMoved = false
            }
            MotionEvent.ACTION_POINTER_DOWN -> {
                tpScrolling = true
                tpTwoFingerMoved = false
                tpTwoFingerDownTime = now
                tpScrollLastY = pointerCentroidY(event)
                if (tpDragging) {
                    nativeCapturedButton(0x110, false)
                    tpDragging = false
                }
            }
            MotionEvent.ACTION_MOVE -> {
                if (tpScrolling || event.pointerCount >= 2) {
                    val y = pointerCentroidY(event)
                    val dy = y - tpScrollLastY
                    tpScrollLastY = y
                    if (kotlin.math.abs(dy) > 0.5f) {
                        if (kotlin.math.abs(dy) > 2f) tpTwoFingerMoved = true
                        nativeCapturedWheel(0f, dy / 60f)
                    }
                } else {
                    val dx = event.x - tpLastX
                    val dy = event.y - tpLastY
                    tpLastX = event.x
                    tpLastY = event.y
                    if (dx != 0f || dy != 0f) {
                        nativeCapturedMotion(dx, dy)
                        if (dx * dx + dy * dy > 64f) tpMoved = true
                    }
                    if (!tpMoved && !tpDragging && now - tpDownTime >= 350L) {
                        // Long press, then move: hold the left button to drag.
                        nativeCapturedButton(0x110, true)
                        tpDragging = true
                    }
                }
            }
            MotionEvent.ACTION_POINTER_UP -> {
                // Keep scrolling with the remaining finger until the last lift.
            }
            MotionEvent.ACTION_UP -> {
                val held = now - tpDownTime
                when {
                    tpDragging -> nativeCapturedButton(0x110, false)
                    tpScrolling -> {
                        if (!tpTwoFingerMoved && now - tpTwoFingerDownTime < 320L) {
                            // Two-finger tap = right click at the cursor.
                            nativeCapturedButton(0x111, true)
                            nativeCapturedButton(0x111, false)
                        }
                    }
                    !tpMoved && held >= 500L -> {
                        nativeCapturedButton(0x111, true)
                        nativeCapturedButton(0x111, false)
                    }
                    !tpMoved -> {
                        nativeCapturedButton(0x110, true)
                        nativeCapturedButton(0x110, false)
                    }
                }
                tpDragging = false
                tpScrolling = false
            }
            MotionEvent.ACTION_CANCEL -> {
                if (tpDragging) nativeCapturedButton(0x110, false)
                tpDragging = false
                tpScrolling = false
            }
        }
        return true
    }

    private fun pointerCentroidY(event: MotionEvent): Float {
        var sum = 0f
        for (i in 0 until event.pointerCount) sum += event.getY(i)
        return sum / event.pointerCount.coerceAtLeast(1)
    }

    // Portal reference: captured mouse / trackpad input goes straight to the
    // Anland session. Normal finger input is delivered by GameActivity's
    // native SurfaceView itself.
    override fun dispatchGenericMotionEvent(event: MotionEvent): Boolean =
        dispatchCaptured(event) || super.dispatchGenericMotionEvent(event)

    override fun dispatchTrackballEvent(event: MotionEvent): Boolean =
        dispatchCaptured(event) || super.dispatchTrackballEvent(event)

    private fun dispatchCaptured(event: MotionEvent): Boolean {
        if (!window.decorView.hasPointerCapture()) return false
        val mouse = event.isFromSource(InputDevice.SOURCE_MOUSE_RELATIVE)
        if (!mouse && !event.isFromSource(InputDevice.SOURCE_TOUCHPAD)) return false
        when (event.actionMasked) {
            MotionEvent.ACTION_BUTTON_PRESS, MotionEvent.ACTION_BUTTON_RELEASE -> {
                val button = if (event.actionButton == MotionEvent.BUTTON_PRIMARY) 0x110
                    else if (event.actionButton == MotionEvent.BUTTON_SECONDARY) 0x111
                    else if (event.actionButton and 0x4 != 0) 0x112
                    else return false
                nativeCapturedButton(button, event.actionMasked == MotionEvent.ACTION_BUTTON_PRESS)
            }
            MotionEvent.ACTION_SCROLL -> nativeCapturedWheel(
                event.getAxisValue(MotionEvent.AXIS_HSCROLL),
                event.getAxisValue(MotionEvent.AXIS_VSCROLL)
            )
            MotionEvent.ACTION_MOVE, MotionEvent.ACTION_HOVER_MOVE ->
                if (mouse) {
                    var dx = event.x
                    var dy = event.y
                    for (i in 0 until event.historySize) {
                        dx += event.getHistoricalX(i)
                        dy += event.getHistoricalY(i)
                    }
                    if (dx != 0f || dy != 0f) nativeCapturedMotion(dx, dy)
                }
        }
        return true
    }

    override fun onSetUpWindow() {
        super.onSetUpWindow()
        runCatching { window.setFormat(PixelFormat.RGBA_8888) }
        runCatching {
            window.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_NOTHING)
        }
    }

    companion object {
        @Volatile var hosted: Boolean = false
        /** Remembered across dashboard round-trips without killing the session. */
        @Volatile var keyboardWasVisible: Boolean = false
        @Volatile var liveActivity: WinlandDesktopActivity? = null

        /** Restart only the guest session (not the app) on a distro switch. */
        @JvmStatic external fun nativeSwitchGuestSession()

        /**
         * Whether the tracked guest session is still alive. Callers must
         * only invoke this after [hosted] is true (the native library is
         * loaded by GameActivity at activity creation); the dashboard Run
         * path guards with runCatching regardless.
         */
        @JvmStatic external fun nativeIsGuestSessionRunning(): Boolean

        @JvmStatic
        fun switchGuestSession() {
            nativeSwitchGuestSession()
        }

        /** Change touch/trackpad/mouse without recreating the desktop session. */
        @JvmStatic
        fun applyInputMode(mode: Int) {
            liveActivity?.apply {
                window.decorView.post { setTrackpadMode(mode != 1) }
            }
        }

        @JvmStatic external fun nativeCapturedMotion(dx: Float, dy: Float)
        @JvmStatic external fun nativeCapturedButton(code: Int, pressed: Boolean)
        @JvmStatic external fun nativeCapturedWheel(horizontal: Float, vertical: Float)
        @JvmStatic external fun nativeAudioOutputChanged()
    }
}

/**
 * Exit mirror of the dashboard launch bubble, in two smooth phases over
 * the latest dashboard snapshot (captured at Run press, refreshed on
 * every dashboard resume so it matches the returning dashboard):
 *  1. the desktop shows through a transparent circle that shrinks into
 *     the pressed Run button over a black field;
 *  2. the black field itself becomes a disk centred on the button and
 *     shrinks into it, revealing the dashboard snapshot around it.
 * The distro logo fades in at the button point during phase 2. At the
 * end the real dashboard (identical to the snapshot) takes over with
 * no transition, so the collapse lands exactly on the Run button.
 */
@Composable
private fun ExitShrinkOverlay(
    cxPx: Float,
    cyPx: Float,
    distroId: String,
    snapshot: Bitmap?,
    snapOriginXPx: Float,
    snapOriginYPx: Float,
    onFinished: () -> Unit
) {
    val progress = remember { Animatable(0f) }
    var originX by remember { mutableStateOf(0f) }
    var originY by remember { mutableStateOf(0f) }
    var originReady by remember { mutableStateOf(false) }
    val density = LocalDensity.current
    val decorContext = LocalContext.current
    val winLoc = remember {
        IntArray(2).also { loc ->
            (decorContext as? android.app.Activity)?.window?.decorView?.getLocationOnScreen(loc)
        }
    }
    val isKali = distroId.contains("kali", ignoreCase = true)
    val brand = if (isKali) Color(0xFF8FB4D9) else Color(0xFFE95420)
    val logoRes = if (isKali) R.drawable.ic_distro_kali else R.drawable.ic_distro_ubuntu
    // Never animate against the (0,0) placeholder origin: the first
    // frames would draw the hole offset, then jump when layout lands.
    LaunchedEffect(originReady) {
        if (originReady) {
            progress.animateTo(1f, tween(950, easing = FastOutSlowInEasing))
            onFinished()
        }
    }
    val p = progress.value
    BoxWithConstraints(
        modifier = Modifier
            .fillMaxSize()
            .onGloballyPositioned {
                val pos = it.positionInWindow()
                originX = pos.x
                originY = pos.y
                if (!originReady) {
                    originReady = true
                    Log.i(
                        "WinlandDiag",
                        "exit overlay ready snapshot=${snapshot?.width}x${snapshot?.height} " +
                            "boxPx=${it.size.width}x${it.size.height} origin=$originX,$originY " +
                            "winLoc=${winLoc[0]},${winLoc[1]} center=${cxPx - originX - winLoc[0]},${cyPx - originY - winLoc[1]}"
                    )
                }
            }
    ) {
        // cx/cy and the snapshot origin are SCREEN px; convert into this
        // box's coordinates (box origin in window + window screen offset).
        val screenOx = originX + winLoc[0].toFloat()
        val screenOy = originY + winLoc[1].toFloat()
        val center = Offset(cxPx - screenOx, cyPx - screenOy)
        if (snapshot != null) {
            // Draw the backdrop at natural pixel size, offset so its
            // captured screen position lands on the same screen pixels
            // here (no stretch/crop shift); fade it in across the phase
            // switch so the desktop->snapshot swap is not a visible pop.
            val snapAlpha = ((p - 0.40f) / 0.18f).coerceIn(0f, 1f)
            val dxDp = with(density) { (snapOriginXPx - screenOx).toDp() }
            val dyDp = with(density) { (snapOriginYPx - screenOy).toDp() }
            Image(
                bitmap = snapshot.asImageBitmap(),
                contentDescription = null,
                modifier = Modifier
                    .offset(x = dxDp, y = dyDp)
                    .size(
                        with(density) { snapshot.width.toDp() },
                        with(density) { snapshot.height.toDp() }
                    )
                    .alpha(snapAlpha),
                contentScale = ContentScale.FillBounds
            )
        }
        val maxRadiusDp = (sqrt(maxWidth.value * maxWidth.value + maxHeight.value * maxHeight.value) / 2f * 1.1f).dp
        Canvas(modifier = Modifier.fillMaxSize()) {
            val maxR = with(density) { maxRadiusDp.toPx() }
            val endR = with(density) { 10.dp.toPx() }
            if (snapshot == null) {
                // No backdrop to reveal: shrink the desktop hole all
                // the way into the button, then hand over.
                drawRect(Color.Black)
                val holeR = maxR * (1f - p) + endR * p
                if (holeR > 1f) {
                    drawCircle(
                        color = Color.Transparent,
                        radius = holeR,
                        center = center,
                        blendMode = BlendMode.Clear
                    )
                }
            } else if (p < 0.5f) {
                drawRect(Color.Black)
                val holeR = maxR * (1f - (p / 0.5f).coerceIn(0f, 1f))
                if (holeR > 1f) {
                    drawCircle(
                        color = Color.Transparent,
                        radius = holeR,
                        center = center,
                        blendMode = BlendMode.Clear
                    )
                }
            } else {
                val q = ((p - 0.5f) / 0.5f).coerceIn(0f, 1f)
                val diskR = maxR * (1f - q) + with(density) { 10.dp.toPx() } * q
                drawCircle(Color.Black, diskR.coerceAtLeast(1f), center)
            }
        }
        if (p > 0.5f) {
            val q = ((p - 0.5f) / 0.5f).coerceIn(0f, 1f)
            val diskRadiusDp = maxRadiusDp * (1f - q) + 10.dp * q
            val logoDp = minOf(44.dp, diskRadiusDp * 0.85f)
            val logoPx = with(density) { logoDp.toPx() }
            Box(
                Modifier
                    .offset {
                        IntOffset(
                            (center.x - logoPx / 2f).toInt(),
                            (center.y - logoPx / 2f).toInt()
                        )
                    }
                    .size(logoDp)
                    .alpha(q),
                contentAlignment = Alignment.Center
            ) {
                Icon(
                    painter = painterResource(logoRes),
                    contentDescription = null,
                    tint = brand,
                    modifier = Modifier.size(logoDp * 0.62f)
                )
            }
        }
    }
}

/**
 * Enter mirror of [ExitShrinkOverlay]: opens as a circle expanding from
 * the pressed Run button. The dashboard launch bubble ends on a full
 * black field; this overlay starts on the same black field with a
 * transparent hole at the button point that grows until the whole
 * desktop surface is revealed, so the hand-off is one continuous
 * circular opening instead of a rectangular window pop. The distro
 * logo sits at the same centre and fades out as the hole opens.
 */
@Composable
private fun EnterRevealOverlay(
    cxPx: Float,
    cyPx: Float,
    distroId: String,
    onFinished: () -> Unit
) {
    val progress = remember { Animatable(0f) }
    var originX by remember { mutableStateOf(0f) }
    var originY by remember { mutableStateOf(0f) }
    var originReady by remember { mutableStateOf(false) }
    val density = LocalDensity.current
    val decorContext = LocalContext.current
    val winLoc = remember {
        IntArray(2).also { loc ->
            (decorContext as? android.app.Activity)?.window?.decorView?.getLocationOnScreen(loc)
        }
    }
    val isKali = distroId.contains("kali", ignoreCase = true)
    val brand = if (isKali) Color(0xFF8FB4D9) else Color(0xFFE95420)
    val logoRes = if (isKali) R.drawable.ic_distro_kali else R.drawable.ic_distro_ubuntu
    LaunchedEffect(originReady) {
        if (originReady) {
            progress.animateTo(1f, tween(650, easing = FastOutSlowInEasing))
            onFinished()
        }
    }
    val p = progress.value
    BoxWithConstraints(
        modifier = Modifier
            .fillMaxSize()
            .onGloballyPositioned {
                val pos = it.positionInWindow()
                originX = pos.x
                originY = pos.y
                if (!originReady) {
                    originReady = true
                    Log.i(
                        "WinlandDiag",
                        "enter reveal ready boxPx=${it.size.width}x${it.size.height} " +
                            "origin=$originX,$originY winLoc=${winLoc[0]},${winLoc[1]} " +
                            "center=${cxPx - originX - winLoc[0]},${cyPx - originY - winLoc[1]}"
                    )
                }
            }
    ) {
        val screenOx = originX + winLoc[0].toFloat()
        val screenOy = originY + winLoc[1].toFloat()
        val center = Offset(cxPx - screenOx, cyPx - screenOy)
        val maxRadiusDp = (sqrt(maxWidth.value * maxWidth.value + maxHeight.value * maxHeight.value) / 2f * 1.1f).dp
        Canvas(modifier = Modifier.fillMaxSize()) {
            val maxR = with(density) { maxRadiusDp.toPx() }
            drawRect(Color.Black)
            val holeR = maxR * p
            if (holeR > 1f) {
                drawCircle(
                    color = Color.Transparent,
                    radius = holeR,
                    center = center,
                    blendMode = BlendMode.Clear
                )
            }
        }
        if (p < 0.85f) {
            val logoDp = 44.dp
            val logoPx = with(density) { logoDp.toPx() }
            Box(
                Modifier
                    .offset {
                        IntOffset(
                            (center.x - logoPx / 2f).toInt(),
                            (center.y - logoPx / 2f).toInt()
                        )
                    }
                    .size(logoDp)
                    .alpha(1f - (p / 0.85f).coerceIn(0f, 1f)),
                contentAlignment = Alignment.Center
            ) {
                Icon(
                    painter = painterResource(logoRes),
                    contentDescription = null,
                    tint = brand,
                    modifier = Modifier.size(logoDp * 0.62f)
                )
            }
        }
    }
}
