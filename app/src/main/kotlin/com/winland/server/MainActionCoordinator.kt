package com.winland.server

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.PowerManager
import android.provider.Settings
import android.util.Log
import androidx.core.content.ContextCompat
import com.winland.server.desktop.WinlandDesktopActivity
import com.winland.server.engine.ChrootInstaller
import com.winland.server.engine.usecase.DownloadAndExtractRootfsUseCase
import com.winland.server.engine.usecase.PrepareRunUseCase
import com.winland.server.engine.usecase.RestartChrootUseCase
import com.winland.server.engine.usecase.SetupRootfsUseCase
import com.winland.server.engine.usecase.StopChrootUseCase
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext

fun interface RuntimeLauncher {
    /**
     * @param switchSession true when the native host must tear down the
     * current guest session and rebuild it for [distroId] (different distro
     * than the live one, a restart, or a stale session whose guest exited);
     * false to resume the live session or cold-launch a fresh process.
     * @param openDesktop true brings the desktop activity to the front
     * (Run/Resume, after the launch-bubble animation); false keeps the
     * dashboard in front (background Restart: the guest rebuild is queued
     * and completes the next time the desktop surface resumes).
     */
    fun launchRuntime(distroId: String, switchSession: Boolean, openDesktop: Boolean)
}

