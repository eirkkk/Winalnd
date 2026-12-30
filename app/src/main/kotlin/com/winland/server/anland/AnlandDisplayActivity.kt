package com.winland.server.anland

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.SharedPreferences
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.text.InputType
import android.util.Log
import android.view.HapticFeedbackConstants
import android.view.KeyCharacterMap
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.View
import android.view.WindowManager
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputMethodManager
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.background
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.PressInteraction
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Keyboard
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SmallFloatingActionButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.lifecycle.lifecycleScope
import com.winland.server.engine.ChrootInstaller
import com.winland.server.engine.SessionStager
import com.winland.server.utils.getUnifiedRootfsDir
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import com.winland.server.AnlandNative
import com.winland.server.ui.theme.WinlandServerTheme
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/**
 * Display consumer for the Anland transport, with on-screen keyboard / arrow /
 * modifier controls restored on top of the SurfaceView.
 *
 * The SurfaceView is a text editor: the system IME attaches to it and every
 * committed character, preedit change and editing key is forwarded to the
 * guest compositor through `nativeSendTextInput` / `nativeSendKey`.
 */
class AnlandDisplayActivity : ComponentActivity(), SurfaceHolder.Callback {

    companion object {
        private const val TAG = "AnlandDisplay"
        const val EXTRA_SOCKET = "anland_socket"
        const val EXTRA_RESOLUTION = "anland_resolution"

        // Linux evdev key codes (linux/input-event-codes.h).
        private const val EVDEV_ESC = 1
        private const val EVDEV_BACKSPACE = 14
        private const val EVDEV_TAB = 15
        private const val EVDEV_ENTER = 28
        private const val EVDEV_LEFTSHIFT = 42
        private const val EVDEV_CTRL_LEFT = 29
        private const val EVDEV_ALT_LEFT = 56
        private const val EVDEV_DELETE = 111
        private const val MIRROR_CAP = 4096

        // Input modes, shared with the dashboard through "input_mode_mask".
        private const val MODE_TOUCH = 1
        private const val MODE_TRACKPAD = 2
        private const val MODE_EXTERNAL_TOUCHPAD = 4

        /** Touch slots the guest compositor keeps for wl_touch (Android's own
         *  pointer limit); ids are recycled inside this range. */
        private const val MAX_TOUCH_POINTERS = 10

        private const val BTN_LEFT = 0x110
        private const val BTN_RIGHT = 0x111
        private const val POINTER_TAP_TIMEOUT_MS = 300L
        private const val POINTER_TAP_SLOP_PX = 12f
        private const val POINTER_LONG_PRESS_MS = 400L
        private const val TAP_DRAG_WINDOW_MS = 300L
    }

    private lateinit var clipboard: ClipboardManager
    private var socketPath: String = ""
    private var logicalWidth = 0
    private var logicalHeight = 0
    private var scaleX = 1f
    private var scaleY = 1f

    // Android never reports more than ten pointers at once, and the guest
    // compositor keeps one wl_touch slot per id. Recycle ids from a fixed pool
    // instead of incrementing forever: a long session used to hand out ids far
    // past the slot count, and KWin then ignored the touch stream.
    private val pointerIds = HashMap<Int, Int>()
    private val freePointerIds = ArrayDeque<Int>().apply {
        for (id in 1..MAX_TOUCH_POINTERS) addLast(id)
    }

    private var ctrlActive by mutableStateOf(false)
    private var altActive by mutableStateOf(false)
    private var shiftActive by mutableStateOf(false)
    private var inputMode by mutableStateOf(MODE_TOUCH)

    private var displayView: InputSurfaceView? = null

    private lateinit var prefs: SharedPreferences

    private val mainHandler = Handler(Looper.getMainLooper())

    // Input events are written to a socket with a blocking send_all(). During
    // an X11 window grab KWin stops draining that socket; writing on the main
    // thread then froze UI for 5s (ANR: "Waited 5000ms for MotionEvent").
    // A single dedicated thread keeps FIFO order AND keeps the UI responsive.
    private val inputThread = android.os.HandlerThread("anland-input").apply { start() }
    private val inputHandler = Handler(inputThread.looper)
    private fun postInput(block: () -> Unit) { inputHandler.post(block) }

    // Relative-pointer gesture state (mouse / trackpad modes).
    private var pointerX = 0f
    private var pointerY = 0f
    private var pointerKnown = false
    private var gestureDownX = 0f
    private var gestureDownY = 0f
    private var gestureLastX = 0f
    private var gestureLastY = 0f
    private var gestureDownTime = 0L
    private var gestureMoved = false
    private var gestureDragging = false
    private var gestureMaxPointers = 1
    private var gestureScrollTravel = 0f
    private var lastTapUpTime = 0L

    private val longPressRunnable = Runnable { beginPointerDrag() }

    private val inputModeListener =
        SharedPreferences.OnSharedPreferenceChangeListener { _, key ->
            if (key == "input_mode_mask") {
                inputMode = prefs.getInt("input_mode_mask", MODE_TOUCH)
                resetPointerGesture()
            }
        }

