package com.winland.server

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import android.util.Log
import androidx.core.app.NotificationCompat
import com.winland.server.engine.ChrootInstaller
import com.winland.server.engine.DownloadManager
import com.winland.server.engine.usecase.DownloadAndExtractRootfsUseCase
import java.util.concurrent.atomic.AtomicBoolean
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

enum class DownloadPhase {
    IDLE, DOWNLOADING, EXTRACTING, DONE, FAILED, CANCELLED
}

/**
 * One snapshot of the background download, shared between
 * [DownloadService] (writer) and the dashboard ViewModel (reader).
 * Lives in a process-wide holder so it survives Activity death: a
 * recreated dashboard replays the latest value instead of showing a
 * false PENDING/"Download failed" state.
 */
data class DownloadStatus(
    val phase: DownloadPhase = DownloadPhase.IDLE,
    val distroId: String? = null,
    val fraction: Float = -1f,
    val bytesRead: Long = 0L,
    val totalBytes: Long = -1L,
    val bytesPerSec: Long = 0L,
    val message: String = "",
    val failurePhase: String? = null,
    val generation: Long = 0L
) {
    val isActive: Boolean
        get() = phase == DownloadPhase.DOWNLOADING || phase == DownloadPhase.EXTRACTING
}

object DownloadStatusHolder {
    private val _status = MutableStateFlow(DownloadStatus())
    val status: StateFlow<DownloadStatus> = _status.asStateFlow()

    val current: DownloadStatus
        get() = _status.value

    fun emit(status: DownloadStatus) {
        _status.value = status
    }

    /** Back to IDLE once a terminal status has been consumed by the UI. */
    fun resetToIdle(generation: Long) {
        val current = _status.value
        if (current.generation == generation && !current.isActive &&
            current.phase != DownloadPhase.IDLE
        ) {
            _status.value = DownloadStatus(generation = generation)
        }
    }
}

/**
 * Foreground service (dataSync) that owns a rootfs download end to end:
 * download -> SHA-256 verify -> extract -> prebuilt promotion. The
 * download used to run in the dashboard Activity's lifecycleScope, so
 * leaving the app killed it mid-transfer (the blocking body read kept
 * an orphan thread alive, growing the `.part` with nobody watching).
 *
 * Lifetime rules that keep restarts safe:
 * - The persisted "active distro" preference is the authority, not the
 *   start intent: ACTION_STOP clears it synchronously first, so a stale
 *   ACTION_START redelivered by START_REDELIVER_INTENT after a kill
 *   finds nothing to resume and exits.
 * - A generation counter bumped at every start/terminal transition
 *   rejects redelivered intents from an older run.
 * - Every terminal path funnels through [finishTerminal] exactly once:
 *   it clears the preference, publishes the final status, fixes the
 *   notification, releases the wake lock and stops the service.
 */
class DownloadService : Service() {

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private var job: Job? = null
    private val finished = AtomicBoolean(false)
    private var wakeLock: PowerManager.WakeLock? = null

