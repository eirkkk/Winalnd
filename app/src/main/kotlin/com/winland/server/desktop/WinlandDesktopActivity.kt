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
import android.view.PointerIcon
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import com.google.androidgamesdk.GameActivity
import androidx.compose.ui.platform.ComposeView
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.positionInWindow
import com.winland.server.ui.DashboardTransitionHolder
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.wrapContentSize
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
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathFillType
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Outline
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.LayoutDirection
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
        // Same reason for the sensor/GPS bridges: their host trees must
        // exist before the engine bind-mounts them into the guest session.
        WinlandSensorBridge.start(this)
        WinlandGpsBridge.start(this)
        if (!WinlandGpsBridge.hasPermission(this)) {
            requestPermissions(
                arrayOf(
                    android.Manifest.permission.ACCESS_FINE_LOCATION,
                    android.Manifest.permission.ACCESS_COARSE_LOCATION,
                ),
                GPS_PERMISSION_REQUEST,
            )
        }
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
        externalTouchpadActive = mode == 4
        if (externalTouchpadActive) applyExternalTouchpadCapture()
        exitCxPx = intent?.getFloatExtra("bubble_cx", -1f) ?: -1f
        exitCyPx = intent?.getFloatExtra("bubble_cy", -1f) ?: -1f
        exitDistroId = intent?.getStringExtra("distro_id") ?: "ubuntu"
        // Fresh launch from the dashboard bubble: start on the same
        // full black field and fade the whole surface out smoothly,
        // revealing the stationary desktop (no second bubble/hole).
        if (exitCxPx >= 0f && exitCyPx >= 0f) {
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
        window.decorView.post {
            installInActivityOverlay()
            installExitOverlay()
            installHierarchyGuard(window.decorView)
        }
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
        if (requestCode == GPS_PERMISSION_REQUEST &&
            grantResults.any { it == android.content.pm.PackageManager.PERMISSION_GRANTED }
        ) {
            WinlandGpsBridge.start(this)
        }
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
        // smooth black fade into the stationary desktop.
        if (intent.hasExtra("bubble_cx")) {
            enterRevealActive.value = true
            Log.i("WinlandDiag", "onNewIntent enter fade armed")
        }
    }

    override fun onResume() {
        super.onResume()
        // Restore the desktop surface hidden by goToDashboard().
        showSurface()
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
        // Detach the surface now, but keep the exit overlay (full
        // dashboard snapshot) visible through the hand-off gap: it
        // is hidden in onStop, after MainActivity's window covers
        // this one, so no black frame shows between them.
        hideSurfaceForDashboard(hideExitOverlay = false)
        super.onPause()
    }

    override fun onStop() {
        // The dashboard window now covers this activity (or it is
        // fully backgrounded): hand-off is done, hide the exit
        // overlay so it cannot linger into a later resume.
        // showSurface() in onResume re-shows it (empty) on return.
        exitOverlayView?.visibility = android.view.View.GONE
        Log.i("WinlandDiag", "exit overlay hidden at onStop")
        super.onStop()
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
    private var exitBtnWPx = 0f
    private var exitBtnHPx = 0f
    private var exitDistroId = "ubuntu"
    private var overlayView: android.view.View? = null
    private var pointerX = 540f
    private var pointerY = 1200f
    private var ctrlActive by mutableStateOf(false)
    private var altActive by mutableStateOf(false)
    private var shiftActive by mutableStateOf(false)
    private var trackpadActive by mutableStateOf(false)
    // Input mode 4 (ExternalTouchpad): a physical Bluetooth touchpad/mouse.
    // Android pointer capture is held for the whole mode so the system
    // arrow stays hidden and the device delivers raw relative motion;
    // only KWin's own cursor is visible and moves.
    private var externalTouchpadActive = false
    private var tpAbsLastX = 0f
    private var tpAbsLastY = 0f
    private var tpAbsValid = false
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

    private fun setInputMode(mode: Int) {
        val enabled = mode != 1
        trackpadActive = enabled
        externalTouchpadActive = mode == 4
        applyExternalTouchpadCapture()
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

    /**
     * Hold Android pointer capture while the external-touchpad mode is
     * active: the system arrow is hidden (TYPE_NULL icon) and the BT
     * device streams raw relative deltas, so KWin applies its own
     * acceleration exactly once — no edge clamping, no double-stepping.
     * Capture must be re-requested on window focus gain (Android drops
     * it when the window loses focus).
     */
    private fun applyExternalTouchpadCapture() {
        window.decorView.post {
            val view = window.decorView
            if (externalTouchpadActive) {
                // The hovered view is GameActivity's surface, a decorView
                // child: hide the system arrow on the whole tree so only
                // KWin's cursor shows.
                setPointerIconRecursive(view, PointerIcon.getSystemIcon(this, PointerIcon.TYPE_NULL))
                if (!view.hasPointerCapture()) {
                    runCatching { view.requestPointerCapture() }
                }
                Log.i("WinlandDesktopActivity", "external touchpad capture=${view.hasPointerCapture()}")
            } else if (!view.hasPointerCapture()) {
                setPointerIconRecursive(view, null)
            }
        }
    }

    private fun setPointerIconRecursive(view: android.view.View, icon: PointerIcon?) {
        view.pointerIcon = icon
        if (view is android.view.ViewGroup) {
            for (i in 0 until view.childCount) setPointerIconRecursive(view.getChildAt(i), icon)
        }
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
        DashboardTransitionHolder.buttonCenter(exitDistroId)?.let { (cx, cy) ->
            exitCxPx = cx
            exitCyPx = cy
            source = "live-holder"
        }
        DashboardTransitionHolder.buttonSize(exitDistroId)?.let { (w, h) ->
            exitBtnWPx = w
            exitBtnHPx = h
        }
        if (exitCxPx < 0f || exitCyPx < 0f) {
            val dm = resources.displayMetrics
            exitCxPx = dm.widthPixels / 2f
            exitCyPx = dm.heightPixels * 0.85f
            source = "fallback"
        }
        Log.i("WinlandDiag", "exit shrink start cx=$exitCxPx cy=$exitCyPx btn=${exitBtnWPx}x$exitBtnHPx source=$source distro=$exitDistroId")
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
                            btnWPx = exitBtnWPx,
                            btnHPx = exitBtnHPx,
                            distroId = exitDistroId,
                            snapshot = DashboardTransitionHolder.bitmap,
                            snapOriginXPx = DashboardTransitionHolder.bitmapOriginX,
                            snapOriginYPx = DashboardTransitionHolder.bitmapOriginY,
                            onFinished = { goToDashboard() }
                        )
                    }
                    // Entry fade is the window crossfade from MainActivity
                    // (winland_window_fade_in over the held black bubble);
                    // no overlay here, so nothing can pop in late.
                }
            }
        }
        // Content-frame placement (as before): the overlay must sit in
        // the same hierarchy as the desktop SurfaceView for the holes
        // punched with BlendMode.Clear to reveal it; parenting to the
        // decor view broke the reveal (hole rendered black).
        val params = android.widget.FrameLayout.LayoutParams(
            android.view.ViewGroup.LayoutParams.MATCH_PARENT,
            android.view.ViewGroup.LayoutParams.MATCH_PARENT
        )
        addContentView(overlay, params)
        overlay.bringToFront()
        exitOverlayView = overlay
    }

    private class DetachedSurface(
        val view: android.view.SurfaceView,
        val parent: android.view.ViewGroup,
        val index: Int,
        val params: android.view.ViewGroup.LayoutParams
    )

    private val detachedSurfaces = mutableListOf<DetachedSurface>()
    private val holderGuardedViews = mutableSetOf<android.view.SurfaceView>()
    private val hierarchyGuardedGroups = mutableSetOf<android.view.ViewGroup>()

    private fun collectAttachedSurfaceViews(root: android.view.View): List<android.view.SurfaceView> {
        val out = mutableListOf<android.view.SurfaceView>()
        fun walk(v: android.view.View) {
            if (v is android.view.SurfaceView && v.parent != null) out.add(v)
            if (v is android.view.ViewGroup) {
                for (i in 0 until v.childCount) walk(v.getChildAt(i))
            }
        }
        walk(root)
        return out
    }

    private fun shortStackTrace(): String {
        val full = Throwable().stackTraceToString()
        return full.lineSequence()
            .filter {
                it.contains("winland") || it.contains("gamesdk") ||
                    it.contains("GameActivity") || it.contains("SurfaceView")
            }
            .take(14)
            .joinToString("\n")
            .ifBlank { full.lineSequence().take(14).joinToString("\n") }
    }

    private fun attachHolderGuard(sv: android.view.SurfaceView) {
        if (!holderGuardedViews.add(sv)) return
        val cb = object : android.view.SurfaceHolder.Callback {
            override fun surfaceCreated(holder: android.view.SurfaceHolder) {
                if (surfaceHiddenForDashboard) {
                    Log.i(
                        "WinlandDiag",
                        "surface recreated while hidden view=${sv.javaClass.name} trace:\n${shortStackTrace()}"
                    )
                    sv.post {
                        if (surfaceHiddenForDashboard) detachSurface(sv, "holder-recreated")
                    }
                }
            }
            override fun surfaceChanged(
                holder: android.view.SurfaceHolder, format: Int, width: Int, height: Int
            ) {
            }
            override fun surfaceDestroyed(holder: android.view.SurfaceHolder) {}
        }
        sv.holder.addCallback(cb)
    }

    private fun detachSurface(sv: android.view.SurfaceView, reason: String) {
        val parent = sv.parent as? android.view.ViewGroup ?: return
        if (detachedSurfaces.any { it.view === sv }) return
        val index = parent.indexOfChild(sv)
        val params = sv.layoutParams
        Log.i(
            "WinlandDiag",
            "surface detached reason=$reason view=${sv.javaClass.name} " +
                "parent=${parent.javaClass.simpleName} idx=$index bounds=${sv.width}x${sv.height}"
        )
        detachedSurfaces.add(DetachedSurface(sv, parent, index, params))
        parent.removeView(sv)
    }

    // Hierarchy guard: detach any SurfaceView added while hidden, at
    // the moment of addition (GameActivity may re-add/recreate its
    // surface minutes after an exit while this activity sits behind
    // the dashboard). The stack trace captures WHO re-adds it; the
    // actual removal is posted, never done inside the hierarchy
    // dispatch. Verified beforehand: no OnHierarchyChangeListener
    // exists in this codebase or in games-activity-4.4.0 classes.
    private val hierarchyListener = object : android.view.ViewGroup.OnHierarchyChangeListener {
        override fun onChildViewAdded(parent: android.view.View, child: android.view.View) {
            installHierarchyGuard(child)
            if (!surfaceHiddenForDashboard) return
            val candidates = collectAttachedSurfaceViews(child)
            if (candidates.isEmpty()) return
            val trace = shortStackTrace()
            Log.i(
                "WinlandDiag",
                "surface re-added while hidden views=${candidates.map { it.javaClass.name }} trace:\n$trace"
            )
            parent.post {
                if (!surfaceHiddenForDashboard) return@post
                candidates.forEach { sv ->
                    attachHolderGuard(sv)
                    detachSurface(sv, "hierarchy-add")
                }
            }
        }

        override fun onChildViewRemoved(parent: android.view.View, child: android.view.View) {}
    }

    private fun installHierarchyGuard(root: android.view.View) {
        fun guard(v: android.view.View) {
            if (v is android.view.ViewGroup) {
                // Never replace a ComposeView's own hierarchy listener.
                if (!v.javaClass.name.contains("ComposeView") && hierarchyGuardedGroups.add(v)) {
                    v.setOnHierarchyChangeListener(hierarchyListener)
                }
                for (i in 0 until v.childCount) guard(v.getChildAt(i))
            }
        }
        guard(root)
    }

    /**
     * Detach EVERY desktop SurfaceView currently in the hierarchy
     * (and hide the overlay layers) while the dashboard is in front.
     * No cached/first-found view is trusted: GameActivity can
     * recreate or replace its surface minutes after an exit, and a
     * detached view cannot present anything however it is reshown.
     */
    fun hideSurfaceForDashboard(hideExitOverlay: Boolean = true) {
        surfaceHiddenForDashboard = true
        collectAttachedSurfaceViews(window.decorView).forEach { sv ->
            attachHolderGuard(sv)
            detachSurface(sv, "pass-hide")
        }
        overlayView?.visibility = android.view.View.GONE
        if (hideExitOverlay) {
            exitOverlayView?.visibility = android.view.View.GONE
        }
    }

    private fun showSurface() {
        // Clear the hidden flag FIRST: the hierarchy guard must not
        // intercept our own re-attach as a surface added while hidden.
        surfaceHiddenForDashboard = false
        val pending = detachedSurfaces.toList()
        detachedSurfaces.clear()
        for (d in pending) {
            val sv = d.view
            if (sv.parent == null) {
                val idx = d.index.coerceAtLeast(0).coerceAtMost(d.parent.childCount)
                d.parent.addView(sv, idx, d.params)
                Log.i("WinlandDiag", "surface reattached view=${sv.javaClass.name}")
            }
            sv.visibility = android.view.View.VISIBLE
        }
        overlayView?.visibility = android.view.View.VISIBLE
        exitOverlayView?.visibility = android.view.View.VISIBLE
    }

    /** Go back to the dashboard without ending the guest session. */
    private fun goToDashboard() {
        // Hide the desktop surface while the dashboard is in front:
        // this activity stays alive behind it (finishing would kill
        // the process), and its presenting panel otherwise shows
        // through the dashboard window's transparent nav-bar zone.
        // Detach only: keep the exit overlay up until onStop (after
        // MainActivity covers this window) - hiding it here left
        // this window black until MainActivity's first frame.
        hideSurfaceForDashboard(hideExitOverlay = false)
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

    fun setPointerCaptureWanted(wanted: Boolean) {
        // Guest pointer lock (Portal core) and the external-touchpad mode
        // share the capture: either one keeps it held and the Android
        // arrow hidden; releasing one must not drop the other's lock.
        runOnUiThread {
            val view = window.decorView
            val effective = wanted || externalTouchpadActive
            if (effective) {
                setPointerIconRecursive(view, PointerIcon.getSystemIcon(this, PointerIcon.TYPE_NULL))
                if (!view.hasPointerCapture()) {
                    runCatching { view.requestPointerCapture() }
                }
            } else {
                if (!externalTouchpadActive) setPointerIconRecursive(view, null)
                if (view.hasPointerCapture()) view.releasePointerCapture()
            }
        }
    }

    override fun onDestroy() {
        WinlandBatteryBridge.stop(this)
        WinlandSensorBridge.stop(this)
        WinlandGpsBridge.stop(this)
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
            if (externalTouchpadActive) applyExternalTouchpadCapture()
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
        val touchpad = event.isFromSource(InputDevice.SOURCE_TOUCHPAD)
        if (!mouse && !touchpad) return false
        when (event.actionMasked) {
            MotionEvent.ACTION_BUTTON_PRESS, MotionEvent.ACTION_BUTTON_RELEASE -> {
                val button = if (event.actionButton == MotionEvent.BUTTON_PRIMARY) 0x110
                    else if (event.actionButton == MotionEvent.BUTTON_SECONDARY) 0x111
                    else if (event.actionButton and 0x4 != 0) 0x112
                    else return false
                // Press and release travel separately, exactly as the
                // device sends them: KWin opens its context menu on the
                // press and keeps it for the release.
                nativeCapturedButton(button, event.actionMasked == MotionEvent.ACTION_BUTTON_PRESS)
            }
            MotionEvent.ACTION_SCROLL -> nativeCapturedWheel(
                event.getAxisValue(MotionEvent.AXIS_HSCROLL),
                event.getAxisValue(MotionEvent.AXIS_VSCROLL)
            )
            MotionEvent.ACTION_MOVE, MotionEvent.ACTION_HOVER_MOVE -> {
                // Raw relative deltas first (latest sample plus every
                // batched history sample). These are unaccelerated device
                // counts: KWin accelerates them once, so the cursor
                // follows the finger steadily with no Android edge clamp
                // making it stick and jump.
                var dx = event.getAxisValue(MotionEvent.AXIS_RELATIVE_X)
                var dy = event.getAxisValue(MotionEvent.AXIS_RELATIVE_Y)
                for (i in 0 until event.historySize) {
                    dx += event.getHistoricalAxisValue(MotionEvent.AXIS_RELATIVE_X, 0, i)
                    dy += event.getHistoricalAxisValue(MotionEvent.AXIS_RELATIVE_Y, 0, i)
                }
                if (dx == 0f && dy == 0f) {
                    if (mouse) {
                        // Relative-mouse fallback: event.x/y are the deltas.
                        dx = event.x
                        dy = event.y
                        for (i in 0 until event.historySize) {
                            dx += event.getHistoricalX(i)
                            dy += event.getHistoricalY(i)
                        }
                    } else if (tpAbsValid) {
                        // Absolute-touchpad fallback: delta since the
                        // previous sample, re-anchoring on any implausible
                        // jump instead of teleporting the guest cursor.
                        val adx = event.x - tpAbsLastX
                        val ady = event.y - tpAbsLastY
                        if (kotlin.math.abs(adx) <= 500f && kotlin.math.abs(ady) <= 500f) {
                            dx = adx
                            dy = ady
                        }
                    }
                }
                if (touchpad) {
                    tpAbsLastX = event.x
                    tpAbsLastY = event.y
                    tpAbsValid = true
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
        private const val GPS_PERMISSION_REQUEST = 4716
        @Volatile var hosted: Boolean = false
        /** Remembered across dashboard round-trips without killing the session. */
        @Volatile var keyboardWasVisible: Boolean = false
        @Volatile var liveActivity: WinlandDesktopActivity? = null

        /** True while the dashboard is in front: recreated desktop
         *  surfaces must stay hidden (see hideSurfaceForDashboard). */
        @Volatile var surfaceHiddenForDashboard: Boolean = false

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
                window.decorView.post { setInputMode(mode) }
            }
        }

        @JvmStatic external fun nativeCapturedMotion(dx: Float, dy: Float)
        @JvmStatic external fun nativeCapturedButton(code: Int, pressed: Boolean)
        @JvmStatic external fun nativeCapturedWheel(horizontal: Float, vertical: Float)
        @JvmStatic external fun nativeAudioOutputChanged()
    }
}

/**
 * Exit: the desktop ITSELF is the bubble — no layers over it. The
 * dashboard backdrop (snapshot, pixel-aligned) is clipped to
 * everything OUTSIDE a hole that shrinks continuously from
 * full-screen into the pressed Run button (circle morphing into the
 * button pill, then closing to a point inside it), so the desktop
 * surface behind this overlay window shows through the hole while
 * the dashboard is already visible around it. No logo, no graphics:
 * one shrinking desktop circle into the button, then the real
 * dashboard (identical layout) takes over with no pop.
 * Centres/sizes are SCREEN px, converted into this box's coordinates.
 */
@Composable
private fun ExitShrinkOverlay(
    cxPx: Float,
    cyPx: Float,
    btnWPx: Float,
    btnHPx: Float,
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
                        "exit overlay ready boxPx=${it.size.width}x${it.size.height} " +
                            "origin=$originX,$originY winLoc=${winLoc[0]},${winLoc[1]} " +
                            "center=${cxPx - originX - winLoc[0]},${cyPx - originY - winLoc[1]} btn=${btnWPx}x$btnHPx"
                    )
                }
            }
    ) {
        // cx/cy and the snapshot origin are SCREEN px; convert into this
        // box's coordinates (box origin in window + window screen offset).
        val screenOx = originX + winLoc[0].toFloat()
        val screenOy = originY + winLoc[1].toFloat()
        val center = Offset(cxPx - screenOx, cyPx - screenOy)
        val maxRadiusDp = (sqrt(maxWidth.value * maxWidth.value + maxHeight.value * maxHeight.value) / 2f * 1.1f).dp
        // Hole geometry (px): circle shrinking from full-screen, morphing
        // to the button pill, then closing to a point inside the button.
        val maxR = with(density) { maxRadiusDp.toPx() }
        val btnW = btnWPx.takeIf { it > 0f } ?: with(density) { 300.dp.toPx() }
        val btnH = btnHPx.takeIf { it > 0f } ?: with(density) { 130.dp.toPx() }
        val r = maxR * (1f - p) + btnH / 2f * p
        val mRaw = ((p - 0.7f) / 0.3f).coerceIn(0f, 1f)
        val m = mRaw * mRaw * (3f - 2f * mRaw)
        var halfW = r + (btnW / 2f - r) * m
        var halfH = r + (btnH / 2f - r) * m
        var corner = r + (btnH / 2f - r) * m
        if (p > 0.85f) {
            val sRaw = ((p - 0.85f) / 0.15f).coerceIn(0f, 1f)
            val s = 1f - sRaw * sRaw * (3f - 2f * sRaw)
            halfW *= s
            halfH *= s
            corner *= s
        }
        if (snapshot != null) {
            // Dashboard backdrop at natural pixel size, clipped to
            // everything outside the hole: the desktop surface behind
            // this overlay window shows through the hole itself, so the
            // desktop is the bubble over the dashboard — no black layer,
            // no logo, no graphics in the exit bubble.
            val dxPx = snapOriginXPx - screenOx
            val dyPx = snapOriginYPx - screenOy
            // Dashboard background behind the snapshot, full overlay
            // height, same hole clip: the snapshot's bottom rows are
            // transparent (it ends above the window bottom), which
            // let the desktop surface show through there for the
            // whole shrink. Outside the hole only this colour shows;
            // through the hole the desktop still shows. The colour is
            // sampled from the snapshot itself (left edge, mid height:
            // bare background in both themes) so a light-theme
            // dashboard matches too. Clip-space note: the Box clip
            // centre is in box coords (center); the Image clip centre
            // below is in image coords (center - offset), i.e. the
            // same physical hole after accounting for dxPx/dyPx.
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .clip(HoleShape(center.x, center.y, halfW, halfH, corner))
                    .background(Color(snapshot.getPixel(2, snapshot.height / 2)))
            )
            Image(
                bitmap = snapshot.asImageBitmap(),
                contentDescription = null,
                modifier = Modifier
                    // Unbounded wrap first: the snapshot (2400px tall)
                    // exceeds the overlay box (2277px). Plain size()
                    // is coerced to 2277 and FillBounds squeezes it;
                    // requiredSize instead centres the overflow by
                    // half the excess (~62px), shifting the backdrop
                    // vs the real dashboard. wrapContentSize with
                    // unbounded=true lifts the constraint before
                    // size(), so the image keeps its natural size
                    // pinned at the offset origin - pixel-aligned
                    // with the capture, no squeeze, no centring.
                    // Clip centre stays in image coords
                    // (center - offset), the same physical hole as
                    // the Box clip above (center in box coords).
                    .wrapContentSize(Alignment.TopStart, unbounded = true)
                    .offset(x = with(density) { dxPx.toDp() }, y = with(density) { dyPx.toDp() })
                    .size(
                        with(density) { snapshot.width.toDp() },
                        with(density) { snapshot.height.toDp() }
                    )
                    .clip(HoleShape(center.x - dxPx, center.y - dyPx, halfW, halfH, corner)),
                contentScale = ContentScale.FillBounds
            )
        }
    }
}

/**
 * Clip shape covering everything EXCEPT a centred rounded-rect hole
 * (even-odd fill). Applied to the dashboard backdrop in the exit
 * shrink so the desktop surface behind the overlay window shows
 * through the hole itself — the desktop is the bubble, with no
 * black layer over it. Coordinates are in the clipped layout's px.
 */
private class HoleShape(
    private val holeCx: Float,
    private val holeCy: Float,
    private val halfW: Float,
    private val halfH: Float,
    private val corner: Float
) : Shape {
    override fun createOutline(
        size: Size,
        layoutDirection: LayoutDirection,
        density: Density
    ): Outline {
        val path = Path().apply {
            fillType = PathFillType.EvenOdd
            addRect(Rect(Offset(0f, 0f), size))
            addRoundRect(
                RoundRect(
                    Rect(
                        Offset(holeCx - halfW, holeCy - halfH),
                        Size(halfW * 2f, halfH * 2f)
                    ),
                    corner, corner
                )
            )
        }
        return Outline.Generic(path)
    }
}