    /**
     * Text already pushed to the guest. Cursor is assumed to sit at its tail;
     * used to turn IME preedit changes into backspace + new text deltas.
     */
    private val mirror = StringBuilder()
    private val composing = StringBuilder()

    private val virtualKcm: KeyCharacterMap by lazy {
        KeyCharacterMap.load(KeyCharacterMap.VIRTUAL_KEYBOARD)
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        WindowCompat.setDecorFitsSystemWindows(window, false)
        goImmersive()

        socketPath = intent.getStringExtra(EXTRA_SOCKET).orEmpty()
            .ifEmpty { CompositorMode.socketPath(this) }
        parseResolution(intent.getStringExtra(EXTRA_RESOLUTION))

        clipboard = getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
        prefs = getSharedPreferences("winland_prefs", Context.MODE_PRIVATE)
        // Input mode is chosen from the dashboard (Settings -> Input Mode).
        // Do not force a value here; mirror whatever the dashboard stored.
        // Default: direct touch, like Portal — a tablet's native path. The
        // trackpad mode stays available because a bare desktop still needs a
        // precise pointer.
        inputMode = prefs.getInt("input_mode_mask", MODE_TOUCH)
        prefs.registerOnSharedPreferenceChangeListener(inputModeListener)

        if (!AnlandNative.ensureLoaded()) {
            Log.e(TAG, "native library unavailable; finishing")
            finish()
            return
        }
        AnlandDaemon.ensureRunning(this, socketPath)
        AnlandNative.nativeConfigure(socketPath, false, "", "")
        if (logicalWidth > 0 && logicalHeight > 0) {
            AnlandNative.nativeSetCustomResolution(logicalWidth, logicalHeight)
        }
        AnlandNative.nativeSetMicEnabled(true)

        // The Anland activity is now the only path that requests a session,
        // so boot the guest from here (idempotent: startChroot keeps its own
        // boot-generation guard).
        val distroId = intent.getStringExtra("distro_id") ?: CompositorMode.activeDistro(this)
        lifecycleScope.launch(Dispatchers.IO) {
            // The engine's service stages these on startup, but this activity
            // is the only entry point that requests a session in this build,
            // so stage before ProotScriptBuilder binds filesDir/guest-libs.
            val rootfs = java.io.File(getUnifiedRootfsDir(distroId))
            SessionStager.stageSessionFiles(this@AnlandDisplayActivity, rootfs)
            SessionStager.ensureGuestLibs(this@AnlandDisplayActivity, rootfs)
            val res = ChrootInstaller.startChroot(
                this@AnlandDisplayActivity,
                distroId,
                resources.displayMetrics.density
            )
            if (res.isFailure) {
                Log.e(TAG, "guest session start failed: ${res.exceptionOrNull()?.message}")
            } else {
                Log.i(TAG, "guest session requested ($distroId)")
            }
        }

        setContent {
            WinlandServerTheme {
                // The bar is positioned from the live IME inset, so it rises
                // with the keyboard, follows it while it animates, and hides
                // exactly when the IME is dismissed (back gesture included).
                val imeVisible = WindowInsets.ime.getBottom(LocalDensity.current) > 0

                Box(modifier = Modifier.fillMaxSize().background(Color.Black)) {
                    AndroidView(
                        factory = { ctx ->
                            InputSurfaceView(ctx).also { displayView = it }
                        },
                        modifier = Modifier.fillMaxSize()
                    )
                    // Control bar (arrows + modifiers + ESC/TAB/ENTER). It is
                    // padded by the IME inset so it floats above the keyboard
                    // instead of being covered by it.
                    if (imeVisible) {
                        ControlBar(
                            ctrlActive = ctrlActive,
                            altActive = altActive,
                            shiftActive = shiftActive,
                            onModifierToggle = { key, active ->
                                when (key) {
                                    "SHIFT" -> shiftActive = active
                                    "CTRL" -> ctrlActive = active
                                    "ALT" -> altActive = active
                                }
                            },
                            onKey = { evdev -> tapKeyWithModifiers(evdev) },
                            onToggleKeyboard = { toggleIme() },
                            modifier = Modifier
                                .align(Alignment.BottomStart)
                                .imePadding()
                        )
                    }
                    // Only when the IME is hidden: a floating keyboard opener.
                    // While the keyboard is up the ControlBar above it already
                    // carries the keyboard button, so this one is not shown and
                    // can never sit "stuck" on top of the bar.
                    if (!imeVisible) {
                        SmallFloatingActionButton(
                            onClick = { toggleIme() },
                            modifier = Modifier
                                .align(Alignment.BottomEnd)
                                .padding(16.dp),
                            containerColor = MaterialTheme.colorScheme.primary.copy(alpha = 0.6f)
                        ) {
                            Icon(
                                Icons.Default.Keyboard,
                                contentDescription = "Toggle Keyboard",
                                tint = Color.White
                            )
                        }
                    }
                }
            }
        }
    }

    override fun onResume() {
        super.onResume()
        goImmersive()
    }

