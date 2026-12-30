
package com.winland.server

import android.app.Activity
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.res.Configuration
import android.os.Build
import android.os.Bundle
import android.os.SystemClock
import android.system.ErrnoException
import android.system.Os
import android.system.OsConstants
import android.text.InputType
import android.util.Log
import android.util.DisplayMetrics
import android.view.HapticFeedbackConstants
import android.view.InputDevice
import android.view.KeyEvent
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.View
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.view.PointerIcon
import android.view.WindowManager
import android.view.inputmethod.BaseInputConnection
import android.content.SharedPreferences
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputMethodManager
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import kotlinx.coroutines.Job
import androidx.compose.foundation.background
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.PressInteraction
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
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
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.view.WindowCompat
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.lifecycle.lifecycleScope
import kotlinx.coroutines.*
import com.winland.server.utils.*
import com.winland.server.engine.ChrootInstaller
import com.winland.server.engine.XwaylandManager
import com.winland.server.ui.theme.WinlandServerTheme
import kotlinx.coroutines.launch
import java.io.File
import java.lang.ref.WeakReference
import java.util.concurrent.atomic.AtomicBoolean

class DisplayActivity : ComponentActivity() {

    private inline fun runIfNativeLoaded(actionName: String, block: () -> Unit) {
        if (!NativeBridge.isLoaded()) {
            Log.w("DisplayActivity", "Skipping $actionName: native library is not loaded yet")
            return
        }
        runCatching { block() }
            .onFailure { Log.w("DisplayActivity", "Native call failed for $actionName", it) }
    }

    private inline fun traceLifecycle(name: String, block: () -> Unit) {
        val start = SystemClock.elapsedRealtime()
        Log.i("DisplayActivity", "$name start")
        try {
            block()
        } finally {
            val elapsed = SystemClock.elapsedRealtime() - start
            Log.i("DisplayActivity", "$name end (${elapsed}ms)")
        }
    }

    // One-shot modifier: Ctrl/Alt toggled from bar sends DOWN immediately,
    // auto-releases on the next non-modifier key's UP event.
    private var ctrlOneShotPending: Boolean = false
    private var altOneShotPending: Boolean = false

    // Compose-observable state (crosses composable/Activity boundary)
    private val _ctrlActive = mutableStateOf(false)
    private val _altActive = mutableStateOf(false)

    companion object {
        private const val MOVE_DISPATCH_MIN_INTERVAL_MS = 8L
        private const val CLIPBOARD_IMAGE_MAX_BYTES = 25L * 1024 * 1024
        private const val CLIPBOARD_IMAGE_BUF = 128 * 1024
        // Weak reference: a strong static kept the destroyed Activity's
        // SurfaceView (and its Context) alive across rotation.
        @Volatile
        private var activeSurfaceViewRef: WeakReference<WaylandInputSurfaceView>? = null
        private fun activeView(): WaylandInputSurfaceView? = activeSurfaceViewRef?.get()
        private fun setActiveView(view: WaylandInputSurfaceView?) {
            activeSurfaceViewRef = view?.let { WeakReference(it) }
        }
        private fun clearActiveViewIf(view: WaylandInputSurfaceView) {
            if (activeSurfaceViewRef?.get() === view) activeSurfaceViewRef = null
        }
        @Volatile
        private var currentActivityRef: WeakReference<Activity>? = null

        /**
         * Called from JNI (NativeBridge.onKeyboardInitFailed) to إظهار رسالة فشل تهيئة الكيبورد.
         */
        @JvmStatic
        fun onKeyboardInitFailed(reason: String) {
            Log.e("DisplayActivity", "Keyboard initialization failed: $reason")
            val msg = if (reason.contains("keymap", true) || reason.contains("xkbcommon", true)) {
                "Keyboard initialization failed: keymap or xkbcommon files are missing in chroot. Please ensure xkb files are copied to /usr/share/X11/xkb inside chroot."
            } else {
                "Keyboard initialization failed: $reason"
            }
            // Show Toast only if we have a valid activity
            val ctx = currentActivity
            if (ctx is Activity && !ctx.isFinishing && !ctx.isDestroyed) {
                ctx.runOnUiThread {
                    try {
                        Toast.makeText(ctx, msg, Toast.LENGTH_LONG).show()
                    } catch (e: Exception) {
                        Log.w("DisplayActivity", "Safe toast failed: ${e.message}")
                    }
                }
            }
        }

        // Helper to get current activity for static calls
        val currentActivity: Activity?
            get() = try {
                currentActivityRef?.get()
            } catch (_: Exception) { null }

        /** Called from JNI when a Wayland app enables text input — show Android soft keyboard. */
        @JvmStatic
        fun showSoftKeyboard() {
            val ctx = currentActivity ?: return
            ctx.runOnUiThread {
                val imm = ctx.getSystemService(Context.INPUT_METHOD_SERVICE) as? android.view.inputmethod.InputMethodManager ?: return@runOnUiThread
                val target = activeView() ?: ctx.window.decorView
                target.requestFocus()
                imm.showSoftInput(target, android.view.inputmethod.InputMethodManager.SHOW_IMPLICIT)
            }
        }

        /** Called from JNI when a Wayland app disables text input — hide Android soft keyboard. */
        @JvmStatic
        fun hideSoftKeyboard() {
            val ctx = currentActivity ?: return
            ctx.runOnUiThread {
                val imm = ctx.getSystemService(Context.INPUT_METHOD_SERVICE) as? android.view.inputmethod.InputMethodManager ?: return@runOnUiThread
                val token = ctx.window.decorView.windowToken
                imm.hideSoftInputFromWindow(token, 0)
            }
        }
    }

    private lateinit var clipboardManager: ClipboardManager
    private val waylandClipboardListener: (String) -> Unit = { text -> updateAndroidClipboard(text) }
    @Volatile
    private var suppressNextClipboardSync = false
    @Volatile
    private var lastSyncedClipboardText: String? = null
    private var lastSyncedImageUri: String? = null

    private fun clipboardImageDir(): java.io.File = java.io.File(cacheDir, "clipboard")

    private fun cleanupClipboardImageCache() {
        try {
            clipboardImageDir().listFiles()?.forEach { it.delete() }
        } catch (e: Exception) {
            Log.w("DisplayActivity", "Clipboard image cache cleanup failed", e)
        }
    }

    /**
     * Image clipboard path (Android → Wayland), parallel to the text path.
     * Returns true when the current clip is an image (handled: text path
     * must be skipped). Streams content:// to cacheDir/clipboard and passes
     * (mime, path, size) to native; bytes never cross JNI, nothing decoded.
     * Same foreground constraint as text (Android 10+).
     */
    private fun syncImageToWayland(): Boolean {
        val clip = clipboardManager.primaryClip ?: return false
        val desc = clip.description ?: return false
        var mime: String? = null
        for (i in 0 until desc.mimeTypeCount) {
            val t = desc.getMimeType(i)
            if (t.startsWith("image/")) { mime = t; break }
        }
        mime ?: return false
        val uri = clip.getItemAt(0)?.uri ?: return false
        if (uri.toString() == lastSyncedImageUri) return true
        val resolved = try {
            contentResolver.getType(uri) ?: mime
        } catch (e: Exception) {
            Log.w("DisplayActivity", "Clipboard image type query failed", e)
            return false
        }
        if (!resolved.startsWith("image/")) return false
        lifecycleScope.launch(Dispatchers.IO) {
            try {
                val dir = clipboardImageDir()
                dir.mkdirs()
                cleanupClipboardImageCache()
                val ext = when {
                    resolved.contains("jpeg") || resolved.contains("jpg") -> "jpg"
                    resolved.contains("webp") -> "webp"
                    resolved.contains("gif") -> "gif"
                    else -> "png"
                }
                val tmp = java.io.File(dir, "clip-${System.currentTimeMillis()}.part")
                var total = 0L
                var over = false
                contentResolver.openInputStream(uri)?.use { inp ->
                    java.io.FileOutputStream(tmp).use { out ->
                        val buf = ByteArray(CLIPBOARD_IMAGE_BUF)
                        while (true) {
                            val n = inp.read(buf)
                            if (n <= 0) break
                            total += n
                            if (total > CLIPBOARD_IMAGE_MAX_BYTES) { over = true; break }
                            out.write(buf, 0, n)
                        }
                    }
                } ?: return@launch
                if (over || total <= 0) {
                    tmp.delete()
                    Log.w("DisplayActivity", "Clipboard image ignored (over cap or empty) mime=$resolved")
                    return@launch
                }
                val dst = java.io.File(dir, "clip-${System.currentTimeMillis()}.$ext")
                if (!tmp.renameTo(dst)) {
                    tmp.delete()
                    Log.w("DisplayActivity", "Clipboard image stage rename failed")
                    return@launch
                }
                lastSyncedImageUri = uri.toString()
                NativeBridge.sendClipboardImageToWayland(resolved, dst.absolutePath, total)
                Log.i("DisplayActivity", "Clipboard image staged mime=$resolved size=$total")
            } catch (e: Exception) {
                Log.w("DisplayActivity", "Clipboard image copy failed", e)
            }
        }
        return true
    }
    @Volatile
    private var clipboardListenerRegistered = false
    @Volatile
    private var isActivityForeground = false