class MainActionCoordinator(
    private val appContext: Context,
    private val scope: CoroutineScope,
    private val viewModel: MainViewModel,
    private val showToast: (String, Boolean) -> Unit,
    private val runtimeLauncher: RuntimeLauncher
) {
    private val setupRootfsUseCase = SetupRootfsUseCase()
    private val prepareRunUseCase = PrepareRunUseCase()
    private val stopChrootUseCase = StopChrootUseCase()
    private val restartChrootUseCase = RestartChrootUseCase()

    fun handleDistroInstall(distro: LinuxDistro) {
        // DownloadService owns the download now; its published status is
        // the source of truth. A running download for this distro is a
        // silent no-op (the dashboard recomposes often enough to have
        // spammed duplicate requests when this lived in the Activity).
        val running = DownloadStatusHolder.current
        if (running.isActive) {
            if (running.distroId != distro.id) {
                showToast("Another download is running. Wait until it finishes.", false)
            }
            return
        }
        if (!viewModel.tryBeginOperation(MainViewModel.UiOperation.DOWNLOAD)) {
            showToast("Another operation is running. Wait until it finishes.", false)
            return
        }

        requestBatteryExemptionIfNeeded()

        // Persist the active download synchronously BEFORE starting the
        // service: the service treats this preference as authoritative
        // on redelivery after a kill. The generation rejects intents
        // from an older run.
        val prefs = appContext.getSharedPreferences(
            DownloadService.PREFS_NAME, Context.MODE_PRIVATE
        )
        val generation = prefs.getLong(DownloadService.KEY_GENERATION, 0L) + 1
        prefs.edit()
            .putString(DownloadService.KEY_ACTIVE_DISTRO, distro.id)
            .putLong(DownloadService.KEY_GENERATION, generation)
            .commit()

        try {
            ContextCompat.startForegroundService(
                appContext,
                DownloadService.startIntent(appContext, distro.id, generation)
            )
        } catch (e: Exception) {
            Log.e("WinlandDownloader", "Failed to start download service", e)
            prefs.edit()
                .remove(DownloadService.KEY_ACTIVE_DISTRO)
                .putLong(DownloadService.KEY_GENERATION, generation + 1)
                .commit()
            DownloadStatusHolder.emit(
                DownloadStatus(
                    phase = DownloadPhase.FAILED,
                    distroId = distro.id,
                    message = "Could not start the background download service",
                    failurePhase = DownloadAndExtractRootfsUseCase.FailurePhase.DOWNLOAD.name,
                    generation = generation + 1
                )
            )
            viewModel.endOperation(MainViewModel.UiOperation.DOWNLOAD)
            showToast("Could not start background download", true)
            return
        }

        // Handoff complete: the service owns the operation from here.
        // Release the UI guard immediately so closing the Activity can
        // never leave it locked; duplicate installs are rejected by the
        // holder check above, and progress/results flow back through
        // DownloadStatusHolder into the ViewModel.
        viewModel.endOperation(MainViewModel.UiOperation.DOWNLOAD)
        Log.d("WinlandDownloader", "Download handed to DownloadService for ${distro.name}")
    }

    /**
     * Ask for battery-optimization exemption at download start (only
     * when not already granted): a ~1 GiB foreground download is exactly
     * the workload OEM killers abort. Must be fired from a foreground
     * context — this runs on the Install tap.
     */
    private fun requestBatteryExemptionIfNeeded() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.M) return
        val powerManager = appContext.getSystemService(Context.POWER_SERVICE) as? PowerManager ?: return
        if (powerManager.isIgnoringBatteryOptimizations(appContext.packageName)) return
        try {
            val intent = Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS).apply {
                data = Uri.parse("package:${appContext.packageName}")
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            appContext.startActivity(intent)
        } catch (e: Exception) {
            Log.w("WinlandDownloader", "Battery exemption request failed", e)
        }
    }

    fun handleDistroSetup(distroId: String) {
        if (!viewModel.tryBeginOperation(MainViewModel.UiOperation.SETUP)) {
            showToast("Another operation is running. Wait until it finishes.", false)
            return
        }

        scope.launch(Dispatchers.IO) {
            try {
                val setupResult = setupRootfsUseCase(appContext, distroId)
                withContext(Dispatchers.Main) {
                    viewModel.refreshChrootRuntimeState()
                    viewModel.updateDistroStage(distroId, setupResult.stageText)
                    showToast(setupResult.message, !setupResult.success)
                }
            } finally {
                viewModel.endOperation(MainViewModel.UiOperation.SETUP)
            }
        }
    }

    fun handleDistroRun(distroId: String) {
        launchDistro(distroId, forceRebuild = false)
    }

    fun handleDistroRestart(distroId: String) {
        viewModel.setRestartingDistro(distroId)
        if (!WinlandDesktopActivity.hosted) {
            // Legacy (Smithay) transport: no native desktop host owns the
            // session, so keep the Kotlin stop+start restart path.
            scope.launch(Dispatchers.IO) {
                try {
                    val result = restartChrootUseCase(appContext, distroId)
                    withContext(Dispatchers.Main) {
                        if (result.isSuccess) {
                            viewModel.setLiveDistro(distroId)
                            viewModel.refreshChrootRuntimeState()
                            showToast("Chroot restarted", false)
                        } else {
                            showToast("Restart failed: ${result.exceptionOrNull()?.message}", true)
                        }
                    }
                } finally {
                    viewModel.setRestartingDistro(null)
                }
            }
            return
        }
        // Anland host alive: restart means rebuilding the same distro's
        // guest session natively (preserves its rootfs and user data).
        // The dashboard stays in front: the rebuild runs in the background
        // and the desktop is only opened when the user presses Run/Resume.
        launchDistro(distroId, forceRebuild = true, openDesktop = false)
    }

    private fun launchDistro(distroId: String, forceRebuild: Boolean, openDesktop: Boolean = true) {
        // A pending update (the APK version changed since this rootfs
        // last completed Setup) must be applied first: keep the old
        // session down and let the card's Update button drive the
        // idempotent Setup re-run. After the update lands the version
        // stamp clears the pending state and the normal Run row
        // returns.
        if (ChrootInstaller.isSetupUpdatePending(appContext, distroId)) {
            viewModel.updateDistroStage(distroId, "Update available")
            return
        }
        if (!viewModel.tryBeginOperation(MainViewModel.UiOperation.RUN)) {
            if (forceRebuild) viewModel.setRestartingDistro(null)
            showToast("Another operation is running. Wait until it finishes.", false)
            return
        }

        // Decide resume vs switch from the LIVE session, captured before
        // the pressed card becomes the active distro.
        val previousActive = viewModel.activeDistroId.value
        val effectiveLive = viewModel.liveDistroId.value ?: previousActive
        val hosted = WinlandDesktopActivity.hosted
        val guestRunning = hosted && runCatching {
            WinlandDesktopActivity.nativeIsGuestSessionRunning()
        }.getOrDefault(false)
        val sameLiveDistro = effectiveLive != null && effectiveLive == distroId
        // A native rebuild is required when the host already owns a session
        // that cannot simply resume: a different distro is live, the guest
        // behind the hosted session already exited (Stop/logout/crash), or
        // a restart was requested. A live same-distro session just resumes
        // its surface; a cold process launches normally.
        val needsSwitch = hosted && (forceRebuild || !guestRunning || !sameLiveDistro)
        val stage = when {
            needsSwitch && forceRebuild -> "Restarting…"
            needsSwitch && effectiveLive != null && !sameLiveDistro -> "Switching distro…"
            needsSwitch -> "Rebuilding session…"
            guestRunning -> "Resuming…"
            else -> "Run launching"
        }

        // The pressed card is the distro to boot: pin it as active first so
        // every downstream consumer (service, session builder, and the Rust
        // engine's runtime-root selection) agrees on the same rootfs.
        viewModel.setActiveDistro(distroId)
        // The launch bubble is tied to isRunLaunching; a background restart
        // must not raise it (the dashboard stays visible throughout).
        viewModel.setDistroRunLaunching(distroId, openDesktop)
        viewModel.updateDistroStage(distroId, stage)
        scope.launch(Dispatchers.IO) {
            try {
                val runPreparation = prepareRunUseCase(appContext, distroId)
                if (!runPreparation.canLaunch) {
                    withContext(Dispatchers.Main) {
                        showToast(runPreparation.message, true)
                        viewModel.updateDistroStage(distroId, "Run blocked")
                    }
                    return@launch
                }

                if (!openDesktop) {
                    // Background restart: stop the live guest now so the
                    // queued native rebuild is a true restart. The host
                    // rebuilds the session for the selected rootfs when the
                    // desktop surface next resumes (Run/Resume).
                    runCatching { stopChrootUseCase(appContext, distroId) }
                }

                withContext(Dispatchers.Main) {
                    runtimeLauncher.launchRuntime(distroId, needsSwitch, openDesktop)
                    if (!openDesktop) {
                        showToast("Restarting in the background", false)
                    }
                    viewModel.setLiveDistro(distroId)
                    viewModel.refreshChrootRuntimeState()
                    viewModel.updateDistroStage(
                        distroId,
                        if (needsSwitch || guestRunning) stage else runPreparation.message
                    )
                }
            } catch (e: Exception) {
                withContext(Dispatchers.Main) {
                    showToast("Run failed: ${e.message}", true)
                    viewModel.updateDistroStage(distroId, "Run failed")
                }
            } finally {
                if (forceRebuild) viewModel.setRestartingDistro(null)
                // Keep the launch bubble up while its boot logo fades out
                // (500ms), finishing just as MainActivity's delayed desktop
                // start fronts the desktop activity (2000ms), so the logo
                // disappearance happens fully on the black bubble.
                if (openDesktop) delay(1500)
                withContext(Dispatchers.Main) {
                    viewModel.setDistroRunLaunching(distroId, false)
                }
                viewModel.endOperation(MainViewModel.UiOperation.RUN)
            }
        }
    }

    fun handleDistroStop(distroId: String) {
        val effectiveLive = viewModel.liveDistroId.value ?: viewModel.activeDistroId.value
        if (effectiveLive == null || effectiveLive != distroId) {
            showToast("$distroId is not running", false)
            return
        }
        scope.launch(Dispatchers.IO) {
            val result = stopChrootUseCase(appContext, distroId)
            withContext(Dispatchers.Main) {
                if (result.isSuccess) {
                    if (viewModel.liveDistroId.value == distroId) {
                        viewModel.setLiveDistro(null)
                    }
                    viewModel.refreshChrootRuntimeState()
                    showToast("Chroot stopped", false)
                } else {
                    showToast("Stop failed: ${result.exceptionOrNull()?.message}", true)
                }
            }
        }
    }
}