    private fun goImmersive() {
        // Let the desktop surface own the whole display, including the status
        // bar strip and the display cutout. The deprecated systemUiVisibility
        // flags no longer expand the window on this target, so use the modern
        // insets controller and an explicit cutout mode.
        WindowCompat.setDecorFitsSystemWindows(window, false)
        val controller = WindowCompat.getInsetsController(window, window.decorView)
        controller.hide(WindowInsetsCompat.Type.systemBars())
        controller.systemBarsBehavior =
            WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.R) {
            window.attributes = window.attributes.apply {
                layoutInDisplayCutoutMode =
                    WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS
            }
        } else if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.P) {
            window.attributes = window.attributes.apply {
                layoutInDisplayCutoutMode =
                    WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
            }
        }
    }

    private fun parseResolution(spec: String?) {
        if (spec.isNullOrBlank()) return
        val parts = spec.lowercase().split('x')
        if (parts.size == 2) {
            logicalWidth = parts[0].toIntOrNull() ?: 0
            logicalHeight = parts[1].toIntOrNull() ?: 0
        }
    }

    private fun handleTouch(e: MotionEvent): Boolean {
        if (inputMode == MODE_TOUCH) return handleTouchMode(e)
        return handlePointerMode(e)
    }

    private fun handleTouchMode(e: MotionEvent): Boolean {
        when (e.actionMasked) {
            MotionEvent.ACTION_DOWN, MotionEvent.ACTION_POINTER_DOWN -> {
                val idx = e.actionIndex
                val id = freePointerIds.removeFirstOrNull() ?: return true
                pointerIds[e.getPointerId(idx)] = id
                postInput { AnlandNative.nativeSendTouch(AnlandNative.ACTION_DOWN, e.getX(idx) * scaleX, e.getY(idx) * scaleY, id) }
                postInput { AnlandNative.nativeSendTouchFrame() }
            }
            MotionEvent.ACTION_MOVE -> {
                // Android batches several 120/240 Hz touch samples into one
                // MotionEvent. Sending only the newest point drops the rest,
                // which shows up as stutter while dragging X11 windows. Send
                // every historical sample, each in its own wl_touch frame.
                val hist = e.historySize
                for (h in 0 until hist) {
                    for (i in 0 until e.pointerCount) {
                        val id = pointerIds[e.getPointerId(i)] ?: continue
                        postInput {
                            AnlandNative.nativeSendTouch(
                                AnlandNative.ACTION_MOVE,
                                e.getHistoricalX(i, h) * scaleX,
                                e.getHistoricalY(i, h) * scaleY,
                                id
                            )
                        }
                    }
                    postInput { AnlandNative.nativeSendTouchFrame() }
                }
                for (i in 0 until e.pointerCount) {
                    val id = pointerIds[e.getPointerId(i)] ?: continue
                    postInput { AnlandNative.nativeSendTouch(AnlandNative.ACTION_MOVE, e.getX(i) * scaleX, e.getY(i) * scaleY, id) }
                }
                postInput { AnlandNative.nativeSendTouchFrame() }
            }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP -> {
                val idx = e.actionIndex
                val id = pointerIds.remove(e.getPointerId(idx))
                if (id != null) {
                    postInput { AnlandNative.nativeSendTouch(AnlandNative.ACTION_UP, e.getX(idx) * scaleX, e.getY(idx) * scaleY, id) }
                    postInput { AnlandNative.nativeSendTouchFrame() }
                    freePointerIds.addLast(id)
                }
            }
            MotionEvent.ACTION_CANCEL -> releaseAllTouches()
        }
        return true
    }

    // --- external-touchpad / trackpad modes -------------------------------

    private fun cycleInputMode() {
        // The bar button toggles the two pointer paths: direct touch (native on
        // a tablet) and the relative trackpad.
        inputMode = if (inputMode == MODE_TOUCH) MODE_TRACKPAD else MODE_TOUCH
        resetPointerGesture()
        releaseAllTouches()
        prefs.edit().putInt("input_mode_mask", inputMode).apply()
    }

    /** Lifts every finger the guest still believes is down. */
    private fun releaseAllTouches() {
        if (pointerIds.isEmpty()) return
        for ((_, id) in pointerIds) postInput { AnlandNative.nativeSendTouch(AnlandNative.ACTION_UP, 0f, 0f, id) }
        pointerIds.clear()
        freePointerIds.clear()
        for (id in 1..MAX_TOUCH_POINTERS) freePointerIds.addLast(id)
        postInput { AnlandNative.nativeSendTouchFrame() }
    }

    private fun resetPointerGesture() {
        mainHandler.removeCallbacks(longPressRunnable)
        if (gestureDragging) {
            gestureDragging = false
            postInput { AnlandNative.nativeSendMouseButton(BTN_LEFT, false) }
        }
        gestureMoved = false
        gestureMaxPointers = 1
        gestureScrollTravel = 0f
    }

    private fun ensurePointer(x: Float, y: Float) {
        if (pointerKnown) return
        pointerX = x * scaleX
        pointerY = y * scaleY
        pointerKnown = true
    }

    private fun clampPointer() {
        val maxX = if (logicalWidth > 0) logicalWidth.toFloat()
        else (displayView?.width ?: 0).toFloat()
        val maxY = if (logicalHeight > 0) logicalHeight.toFloat()
        else (displayView?.height ?: 0).toFloat()
        if (maxX > 0f) pointerX = pointerX.coerceIn(0f, maxX)
        if (maxY > 0f) pointerY = pointerY.coerceIn(0f, maxY)
    }

    /** One pointer-motion sample: update the accumulated cursor and send delta. */
    private fun sendMoveSample(x: Float, y: Float) {
        val dx = x - gestureLastX
        val dy = y - gestureLastY
        gestureLastX = x
        gestureLastY = y
        sendPointerDelta(dx, dy)
    }

    /** Mirror input into Portal's engine (stage 4 of the migration) without
     *  ever breaking the Anland path if that library is unavailable. */

    private fun sendPointerDelta(dxPx: Float, dyPx: Float) {
        val dx = dxPx * scaleX
        val dy = dyPx * scaleY
        if (dx == 0f && dy == 0f) return
        pointerX += dx
        pointerY += dy
        clampPointer()
        postInput { AnlandNative.nativeSendMouseMotion(pointerX, pointerY, dx, dy) }
    }

    private fun sendPointerClick(button: Int) {
        postInput { AnlandNative.nativeSendMouseButton(button, true) }
        postInput { AnlandNative.nativeSendMouseButton(button, false) }
    }

    private fun beginPointerDrag() {
        if (gestureDragging) return
        gestureDragging = true
        postInput { AnlandNative.nativeSendMouseButton(BTN_LEFT, true) }
    }

    private fun endPointerDrag() {
        if (!gestureDragging) return
        gestureDragging = false
        postInput { AnlandNative.nativeSendMouseButton(BTN_LEFT, false) }
    }

    /**
     * External touchpad mode (value 4): the finger is the left button — press on touch-down, move to
     * drag, release on lift. Trackpad mode: a tap clicks, a long press (or a
     * quick tap-then-move) drags, two fingers scroll, a two-finger tap is a
     * right click.
     */
    private fun handlePointerMode(e: MotionEvent): Boolean {
        when (e.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                gestureMaxPointers = 1
                gestureMoved = false
                gestureDragging = false
                gestureDownTime = SystemClock.uptimeMillis()
                gestureDownX = e.x
                gestureDownY = e.y
                gestureLastX = e.x
                gestureLastY = e.y
                gestureScrollTravel = 0f
                ensurePointer(e.x, e.y)
                // Moving the finger only moves the cursor. A dwell (long
                // press) starts a left-button drag; a lift without movement
                // is a click.
                mainHandler.postDelayed(longPressRunnable, POINTER_LONG_PRESS_MS)
            }

            MotionEvent.ACTION_POINTER_DOWN -> {
                gestureMaxPointers = maxOf(gestureMaxPointers, e.pointerCount)
                mainHandler.removeCallbacks(longPressRunnable)
                // A second finger turns the gesture into scrolling, never a
                // left-button drag.
                endPointerDrag()
                gestureLastY = averageY(e)
                gestureScrollTravel = 0f
            }

            MotionEvent.ACTION_MOVE -> {
                if (gestureMaxPointers >= 2) {
                    val avgY = averageY(e)
                    val dy = avgY - gestureLastY
                    gestureLastY = avgY
                    if (dy != 0f) {
                        gestureScrollTravel += kotlin.math.abs(dy)
                        if (gestureScrollTravel > POINTER_TAP_SLOP_PX) gestureMoved = true
                        // Finger up = wheel up (natural scrolling).
                        postInput { AnlandNative.nativeSendMouseScroll(0, -dy * 0.03f) }
                    }
                    return true
                }

                // Forward every batched touch sample. Dropping the
                // historical points makes the cursor/window jump in chunks
                // instead of following the finger continuously.
                val hist = e.historySize
                for (h in 0 until hist) {
                    sendMoveSample(e.getHistoricalX(0, h), e.getHistoricalY(0, h))
                }
                val x = e.getX(0)
                val y = e.getY(0)

                if (!gestureMoved &&
                    (kotlin.math.abs(x - gestureDownX) > POINTER_TAP_SLOP_PX ||
                        kotlin.math.abs(y - gestureDownY) > POINTER_TAP_SLOP_PX)) {
                    gestureMoved = true
                    mainHandler.removeCallbacks(longPressRunnable)
                    if (inputMode == MODE_TRACKPAD && !gestureDragging &&
                        SystemClock.uptimeMillis() - lastTapUpTime <= TAP_DRAG_WINDOW_MS) {
                        // Tap followed by touch-and-move: drag without dwell.
                        beginPointerDrag()
                    }
                }
                sendMoveSample(x, y)
            }

            MotionEvent.ACTION_POINTER_UP -> {
                if (e.pointerCount - 1 >= 1) gestureLastY = averageY(e, e.actionIndex)
            }

            MotionEvent.ACTION_UP -> {
                mainHandler.removeCallbacks(longPressRunnable)
                val elapsed = SystemClock.uptimeMillis() - gestureDownTime
                if (gestureDragging) {
                    endPointerDrag()
                } else if (!gestureMoved && elapsed < POINTER_TAP_TIMEOUT_MS) {
                    val button = if (gestureMaxPointers >= 2) BTN_RIGHT else BTN_LEFT
                    sendPointerClick(button)
                    lastTapUpTime = SystemClock.uptimeMillis()
                }
                gestureMaxPointers = 1
            }

            MotionEvent.ACTION_CANCEL -> resetPointerGesture()
        }
        return true
    }

    private fun averageY(e: MotionEvent, skipIndex: Int = -1): Float {
        var sum = 0f
        var count = 0
        for (i in 0 until e.pointerCount) {
            if (i == skipIndex) continue
            sum += e.getY(i)
            count++
        }
        return if (count > 0) sum / count else 0f
    }

    // --- SurfaceHolder.Callback ---
    override fun surfaceCreated(holder: SurfaceHolder) = startConsumer(holder)
    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) = startConsumer(holder)
    override fun surfaceDestroyed(holder: SurfaceHolder) = AnlandNative.nativeStop()

    private fun startConsumer(holder: SurfaceHolder) {
        val surface = holder.surface ?: return
        if (!surface.isValid) return
        val vw = holder.surfaceFrame.width().coerceAtLeast(1)
        val vh = holder.surfaceFrame.height().coerceAtLeast(1)
        scaleX = if (logicalWidth > 0) logicalWidth.toFloat() / vw else 1f
        scaleY = if (logicalHeight > 0) logicalHeight.toFloat() / vh else 1f
        // Portal resolves the panel's preferred high refresh rate from
        // Display.getSupportedModes() and votes for it on the compositing
        // Surface. Tell the native consumer/guest too so KWin paces X11
        // window drags at the same rate instead of a slow 60 Hz cadence.
        val hz = if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.R) {
            val modes = window.windowManager.defaultDisplay.supportedModes
            (modes.maxOfOrNull { it.refreshRate } ?: window.windowManager.defaultDisplay.refreshRate)
        } else {
            @Suppress("DEPRECATION")
            window.windowManager.defaultDisplay.refreshRate
        }
        if (hz > 0f) AnlandNative.nativeSetRefreshRate(hz)
        // Monitoring: native writes anland-monitor.log here so we can trace
        // pointer/touch/button events during X11 window drags.
        runCatching { AnlandNative.nativeSetMonitorDir(filesDir.absolutePath) }
        AnlandNative.nativeStart(surface, this)
    }

    override fun onKeyDown(keyCode: Int, event: KeyEvent): Boolean {
        val scan = AnlandKeyMap.scanCode(keyCode)
        if (scan >= 0) {
            postInput { AnlandNative.nativeSendKey(AnlandNative.KEY_ACTION_DOWN, scan) }
            return true
        }
        return super.onKeyDown(keyCode, event)
    }

    override fun onKeyUp(keyCode: Int, event: KeyEvent): Boolean {
        val scan = AnlandKeyMap.scanCode(keyCode)
        if (scan >= 0) {
            postInput { AnlandNative.nativeSendKey(AnlandNative.KEY_ACTION_UP, scan) }
            return true
        }
        return super.onKeyUp(keyCode, event)
    }

    override fun onDestroy() {
        // The relay daemon is owned by WinlandService (process-level): keeping
        // it here would let a recreated activity kill the socket the guest's
        // KWin is about to connect to.
        prefs.unregisterOnSharedPreferenceChangeListener(inputModeListener)
        mainHandler.removeCallbacks(longPressRunnable)
        endPointerDrag()
        displayView = null
        AnlandNative.nativeStop()
        inputThread.quitSafely()
        super.onDestroy()
    }

    // --- key helpers -------------------------------------------------------

    private fun sendKeyDown(evdev: Int) {
        postInput { AnlandNative.nativeSendKey(AnlandNative.KEY_ACTION_DOWN, evdev) }
    }

    private fun sendKeyUp(evdev: Int) {
        postInput { AnlandNative.nativeSendKey(AnlandNative.KEY_ACTION_UP, evdev) }
    }

    private fun tapKey(evdev: Int) {
        sendKeyDown(evdev)
        sendKeyUp(evdev)
    }

    /**
     * Send a tap wrapped in the modifiers currently armed on the control bar,
     * then disarm them. This mirrors Termux/Anland semantics: tapping CTRL
     * arms it for exactly the next key instead of leaving it held (or stuck)
     * in the guest.
     */
    private fun tapKeyWithModifiers(evdev: Int) {
        val held = ArrayList<Int>(3)
        if (shiftActive) held.add(EVDEV_LEFTSHIFT)
        if (ctrlActive) held.add(EVDEV_CTRL_LEFT)
        if (altActive) held.add(EVDEV_ALT_LEFT)
        held.forEach { sendKeyDown(it) }
        tapKey(evdev)
        held.asReversed().forEach { sendKeyUp(it) }
        if (held.isNotEmpty()) {
            shiftActive = false
            ctrlActive = false
            altActive = false
        }
    }

    private fun sendText(text: String) {
        if (text.isEmpty()) return
        mirror.append(text)
        if (mirror.length > MIRROR_CAP) {
            mirror.delete(0, mirror.length - MIRROR_CAP)
        }
        postInput { AnlandNative.nativeSendTextInput(text.toByteArray(Charsets.UTF_8)) }
    }

    private fun charToEvdev(ch: Char): Int {
        val events = virtualKcm.getEvents(charArrayOf(ch)) ?: return -1
        for (event in events) {
            if (event.action == KeyEvent.ACTION_DOWN) {
                val scan = AnlandKeyMap.scanCode(event.keyCode)
                if (scan >= 0) return scan
            }
        }
        return -1
    }

    /** Combine armed bar modifiers with a typed soft-keyboard character. */
    private fun maybeSendModifierCombo(text: String): Boolean {
        if ((!ctrlActive && !altActive && !shiftActive) || text.isEmpty()) return false
        for (ch in text) {
            val evdev = charToEvdev(ch)
            if (evdev >= 0) {
                tapKeyWithModifiers(evdev)
                return true
            }
        }
        return false
    }

    private fun toEvdevKey(keyCode: Int): Int = when (keyCode) {
        KeyEvent.KEYCODE_ENTER, KeyEvent.KEYCODE_NUMPAD_ENTER -> EVDEV_ENTER
        KeyEvent.KEYCODE_DEL -> EVDEV_BACKSPACE
        KeyEvent.KEYCODE_TAB -> EVDEV_TAB
        KeyEvent.KEYCODE_ESCAPE -> EVDEV_ESC
        else -> AnlandKeyMap.scanCode(keyCode)
    }

    // --- IME ---------------------------------------------------------------

    private fun toggleIme() {
        val view = displayView ?: window.decorView
        val imm = getSystemService(InputMethodManager::class.java)
        val controller = WindowCompat.getInsetsController(window, view)
        val visible = ViewCompat.getRootWindowInsets(view)
            ?.isVisible(WindowInsetsCompat.Type.ime()) == true

        if (visible) {
            controller.hide(WindowInsetsCompat.Type.ime())
            imm.hideSoftInputFromWindow(view.windowToken, 0)
            view.requestFocus()
        } else {
            view.requestFocus()
            // A freshly focused editor is registered with IMM asynchronously;
            // show once now and once after it had a chance to register.
            view.post {
                controller.show(WindowInsetsCompat.Type.ime())
                imm.showSoftInput(view, InputMethodManager.SHOW_IMPLICIT)
            }
            view.postDelayed({
                if (ViewCompat.getRootWindowInsets(view)
                        ?.isVisible(WindowInsetsCompat.Type.ime()) != true) {
                    controller.show(WindowInsetsCompat.Type.ime())
                    imm.showSoftInput(view, InputMethodManager.SHOW_IMPLICIT)
                }
            }, 250L)
        }
    }

    /**
     * Surface that the system IME treats as a text editor. Text and editing
     * keys are forwarded to the guest instead of being stored locally.
     */
    private inner class InputSurfaceView(context: Context) : SurfaceView(context) {

        init {
            holder.addCallback(this@AnlandDisplayActivity)
            isFocusable = true
            isFocusableInTouchMode = true
            // Do not request focus on touch: focusing this editable surface
            // auto-opens the soft keyboard, which resizes/destroys the
            // surface and drops the Anland consumer. The keyboard button
            // focuses it explicitly when the user wants to type.
            setOnTouchListener { _, event ->
                handleTouch(event)
                true
            }
        }

        override fun onCheckIsTextEditor(): Boolean = true

        override fun onCreateInputConnection(outAttrs: EditorInfo): InputConnection {
            outAttrs.inputType = InputType.TYPE_CLASS_TEXT or
                InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS or
                InputType.TYPE_TEXT_VARIATION_NORMAL
            outAttrs.imeOptions = EditorInfo.IME_FLAG_NO_EXTRACT_UI or
                EditorInfo.IME_FLAG_NO_FULLSCREEN or
                EditorInfo.IME_FLAG_NO_ENTER_ACTION
            return ForwardingInputConnection(this)
        }
    }

    /**
     * Bridges the soft keyboard to the guest compositor. Committed text is sent
     * immediately; preedit (composing) text is diffed against what was already
     * forwarded so each keystroke shows up live. Editing keys become evdev
     * taps.
     */
    private inner class ForwardingInputConnection(target: View) :
        BaseInputConnection(target, false) {

        override fun commitText(text: CharSequence?, newCursorPosition: Int): Boolean {
            val s = text?.toString().orEmpty()
            // Phone keyboards send the Enter/return key as a newline commit
            // instead of a KeyEvent on many IMEs (Gboard included). Forward it
            // as a real Return key so the guest's password/lock screen accepts
            // it; otherwise the newline is swallowed as plain text.
            val newlines = s.count { it == '\n' || it == '\r' }
            if (newlines > 0) {
                val cleaned = s.replace("\r", "").replace("\n", "")
                if (cleaned.isNotEmpty()) {
                    eraseComposing()
                    sendText(cleaned)
                }
                repeat(newlines) { tapKey(EVDEV_ENTER) }
                composing.setLength(0)
                mirror.setLength(0)
                return true
            }
            if (maybeSendModifierCombo(s)) {
                composing.setLength(0)
                return true
            }
            // Commit that just finalizes the current preedit: already sent.
            if (composing.isNotEmpty() && composing.toString() == s) {
                composing.setLength(0)
                return true
            }
            eraseComposing()
            sendText(s)
            return true
        }

        override fun setComposingText(text: CharSequence?, newCursorPosition: Int): Boolean {
            val s = text?.toString().orEmpty()
            if (maybeSendModifierCombo(s)) {
                composing.setLength(0)
                return true
            }
            replaceComposing(s)
            return true
        }

        override fun finishComposingText(): Boolean {
            composing.setLength(0) // accepted as-is; keep what was forwarded
            return true
        }

        override fun deleteSurroundingText(beforeLength: Int, afterLength: Int): Boolean {
            repeat(beforeLength) {
                dropMirrorTail()
                tapKey(EVDEV_BACKSPACE)
            }
            repeat(afterLength) { tapKey(EVDEV_DELETE) }
            return true
        }

        override fun deleteSurroundingTextInCodePoints(beforeLength: Int, afterLength: Int): Boolean =
            deleteSurroundingText(beforeLength, afterLength)

        /**
         * The IME may reclaim already-committed text as a composing region
         * (e.g. backspacing into a finished word). Re-seed the tracker with
         * that region so the following preedit overwrites instead of appends.
         */
        override fun setComposingRegion(start: Int, end: Int): Boolean {
            val len = end - start
            if (len in 0..mirror.length) {
                composing.setLength(0)
                composing.append(mirror, mirror.length - len, mirror.length)
            }
            return true
        }

        override fun performEditorAction(actionId: Int): Boolean {
            // The IME action key (Done/Go/Return) must type Return in the guest.
            tapKey(EVDEV_ENTER)
            mirror.setLength(0)
            composing.setLength(0)
            return true
        }

        override fun sendKeyEvent(event: KeyEvent): Boolean {
            val evdev = toEvdevKey(event.keyCode)
            if (evdev < 0) return super.sendKeyEvent(event)
            when (event.action) {
                KeyEvent.ACTION_DOWN -> sendKeyDown(evdev)
                KeyEvent.ACTION_UP -> {
                    sendKeyUp(evdev)
                    if (evdev == EVDEV_BACKSPACE) {
                        dropMirrorTail()
                    } else {
                        // Cursor movement / insertion we cannot track tail-only.
                        mirror.setLength(0)
                        composing.setLength(0)
                    }
                }
            }
            return true
        }

        /** Forward only the delta between the previous and new preedit. */
        private fun replaceComposing(next: String) {
            val prev = composing.toString()
            var prefix = 0
            val min = minOf(prev.length, next.length)
            while (prefix < min && prev[prefix] == next[prefix]) prefix++
            if (prefix > 0 && Character.isHighSurrogate(prev[prefix - 1])) prefix--

            repeat(prev.codePointCount(prefix, prev.length)) {
                dropMirrorTail()
                tapKey(EVDEV_BACKSPACE)
            }
            if (prefix < next.length) sendText(next.substring(prefix))
            composing.setLength(0)
            composing.append(next)
        }

        private fun eraseComposing() {
            repeat(composing.codePointCount(0, composing.length)) {
                dropMirrorTail()
                tapKey(EVDEV_BACKSPACE)
            }
            composing.setLength(0)
        }
    }

    private fun dropMirrorTail() {
        if (mirror.isNotEmpty()) {
            mirror.setLength(mirror.offsetByCodePoints(mirror.length, -1))
        }
    }

    // --- callbacks from native ---
    @Suppress("unused")
    fun nativeSetClipboardText(text: String) {
        runOnUiThread { clipboard.setPrimaryClip(ClipData.newPlainText("winland", text)) }
    }
    @Suppress("unused")
    fun nativeClipListening(listening: Boolean) { Log.d(TAG, "clipboard listening=$listening") }

    /** KWin asked Android to take/release pointer capture (guest pointer lock). */
    @Suppress("unused")
    fun nativeConsumerVar(varId: Int, value: Int) {
        if (varId != 1) return  // CONSUMER_VAR_CAPTURE_MOUSE
        val capture = value != 0
        Log.i(TAG, "nativeConsumerVar capture=$capture")
        runOnUiThread {
            val view = window.decorView
            if (capture && !view.hasPointerCapture()) {
                view.requestPointerCapture()
            } else if (!capture && view.hasPointerCapture()) {
                view.releasePointerCapture()
            }
        }
    }
    @Suppress("unused")
    fun nativeClipboardSync() {
        val clip = clipboard.primaryClip ?: return
        if (clip.itemCount == 0) return
        val text = clip.getItemAt(0).coerceToText(this)?.toString() ?: return
        if (text.isEmpty()) return
        postInput { runCatching { AnlandNative.nativeSendClipboard(text.toByteArray(Charsets.UTF_8)) } }
    }
}