    private var lastClipboardGen: Long = 0L
    private var pendingShotPath: String? = null

    private fun screenshotDir(): java.io.File = java.io.File(cacheDir, "screenshots")

    private fun pruneScreenshots(keep: Int = 10) {
        try {
            val files = screenshotDir().listFiles()?.sortedBy { it.lastModified() } ?: return
            if (files.size > keep) files.take(files.size - keep).forEach { it.delete() }
        } catch (e: Exception) {
            Log.w("DisplayActivity", "Screenshot prune failed", e)
        }
    }

    /**
     * Screenshot → Android clipboard (event-driven, Linux→Android only).
     * Called on the compositor thread; hops to UI. Writes PNG, publishes
     * ClipData when foregrounded, else defers to next resume.
     */
    private fun handleScreenshot(data: ByteArray, width: Int, height: Int) {
        runOnUiThread {
            try {
                Log.i("DisplayActivity", "Screenshot handle enter bytes=${data.size} ${width}x${height}")
                if (width <= 0 || height <= 0 || data.size != width * height * 4) {
                    Log.w("DisplayActivity", "Screenshot bad dims ${width}x${height} bytes=${data.size}")
                    return@runOnUiThread
                }
                val dir = screenshotDir()
                dir.mkdirs()
                val dst = java.io.File(dir, "shot-${System.currentTimeMillis()}.png")
                val bmp = android.graphics.Bitmap.createBitmap(width, height, android.graphics.Bitmap.Config.ARGB_8888)
                bmp.copyPixelsFromBuffer(java.nio.ByteBuffer.wrap(data))
                Log.i("DisplayActivity", "Screenshot bitmap ok")
                java.io.FileOutputStream(dst).use { out ->
                    bmp.compress(android.graphics.Bitmap.CompressFormat.PNG, 100, out)
                }
                bmp.recycle()
                Log.i("DisplayActivity", "Screenshot png written size=${dst.length()}")
                pruneScreenshots()
                if (!isActivityForeground || !hasWindowFocus()) {
                    pendingShotPath = dst.absolutePath
                    Log.i("DisplayActivity", "Screenshot deferred (background)")
                    return@runOnUiThread
                }
                publishScreenshot(dst)
            } catch (e: OutOfMemoryError) {
                Log.w("DisplayActivity", "Screenshot OOM, dropping", e)
            } catch (e: Exception) {
                Log.w("DisplayActivity", "Screenshot handle failed", e)
            }
        }
    }

    private fun publishScreenshot(file: java.io.File) {
        try {
            if (!file.isFile) {
                Log.w("DisplayActivity", "Screenshot file gone")
                return
            }
            val uri = androidx.core.content.FileProvider.getUriForFile(
                this, "${packageName}.fileprovider", file
            )
            suppressNextClipboardSync = true
            clipboardManager.setPrimaryClip(ClipData.newUri(contentResolver, "Screenshot", uri))
            Log.i("DisplayActivity", "Screenshot published size=${file.length()}")
            android.widget.Toast.makeText(this, "Screenshot ready to paste", android.widget.Toast.LENGTH_SHORT).show()
        } catch (e: Exception) {
            Log.w("DisplayActivity", "Screenshot publish failed", e)
            suppressNextClipboardSync = false
        }
    }
    private var lastClipboardFileGen: Long = 0L
    private var lastImeState: Boolean = false
    private val clipboardPoller = Runnable { pollClipboardSync() }
    private val imePoller = Runnable { pollImeSync() }
    private val pollHandler = android.os.Handler(android.os.Looper.getMainLooper())
    private val didRequestGuestStart = AtomicBoolean(false)
    private var isNativeBridgeInitialized = false
    private val primaryClipChangedListener = ClipboardManager.OnPrimaryClipChangedListener {
        if (suppressNextClipboardSync) {
            suppressNextClipboardSync = false
            return@OnPrimaryClipChangedListener
        }
        // Image path first: text path untouched below.
        try {
            if (syncImageToWayland()) return@OnPrimaryClipChangedListener
        } catch (e: Exception) {
            Log.w("DisplayActivity", "Clipboard image check failed", e)
        }
        // Android 10+ returns null when background; the try handles it gracefully.
        try {
            clipboardManager.primaryClip?.getItemAt(0)?.text?.let { text ->
                val value = text.toString()
                if (value == lastSyncedClipboardText) {
                    return@let
                }
                lastSyncedClipboardText = value
                Log.i("DisplayActivity", "Clipboard changed, syncing to Wayland len=${value.length}")
                NativeBridge.sendClipboardTextToWayland(value)
            }
        } catch (e: Exception) {
            Log.w("DisplayActivity", "Clipboard read denied", e)
        }
    }

    private var distroId: String = "ubuntu"

    override fun onCreate(savedInstanceState: Bundle?) {
        distroId = intent.getStringExtra("distro_id") ?: "ubuntu"
        Log.i("WinlandDiag", "onCreate: Entry. Distro: $distroId. Native libraries loaded: ${NativeBridge.isLoaded()}")
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        // Deterministic safe area in every orientation: never extend into
        // the display cutout (the implicit DEFAULT mode letterboxes only in
        // landscape, making window dimensions asymmetric across rotations).
        // With NEVER, surface == safe window bounds in both orientations,
        // so touch mapping stays 1:1 with the compositor output.
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            window.attributes.layoutInDisplayCutoutMode =
                WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_NEVER
        }
        markAsCurrentActivity()

        clipboardManager = getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
        pruneScreenshots(10)
        cleanupClipboardImageCache()
        cleanupClipboardStaging()
        NativeBridge.setClipboardListener(waylandClipboardListener)
        NativeBridge.setScreenshotListener { data, w, h -> handleScreenshot(data, w, h) }