    @Volatile
    private var currentDistroId: String? = null

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == ACTION_STOP) {
            handleStop()
            return START_NOT_STICKY
        }

        val requestedGeneration = intent?.getLongExtra(EXTRA_GENERATION, -1L) ?: -1L
        val storedGeneration = currentGeneration()
        if (requestedGeneration >= 0 && requestedGeneration != storedGeneration) {
            Log.w(TAG, "ignoring stale start intent (gen=$requestedGeneration, stored=$storedGeneration)")
            stopSelf(startId)
            return START_NOT_STICKY
        }

        // The persisted active distro is authoritative; the intent extra
        // only matters for the very first start, when the coordinator
        // has just written the preference before starting us.
        val distroId = activeDistroId()
            ?: intent?.getStringExtra(EXTRA_DISTRO_ID)?.takeIf { id ->
                DistroCatalog.supportedDistros.any { it.id == id }
            }
        if (distroId == null) {
            Log.i(TAG, "start intent without an active download; stopping")
            stopSelf(startId)
            return START_NOT_STICKY
        }

        if (job?.isActive == true) {
            // Duplicate start (e.g. redelivery while running): keep the
            // foreground notification up and let the run continue.
            runCatching { ensureForeground(distroId) }
                .onFailure { Log.w(TAG, "ensureForeground on duplicate start failed", it) }
            return START_REDELIVER_INTENT
        }

        // Already installed (killed after promotion but before the
        // terminal cleanup ran): nothing left to download or extract.
        val alreadyInstalled = runCatching {
            ChrootInstaller.getChrootStatus(applicationContext, distroId).installed
        }.getOrDefault(false)
        if (alreadyInstalled) {
            Log.i(TAG, "$distroId already installed; nothing to resume")
            clearActiveAndBumpGeneration()
            stopSelf(startId)
            return START_NOT_STICKY
        }

        finished.set(false)
        currentDistroId = distroId
        try {
            ensureForeground(distroId)
        } catch (e: Exception) {
            Log.e(TAG, "startForeground denied; failing the download loudly", e)
            finishTerminal(
                DownloadPhase.FAILED,
                "Could not start the background download service",
                failurePhase = DownloadAndExtractRootfsUseCase.FailurePhase.DOWNLOAD.name
            )
            return START_NOT_STICKY
        }
        job = scope.launch { runDownload(distroId) }
        return START_REDELIVER_INTENT
    }

    override fun onDestroy() {
        scope.cancel()
        releaseWakeLock()
        super.onDestroy()
    }

    private fun handleStop() {
        Log.i(TAG, "stop requested")
        // Clear the persisted active distro FIRST: if the system kills
        // us before the rest runs, a redelivered ACTION_START finds no
        // active download and cannot resurrect this run.
        clearActiveAndBumpGeneration()
        DownloadManager.cancelDownload()
        job?.cancel()
        val prev = DownloadStatusHolder.current
        finishTerminal(
            DownloadPhase.CANCELLED,
            "Download stopped",
            removeNotification = true,
            prefsAlreadyCleared = true,
            fallback = prev
        )
    }

    private suspend fun runDownload(distroId: String) {
        val distro = DistroCatalog.supportedDistros.firstOrNull { it.id == distroId }
        if (distro == null) {
            finishTerminal(DownloadPhase.FAILED, "Unknown distro: $distroId")
            return
        }
        acquireWakeLock()
        emitStatus(
            DownloadStatus(
                phase = DownloadPhase.DOWNLOADING,
                distroId = distroId,
                generation = currentGeneration()
            )
        )
        try {
            val result = DownloadAndExtractRootfsUseCase()(
                context = applicationContext,
                distro = distro,
                onProgress = { p ->
                    if (!DownloadManager.isCancellationRequested()) {
                        val status = DownloadStatus(
                            phase = DownloadPhase.DOWNLOADING,
                            distroId = distroId,
                            fraction = p.fraction,
                            bytesRead = p.bytesRead,
                            totalBytes = p.totalBytes,
                            bytesPerSec = p.bytesPerSec,
                            generation = currentGeneration()
                        )
                        DownloadStatusHolder.emit(status)
                        updateNotification(status)
                    }
                },
                onExtractStart = {
                    if (!DownloadManager.isCancellationRequested()) {
                        val prev = DownloadStatusHolder.current
                        val status = prev.copy(
                            phase = DownloadPhase.EXTRACTING,
                            fraction = 1f,
                            bytesPerSec = 0L,
                            generation = currentGeneration()
                        )
                        DownloadStatusHolder.emit(status)
                        updateNotification(status)
                    }
                }
            )
            when {
                DownloadManager.isCancellationRequested() ->
                    finishTerminal(DownloadPhase.CANCELLED, "Download stopped")
                result.success ->
                    finishTerminal(DownloadPhase.DONE, "Download complete")
                result.failurePhase == DownloadAndExtractRootfsUseCase.FailurePhase.EXTRACT ->
                    finishTerminal(
                        DownloadPhase.FAILED,
                        "Extraction failed — tap Install to retry",
                        failurePhase = DownloadAndExtractRootfsUseCase.FailurePhase.EXTRACT.name
                    )
                else ->
                    finishTerminal(
                        DownloadPhase.FAILED,
                        "Download failed — tap Install to resume",
                        failurePhase = DownloadAndExtractRootfsUseCase.FailurePhase.DOWNLOAD.name
                    )
            }
        } catch (e: CancellationException) {
            finishTerminal(DownloadPhase.CANCELLED, "Download stopped")
        } catch (e: Exception) {
            if (DownloadManager.isCancellationRequested()) {
                finishTerminal(DownloadPhase.CANCELLED, "Download stopped")
            } else {
                Log.e(TAG, "download run failed for $distroId", e)
                finishTerminal(
                    DownloadPhase.FAILED,
                    "Download failed: ${e.message ?: "unknown error"} — tap Install to resume",
                    failurePhase = DownloadAndExtractRootfsUseCase.FailurePhase.DOWNLOAD.name
                )
            }
        } finally {
            releaseWakeLock()
        }
    }

    /**
     * The single terminal funnel: exactly one caller wins the CAS, so a
     * racing Stop handler and coroutine exit can never publish both
     * Cancelled and Failed. Clears the persisted active distro (unless
     * the Stop handler already did), publishes the final status, fixes
     * the notification and stops the service.
     */
    private fun finishTerminal(
        phase: DownloadPhase,
        message: String,
        failurePhase: String? = null,
        removeNotification: Boolean = false,
        prefsAlreadyCleared: Boolean = false,
        fallback: DownloadStatus = DownloadStatusHolder.current
    ) {
        if (!finished.compareAndSet(false, true)) {
            stopForeground(STOP_FOREGROUND_REMOVE)
            runCatching { notificationManager().cancel(NOTIFICATION_ID) }
            stopSelf()
            return
        }
        val generation = if (prefsAlreadyCleared) {
            currentGeneration()
        } else {
            clearActiveAndBumpGeneration()
        }
        val status = fallback.copy(
            phase = phase,
            distroId = currentDistroId ?: fallback.distroId,
            bytesPerSec = 0L,
            message = message,
            failurePhase = failurePhase,
            generation = generation
        )
        DownloadStatusHolder.emit(status)
        when {
            removeNotification -> {
                notificationManager().cancel(NOTIFICATION_ID)
                stopForeground(STOP_FOREGROUND_REMOVE)
            }
            phase == DownloadPhase.DONE || phase == DownloadPhase.FAILED -> {
                runCatching { notificationManager().notify(NOTIFICATION_ID, buildNotification(status)) }
                stopForeground(STOP_FOREGROUND_DETACH)
            }
            else -> stopForeground(STOP_FOREGROUND_REMOVE)
        }
        releaseWakeLock()
        stopSelf()
    }

    private fun emitStatus(status: DownloadStatus) {
        DownloadStatusHolder.emit(status)
        updateNotification(status)
    }

    // ---- notification -------------------------------------------------

    private fun notificationManager(): NotificationManager =
        getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager

    private fun ensureForeground(distroId: String) {
        val status = DownloadStatusHolder.current.takeIf { it.distroId == distroId }
            ?: DownloadStatus(
                phase = DownloadPhase.DOWNLOADING,
                distroId = distroId,
                generation = currentGeneration()
            )
        DownloadStatusHolder.emit(status)
        val notification = buildNotification(status, ongoing = true)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            startForeground(
                NOTIFICATION_ID,
                notification,
                ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC
            )
        } else {
            startForeground(NOTIFICATION_ID, notification)
        }
    }

    private fun updateNotification(status: DownloadStatus) {
        runCatching { notificationManager().notify(NOTIFICATION_ID, buildNotification(status)) }
            .onFailure { Log.w(TAG, "notification update failed", it) }
    }

    private fun buildNotification(status: DownloadStatus, ongoing: Boolean = status.isActive): Notification {
        val manager = notificationManager()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            manager.createNotificationChannel(
                NotificationChannel(CHANNEL_ID, "Downloads", NotificationManager.IMPORTANCE_LOW)
            )
        }
        val distroName = DistroCatalog.supportedDistros
            .firstOrNull { it.id == status.distroId }?.name
            ?: status.distroId
            ?: "rootfs"
        val (title, text) = when (status.phase) {
            DownloadPhase.EXTRACTING ->
                "Winland — extracting $distroName" to "Verifying and unpacking the image…"
            DownloadPhase.DONE ->
                "Winland — download complete" to "$distroName is ready. Tap to open Winland."
            DownloadPhase.FAILED ->
                "Winland — download failed" to (status.message.ifBlank { "$distroName download failed" })
            DownloadPhase.CANCELLED ->
                "Winland — download stopped" to "$distroName stopped. Tap Install to resume."
            else -> {
                val pct = if (status.fraction >= 0f) "${(status.fraction * 100).toInt()}%" else "…"
                val sizes = if (status.totalBytes > 0) {
                    " • ${formatBytes(status.bytesRead)}/${formatBytes(status.totalBytes)}"
                } else {
                    ""
                }
                val speed = if (status.bytesPerSec > 0) " • ${formatBytes(status.bytesPerSec)}/s" else ""
                "Winland — downloading $distroName" to "$pct$sizes$speed"
            }
        }

        val openIntent = PendingIntent.getActivity(
            this,
            0,
            Intent(this, MainActivity::class.java).addFlags(
                Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP
            ),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )
        val builder = NotificationCompat.Builder(this, CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_stat_winland)
            .setContentTitle(title)
            .setContentText(text)
            .setContentIntent(openIntent)
            .setOngoing(ongoing)
            .setOnlyAlertOnce(true)
            .setPriority(NotificationCompat.PRIORITY_LOW)
        if (status.isActive && status.fraction >= 0f) {
            builder.setProgress(100, (status.fraction * 100).toInt(), false)
        } else if (status.isActive) {
            builder.setProgress(0, 0, true)
        }
        if (status.isActive) {
            val stopIntent = PendingIntent.getService(
                this,
                0,
                Intent(this, DownloadService::class.java).setAction(ACTION_STOP),
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
            )
            builder.addAction(android.R.drawable.ic_menu_close_clear_cancel, "Stop", stopIntent)
        }
        return builder.build()
    }

    private fun formatBytes(bytes: Long): String = when {
        bytes >= 1_073_741_824L -> "%.2f GB".format(bytes / 1_073_741_824.0)
        bytes >= 1_048_576L -> "%.1f MB".format(bytes / 1_048_576.0)
        bytes >= 1024L -> "%.0f KB".format(bytes / 1024.0)
        else -> "$bytes B"
    }

    // ---- wake lock -----------------------------------------------------

    private fun acquireWakeLock() {
        try {
            wakeLock?.let { if (it.isHeld) return }
            val powerManager = getSystemService(Context.POWER_SERVICE) as PowerManager
            wakeLock = powerManager.newWakeLock(
                PowerManager.PARTIAL_WAKE_LOCK,
                "$packageName:DownloadService"
            ).apply {
                setReferenceCounted(false)
                // Safety timeout: even a missed release in an abrupt exit
                // cannot hold the lock past the dataSync quota window.
                acquire(WAKE_LOCK_TIMEOUT_MS)
            }
            Log.d(TAG, "wake lock acquired")
        } catch (e: Exception) {
            Log.w(TAG, "wake lock acquire failed", e)
        }
    }

    private fun releaseWakeLock() {
        try {
            wakeLock?.let {
                if (it.isHeld) it.release()
            }
        } catch (e: Exception) {
            Log.w(TAG, "wake lock release failed", e)
        }
        wakeLock = null
    }

    // ---- persisted active-download state --------------------------------

    private fun prefs() = getSharedPreferences(PREFS_NAME, MODE_PRIVATE)

    private fun activeDistroId(): String? =
        prefs().getString(KEY_ACTIVE_DISTRO, null)?.takeIf { id ->
            DistroCatalog.supportedDistros.any { it.id == id }
        }

    private fun currentGeneration(): Long = prefs().getLong(KEY_GENERATION, 0L)

    /** Synchronous (commit): the STOP/redelivery race depends on the
     *  cleared value being durable before any other thread proceeds. */
    private fun clearActiveAndBumpGeneration(): Long {
        val generation = currentGeneration() + 1
        prefs().edit()
            .remove(KEY_ACTIVE_DISTRO)
            .putLong(KEY_GENERATION, generation)
            .commit()
        return generation
    }

    companion object {
        private const val TAG = "WinlandDownloadService"

        const val ACTION_START = "com.winland.server.action.START_DOWNLOAD"
        const val ACTION_STOP = "com.winland.server.action.STOP_DOWNLOAD"
        const val EXTRA_DISTRO_ID = "distro_id"
        const val EXTRA_GENERATION = "generation"

        const val PREFS_NAME = "winland_download"
        const val KEY_ACTIVE_DISTRO = "active_distro_id"
        const val KEY_GENERATION = "generation"

        private const val CHANNEL_ID = "winland_downloads"
        private const val NOTIFICATION_ID = 2002
        private const val WAKE_LOCK_TIMEOUT_MS = 2L * 60L * 60L * 1000L

        fun startIntent(context: Context, distroId: String, generation: Long): Intent =
            Intent(context, DownloadService::class.java)
                .setAction(ACTION_START)
                .putExtra(EXTRA_DISTRO_ID, distroId)
                .putExtra(EXTRA_GENERATION, generation)
    }
}