@Suppress("DEPRECATION")
private fun View.hapticTap() {
    val constant = if (android.os.Build.VERSION.SDK_INT >= 30) {
        HapticFeedbackConstants.KEYBOARD_TAP
    } else {
        HapticFeedbackConstants.CONFIRM
    }
    performHapticFeedback(constant, HapticFeedbackConstants.FLAG_IGNORE_GLOBAL_SETTING)
}

private data class BarKey(val label: String, val evdev: Int)

@Composable
private fun ControlBar(
    ctrlActive: Boolean,
    altActive: Boolean,
    shiftActive: Boolean,
    onModifierToggle: (String, Boolean) -> Unit,
    onKey: (Int) -> Unit,
    onToggleKeyboard: () -> Unit,
    modifier: Modifier = Modifier
) {
    val view = LocalView.current
    val regularKeys = listOf(
        BarKey("ESC", 1),
        BarKey("TAB", 15),
        BarKey("↑", 103),
        BarKey("↓", 108),
        BarKey("←", 105),
        BarKey("→", 106),
    )
    val arrowCodes = setOf(103, 108, 105, 106)

    LazyRow(
        modifier = modifier
            .fillMaxWidth()
            .background(Color.Black.copy(alpha = 0.6f))
            .padding(4.dp),
        horizontalArrangement = Arrangement.spacedBy(4.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        item {
            Button(
                onClick = {
                    view.hapticTap()
                    onToggleKeyboard()
                },
                contentPadding = PaddingValues(horizontal = 8.dp, vertical = 4.dp),
                colors = ButtonDefaults.buttonColors(containerColor = Color.DarkGray)
            ) {
                Icon(Icons.Default.Keyboard, contentDescription = "Keyboard", tint = Color.White)
            }
        }

        item {
            Button(
                onClick = {
                    view.hapticTap()
                    onModifierToggle("SHIFT", !shiftActive)
                },
                contentPadding = PaddingValues(horizontal = 8.dp, vertical = 4.dp),
                colors = ButtonDefaults.buttonColors(
                    containerColor = if (shiftActive) Color(0xFF4CAF50) else Color.DarkGray
                )
            ) {
                Text("SHIFT", color = Color.White, style = MaterialTheme.typography.labelSmall)
            }
        }

        item {
            Button(
                onClick = {
                    view.hapticTap()
                    onModifierToggle("CTRL", !ctrlActive)
                },
                contentPadding = PaddingValues(horizontal = 8.dp, vertical = 4.dp),
                colors = ButtonDefaults.buttonColors(
                    containerColor = if (ctrlActive) Color(0xFF00BCD4) else Color.DarkGray
                )
            ) {
                Text("CTRL", color = Color.White, style = MaterialTheme.typography.labelSmall)
            }
        }

        item {
            Button(
                onClick = {
                    view.hapticTap()
                    onModifierToggle("ALT", !altActive)
                },
                contentPadding = PaddingValues(horizontal = 8.dp, vertical = 4.dp),
                colors = ButtonDefaults.buttonColors(
                    containerColor = if (altActive) Color(0xFFFF9800) else Color.DarkGray
                )
            ) {
                Text("ALT", color = Color.White, style = MaterialTheme.typography.labelSmall)
            }
        }

        items(regularKeys, key = { it.evdev }) { key ->
            // Arrows auto-repeat while held; other keys fire once.
            val repeatable = key.evdev in arrowCodes
            val interactionSource = remember { MutableInteractionSource() }
            val scope = rememberCoroutineScope()
            var repeatJob by remember { mutableStateOf<Job?>(null) }
            var suppressClick by remember { mutableStateOf(false) }

            LaunchedEffect(interactionSource) {
                interactionSource.interactions.collect { interaction ->
                    if (!repeatable) return@collect
                    when (interaction) {
                        is PressInteraction.Press -> {
                            repeatJob?.cancel()
                            suppressClick = false
                            repeatJob = scope.launch {
                                delay(400)
                                suppressClick = true
                                while (true) {
                                    onKey(key.evdev)
                                    delay(50)
                                }
                            }
                        }
                        is PressInteraction.Release -> {
                            repeatJob?.cancel()
                            repeatJob = null
                        }
                        is PressInteraction.Cancel -> {
                            repeatJob?.cancel()
                            repeatJob = null
                            suppressClick = false
                        }
                    }
                }
            }

            Button(
                onClick = {
                    if (!repeatable) {
                        view.hapticTap()
                        onKey(key.evdev)
                    } else {
                        // A hold already repeated; a quick tap fires once.
                        repeatJob?.cancel()
                        repeatJob = null
                        if (suppressClick) {
                            suppressClick = false
                        } else {
                            view.hapticTap()
                            onKey(key.evdev)
                        }
                    }
                },
                interactionSource = interactionSource,
                contentPadding = PaddingValues(horizontal = 10.dp, vertical = 4.dp),
                colors = ButtonDefaults.buttonColors(containerColor = Color.DarkGray)
            ) {
                Text(key.label, color = Color.White, style = MaterialTheme.typography.labelSmall)
            }
        }
    }
}