        setContent {
            var keyboardVisible by remember { mutableStateOf(false) }
            val ctrlActive by _ctrlActive
            val altActive by _altActive

            val imeCheckView = LocalView.current
            LaunchedEffect(Unit) {
                var stableSince = 0L
                while (true) {
                    delay(50)
                    val imeVisible = ViewCompat.getRootWindowInsets(imeCheckView)
                        ?.isVisible(WindowInsetsCompat.Type.ime()) ?: false
                    if (imeVisible == keyboardVisible) {
                        stableSince = 0L
                    } else if (stableSince == 0L) {
                        stableSince = SystemClock.uptimeMillis()
                    } else if (SystemClock.uptimeMillis() - stableSince > 300) {
                        keyboardVisible = imeVisible
                        stableSince = 0L
                    }
                }
            }

            // Immersive Full Screen - AndroidX Compat
            // FIXED: Safety check for decorView attachment
            SideEffect {
                WindowCompat.setDecorFitsSystemWindows(window, false)
                val controller = WindowInsetsControllerCompat(window, window.decorView)
                controller.let {
                    it.hide(WindowInsetsCompat.Type.systemBars())
                    it.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
                }
            }

            WinlandServerTheme {
                Log.i("WinlandDiag", "WinlandServerTheme: Entry")
                Box(modifier = Modifier
                    .fillMaxSize()
                    .background(Color.Black)
                ) {
                    LinuxDisplay()

                    AnimatedVisibility(
                        visible = keyboardVisible,
                        enter = slideInVertically { it },
                        exit = slideOutVertically { it },
                        modifier = Modifier
                            .align(Alignment.BottomStart)
                            .imePadding()
                    ) {
                        ExtraKeysBar(
                            ctrlActive = ctrlActive,
                            altActive = altActive,
                            onModifierToggle = { key, active ->
                                if (key == "CTRL") {
                                    _ctrlActive.value = active
                                    if (NativeBridge.isLoaded()) {
                                        NativeBridge.sendKeyEvent(KeyEvent.KEYCODE_CTRL_LEFT, active)
                                    }
                                    ctrlOneShotPending = active
                                }
                                if (key == "ALT") {
                                    _altActive.value = active
                                    if (NativeBridge.isLoaded()) {
                                        NativeBridge.sendKeyEvent(KeyEvent.KEYCODE_ALT_LEFT, active)
                                    }
                                    altOneShotPending = active
                                }
                            }
                        )
                    }

                    // Translucent floating keyboard button — always visible
                    SmallFloatingActionButton(
                        onClick = { toggleKeyboard() },
                        modifier = Modifier
                            .align(Alignment.BottomEnd)
                            .padding(16.dp),
                        containerColor = MaterialTheme.colorScheme.primary.copy(alpha = 0.5f)
                    ) {
                        Icon(Icons.Default.Keyboard, contentDescription = "Toggle Keyboard")
                    }
                }
            }
        }
    }

    @Suppress("DEPRECATION")
    private fun View.hapticTap() {
        val constant = if (Build.VERSION.SDK_INT >= 30) {
            HapticFeedbackConstants.KEYBOARD_TAP
        } else {
            HapticFeedbackConstants.CONFIRM
        }
        performHapticFeedback(constant, HapticFeedbackConstants.FLAG_IGNORE_GLOBAL_SETTING)
    }

    @Composable
    fun ExtraKeysBar(
        ctrlActive: Boolean,
        altActive: Boolean,
        onModifierToggle: (key: String, active: Boolean) -> Unit,
    ) {
        val view = LocalView.current
        val regularKeys = listOf("ESC", "TAB", "↑", "↓", "←", "→")

        LazyRow(
            modifier = Modifier
                .fillMaxWidth()
                .background(Color.Black.copy(alpha = 0.5f))
                .padding(4.dp),
            horizontalArrangement = Arrangement.spacedBy(4.dp)
        ) {
            item {
                Button(
                    onClick = {
                        view.hapticTap()
                        forceShowKeyboard()
                    },
                    contentPadding = androidx.compose.foundation.layout.PaddingValues(horizontal = 8.dp, vertical = 4.dp),
                    colors = ButtonDefaults.buttonColors(containerColor = MaterialTheme.colorScheme.primary.copy(alpha = 0.7f))
                ) {
                    Icon(Icons.Default.Keyboard, contentDescription = "Show Keyboard", tint = Color.White)
                }
            }

            // CTRL — toggle modifier with visual state
            item {
                val bgColor = if (ctrlActive) Color(0xFF00BCD4) else Color.DarkGray
                Button(
                    onClick = {
                        view.hapticTap()
                        val newState = !ctrlActive
                        onModifierToggle("CTRL", newState)
                    },
                    contentPadding = androidx.compose.foundation.layout.PaddingValues(horizontal = 8.dp, vertical = 4.dp),
                    colors = ButtonDefaults.buttonColors(containerColor = bgColor)
                ) {
                    Text("CTRL", color = Color.White, style = MaterialTheme.typography.labelSmall,
                        fontWeight = if (ctrlActive) androidx.compose.ui.text.font.FontWeight.Bold else androidx.compose.ui.text.font.FontWeight.Normal)
                }
            }

            // ALT — toggle modifier with visual state
            item {
                val bgColor = if (altActive) Color(0xFFFF9800) else Color.DarkGray
                Button(
                    onClick = {
                        view.hapticTap()
                        val newState = !altActive
                        onModifierToggle("ALT", newState)
                    },
                    contentPadding = androidx.compose.foundation.layout.PaddingValues(horizontal = 8.dp, vertical = 4.dp),
                    colors = ButtonDefaults.buttonColors(containerColor = bgColor)
                ) {
                    Text("ALT", color = Color.White, style = MaterialTheme.typography.labelSmall,
                        fontWeight = if (altActive) androidx.compose.ui.text.font.FontWeight.Bold else androidx.compose.ui.text.font.FontWeight.Normal)
                }
            }

            items(regularKeys) { key ->
                // Arrows auto-repeat on long-press; other keys fire once.
                // Tap path stays identical to the original (fire on release);
                // press observation never consumes gestures (bar stays
                // scrollable, taps unaffected).
                val repeatable = key == "↑" || key == "↓" || key == "←" || key == "→"
                val keyInteractionSource = remember { MutableInteractionSource() }
                val keyScope = rememberCoroutineScope()
                var keyRepeatJob: Job? = remember { null }
                var keySuppressClick by remember { mutableStateOf(false) }
                LaunchedEffect(Unit) {
                    // Always drain so emissions never stall the button;
                    // repeat logic runs only for arrows.
                    keyInteractionSource.interactions.collect { interaction ->
                        if (!repeatable) return@collect
                        when (interaction) {
                                is PressInteraction.Press -> {
                                    keyRepeatJob?.cancel()
                                    keySuppressClick = false
                                    keyRepeatJob = keyScope.launch {
                                        delay(400)
                                        keySuppressClick = true
                                        while (true) {
                                            simulateKey(key)
                                            delay(50)
                                        }
                                    }
                                }
                                is PressInteraction.Release -> {
                                    keyRepeatJob?.cancel()
                                    keyRepeatJob = null
                                }
                                is PressInteraction.Cancel -> {
                                    keyRepeatJob?.cancel()
                                    keyRepeatJob = null
                                    keySuppressClick = false
                                }
                            }
                        }
                    }
                Button(
                    onClick = {
                        if (!repeatable) {
                            view.hapticTap()
                            simulateKey(key)
                        } else {
                            // Release after hold: repeats already fired.
                            // Quick tap: fire exactly once (as before).
                            keyRepeatJob?.cancel()
                            keyRepeatJob = null
                            if (keySuppressClick) keySuppressClick = false
                            else {
                                view.hapticTap()
                                simulateKey(key)
                            }
                        }
                    },
                    interactionSource = keyInteractionSource,
                    contentPadding = androidx.compose.foundation.layout.PaddingValues(horizontal = 8.dp, vertical = 4.dp),
                    colors = ButtonDefaults.buttonColors(containerColor = Color.DarkGray)
                ) {
                    Text(key, color = Color.White, style = MaterialTheme.typography.labelSmall)
                }
            }
        }
    }

    private fun simulateKey(key: String) {
        val keyCode = when(key) {
            "ESC" -> KeyEvent.KEYCODE_ESCAPE
            "TAB" -> KeyEvent.KEYCODE_TAB
            "↑" -> KeyEvent.KEYCODE_DPAD_UP
            "↓" -> KeyEvent.KEYCODE_DPAD_DOWN
            "←" -> KeyEvent.KEYCODE_DPAD_LEFT
            "→" -> KeyEvent.KEYCODE_DPAD_RIGHT
            else -> 0
        }
        if (keyCode != 0) {
            runIfNativeLoaded("simulateKey:$key") {
                NativeBridge.sendKeyEvent(keyCode, true)
                NativeBridge.sendKeyEvent(keyCode, false)
            }
        }
    }

    @Composable
    fun LinuxDisplay() {
        AndroidView(
            factory = { context ->
                Log.i("WinlandDiag", "LinuxDisplay: AndroidView Factory invoked")
                WaylandInputSurfaceView(context, ::releaseOneShotModifiers, { _ctrlActive.value }, { _altActive.value }).apply {
                    requestFocus()
                    setupLifecycle(this@DisplayActivity.lifecycleScope,
                        isForeground = { isActivityForeground },
                        onSurfaceCreated = { holder ->
                            Log.i("WinlandDiag", "surfaceCreated: Surface is ready, starting native init")

                            if (!NativeBridge.isLoaded()) {
                                handleNativeInitFailure("Native libraries are not loaded")
                                return@setupLifecycle
                            }

                            // --- [Winland OS: Pre-flight Environment Validation] ---
                            val status = withContext(Dispatchers.IO) {
                                ChrootInstaller.getChrootStatus(context, distroId)
                            }
                            if (!status.ready) {
                                val err = "Environment not ready: ${status.reason}"
                                Log.e("DisplayActivity", err)
                                withContext(Dispatchers.Main) {
                                    Toast.makeText(context, err, Toast.LENGTH_LONG).show()
                                }
                                handleNativeInitFailure(err)
                                return@setupLifecycle
                            }


                            if (isNativeBridgeInitialized) {
                                Log.i("WinlandDiag", "NativeBridge already initialized, rebinding surface...")
                                NativeBridge.rebindSurface(holder.surface)
                                NativeBridge.resumeRendering()
                                return@setupLifecycle
                            }

                            val nativeInitOk = withContext(Dispatchers.IO) {
                                NativeBridge.initWaylandConnection(holder.surface, this@DisplayActivity, distroId)
                            }
                            isNativeBridgeInitialized = nativeInitOk
                            Log.i("WinlandDiag", "NativeBridge.initWaylandConnection: result=$nativeInitOk")

                            if (nativeInitOk) {
                                val refreshRate = if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.R) {
                                    @Suppress("DEPRECATION")
                                    display?.mode?.refreshRate ?: 60f
                                } else {
                                    @Suppress("DEPRECATION")
                                    windowManager.defaultDisplay.refreshRate
                                }
                                NativeBridge.setRefreshRate(refreshRate)
                                android.util.Log.i("DisplayActivity", "Configured native refresh rate: $refreshRate Hz")

                                val prefs = context.getSharedPreferences("winland_settings", Context.MODE_PRIVATE)
                                NativeBridge.setScrollSensitivity(prefs.getFloat("scroll_sensitivity", 1.0f))
                                val inputPrefs = context.getSharedPreferences("winland_prefs", Context.MODE_PRIVATE)
                                NativeBridge.setInputMode(inputPrefs.getInt("input_mode_mask", 1))
                                if (didRequestGuestStart.compareAndSet(false, true)) {
                                    lifecycleScope.launch(Dispatchers.IO) {
                                        Log.i("WinlandDiag", "Guest Start: Waiting for Wayland socket probe...")

                                        var waited = 0
                                        while (!WinlandService.socketRuntimeReady && waited < 50) {
                                            delay(100)
                                            waited++
                                        }
                                        if (!WinlandService.socketRuntimeReady) {
                                            Log.w("WinlandDiag", "Guest Start: Runtime not ready after 5s, probing anyway")
                                        } else if (waited > 0) {
                                            Log.i("WinlandDiag", "Guest Start: Compositor runtime ready after ${waited * 100}ms")
                                        }

                                        val socketReady = waitForWaylandSocket(context.getUnifiedFilesDir().let { java.io.File(it) })

                                        if (socketReady) {
                                            var clientsConnected = NativeBridge.areClientsConnected()

                                            if (!clientsConnected && NativeBridge.wasSessionActive(context)) {
                                                Log.i("WinlandDiag", "Guest Start: Persistent flag shows session was active, retrying client check...")
                                                for (i in 1..5) {
                                                    delay(500)
                                                    clientsConnected = NativeBridge.areClientsConnected()
                                                    if (clientsConnected) {
                                                        Log.i("WinlandDiag", "Guest Start: Clients reconnected after ${i * 500}ms")
                                                        break
                                                    }
                                                }
                                            }

                                            if (clientsConnected) {
                                                Log.i("WinlandDiag", "Guest Start: Wayland clients already connected, desktop is running — skipping startChroot")
                                                // Compositor-owned XWayland: ensure it is up (idempotent).
                                                val x11Dir = context.getUnifiedFilesDir()
                                                NativeBridge.setX11SocketDir("$x11Dir/tmp")
                                                XwaylandManager.start(context, distroId)
                                                Log.i("WinlandDiag", "Guest Start: ensured compositor-owned XWayland display :0")
                                            } else {
                                                Log.i("WinlandDiag", "Guest Start: Socket detected! Booting Linux desktop ($distroId)...")
                                                // Compositor launches XWayland FIRST so the first
                                                // guest X11 app finds /tmp/.X11-unix/X0 ready.
                                                val x11Dir = context.getUnifiedFilesDir()
                                                NativeBridge.setX11SocketDir("$x11Dir/tmp")
                                                if (!XwaylandManager.start(context, distroId)) {
                                                    Log.e("WinlandDiag", "Guest Start: XwaylandManager.start failed")
                                                }
                                                val res = ChrootInstaller.startChroot(context, distroId, context.resources.displayMetrics.density)
                                                if (res.isFailure) {
                                                    val err = res.exceptionOrNull()
                                                    Log.e("WinlandDiag", "Guest Start: FAILED - ${err?.message}")
                                                    // Allow a later retry: without reset the
                                                    // one-shot flag blocks every future boot.
                                                    didRequestGuestStart.set(false)
                                                    withContext(Dispatchers.Main) {
                                                        Toast.makeText(context, "Linux Start Failed: ${err?.message}", Toast.LENGTH_LONG).show()
                                                    }
                                                } else {
                                                    Log.i("WinlandDiag", "Guest Start: desktop booted with compositor-owned XWayland display :0")
                                                }
                                            }
                                        } else {
                                            Log.e("WinlandDiag", "Guest Start: ABORTED - Wayland socket timeout")
                                            didRequestGuestStart.set(false)
                                            withContext(Dispatchers.Main) {
                                                Toast.makeText(context, "Graphics Bridge Timeout", Toast.LENGTH_LONG).show()
                                            }
                                        }
                                    }
                                }

                                withContext(Dispatchers.Main) {
                                    android.widget.Toast.makeText(context, "Wayland Engine Started", android.widget.Toast.LENGTH_SHORT).show()
                                }
                            } else {
                                handleNativeInitFailure("Failed to initialize Wayland native bridge")
                            }
                        },
                        onSurfaceDestroyed = {
                            runCatching {
                                NativeBridge.suspendRendering()
                            }.onFailure {
                                Log.w("DisplayActivity", "Immediate suspendRendering failed in surfaceDestroyed", it)
                            }
                        },
                        onSurfaceChanged = { _, format, width, height ->
                            android.util.Log.i("DisplayActivity", "com.winland.server: surfaceChanged format=$format width=$width height=$height")
                            // Geometry check: surface must equal the safe window
                            // bounds in every orientation (cutout mode NEVER).
                            // A mismatch here means touch mapping cannot be 1:1.
                            runCatching {
                                val bounds = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                                    windowManager.currentWindowMetrics.bounds
                                } else {
                                    @Suppress("DEPRECATION")
                                    val dm = DisplayMetrics()
                                    @Suppress("DEPRECATION")
                                    windowManager.defaultDisplay.getMetrics(dm)
                                    android.graphics.Rect(0, 0, dm.widthPixels, dm.heightPixels)
                                }
                                android.util.Log.i("DisplayActivity",
                                    "Geometry: window=${bounds.width()}x${bounds.height()} surface=${width}x${height}" +
                                    " match=${bounds.width() == width && bounds.height() == height}")
                            }
                            var leftInset = 0; var topInset = 0; var rightInset = 0; var bottomInset = 0
                            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                                val insets = window.decorView.rootWindowInsets
                                if (insets != null) {
                                    // Visibility-respecting insets: the desktop runs
                                    // fullscreen immersive (bars hidden), so
                                    // getInsetsIgnoringVisibility reports phantom
                                    // bar heights that do not match the visible
                                    // layout — subtracting them shifts taps
                                    // (e.g. slightly up in landscape).
                                    val sb = insets.getInsets(WindowInsets.Type.statusBars())
                                    leftInset = sb.left; topInset = sb.top
                                    rightInset = sb.right; bottomInset = sb.bottom
                                }
                            } else if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                                val cutout = window.decorView.rootWindowInsets?.displayCutout
                                if (cutout != null) {
                                    leftInset = cutout.safeInsetLeft; topInset = cutout.safeInsetTop
                                    rightInset = cutout.safeInsetRight
                                }
                            }
                            android.util.Log.i("DisplayActivity",
                                "Insets L=$leftInset T=$topInset R=$rightInset B=$bottomInset" +
                                " surface=${width}x${height}")
                            val metrics = DisplayMetrics()
                            @Suppress("DEPRECATION")
                            windowManager.defaultDisplay.getRealMetrics(metrics)
                            android.util.Log.i("DisplayActivity",
                                "DPI debug: wPx=${metrics.widthPixels} hPx=${metrics.heightPixels}" +
                                " xdpi=${metrics.xdpi} ydpi=${metrics.ydpi}" +
                                " rot=${windowManager.defaultDisplay.rotation}")
                            val physW = (width * 25.4f / metrics.xdpi).toInt().coerceAtLeast(1)
                            val physH = (height * 25.4f / metrics.ydpi).toInt().coerceAtLeast(1)
                            runIfNativeLoaded("onSurfaceChanged") {
                                NativeBridge.onSurfaceChanged(width, height, physW, physH)
                                // The SurfaceView is fullscreen at window origin:
                                // view pixels == surface pixels == output
                                // pixels, so no inset offset must be subtracted.
                                // Window insets (status bar/cutout) were shifting
                                // taps upward (hitting the option above). Force 0.
                                NativeBridge.setOffsets(0, 0)
                            }
                        }
                    )
                }
                },
            modifier = Modifier.fillMaxSize()
        )
    }

    private fun handleNativeInitFailure(message: String) {
        didRequestGuestStart.set(false)
        val diag = "com.winland.server: native init failure: $message"
        android.util.Log.e("DisplayActivity", diag)
        appendWaylandDiag(diag)
        // Do not try to show Toast if Activity is finishing
        if (!isFinishing && !isDestroyed) {
            runOnUiThread {
                Toast.makeText(this, message, Toast.LENGTH_LONG).show()
                finish()
            }
        }
    }

    private fun appendWaylandDiag(message: String) {
        runCatching {
            val tmpDir = File(filesDir, "tmp")
            if (!tmpDir.exists()) {
                tmpDir.mkdirs()
            }
            val logFile = File(tmpDir, "wayland-debug.txt")
            logFile.appendText("${System.currentTimeMillis()} $message\n")
        }
    }

    private fun setupClipboardListener() {
        if (!clipboardListenerRegistered) {
            clipboardManager.addPrimaryClipChangedListener(primaryClipChangedListener)
            clipboardListenerRegistered = true
        }
        // Catch clipboard copies that happened while the app was backgrounded.
        syncAndroidClipboardToWayland()
        // Flush a screenshot deferred while backgrounded.
        pendingShotPath?.let { p ->
            pendingShotPath = null
            publishScreenshot(java.io.File(p))
        }
    }

    private fun syncAndroidClipboardToWayland() {
        if (!isActivityForeground) return
        try {
            if (syncImageToWayland()) return
        } catch (e: Exception) {
            Log.w("DisplayActivity", "Clipboard image check on resume failed", e)
        }
        try {
            clipboardManager.primaryClip?.getItemAt(0)?.text?.let { text ->
                val value = text.toString()
                if (value != lastSyncedClipboardText && value.isNotEmpty()) {
                    lastSyncedClipboardText = value
                    Log.i("DisplayActivity", "Syncing Android clipboard to Wayland on resume len=${value.length}")
                    NativeBridge.sendClipboardTextToWayland(value)
                }
            }
        } catch (e: Exception) {
            Log.w("DisplayActivity", "Clipboard read on resume denied", e)
        }
    }

    private fun teardownClipboardListener() {
        if (clipboardListenerRegistered) {
            clipboardManager.removePrimaryClipChangedListener(primaryClipChangedListener)
            clipboardListenerRegistered = false
        }
    }

    private fun pollClipboardSync() {
        if (!isActivityForeground) return
        // Detect Android clipboard changes (catches copies while app is foreground).
        syncAndroidClipboardToWayland()
        val currentGen = try {
            NativeBridge.getWaylandClipboardGen()
        } catch (e: Exception) {
            lastClipboardGen
        }
        if (currentGen > lastClipboardGen) {
            lastClipboardGen = currentGen
            val text = try {
                NativeBridge.pollWaylandClipboard()
            } catch (e: Exception) {
                null
            }
            if (text != null && text.isNotEmpty()) {
                updateAndroidClipboard(text)
            }
        }
        // Staged desktop file (Linux file copy → Android ClipData).
        // Same foreground/polling discipline as text.
        try {
            val fileGen = NativeBridge.getClipboardFileGen()
            if (fileGen > lastClipboardFileGen) {
                lastClipboardFileGen = fileGen
                try {
                    NativeBridge.pollClipboardFile()
                } catch (e: Exception) {
                    null
                }?.let { publishClipboardFile(it) }
            }
        } catch (e: Exception) {
            Log.w("DisplayActivity", "Clipboard file poll failed", e)
        }
        pollHandler.postDelayed(clipboardPoller, 1000)
    }

    /**
     * Publish a native-staged desktop file as ClipData (content:// via
     * FileProvider). Payload is "mime\\npath". Skips silently on missing
     * file; suppresses the echo so our own clip isn't re-synced.
     */
    private fun publishClipboardFile(payload: String) {
        try {
            val nl = payload.indexOf('\n')
            if (nl <= 0) return
            val mime = payload.substring(0, nl)
            val path = payload.substring(nl + 1)
            if (!mime.startsWith("image/")) return
            val file = java.io.File(path)
            if (!file.isFile) {
                Log.w("DisplayActivity", "Clipboard staged file gone")
                return
            }
            val uri = androidx.core.content.FileProvider.getUriForFile(
                this, "${packageName}.fileprovider", file
            )
            suppressNextClipboardSync = true
            val clip = ClipData.newUri(contentResolver, "Wayland image", uri)
            clipboardManager.setPrimaryClip(clip)
            Log.i("DisplayActivity", "Clipboard file published mime=$mime size=${file.length()}")
            android.widget.Toast.makeText(this, "Image ready to paste", android.widget.Toast.LENGTH_SHORT).show()
        } catch (e: Exception) {
            Log.w("DisplayActivity", "Clipboard file publish failed", e)
            suppressNextClipboardSync = false
        }
    }

    private fun cleanupClipboardStaging() {
        try {
            java.io.File(cacheDir, "clipboard_staging").listFiles()?.forEach { it.delete() }
        } catch (e: Exception) {
            Log.w("DisplayActivity", "Clipboard staging cleanup failed", e)
        }
    }

    private fun pollImeSync() {
        if (!isActivityForeground) return
        val visible = try {
            NativeBridge.pollImeVisible()
        } catch (e: Exception) {
            return
        }
        if (visible != lastImeState) {
            lastImeState = visible
            if (visible) showSoftKeyboard() else hideSoftKeyboard()
        }
        pollHandler.postDelayed(imePoller, 200)
    }

    // This could be called from NativeBridge.onWaylandClipboardChanged
    fun updateAndroidClipboard(text: String) {
        runOnUiThread {
            if (text == lastSyncedClipboardText) {
                return@runOnUiThread
            }

            // Android security: Cannot set clipboard unless in foreground and focused.
            if (!isActivityForeground || !hasWindowFocus()) {
                Log.d("DisplayActivity", "Ignoring background clipboard update from Wayland")
                return@runOnUiThread
            }

            try {
                suppressNextClipboardSync = true
                lastSyncedClipboardText = text
                val clip = ClipData.newPlainText("Wayland", text)
                clipboardManager.setPrimaryClip(clip)
                Log.i("DisplayActivity", "Synced Wayland clipboard to Android")
            } catch (e: Exception) {
                Log.w("DisplayActivity", "Clipboard access denied (likely focus lost)", e)
                suppressNextClipboardSync = false
            }
        }
    }

    override fun onDestroy() {
        traceLifecycle("onDestroy") {
            clearCurrentActivityIfSelf()
            NativeBridge.setClipboardListener(null)
            teardownClipboardListener()
            super.onDestroy()
        }
    }

    override fun onStart() {
        traceLifecycle("onStart") {
            super.onStart()
            markAsCurrentActivity()
        }
    }

    override fun onResume() {
        traceLifecycle("onResume") {
            super.onResume()
            isActivityForeground = true
            markAsCurrentActivity()
            setupClipboardListener()
            pollHandler.post(clipboardPoller)
            pollHandler.post(imePoller)
            // resumeRendering() is idempotent — it only flips RENDERING_ACTIVE to true.
            // The compositor also checks egl_surface validity before actually drawing,
            // so this is safe to call even if the EGL surface isn't ready yet.
            // Needed here because surfaceCreated() does NOT always fire on resume
            // (Android may keep the Surface alive during background). Without this,
            // RENDERING_ACTIVE stays false from onStop() and the screen stays black.
            runCatching {
                NativeBridge.resumeRendering()
            }.onFailure {
                Log.w("DisplayActivity", "resumeRendering in onResume failed", it)
            }
        }
    }

    override fun onStop() {
        traceLifecycle("onStop") {
            isActivityForeground = false
            // Cancel any pending delayed boot: it must not run while
            // backgrounded (guest boot + Toast from background).
            activeView()?.cancelPendingBoot()
            pollHandler.removeCallbacks(clipboardPoller)
            pollHandler.removeCallbacks(imePoller)
            teardownClipboardListener()
            setNativeRenderingActiveAsync(active = false)
            clearCurrentActivityIfSelf()
            super.onStop()
        }
    }

    private fun setNativeRenderingActiveAsync(active: Boolean) {
        lifecycleScope.launch(Dispatchers.Default) {
            runCatching {
                if (active) {
                    NativeBridge.resumeRendering()
                } else {
                    NativeBridge.suspendRendering()
                }
            }.onFailure {
                Log.w("DisplayActivity", "Failed to toggle rendering state active=$active", it)
            }
        }
    }

    private fun markAsCurrentActivity() {
        currentActivityRef = WeakReference(this)
        Log.d("DisplayActivity", "Current activity attached")
    }

    private fun clearCurrentActivityIfSelf() {
        val current = currentActivityRef?.get()
        if (current === this) {
            currentActivityRef = null
            Log.d("DisplayActivity", "Current activity detached")
        }
    }

    private fun toggleKeyboard() {
        val imm = getSystemService(Context.INPUT_METHOD_SERVICE) as InputMethodManager
        val target = activeView() ?: window.decorView
        val decor = window.decorView
        val imeVisible = ViewCompat.getRootWindowInsets(decor)?.isVisible(WindowInsetsCompat.Type.ime()) == true
        if (imeVisible) {
            imm.hideSoftInputFromWindow(decor.windowToken, 0)
        } else {
            target.requestFocus()
            imm.showSoftInput(target, InputMethodManager.SHOW_IMPLICIT)
        }
    }

    // SHOW_FORCED is deprecated in API 33 but intentionally used here: the force-keyboard button
    // is specifically for use in games/apps that don't declare text fields, so forcing is correct.
    @Suppress("DEPRECATION")
    private fun forceShowKeyboard() {
        val imm = getSystemService(Context.INPUT_METHOD_SERVICE) as InputMethodManager
        val target = activeView() ?: window.decorView
        target.requestFocus()
        imm.showSoftInput(target, InputMethodManager.SHOW_FORCED)
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        android.util.Log.i("DisplayActivity", "onConfigurationChanged: ${newConfig.orientation}")
        // Re-apply: some OEMs reset window attributes on rotation.
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            window.attributes.layoutInDisplayCutoutMode =
                WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_NEVER
        }
        if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.R) {
            window.insetsController?.let {
                it.hide(android.view.WindowInsets.Type.statusBars() or android.view.WindowInsets.Type.navigationBars())
                it.systemBarsBehavior = WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            }
        }
    }

    private fun isModifierKey(keyCode: Int): Boolean = keyCode in listOf(
        KeyEvent.KEYCODE_CTRL_LEFT, KeyEvent.KEYCODE_CTRL_RIGHT,
        KeyEvent.KEYCODE_ALT_LEFT, KeyEvent.KEYCODE_ALT_RIGHT,
        KeyEvent.KEYCODE_SHIFT_LEFT, KeyEvent.KEYCODE_SHIFT_RIGHT,
        KeyEvent.KEYCODE_META_LEFT, KeyEvent.KEYCODE_META_RIGHT,
        KeyEvent.KEYCODE_SYM, KeyEvent.KEYCODE_FUNCTION
    )

    override fun onKeyDown(keyCode: Int, event: KeyEvent?): Boolean {
        runIfNativeLoaded("onKeyDown:$keyCode") {
            NativeBridge.sendKeyEvent(keyCode, true)
        }
        return super.onKeyDown(keyCode, event)
    }

    override fun onKeyUp(keyCode: Int, event: KeyEvent?): Boolean {
        runIfNativeLoaded("onKeyUp:$keyCode") {
            NativeBridge.sendKeyEvent(keyCode, false)
        }

        if (ctrlOneShotPending && !isModifierKey(keyCode)) {
            ctrlOneShotPending = false
            _ctrlActive.value = false
            if (NativeBridge.isLoaded()) {
                NativeBridge.sendKeyEvent(KeyEvent.KEYCODE_CTRL_LEFT, false)
            }
        }
        if (altOneShotPending && !isModifierKey(keyCode)) {
            altOneShotPending = false
            _altActive.value = false
            if (NativeBridge.isLoaded()) {
                NativeBridge.sendKeyEvent(KeyEvent.KEYCODE_ALT_LEFT, false)
            }
        }

        return super.onKeyUp(keyCode, event)
    }

    private fun releaseOneShotModifiers() {
        if (ctrlOneShotPending) {
            ctrlOneShotPending = false
            runOnUiThread { _ctrlActive.value = false }
            if (NativeBridge.isLoaded()) {
                NativeBridge.sendKeyEvent(KeyEvent.KEYCODE_CTRL_LEFT, false)
            }
        }
        if (altOneShotPending) {
            altOneShotPending = false
            runOnUiThread { _altActive.value = false }
            if (NativeBridge.isLoaded()) {
                NativeBridge.sendKeyEvent(KeyEvent.KEYCODE_ALT_LEFT, false)
            }
        }
    }

    @android.annotation.SuppressLint("ClickableViewAccessibility")
    private class WaylandInputSurfaceView(context: Context, private val onImeCommit: () -> Unit, private val ctrlActive: () -> Boolean, private val altActive: () -> Boolean) : SurfaceView(context) {
        companion object {
            private const val MOUSE_POINTER_ID = -1

            private fun charToKeyCode(ch: Char): Int? = when (ch.uppercaseChar()) {
                'A' -> KeyEvent.KEYCODE_A; 'B' -> KeyEvent.KEYCODE_B
                'C' -> KeyEvent.KEYCODE_C; 'D' -> KeyEvent.KEYCODE_D
                'E' -> KeyEvent.KEYCODE_E; 'F' -> KeyEvent.KEYCODE_F
                'G' -> KeyEvent.KEYCODE_G; 'H' -> KeyEvent.KEYCODE_H
                'I' -> KeyEvent.KEYCODE_I; 'J' -> KeyEvent.KEYCODE_J
                'K' -> KeyEvent.KEYCODE_K; 'L' -> KeyEvent.KEYCODE_L
                'M' -> KeyEvent.KEYCODE_M; 'N' -> KeyEvent.KEYCODE_N
                'O' -> KeyEvent.KEYCODE_O; 'P' -> KeyEvent.KEYCODE_P
                'Q' -> KeyEvent.KEYCODE_Q; 'R' -> KeyEvent.KEYCODE_R
                'S' -> KeyEvent.KEYCODE_S; 'T' -> KeyEvent.KEYCODE_T
                'U' -> KeyEvent.KEYCODE_U; 'V' -> KeyEvent.KEYCODE_V
                'W' -> KeyEvent.KEYCODE_W; 'X' -> KeyEvent.KEYCODE_X
                'Y' -> KeyEvent.KEYCODE_Y; 'Z' -> KeyEvent.KEYCODE_Z
                else -> null
            }
        }
        private var lastMoveDispatchUptimeMs: Long = 0L
        private var surfaceJob: Job? = null
        /** Cancel a pending delayed surfaceCreated boot (called from Activity.onStop). */
        fun cancelPendingBoot() {
            surfaceJob?.cancel()
            surfaceJob = null
        }
        private var androidPointerHidden = false
        private var cachedInputModeMask: Int = 1

        private val mainHandler = android.os.Handler(context.mainLooper)

        private val LONG_PRESS_MS = 400L
        private val LONG_PRESS_MOVE_THRESHOLD_PX = 20f
        // Tap-drag latch (trackpad): a tap followed quickly by touch+move
        // becomes a drag immediately, without the 400ms dwell. Preserves
        // free cursor moves (no preceding tap) and tap-to-click.
        private val TAP_DRAG_WINDOW_MS = 300L
        private val TAP_DRAG_SLOP_PX = 8f
        private var lastTapUpTimeMs: Long = 0L

        private enum class GestureState {
            IDLE,
            TAP_PENDING,
            DRAG_ACTIVE,
            MOVING
        }

        private var gestureState = GestureState.IDLE
        private var primaryPointerId = -1
        private var primaryDownX = 0f
        private var primaryDownY = 0f
        private var lastDragX = 0f
        private var lastDragY = 0f

        private val longPressRunnable = Runnable {
            if (gestureState != GestureState.TAP_PENDING) return@Runnable
            Log.d("TrackpadDiag", "DWELL elapsed=400ms state=TAP_PENDING mode=$cachedInputModeMask -> DRAG_ACTIVE")
            gestureState = GestureState.DRAG_ACTIVE
        }

        private val inputModePrefsListener = SharedPreferences.OnSharedPreferenceChangeListener { prefs, key ->
            if (key == "input_mode_mask") {
                cachedInputModeMask = prefs.getInt("input_mode_mask", 1)
                val mode = cachedInputModeMask
                if (mode == 4 && Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
                    pointerIcon = PointerIcon.getSystemIcon(context, PointerIcon.TYPE_NULL)
                    androidPointerHidden = true
                } else if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
                    pointerIcon = null
                    androidPointerHidden = false
                }
            }
        }

        init {
            holder.setFormat(android.graphics.PixelFormat.RGBA_8888)
            isFocusable = true
            isFocusableInTouchMode = true
            setActiveView(this)
            val prefs = context.getSharedPreferences("winland_prefs", Context.MODE_PRIVATE)
            prefs.registerOnSharedPreferenceChangeListener(inputModePrefsListener)
            cachedInputModeMask = prefs.getInt("input_mode_mask", 1)
            val initialMode = cachedInputModeMask
            if (initialMode == 4 && Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
                pointerIcon = PointerIcon.getSystemIcon(context, PointerIcon.TYPE_NULL)
                androidPointerHidden = true
            }
        }

        private fun reapplyPointerIcon() {
            val currentMode = cachedInputModeMask
            if (currentMode == 4 && Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
                if (!androidPointerHidden) {
                    pointerIcon = PointerIcon.getSystemIcon(context, PointerIcon.TYPE_NULL)
                    androidPointerHidden = true
                }
            } else if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N && androidPointerHidden) {
                pointerIcon = null
                androidPointerHidden = false
            }
        }

        fun setupLifecycle(
            lifecycleScope: androidx.lifecycle.LifecycleCoroutineScope,
            isForeground: () -> Boolean,
            onSurfaceCreated: suspend (holder: SurfaceHolder) -> Unit,
            onSurfaceChanged: (holder: SurfaceHolder, format: Int, width: Int, height: Int) -> Unit,
            onSurfaceDestroyed: () -> Unit
        ) {
            holder.addCallback(object : SurfaceHolder.Callback {
                override fun surfaceCreated(holder: SurfaceHolder) {
                    Log.i("DisplayActivity", "com.winland.server: surfaceCreated (setupLifecycle)")
                    setActiveView(this@WaylandInputSurfaceView)
                    surfaceJob?.cancel()
                    holder.setFormat(android.graphics.PixelFormat.RGBA_8888)
                    surfaceJob = lifecycleScope.launch(Dispatchers.Main) {
                        delay(300)
                        // Never boot while backgrounded: surfaceCreated can
                        // outlive visibility (rotation/background within 300ms).
                        if (!isForeground()) {
                            Log.w("DisplayActivity", "surfaceCreated coroutine: not foreground, skipping")
                            return@launch
                        }
                        if (!holder.surface.isValid) {
                            Log.w("DisplayActivity", "surfaceCreated coroutine: Surface is no longer valid, skipping")
                            return@launch
                        }
                        onSurfaceCreated(holder)
                    }
                }
                override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
                    onSurfaceChanged(holder, format, width, height)
                    reapplyPointerIcon()
                }
                override fun surfaceDestroyed(holder: SurfaceHolder) {
                    Log.w("DisplayActivity", "com.winland.server: surfaceDestroyed (setupLifecycle)")
                    surfaceJob?.cancel()
                    surfaceJob = null
                    onSurfaceDestroyed()
                    setActiveView(null)
                }
            })
        }

        @android.annotation.SuppressLint("ClickableViewAccessibility")
        override fun onTouchEvent(event: android.view.MotionEvent): Boolean {
            if (!holder.surface.isValid) {
                return true
            }

            val actionMasked = event.actionMasked

            // BT external touchpad click: only in Touchpad mode (value 4).
            // Android reports BT touchpads/mice as SOURCE_MOUSE.
            val touchpadMode = cachedInputModeMask == 4
            if (touchpadMode && event.isFromSource(InputDevice.SOURCE_MOUSE) && NativeBridge.isLoaded()) {
                val i = event.actionIndex
                val x = event.getX(i)
                val y = event.getY(i)
                val button = when {
                    event.getButtonState() and android.view.MotionEvent.BUTTON_SECONDARY != 0 -> 0x111
                    event.getButtonState() and android.view.MotionEvent.BUTTON_TERTIARY != 0 -> 0x112
                    else -> 0x110
                }
                NativeBridge.sendMouseClick(actionMasked, x, y, button)
                if (actionMasked == android.view.MotionEvent.ACTION_UP) {
                    parent?.requestDisallowInterceptTouchEvent(false)
                }
                return true
            }

            // Two-finger right-click: forward second finger to Rust state machine.
            // The was_armed logic in route_touch handles the context-menu trigger.
            if (actionMasked == android.view.MotionEvent.ACTION_POINTER_DOWN
                && event.pointerCount >= 2
            ) {
                if (gestureState == GestureState.TAP_PENDING || gestureState == GestureState.DRAG_ACTIVE) {
                    mainHandler.removeCallbacks(longPressRunnable)
                }
                if (NativeBridge.isLoaded()) {
                    val i = event.actionIndex
                    val pointerId = event.getPointerId(i)
                    val x = event.getX(i)
                    val y = event.getY(i)
                    NativeBridge.sendTouchEvent(
                        android.view.MotionEvent.ACTION_POINTER_DOWN,
                        pointerId, x, y
                    )
                }
                return true
            }

            when (actionMasked) {
                android.view.MotionEvent.ACTION_DOWN -> {
                    parent?.requestDisallowInterceptTouchEvent(true)
                    requestFocus()
                    val i = event.actionIndex
                    val pointerId = event.getPointerId(i)
                    val x = event.getX(i)
                    val y = event.getY(i)

                    gestureState = GestureState.TAP_PENDING
                    primaryPointerId = pointerId
                    primaryDownX = x
                    primaryDownY = y
                    lastDragX = x
                    lastDragY = y

                    if (NativeBridge.isLoaded()) {
                        NativeBridge.sendTouchEvent(actionMasked, pointerId, x, y)
                    }
                    Log.d("TrackpadDiag", "DOWN mode=$cachedInputModeMask xy=($x,$y) state->TAP_PENDING")
                    mainHandler.postDelayed(longPressRunnable, LONG_PRESS_MS)
                }

                android.view.MotionEvent.ACTION_MOVE -> {
                    if (gestureState == GestureState.TAP_PENDING) {
                        var maxDist2 = 0f
                        for (i in 0 until event.pointerCount) {
                            val pid = event.getPointerId(i)
                            if (pid == primaryPointerId) {
                                val dx = event.getX(i) - primaryDownX
                                val dy = event.getY(i) - primaryDownY
                                val d2 = dx * dx + dy * dy
                                if (d2 > maxDist2) maxDist2 = d2
                            }
                        }
                        val trackpadMode = cachedInputModeMask == 2
                        val nowMs = android.os.SystemClock.uptimeMillis()
                        if (trackpadMode && nowMs - lastTapUpTimeMs <= TAP_DRAG_WINDOW_MS
                            && maxDist2 > TAP_DRAG_SLOP_PX * TAP_DRAG_SLOP_PX) {
                            // Tap-then-touch-and-move: immediate drag, no dwell.
                            // The DOWN already sent stays valid; no CANCEL.
                            mainHandler.removeCallbacks(longPressRunnable)
                            Log.d("TrackpadDiag", "MOVE TAP_PENDING tap-drag LATCH dist2=$maxDist2 -> DRAG_ACTIVE (no dwell)")
                            gestureState = GestureState.DRAG_ACTIVE
                        } else {
                            var movedEnough = false
                            if (maxDist2 > LONG_PRESS_MOVE_THRESHOLD_PX * LONG_PRESS_MOVE_THRESHOLD_PX) {
                                movedEnough = true
                            }
                            if (movedEnough) {
                                Log.d("TrackpadDiag", "MOVE TAP_PENDING dist2_over_400px2 mode=$cachedInputModeMask -> MOVING (CANCEL sent)")
                                mainHandler.removeCallbacks(longPressRunnable)
                            if (NativeBridge.isLoaded()) {
                                NativeBridge.sendTouchEvent(
                                    android.view.MotionEvent.ACTION_CANCEL,
                                    primaryPointerId, primaryDownX, primaryDownY
                                )
                            }
                            for (i in 0 until event.pointerCount) {
                                val pid = event.getPointerId(i)
                                if (pid == primaryPointerId) {
                                    lastDragX = event.getX(i)
                                    lastDragY = event.getY(i)
                                }
                            }
                            gestureState = GestureState.MOVING
                        }
                        } // end else (no tap-drag latch): legacy 20px path above
                    }

                    if (gestureState == GestureState.DRAG_ACTIVE) {
                        for (i in 0 until event.pointerCount) {
                            val pid = event.getPointerId(i)
                            if (pid == primaryPointerId) {
                                if (NativeBridge.isLoaded()) {
                                    NativeBridge.sendTouchEvent(
                                        android.view.MotionEvent.ACTION_MOVE,
                                        pid, event.getX(i), event.getY(i)
                                    )
                                }
                            }
                        }
                    } else if (gestureState == GestureState.MOVING) {
                        for (i in 0 until event.pointerCount) {
                            val pid = event.getPointerId(i)
                            if (pid == primaryPointerId) {
                                val dx = event.getX(i) - lastDragX
                                val dy = event.getY(i) - lastDragY
                                lastDragX = event.getX(i)
                                lastDragY = event.getY(i)
                                if (NativeBridge.isLoaded()) {
                                    val now = (SystemClock.uptimeMillis() and 0x7FFFFFFF).toInt()
                                    NativeBridge.sendRelativeMotion(dx, dy, now)
                                }
                            }
                        }
                    }
                }

                android.view.MotionEvent.ACTION_POINTER_UP -> {
                    if (NativeBridge.isLoaded()) {
                        val i = event.actionIndex
                        val pointerId = event.getPointerId(i)
                        val x = event.getX(i)
                        val y = event.getY(i)
                        NativeBridge.sendTouchEvent(
                            android.view.MotionEvent.ACTION_POINTER_UP,
                            pointerId, x, y
                        )
                    }
                }

                android.view.MotionEvent.ACTION_UP -> {
                    mainHandler.removeCallbacks(longPressRunnable)
                    val i = event.actionIndex
                    val pointerId = event.getPointerId(i)
                    val x = event.getX(i)
                    val y = event.getY(i)
                    val upDx = x - primaryDownX
                    val upDy = y - primaryDownY
                    Log.d("TrackpadDiag", "UP state=$gestureState dist2=${upDx * upDx + upDy * upDy} mode=$cachedInputModeMask")
                    if (NativeBridge.isLoaded()) {
                        when (gestureState) {
                            GestureState.MOVING -> {
                                Log.d("TrackpadDiag", "UP action=silent (MOVING, CANCEL already sent)")
                                // CANCEL already cleared Rust state; RelativeMotion handles cursor.
                                // Sending UP would generate a fake tap in Rust.
                            }
                            GestureState.DRAG_ACTIVE -> {
                                val dx = x - primaryDownX
                                val dy = y - primaryDownY
                                if (dx * dx + dy * dy > LONG_PRESS_MOVE_THRESHOLD_PX * LONG_PRESS_MOVE_THRESHOLD_PX) {
                                    Log.d("TrackpadDiag", "UP action=normal-UP (was real drag)")
                                    // Was a real drag: send normal UP to release held button
                                    NativeBridge.sendTouchEvent(actionMasked, pointerId, x, y)
                                } else {
                                    val trackpadMode = cachedInputModeMask == 2
                                    Log.d("TrackpadDiag", "UP action=stationary-lift trackpadMode=$trackpadMode")
                                    if (trackpadMode) {
                                        // Stationary long-press + lift in Trackpad → LEFT click
                                        NativeBridge.sendTouchEvent(
                                            android.view.MotionEvent.ACTION_CANCEL, pointerId, x, y
                                        )
                                        val now = (SystemClock.uptimeMillis() and 0x7FFFFFFF).toInt()
                                        NativeBridge.sendTrackpadClick(1, 0x110, now)
                                        NativeBridge.sendTrackpadClick(0, 0x110, now)
                                    } else {
                                        // Touch mode: normal UP, Rust handles it (Armed → swallow)
                                        NativeBridge.sendTouchEvent(actionMasked, pointerId, x, y)
                                    }
                                }
                            }
                            else -> {
                                // TAP_PENDING tap completed: stamp for tap-drag latch window.
                                if (gestureState == GestureState.TAP_PENDING) {
                                    lastTapUpTimeMs = android.os.SystemClock.uptimeMillis()
                                    Log.d("TrackpadDiag", "UP tap stamped for latch window")
                                }
                                NativeBridge.sendTouchEvent(actionMasked, pointerId, x, y)
                            }
                        }
                    }
                    gestureState = GestureState.IDLE
                    parent?.requestDisallowInterceptTouchEvent(false)
                    performClick()
                }

                android.view.MotionEvent.ACTION_CANCEL -> {
                    mainHandler.removeCallbacks(longPressRunnable)
                    gestureState = GestureState.IDLE
                    parent?.requestDisallowInterceptTouchEvent(false)
                    for (i in 0 until event.pointerCount) {
                        val pointerId = event.getPointerId(i)
                        val x = event.getX(i)
                        val y = event.getY(i)
                        if (NativeBridge.isLoaded()) {
                            NativeBridge.sendTouchEvent(android.view.MotionEvent.ACTION_CANCEL,
                                pointerId, x, y)
                        }
                    }
                }
            }
            return true
        }

        override fun onGenericMotionEvent(event: android.view.MotionEvent): Boolean {
            if (!holder.surface.isValid || !NativeBridge.isLoaded()) {
                return super.onGenericMotionEvent(event)
            }
            val touchpadMode = cachedInputModeMask == 4
            if (!touchpadMode) return super.onGenericMotionEvent(event)
            if (event.isFromSource(InputDevice.SOURCE_MOUSE)) {
                when (event.actionMasked) {
                    android.view.MotionEvent.ACTION_HOVER_MOVE -> {
                        val x = event.getX(event.actionIndex)
                        val y = event.getY(event.actionIndex)
                        val now = (SystemClock.uptimeMillis() and 0x7FFFFFFF).toInt()
                        NativeBridge.sendMousePosition(x, y, now)
                        return true
                    }
                    android.view.MotionEvent.ACTION_SCROLL -> {
                        val vScroll = event.getAxisValue(android.view.MotionEvent.AXIS_VSCROLL)
                        val hScroll = event.getAxisValue(android.view.MotionEvent.AXIS_HSCROLL)
                        if (vScroll != 0f || hScroll != 0f) {
                            val now = (SystemClock.uptimeMillis() and 0x7FFFFFFF).toInt()
                            NativeBridge.sendRelativeMotion(hScroll * 40f, vScroll * -40f, now)
                        }
                        return true
                    }
                }
            }
            return super.onGenericMotionEvent(event)
        }

        override fun onDetachedFromWindow() {
            clearActiveViewIf(this)
            context.getSharedPreferences("winland_prefs", Context.MODE_PRIVATE)
                .unregisterOnSharedPreferenceChangeListener(inputModePrefsListener)
            super.onDetachedFromWindow()
        }

        override fun onCheckIsTextEditor(): Boolean = true

        override fun performClick(): Boolean {
            super.performClick()
            return true
        }

        override fun onCreateInputConnection(outAttrs: EditorInfo): InputConnection {
            outAttrs.inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_MULTI_LINE
            outAttrs.imeOptions = EditorInfo.IME_ACTION_NONE

            return object : BaseInputConnection(this, false) {
                override fun commitText(text: CharSequence?, newCursorPosition: Int): Boolean {
                    if (!text.isNullOrEmpty() && NativeBridge.isLoaded()) {
                        val str = text.toString()
                        val ctrl = ctrlActive()
                        val alt = altActive()

                        if ((ctrl || alt) && str.length == 1 && str[0].isLetter()) {
                            val keyCode = charToKeyCode(str[0])
                            if (keyCode != null) {
                                if (ctrl) NativeBridge.sendKeyEvent(KeyEvent.KEYCODE_CTRL_LEFT, true)
                                if (alt) NativeBridge.sendKeyEvent(KeyEvent.KEYCODE_ALT_LEFT, true)
                                NativeBridge.sendKeyEvent(keyCode, true)
                                NativeBridge.sendKeyEvent(keyCode, false)
                                if (alt) NativeBridge.sendKeyEvent(KeyEvent.KEYCODE_ALT_LEFT, false)
                                if (ctrl) NativeBridge.sendKeyEvent(KeyEvent.KEYCODE_CTRL_LEFT, false)
                                onImeCommit()
                                return true
                            }
                        }

                        NativeBridge.sendTextInput(str)
                    }
                    onImeCommit()
                    return true
                }

                override fun setComposingText(text: CharSequence?, newCursorPosition: Int): Boolean {
                    if (!text.isNullOrEmpty() && NativeBridge.isLoaded()) {
                        NativeBridge.sendTextInput(text.toString())
                    }
                    return true
                }

                override fun deleteSurroundingText(beforeLength: Int, afterLength: Int): Boolean {
                    if (beforeLength > 0) {
                        if (NativeBridge.isLoaded()) {
                            NativeBridge.sendTextInput("\b")
                        }
                    }
                    return true
                }

                override fun sendKeyEvent(event: KeyEvent): Boolean {
                    if (NativeBridge.isLoaded()) {
                        NativeBridge.sendKeyEvent(event.keyCode, event.action == KeyEvent.ACTION_DOWN)
                    }
                    if (event.action == KeyEvent.ACTION_UP) {
                        onImeCommit()
                    }
                    return true
                }
            }
        }
    }
    private suspend fun waitForWaylandSocket(filesDir: File): Boolean {
        val socketPath = File(filesDir, "tmp/wayland-0")
        Log.i("WinlandDiag", "waitForWaylandSocket: Probing path=${socketPath.absolutePath}")
        
        repeat(150) { i ->
            val exists = socketPath.exists()
            val isSock = isUnixSocket(socketPath)
            
            if (exists || isSock) {
                Log.i("WinlandDiag", "waitForWaylandSocket: SUCCESS at iteration $i! exists=$exists, isSock=$isSock")
                return true
            }
            if (i % 20 == 0) {
                Log.d("WinlandDiag", "waitForWaylandSocket: Still waiting... iter=$i")
            }
            delay(100)
        }
        
        val finalExists = socketPath.exists()
        val finalIsSock = isUnixSocket(socketPath)
        Log.e("WinlandDiag", "waitForWaylandSocket: TIMEOUT! exists=$finalExists, isSock=$finalIsSock")
        return finalExists || finalIsSock
    }

    private fun isUnixSocket(file: File): Boolean {
        return try {
            val stat = Os.lstat(file.absolutePath)
            OsConstants.S_ISSOCK(stat.st_mode)
        } catch (_: ErrnoException) {
            false
        } catch (_: Exception) {
            false
        }
    }
}
