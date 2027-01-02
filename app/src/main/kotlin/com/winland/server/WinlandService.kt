package com.winland.server

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.Manifest
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import android.os.SystemClock
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.lifecycle.LifecycleService
import androidx.lifecycle.lifecycleScope
import com.winland.server.desktop.WinlandDesktopActivity
import com.winland.server.engine.BluetoothLinkPublisher
import com.winland.server.engine.MesaKgslLayer
import com.winland.server.engine.NetworkLinkPublisher
import com.winland.server.engine.PipeWireAudioBridge
import com.winland.server.engine.SessionStager
import com.winland.server.engine.VideoDecodeBridge
import com.winland.server.engine.WinlandCameraBridge
import com.winland.server.anland.CompositorMode
import com.winland.server.utils.getUnifiedFilesDir
import com.winland.server.utils.getUnifiedRootfsDir
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File

class WinlandService : LifecycleService() {

    private val TAG = "WinlandService"
    private lateinit var cameraBridge: WinlandCameraBridge
    private var networkLink: NetworkLinkPublisher? = null
    private var bluetoothLink: BluetoothLinkPublisher? = null
    private var pipeWire: PipeWireAudioBridge? = null
    private var pipeWireReady = false
    private var videoDecode: VideoDecodeBridge? = null
    private var wakeLock: PowerManager.WakeLock? = null

    @Volatile
    private var runtimeStarted = false

    companion object {
        @Volatile
        var socketRuntimeReady = false
            private set
    }

    /**
     * The distro the dashboard selected, clamped to what the catalog still
     * ships. An upgrade from the old Ubuntu install leaves a stale preference;
     * without this the service would provision sockets for a rootfs that no
     * longer exists.
     */
    private fun currentDistroId(): String {
        val id = getSharedPreferences("winland_prefs", MODE_PRIVATE)
            .getString("active_distro_id", null)
        return id?.takeIf { candidate ->
            DistroCatalog.supportedDistros.any { it.id == candidate }
        } ?: "debian"
    }

    /**
     * The distro the desktop was told to boot, recorded by the Run path. The
     * preference only picks the terminal's distro and must not steer the service.
     */
    private fun bootDistroId(): String {
        val id = runCatching { File(getUnifiedFilesDir(), "active-distro").readText().trim() }
            .getOrDefault("")
        return id.takeIf { candidate ->
            candidate.isNotEmpty() && DistroCatalog.supportedDistros.any { it.id == candidate }
        } ?: currentDistroId()
    }

    /**
     * Distro for this start request. The dashboard passes it explicitly because
     * this service lives in the main process: its SharedPreferences instance can
     * still hold the previous distro after a switch made in the dashboard.
     */
    private fun requestedDistroId(intent: Intent?): String {
        val id = intent?.getStringExtra("distro_id")
        return id?.takeIf { candidate ->
            DistroCatalog.supportedDistros.any { it.id == candidate }
        } ?: bootDistroId()
    }

    private inline fun <T> traceLifecycle(name: String, block: () -> T): T {
        val start = SystemClock.elapsedRealtime()
        Log.i(TAG, "$name start")
        return try {
            block()
        } finally {
            val elapsed = SystemClock.elapsedRealtime() - start
            Log.i(TAG, "$name end (${elapsed}ms)")
        }
    }

