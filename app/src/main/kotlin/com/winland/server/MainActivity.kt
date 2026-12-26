package com.winland.server

import android.content.Context
import android.content.Intent
import android.hardware.usb.UsbManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.PowerManager
import android.os.SystemClock
import android.provider.Settings
import android.util.Log
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.lifecycle.lifecycleScope
import com.winland.server.desktop.WinlandDesktopActivity
import com.winland.server.ui.DashboardTransitionHolder
import com.winland.server.ui.ExecutionModeDialog
import com.winland.server.ui.RootAccessRequiredDialog
import com.winland.server.ui.WinlandDashboardActions
import com.winland.server.ui.WinlandDashboardScreen
import com.winland.server.anland.AnlandDisplayActivity
import com.winland.server.anland.CompositorMode
import com.winland.server.ui.theme.WinlandServerTheme
import com.winland.server.utils.RootUtils
import com.winland.server.utils.getUnifiedFilesDir
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.Job
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

class MainActivity : ComponentActivity() {

    private val TAG = "MainActivity"

    private var serviceStarted = false
    private var surfaceHideJob: Job? = null
    private val uiViewModel: MainViewModel by viewModels()
    private val actionCoordinator by lazy {
        MainActionCoordinator(
            appContext = this,
            scope = lifecycleScope,
            viewModel = uiViewModel,
            showToast = ::showToastSafe,
            runtimeLauncher = RuntimeLauncher { requestedDistroId, switchSession, openDesktop ->
                // Session start is blocked until storage is granted: without a
                // raw filesystem grant the guest bind shows empty folders.
                val access = StorageAccessPolicy.current(this)
                uiViewModel.refreshStorageAccess(access)
                if (!access.canStartSession) {
                    showToastSafe("Grant file access first — the desktop cannot see phone storage without it", true)
                    return@RuntimeLauncher
                }
                val distroId = requestedDistroId
                // Bind the Run press to the rootfs folder the engine must
                // boot BEFORE the service/native switch runs: the Rust
                // engine re-reads this file on every production_fs_root()
                // call, so the rebuilt session resolves the new distro
                // while the old one is still tearing down.
                runCatching {
                    val rootDirName = "rootfs_$distroId"
                    val filesDir = File(getUnifiedFilesDir())
                    File(filesDir, "runtime-root").writeText(rootDirName)
                    File(filesDir, "active-distro").writeText(distroId)
                }
                startWinlandServiceForRun(distroId, switchSession)
                if (!openDesktop) {
                    // Background restart: the service/native switch is queued
                    // above; the desktop activity opens only on Run/Resume.
                    return@RuntimeLauncher
                }
                // Let the dashboard's black launch bubble expand, play its
                // boot-logo lifecycle (fade in, hold fully, fade out —
                // coordinator clears launching at +1500ms, logo gone by
                // +2000ms), then hand over to the desktop activity,
                // whose black fade reveals the stationary desktop.
                lifecycleScope.launch {
                    delay(2000)
                    val anland = CompositorMode.isAnlandRequested(this@MainActivity)
                    if (anland) {
                        Log.i("WinlandDiag", "Display transport: Winland Rust engine (android_main)")
                        startActivity(Intent(this@MainActivity, com.winland.server.desktop.WinlandDesktopActivity::class.java).apply {
                            // Reuse the live WinlandDesktopActivity instead of stacking a new
                            // instance (a second onCreate kills the process and loses
                            // the guest session and keyboard state).
                            addFlags(Intent.FLAG_ACTIVITY_REORDER_TO_FRONT)
                            putExtra("distro_id", distroId)
                            putExtra("input_mode", uiViewModel.inputMode.value.value)
                            uiViewModel.runButtonCenters[distroId]?.let { (cx, cy) ->
                                putExtra("bubble_cx", cx)
                                putExtra("bubble_cy", cy)
                                Log.i("WinlandDiag", "bubble extras distro=$distroId cx=$cx cy=$cy")
                            }
                        })
                        // Bubble dissolved into the desktop via one window
                        // crossfade (black dashboard window held underneath
                        // while the desktop fades in over it): no second
                        // bubble, no hole, no rectangular pop.
                        if (Build.VERSION.SDK_INT >= 34) {
                            // OVERRIDE_TRANSIT_OPEN=0, OVERRIDE_TRANSIT_CLOSE=1 (Activity API 34 literals;
                            // the named constants are not in this compileSdk).
                            overrideActivityTransition(
                                0,
                                R.anim.winland_window_fade_in,
                                R.anim.winland_window_fade_out
                            )
                            overrideActivityTransition(1, 0, 0)
                        }
                    } else {
                        Log.i("WinlandDiag", "Display transport: Smithay (legacy)")
                        startActivity(Intent(this@MainActivity, DisplayActivity::class.java).apply {
                            putExtra("distro_id", distroId)
                        })
                    }
                }
            }
        )
    }