    override fun onCreate() {
        traceLifecycle("onCreate") {
            super.onCreate()
            Log.i(TAG, "WinlandService Created")
            RemovableDrives.start(this, android.os.Handler(android.os.Looper.getMainLooper()))
            val activeDistroId = bootDistroId()
            val anland = CompositorMode.isAnlandReady(this)
            val ok = try {
                if (anland) false else NativeBridge.ensureSocketRuntime(this, activeDistroId)
            } catch (t: Throwable) {
                Log.e(TAG, "ensureSocketRuntime onCreate failed", t)
                false
            }
            socketRuntimeReady = ok
            Log.i(TAG, "ensureSocketRuntime onCreate result=$ok (distro=$activeDistroId)")
        }
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        return traceLifecycle("onStartCommand") {
            super.onStartCommand(intent, flags, startId)

            // Must be called quickly after startForegroundService() to avoid system kill.
            val notification = createNotification()
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
                // The microphone type keeps the RECORD_AUDIO app-op (mode
                // "foreground") satisfied while the desktop is in the
                // background; without it the mic bridge is silenced.
                // On a fresh install RECORD_AUDIO is not granted yet
                // (the request is still in flight) and including the
                // microphone type throws SecurityException, killing
                // the process on every first launch. Degrade to
                // specialUse only until the permission is granted;
                // the next startForeground call after the grant (e.g.
                // the next Run) upgrades the type automatically.
                val hasMicPermission =
                    checkSelfPermission(Manifest.permission.RECORD_AUDIO) ==
                        PackageManager.PERMISSION_GRANTED
                val fgType = if (hasMicPermission) {
                    ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE or
                        ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE
                } else {
                    ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE
                }
                try {
                    startForeground(1, notification, fgType)
                } catch (e: SecurityException) {
                    Log.w(TAG, "startForeground types=$fgType denied, retrying specialUse only", e)
                    try {
                        startForeground(
                            1, notification,
                            ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE
                        )
                    } catch (e2: Exception) {
                        Log.e(TAG, "startForeground denied even for specialUse; stopping service", e2)
                        stopSelf(startId)
                    }
                }
            } else {
                startForeground(1, notification)
            }

            // Acquire partial wake lock to keep the process alive across Activity restarts.
            acquireWakeLock()

            // USB: keep the Android usbfs fds alive and serve them to the
            // guest over the abstract socket. The dashboard's USB button and
            // every attach broadcast land here.
            UsbBroker.start(this)

            if (intent?.action == UsbBroker.ACTION_REQUEST) {
                UsbBroker.requestAll()
            }

            // Update compositor XKB config for current distro (compositor may already be running).
            val activeDistroId = requestedDistroId(intent)

            // Stage the session launcher and USB shim BEFORE the guest session
            // starts. The coroutine below also refreshes them, but a Run can
            // reach startplasma first and inherit a stale LD_PRELOAD without
            // the shim (which makes libusb fail with "unable to initialize
            // usb spec"). This copy is a few small files, so do it inline.
            stageSessionFiles(File(getUnifiedRootfsDir(activeDistroId)))

            // The Anland relay/broker now lives inside Portal's Rust engine
            // (libwinland_desktop.so android_main) when the WinlandDesktopActivity host
            // starts. Do NOT start the legacy host daemon: it would bind the
            // same display.sock and the Rust broker would fail with EADDRINUSE.

            val anland = CompositorMode.isAnlandReady(this)
            val ok = try {
                if (anland) false else NativeBridge.ensureSocketRuntime(this, activeDistroId)
            } catch (t: Throwable) {
                Log.e(TAG, "ensureSocketRuntime onStartCommand failed", t)
                false
            }
            socketRuntimeReady = ok
            Log.i(TAG, "ensureSocketRuntime onStartCommand result=$ok (distro=$activeDistroId)")

            // Publish DNS/routes/WiFi into the guest rootfs. Without this the
            // guest has no resolv.conf and apt/browsers cannot resolve names.
            startNetworkLink(activeDistroId)

            // A Run can switch distro while this service is still alive, so the
            // one-time setup below does not happen again. Record the audio
            // transport that is actually running in the newly selected rootfs;
            // otherwise its guest apps read a stale /etc/winland-audio.
            if (runtimeStarted) {
                setGuestAudioMode(
                    File(getUnifiedRootfsDir(activeDistroId)),
                    if (pipeWireReady) "pipewire" else "pulse"
                )
            }

            if (!runtimeStarted) {
                runtimeStarted = true
                lifecycleScope.launch(Dispatchers.Default) {
                    try {
                        if (anland) {
                            Log.i(TAG, "Anland transport: skipping in-process compositor runtime")
                        } else if (!NativeBridge.awaitLibrariesLoaded()) {
                            Log.e(TAG, "Native libraries not loaded; service running in degraded mode")
                        }
                        // Audio/camera: prefer the PipeWire stack (its clients are
                        // built from source by scripts/build-pipewire-aaudio-sink.sh).
                        // When the AAudio client is not packaged this returns false
                        // and the Oboe FIFO bridge stays authoritative.
                        val audioRootfs = File(getUnifiedRootfsDir(activeDistroId))
                        pipeWire = PipeWireAudioBridge(this@WinlandService)
                        pipeWireReady = pipeWire!!.start(audioRootfs)
                        if (!pipeWireReady) {
                            // The guest picks its audio transport from
                            // /etc/winland-audio. A stale "pipewire" left by an
                            // earlier install pointed the desktop at a socket
                            // nothing serves any more, so every app was silent
                            // even though this bridge was running. Keep the
                            // flag in step with what actually started.
                            setGuestAudioMode(audioRootfs, "pulse")
                            // Start the C FIFO -> AAudio bridge whenever the
                            // PipeWire stack is unavailable, in BOTH anland and
                            // non-anland modes. Previously this was skipped in
                            // anland mode, leaving the desktop with no sound.
                            // C-only FIFO -> AAudio bridge (libanland_consumer.so).
                            // The Rust Oboe bridge used to sit here, but it waited
                            // for a live AAudio stream before opening the guest
                            // FIFO; once AAudio disconnected the stream the FIFO
                            // filled and every guest app froze on its first sound.
                            startAudioBridge()
                        } else {
                            setGuestAudioMode(audioRootfs, "pipewire")
                        }
                        // Hardware GL: the Debian runtime already ships Portal's
                        // patched Mesa overlay (KGSL winsys + Turnip), so the
                        // pinned layer is only fetched when the guest really
                        // lacks it.
                        // Always use Portal's pinned 26.3 Mesa KGSL layer. The
                        // distro's newer 27.0 stack reports FD650 but runs the
                        // GPU path far slower (glmark2 ~252 vs ~1239, vkmark
                        // ~410 vs ~3324 on the same phone), so "newer" was not
                        // "faster" here. The layer download is sha256-pinned.
                        val mesaReady = MesaKgslLayer(this@WinlandService).ensure()
                        if (! mesaReady) {
                            Log.w(TAG, "Mesa KGSL layer install failed - session stays on llvmpipe")
                        }
                        Log.i(TAG, "Mesa KGSL layer ready=$mesaReady")
                        // Camera: Portal's lazy V4L2 front, bound into the guest
                        // as /usr/local/lib/winland-guest/portal-v4l2.so.
                        ensureGuestLibs(audioRootfs)
                        // Hardware video decoding (termux-va): the MediaCodec
                        // daemon plus the pinned VA driver for the guest.
                        videoDecode = VideoDecodeBridge(this@WinlandService).also {
                            it.start(audioRootfs)
                        }
                        // Camera bridge: expose the Android camera to the guest.
                        // PipeWire (when it started) already publishes every
                        // lens as a Video/Source node and the guest reaches it
                        // through portal-v4l2/libpw-v4l2. Camera2 allows one
                        // client per lens, so the legacy TCP bridge must stay
                        // off in that case or it would starve PipeWire.
                        val pipewireAudio = runCatching {
                            File(audioRootfs, "etc/winland-audio").readText().trim() == "pipewire"
                        }.getOrDefault(false)
                        if (pipewireAudio) {
                            Log.i(TAG, "PipeWire camera/mic active; legacy TCP camera bridge skipped")
                        } else try {
                            cameraBridge = WinlandCameraBridge(this@WinlandService)
                            cameraBridge.start(this@WinlandService)
                        } catch (t: Throwable) {
                            Log.e(TAG, "camera bridge failed", t)
                        }
                    } catch (t: Throwable) {
                        Log.e(TAG, "Failed starting runtime components", t)
                    }
                }
            }
            // Distro/input switches arrive here from the dashboard process.
            // The service lives in the main process, so it can reach the live
            // WinlandDesktopActivity and the native session host directly.
            if (intent?.getBooleanExtra("switch_session", false) == true) {
                Log.i(TAG, "switch_session requested for $activeDistroId")
                // The one-time Mesa provisioning above only runs when this
                // process first starts, and then for whichever distro was
                // active at that moment (Ubuntu takes the native-pin
                // branch and never downloads the Debian layer). A pin
                // update or a first switch to Kali would otherwise keep
                // binding the stale layer until a cold restart whose
                // active distro happens to match. Provision for the
                // target distro first (the active-distro file already
                // names it), then perform the switch on the main thread.
                lifecycleScope.launch(Dispatchers.IO) {
                    val mesaReady = MesaKgslLayer(this@WinlandService).ensure()
                    if (!mesaReady) {
                        Log.w(TAG, "Mesa KGSL layer install failed - session stays on llvmpipe")
                    }
                    withContext(Dispatchers.Main) {
                        WinlandDesktopActivity.switchGuestSession()
                    }
                }
            }
            if (intent?.hasExtra("input_mode") == true) {
                WinlandDesktopActivity.applyInputMode(intent.getIntExtra("input_mode", 1))
            }
            START_STICKY
        }
    }

    /**
     * Starts the guest network publisher for [distroId]. Restarting the same
     * distro is idempotent; switching distro tears the old one down first so
     * only one callback is registered at a time.
     */
    private fun stageSessionFiles(rootfsDir: File) =
        SessionStager.stageSessionFiles(this, rootfsDir)

    private fun ensureGuestLibs(rootfsDir: File) =
        SessionStager.ensureGuestLibs(this, rootfsDir)

    /**
     * True when the guest already carries a KGSL-capable Mesa stack (Portal's
     * Debian runtime installs `dri/kgsl_dri.so` plus the versioned libgallium
     * core next to their matching EGL/GLX/gbm). Binding the older pinned layer
     * the older pinned layer over that would downgrade a working stack, so
     * the download is skipped entirely.
     */
    private fun guestHasKgslMesa(rootfs: File): Boolean {
        val lib = File(rootfs, "usr/lib/aarch64-linux-gnu")
        if (!File(lib, "dri/kgsl_dri.so").exists()) return false
        return lib.listFiles()?.any {
            it.name.startsWith("libgallium-") && it.name.endsWith(".so")
        } == true
    }

    /**
     * Records which audio transport the guest must use, in the file the
     * session script reads (`/etc/winland-audio`). Best-effort: a failure
     * only leaves the previous choice in place.
     */
    private fun setGuestAudioMode(rootfs: File, mode: String) {
        runCatching {
            val file = File(rootfs, "etc/winland-audio")
            file.parentFile?.mkdirs()
            if (!file.isFile || file.readText().trim() != mode) {
                file.writeText("$mode\n")
                Log.i(TAG, "guest audio mode=$mode (${file.absolutePath})")
            }
        }.onFailure { Log.w(TAG, "could not record guest audio mode=$mode", it) }
    }

    /**
     * Starts the C audio bridges on the guest's PulseAudio pipes: playback
     * (pipe sink -> AAudio output) and microphone (AAudio input -> pipe
     * source). Failure is non-fatal: the desktop simply has no sound.
     */
    private fun startAudioBridge() {
        runCatching {
            if (!AnlandNative.ensureLoaded()) {
                Log.w(TAG, "audio: libanland_consumer unavailable")
                return
            }
            val dir = File(filesDir, "tmp/audio_bridge").apply { mkdirs() }
            // The FIFOs are created by the guest (PulseAudio) and may inherit a
            // stale SELinux context; normalize it so the native bridges can
            // open them under the untrusted_app domain.
            runCatching {
                Runtime.getRuntime().exec(arrayOf("restorecon", "-D", dir.absolutePath)).waitFor()
            }
            val fifo = File(dir, "fifo")
            val ok = AnlandNative.nativeStartFifoAudio(fifo.absolutePath)
            Log.i(TAG, "audio: C playback bridge start=$ok path=${fifo.absolutePath}")

            // The microphone FIFO is created by the guest's module-pipe-source
            // and filled by this bridge; without a writer the guest records
            // silence and recording apps hang on their first read.
            val micFifo = File(dir, "mic_fifo")
            val micOk = AnlandNative.nativeStartFifoMic(micFifo.absolutePath)
            Log.i(TAG, "audio: C microphone bridge start=$micOk path=${micFifo.absolutePath}")
        }.onFailure { Log.e(TAG, "audio: could not start the C audio bridges", it) }
    }

    private fun stopAudioBridge() {
        runCatching { AnlandNative.nativeStopFifoAudio() }
            .onFailure { Log.w(TAG, "audio: could not stop the C playback bridge", it) }
        runCatching { AnlandNative.nativeStopFifoMic() }
            .onFailure { Log.w(TAG, "audio: could not stop the C microphone bridge", it) }
    }

    private fun startNetworkLink(distroId: String) {
        runCatching {
            networkLink?.stop()
            val rootfs = File(getUnifiedRootfsDir(distroId))
            networkLink = NetworkLinkPublisher(this, rootfs).also { it.start() }
            Log.i(TAG, "network link publisher started for $rootfs")
        }.onFailure {
            // Never let guest networking take the foreground service down: the
            // desktop still runs without it (just without working DNS).
            Log.e(TAG, "network link publisher failed to start", it)
            networkLink = null
        }
        startBluetoothLink(distroId)
    }

    /** Bluetooth half of the guest link: snapshot + connect/pair requests. */
    private fun startBluetoothLink(distroId: String) {
        runCatching {
            bluetoothLink?.stop()
            val rootfs = File(getUnifiedRootfsDir(distroId))
            bluetoothLink = BluetoothLinkPublisher(this, rootfs).also { it.start() }
            Log.i(TAG, "bluetooth link publisher started for $rootfs")
        }.onFailure {
            Log.e(TAG, "bluetooth link publisher failed to start", it)
            bluetoothLink = null
        }
    }

    private fun createNotification(): Notification {
        val channelId = "winland_service"
        val channel = NotificationChannel(channelId, "Winland", NotificationManager.IMPORTANCE_LOW)
        val manager = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        manager.createNotificationChannel(channel)

        return NotificationCompat.Builder(this, channelId)
            .setContentTitle("Winland - Active")
            .setContentText("Linux session running. Stop service before uninstalling to protect /sdcard.")
            .setSmallIcon(R.drawable.ic_stat_winland)
            .setOngoing(true)
            .setPriority(NotificationCompat.PRIORITY_LOW)
            .build()
    }

    override fun onBind(intent: Intent): IBinder? {
        super.onBind(intent)
        return null
    }

    private fun acquireWakeLock() {
        try {
            // onStartCommand re-acquires on every Resume; releasing the
            // previous lock first avoids overwriting the only reference
            // (the orphaned lock is later GC-finalized while held).
            wakeLock?.let { previous ->
                runCatching { if (previous.isHeld) previous.release() }
            }
            wakeLock = null
            val powerManager = getSystemService(Context.POWER_SERVICE) as PowerManager
            wakeLock = powerManager.newWakeLock(
                PowerManager.PARTIAL_WAKE_LOCK,
                "WinlandService:CompositorLock"
            )
            wakeLock?.acquire()
            Log.i(TAG, "Wake lock acquired")
        } catch (e: Exception) {
            Log.w(TAG, "Failed to acquire wake lock", e)
        }
    }

    override fun onDestroy() {
        traceLifecycle("onDestroy") {
            // Stop publishing network state before the rootfs goes away.
            runCatching { networkLink?.stop() }
            networkLink = null
            runCatching { bluetoothLink?.stop() }
            bluetoothLink = null
            // Stop the PipeWire stack and its guest marker before the rootfs goes.
            runCatching { pipeWire?.stop() }
            pipeWire = null
            runCatching { videoDecode?.stop() }
            videoDecode = null
            runCatching { UsbBroker.stop() }

            // Release wake lock
            try {
                wakeLock?.release()
                wakeLock = null
                Log.i(TAG, "Wake lock released")
            } catch (_: Exception) {}

            // Full teardown: stop the audio bridges, compositor thread, unbind
            // socket. This is a true service shutdown — not a freeze. The C
            // bridges are also used in anland mode (the guest plays through
            // PulseAudio pipes there too), so they always stop.
            stopAudioBridge()
            if (!CompositorMode.isAnlandReady(this)) {
                NativeBridge.closeAudioBridge()
                NativeBridge.releaseWaylandConnection()
            }

            if (::cameraBridge.isInitialized) {
                runCatching { cameraBridge.stop() }
            }

            // Safe unmount of all chroot bind-mounts (proc/sys/dev/sdcard/dev-shm)
            // This protects /sdcard data if the app is force-stopped or uninstalled,
            // without blocking service teardown on the main thread.
            // Skipped in PROOT mode: proot creates no real mounts, so there is
            // nothing to unmount.
            if (!ExecutionModeManager.isProot(this)) {
                CleanupReceiver.safeUnmountAsync(this)
            } else {
                Log.i(TAG, "PROOT mode: skipping safe unmount (no real mounts)")
            }
            Log.i(TAG, "WinlandService Destroyed - rendering suspended, audio/camera stopped, mounts cleanup scheduled")
            super.onDestroy()
        }
    }
}