    private val usbManager by lazy {
        getSystemService(Context.USB_SERVICE) as UsbManager
    }
    private val platformController by lazy {
        MainActivityPlatformController(
            activity = this,
            usbManager = usbManager,
            showToast = ::showToastSafe
        )
    }

    private fun showToastSafe(message: String, longDuration: Boolean = false) {
        if (isFinishing || isDestroyed) return
        if (!lifecycle.currentState.isAtLeast(androidx.lifecycle.Lifecycle.State.STARTED)) return
        // Shown as Snackbar in the dashboard (buffered until composed).
        uiViewModel.showMessage(message, longDuration)
    }

    private val permissionLauncher = registerForActivityResult(
        ActivityResultContracts.RequestMultiplePermissions()
    ) { permissions ->
        val allGranted = permissions.all { it.value }
        if (!allGranted) {
            showToastSafe("Required permissions denied")
        }
        // Legacy/33+ storage grants arrive through this launcher: keep the
        // dashboard gate in sync (settings-screen grants land via onResume).
        uiViewModel.refreshStorageAccess(StorageAccessPolicy.current(this))
    }

    private inline fun traceLifecycle(name: String, block: () -> Unit) {
        val start = SystemClock.elapsedRealtime()
        Log.i(TAG, "$name start")
        try {
            block()
        } finally {
            val elapsed = SystemClock.elapsedRealtime() - start
            Log.i(TAG, "$name end (${elapsed}ms)")
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        traceLifecycle("onCreate") {
            super.onCreate(savedInstanceState)

            enableEdgeToEdge()

            if (!NativeBridge.isLoaded()) {
                showToastSafe("CRITICAL ERROR: Native libraries failed to load. The app cannot function.", longDuration = true)
            } else {
                // Keep runtime sockets (wayland/audio) available as soon as app opens.
                // Socket bootstrap moved to WinlandService (onCreate) for lifecycle ordering.
                // Deferred until storage is granted: without it the session can
                // only ever see empty folders, so starting sockets is pointless.
                refreshStorageAndBootstrap()
            }

            platformController.registerUsbReceiver()

            // Request permissions after a short delay to avoid blocking the window
            // during first layout (prevents ANR from FocusEvent timeout)
            lifecycleScope.launch {
                delay(500)
                platformController.requestRequiredPermissions(permissionLauncher)
                requestBatteryOptimizationExemptionIfNeeded()
                refreshStorageAndBootstrap()
            }

            setContent {
                val themeSettings by uiViewModel.themeSettings.collectAsState()

                WinlandServerTheme(
                    darkTheme = if (themeSettings.followSystemTheme) isSystemInDarkTheme() else themeSettings.darkModeEnabled,
                    dynamicColor = themeSettings.dynamicColorEnabled
                ) {
                    val scope = rememberCoroutineScope()
                    var rootAvailableState by remember { mutableStateOf(false) }
                    var showModeDialog by remember { mutableStateOf(false) }
                    var showRootDialog by remember { mutableStateOf(false) }
                    val executionMode by uiViewModel.executionMode.collectAsState()

                    LaunchedEffect(Unit) {
                        val root = withContext(Dispatchers.IO) { RootUtils.isRootAvailable() }
                        val proot = withContext(Dispatchers.IO) { RootUtils.isProotAvailable(this@MainActivity) }
                        rootAvailableState = root
                        when {
                            root && proot -> {
                                uiViewModel.refreshExecutionMode()
                                showModeDialog = true
                            }
                            root -> uiViewModel.setExecutionMode(ExecutionMode.ROOT)
                            proot -> uiViewModel.setExecutionMode(ExecutionMode.PROOT)
                            else -> showRootDialog = true
                        }
                    }

                    if (showModeDialog) {
                        ExecutionModeDialog(
                            initial = executionMode,
                            rootAvailable = rootAvailableState,
                            onConfirm = { mode ->
                                uiViewModel.setExecutionMode(mode)
                                showModeDialog = false
                            }
                        )
                    }

                    if (showRootDialog) {
                        RootAccessRequiredDialog(
                            onRetry = {
                                scope.launch {
                                    val root = withContext(Dispatchers.IO) { RootUtils.isRootAvailable() }
                                    val proot = withContext(Dispatchers.IO) { RootUtils.isProotAvailable(this@MainActivity) }
                                    rootAvailableState = root
                                    if (root || proot) {
                                        showRootDialog = false
                                        when {
                                            root && proot -> showModeDialog = true
                                            root -> uiViewModel.setExecutionMode(ExecutionMode.ROOT)
                                            else -> uiViewModel.setExecutionMode(ExecutionMode.PROOT)
                                        }
                                    }
                                }
                            },
                            onExit = { finish() }
                        )
                    }

                    Surface(
                        modifier = Modifier.fillMaxSize(),
                        color = MaterialTheme.colorScheme.background
                    ) {
                        WinlandDashboardScreen(
                            distros = DistroCatalog.supportedDistros,
                            viewModel = uiViewModel,
                            actions = WinlandDashboardActions(
                                onRequestUsb = { platformController.requestUsbPermission() },
                                onDistroInstall = { distro -> actionCoordinator.handleDistroInstall(distro) },
                                onDistroSetup = { distroId -> actionCoordinator.handleDistroSetup(distroId) },
                                onDistroRun = { distroId -> actionCoordinator.handleDistroRun(distroId) },
                                onDistroStop = { distroId -> actionCoordinator.handleDistroStop(distroId) },
                                onDistroRestart = { distroId -> actionCoordinator.handleDistroRestart(distroId) },
                                onShowMessage = ::showToastSafe,
                                onRequestStorage = {
                                    platformController.requestStorageAccess(permissionLauncher)
                                    // Legacy/33+ runtime-dialog outcomes refresh via
                                    // permissionLauncher; settings-screen grants
                                    // (API 30+) land here through onResume.
                                }
                            )
                        )
                    }
                }
            }
        }
    }

    override fun onDestroy() {
        traceLifecycle("onDestroy") {
            super.onDestroy()
            platformController.unregisterUsbReceiver()
        }
    }

    override fun onResume() {
        super.onResume()
        // The all-files grant (API 30+) is given on the Settings screen, which
        // returns no result: re-check here and unlock the session when granted.
        refreshStorageAndBootstrap()
        // Unfreeze button geometry only after the first frame: layouts
        // during the resume window resize mix coordinate frames (see
        // DashboardTransitionHolder).
        window.decorView.postOnAnimation {
            // Refresh the exit backdrop from the dashboard as it now
            // looks (returning from the desktop: RUNNING/Resume state).
            val launching = uiViewModel.distroUiStates.value.values.any { it.isRunLaunching }
            if (!launching) DashboardTransitionHolder.captureFrom(this)
            DashboardTransitionHolder.lifecycleFrozen = false
        }
        // Keep the paused desktop surface hidden behind the dashboard
        // for as long as it is in front: relayouts can recreate the
        // surface VISIBLE minutes after an exit hand-off, leaking the
        // desktop panel into the nav-bar zone. Re-hide periodically
        // (each pass re-finds the current surface view).
        surfaceHideJob?.cancel()
        surfaceHideJob = lifecycleScope.launch {
            while (isActive) {
                // Detach-only: the first pass runs at onResume, before
                // this window's first frame - hiding the exit overlay
                // here would reopen the black hand-off gap. The
                // desktop activity hides it in onStop once covered.
                WinlandDesktopActivity.liveActivity?.hideSurfaceForDashboard(hideExitOverlay = false)
                delay(2000)
            }
        }
    }

    override fun onPause() {
        surfaceHideJob?.cancel()
        DashboardTransitionHolder.lifecycleFrozen = true
        super.onPause()
    }

    private fun refreshStorageAndBootstrap() {
        val access = StorageAccessPolicy.current(this)
        uiViewModel.refreshStorageAccess(access)
        if (access.canStartSession) {
            startWinlandService()
        }
    }

    private fun startWinlandService() {
        if (serviceStarted) return
        val intent = Intent(this, WinlandService::class.java)
        startForegroundService(intent)
        serviceStarted = true
    }

    /**
     * Every Run press re-delivers a start request (the service is already
     * alive in steady state): the explicit distro extra steers per-distro
     * staging, and switch_session asks the live desktop host to rebuild
     * its guest session in-process when the target distro differs from
     * the live one (or the previous guest already exited).
     */
    private fun startWinlandServiceForRun(distroId: String, switchSession: Boolean) {
        val intent = Intent(this, WinlandService::class.java).apply {
            putExtra("distro_id", distroId)
            putExtra("switch_session", switchSession)
            putExtra("input_mode", uiViewModel.inputMode.value.value)
        }
        startForegroundService(intent)
        serviceStarted = true
    }

    private fun requestBatteryOptimizationExemptionIfNeeded() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.M) return

        val powerManager = getSystemService(Context.POWER_SERVICE) as? PowerManager ?: return
        if (powerManager.isIgnoringBatteryOptimizations(packageName)) return

        try {
            val intent = Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS).apply {
                data = Uri.parse("package:$packageName")
            }
            startActivity(intent)
        } catch (e: Exception) {
            Log.w("MainActivity", "Failed to request battery optimization exemption", e)
        }
    }

}
