package com.winland.server.ui

import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.net.Uri
import android.provider.Settings
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.PressInteraction
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.runtime.rememberCoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.verticalScroll
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.core.keyframes
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.material.icons.filled.Check
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInWindow
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.ContentCopy
import androidx.compose.material.icons.filled.Download
import androidx.compose.material.icons.filled.FormatSize
import androidx.compose.material.icons.filled.Home
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Terminal
import androidx.compose.material.icons.filled.Usb
import androidx.compose.material.icons.filled.Update
import androidx.compose.material.icons.filled.OpenInNew
import androidx.compose.material.icons.filled.DarkMode
import androidx.compose.material.icons.filled.PowerSettingsNew
import androidx.compose.material.icons.filled.TouchApp
import androidx.compose.material.icons.filled.Laptop
import androidx.compose.material.icons.filled.Mouse
import androidx.compose.material.icons.filled.LightMode
import androidx.compose.material.icons.filled.PhoneAndroid
import androidx.compose.material.icons.filled.BugReport
import androidx.compose.material.icons.filled.Security
import androidx.compose.material.icons.filled.Info
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CenterAlignedTopAppBar
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.res.painterResource
import androidx.core.content.FileProvider
import androidx.compose.ui.window.Popup
import androidx.compose.ui.window.PopupProperties
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import com.winland.server.DashboardTab
import com.winland.server.ExecutionMode
import com.winland.server.ExecutionModeManager
import com.winland.server.LinuxDistro
import com.winland.server.MainViewModel
import com.winland.server.R
import com.winland.server.StorageAccess
import java.util.UUID
import java.io.File
import java.security.MessageDigest
import kotlinx.coroutines.CancellationException
import java.net.HttpURLConnection
import java.net.URL
import org.json.JSONObject
import com.winland.server.NativeBridge
import com.winland.server.engine.ChrootInstaller
import com.winland.server.engine.ProotManager
import com.winland.server.utils.RootUtils
import com.winland.server.utils.getInstalledDistros
import com.winland.server.ui.theme.ActionGreen
import com.winland.server.ui.theme.ActionBlue
import com.winland.server.ui.theme.ActionRed
import com.winland.server.ui.theme.WinlandCardShape
import com.winland.server.ui.theme.WinlandPillDark
import com.winland.server.ui.theme.WinlandPillLightBg
import com.winland.server.ui.theme.WinlandPillLightText
import com.winland.server.ui.theme.WinlandPillText

// Semantic action colors: Run = green, Restart = blue, Stop = red.
// Single hues readable on both dark and light themes (stepping stone
// toward the full blue-identity redesign, where these become theme roles).
private val RunGreen = ActionGreen
private val RestartBlue = ActionBlue
private val StopRed = ActionRed
private val UpdateOrange = Color(0xFFFF9800)

data class WinlandDashboardActions(
    val onRequestUsb: () -> Unit,
    val onDistroInstall: (LinuxDistro) -> Unit,
    val onDistroSetup: (String) -> Unit,
    val onDistroRun: (String) -> Unit,
    val onDistroStop: (String) -> Unit,
    val onDistroRestart: (String) -> Unit,
    val onShowMessage: (String, Boolean) -> Unit,
    val onRequestStorage: () -> Unit = {}
)

/**
 * Live Run/Resume button geometry (SCREEN px centre + size), refreshed
 * on every dashboard layout. The desktop exit shrink reads it live at
 * exit time (scroll/layout changes since launch cannot strand the
 * target) and morphs its final hole into the button's pill shape and
 * size before handing over to the dashboard.
 */
object DashboardTransitionHolder {
    private val buttonCenters = mutableMapOf<String, Pair<Float, Float>>()
    private val buttonSizes = mutableMapOf<String, Pair<Float, Float>>()

    /**
     * While frozen, layout callbacks must not overwrite the stored
     * geometry: during the launch/dismiss window resizes the button's
     * window-relative position and the decor's on-screen location are
     * updated in different traversals, so a mid-transition read mixes
     * two frames and poisons the stored centre by the status-bar
     * height. The dashboard freezes the holder via these flags while
     * launching and while paused; the last stable value stands.
     */
    @Volatile var launchFrozen: Boolean = false
    @Volatile var lifecycleFrozen: Boolean = false

    fun setButtonCenter(distroId: String, cx: Float, cy: Float, w: Float = 0f, h: Float = 0f) {
        if (launchFrozen || lifecycleFrozen) return
        buttonCenters[distroId] = cx to cy
        if (w > 0f && h > 0f) buttonSizes[distroId] = w to h
    }

    fun buttonCenter(distroId: String): Pair<Float, Float>? = buttonCenters[distroId]

    fun buttonSize(distroId: String): Pair<Float, Float>? = buttonSizes[distroId]

    /**
     * Latest dashboard frame (exit backdrop under the clipped desktop
     * surface), with its window's screen origin at capture time so it
     * can be drawn pixel-aligned over any window frame.
     */
    @Volatile var bitmap: Bitmap? = null
    @Volatile var bitmapOriginX: Float = 0f
    @Volatile var bitmapOriginY: Float = 0f

    fun set(b: Bitmap) {
        val old = bitmap
        bitmap = b
        if (old != null && old !== b) old.recycle()
    }

    /** Capture the activity's current dashboard frame as the exit backdrop. */
    fun captureFrom(activity: android.app.Activity) {
        runCatching {
            val decor = activity.window.decorView
            if (decor.width > 0 && decor.height > 0) {
                val loc = IntArray(2)
                decor.getLocationOnScreen(loc)
                val bmp = Bitmap.createBitmap(decor.width, decor.height, Bitmap.Config.ARGB_8888)
                decor.draw(Canvas(bmp))
                set(bmp)
                bitmapOriginX = loc[0].toFloat()
                bitmapOriginY = loc[1].toFloat()
            }
        }
    }
}

private enum class ConfirmAction { STOP, RESTART }

private data class TerminalSessionTab(
    val id: String = UUID.randomUUID().toString(),
    val label: MutableState<String>,
    val distroId: String,
    val isCustomName: MutableState<Boolean> = mutableStateOf(false),
    val ctrlActive: MutableState<Boolean> = mutableStateOf(false),
    val altActive: MutableState<Boolean> = mutableStateOf(false)
)

@Composable
fun WinlandDashboardScreen(
    distros: List<LinuxDistro>,
    viewModel: MainViewModel,
    actions: WinlandDashboardActions
) {
    val appContext = LocalContext.current
    val clipboard = LocalClipboardManager.current
    val haptics = LocalHapticFeedback.current
    val themeSettings by viewModel.themeSettings.collectAsState()
    val activeUiOperation by viewModel.activeUiOperation.collectAsState()
    val selectedTab by viewModel.selectedTab.collectAsState()
    val activeDistroId by viewModel.activeDistroId.collectAsState()
    val logsPaused by viewModel.logsPaused.collectAsState()
    val logSearchQuery by viewModel.logSearchQuery.collectAsState()
    val displayedLogs by viewModel.filteredLogs.collectAsState()
    val storageAccess by viewModel.storageAccess.collectAsState()
    val snackbarHostState = remember { SnackbarHostState() }
    var snackbarIsError by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        viewModel.messages.collect { (message, isError) ->
            snackbarIsError = isError
            snackbarHostState.showSnackbar(
                message = message,
                withDismissAction = false,
                duration = if (isError) SnackbarDuration.Long else SnackbarDuration.Short
            )
        }
    }
    val distroUiStates by viewModel.distroUiStates.collectAsState()
    val launchingDistroId = distroUiStates.entries.firstOrNull { it.value.isRunLaunching }?.key
    val launchingDistroName = launchingDistroId?.let { id ->
        distros.firstOrNull { it.id == id }?.name
    }
    val launchingCenter = launchingDistroId?.let { viewModel.runButtonCenters[it] }
    SideEffect { DashboardTransitionHolder.launchFrozen = launchingDistroName != null }
    LaunchedEffect(distros) {
        viewModel.ensureDistroStates(distros.map { it.id })
    }

    LaunchedEffect(Unit) {
        ChrootInstaller.logFlow.collect { line ->
            if (!logsPaused) {
                viewModel.appendLogLine(line)
            }
        }
    }

    val activeOperationText = when {
        activeUiOperation == MainViewModel.UiOperation.DOWNLOAD -> "Download + Extract running"
        activeUiOperation == MainViewModel.UiOperation.SETUP -> "Setup running"
        activeUiOperation == MainViewModel.UiOperation.RUN -> "Run launching"
        else -> null
    }

    val embeddedTerminal = remember { EmbeddedTerminal(appContext.applicationContext) }
    val keyboardController = LocalSoftwareKeyboardController.current

    var sessionTabs by remember {
        mutableStateOf(
            listOf(TerminalSessionTab(label = mutableStateOf("Session 1"), distroId = activeDistroId ?: "ubuntu"))
        )
    }
    var activeSessionId by remember { mutableStateOf(sessionTabs.first().id) }
    val activeSession = remember(sessionTabs, activeSessionId) {
        sessionTabs.first { it.id == activeSessionId }
    }

    fun addSession() {
        val newTab = TerminalSessionTab(
            label = mutableStateOf("Session ${sessionTabs.size + 1}"),
            distroId = activeSession.distroId
        )
        sessionTabs = sessionTabs + newTab
        activeSessionId = newTab.id
    }

    fun closeSession(tabId: String) {
        if (sessionTabs.size <= 1) return
        val closedIndex = sessionTabs.indexOfFirst { it.id == tabId }
        sessionTabs = sessionTabs.filter { it.id != tabId }
        embeddedTerminal.finishSession(tabId)
        if (activeSessionId == tabId) {
            val newIndex = closedIndex.coerceAtMost(sessionTabs.size - 1)
            activeSessionId = sessionTabs[newIndex].id
        }
        var counter = 0
        sessionTabs = sessionTabs.map { tab ->
            if (!tab.isCustomName.value) tab.copy(label = mutableStateOf("Session ${++counter}"), ctrlActive = tab.ctrlActive, altActive = tab.altActive, isCustomName = tab.isCustomName) else tab
        }
    }

    LaunchedEffect(selectedTab) {
        keyboardController?.hide()
    }

    // Fixed top inset (never animated): system-bar insets change when
    // the immersive desktop activity fronts/backs, which visibly
    // shifted this dashboard up/down (and exposed the desktop behind
    // it at the bottom edge). Pinning the inset keeps every element
    // pixel-stationary across transitions.
    val statusBarHeightPx = remember {
        appContext.resources.getIdentifier("status_bar_height", "dimen", "android")
            .takeIf { it > 0 }
            ?.let { appContext.resources.getDimensionPixelSize(it) }
            ?: 0
    }

    Box(modifier = Modifier.fillMaxSize()) {
    Scaffold(
        topBar = {
            if (selectedTab != DashboardTab.Terminal) {
                ProfessionalTopBar(activeOperationText = activeOperationText)
            }
        },
        snackbarHost = {
            SnackbarHost(
                hostState = snackbarHostState,
                modifier = Modifier.padding(start = 16.dp, end = 16.dp, bottom = 96.dp)
            ) { data -> WinlandSnackbar(data.visuals.message, snackbarIsError) }
        },
        contentWindowInsets = WindowInsets(0, statusBarHeightPx, 0, 0),
    ) { innerPadding ->
        BoxWithConstraints(modifier = Modifier.fillMaxSize().padding(innerPadding)) {
            val isWide = maxWidth >= 1000.dp

            Box(modifier = Modifier.fillMaxSize()) {
                if (selectedTab == DashboardTab.Terminal) {
                    val imeVisible = WindowInsets.ime.getBottom(LocalDensity.current) > 0
                    val termDark = if (themeSettings.followSystemTheme) isSystemInDarkTheme() else themeSettings.darkModeEnabled

                    LaunchedEffect(Unit) {
                        embeddedTerminal.onBarStateChanged = { sessionId, c, a ->
                            sessionTabs.find { it.id == sessionId }?.let { tab ->
                                tab.ctrlActive.value = c
                                tab.altActive.value = a
                            }
                        }
                    }

                    Column(
                        modifier = Modifier
                            .fillMaxSize()
                            .background(if (termDark) Color(0xFF282C34) else Color(0xFFFAFAFC))
                            .imePadding()
                            .padding(bottom = if (imeVisible) 0.dp else 84.dp)
                    ) {
                        var showRenameDialog by remember { mutableStateOf<TerminalSessionTab?>(null) }

                        fun renameSession(tabId: String, newLabel: String) {
                            if (newLabel.isBlank()) return
                            val tab = sessionTabs.first { it.id == tabId }
                            tab.label.value = newLabel.trim()
                            tab.isCustomName.value = true
                        }

                        showRenameDialog?.let { tab ->
                            var textValue by remember(tab.id) { mutableStateOf(tab.label.value) }
                            AlertDialog(
                                onDismissRequest = { showRenameDialog = null },
                                shape = RoundedCornerShape(24.dp),
                                containerColor = MaterialTheme.colorScheme.surfaceContainerHigh,
                                title = { Text("Rename Session", fontWeight = FontWeight.SemiBold) },
                                text = {
                                    OutlinedTextField(
                                        value = textValue,
                                        onValueChange = { textValue = it },
                                        singleLine = true,
                                        shape = RoundedCornerShape(12.dp),
                                        colors = OutlinedTextFieldDefaults.colors(
                                            focusedContainerColor = MaterialTheme.colorScheme.surfaceContainerLowest,
                                            unfocusedContainerColor = MaterialTheme.colorScheme.surfaceContainerLowest,
                                            focusedBorderColor = MaterialTheme.colorScheme.primary,
                                            unfocusedBorderColor = MaterialTheme.colorScheme.outlineVariant,
                                            focusedTextColor = MaterialTheme.colorScheme.onSurface,
                                            unfocusedTextColor = MaterialTheme.colorScheme.onSurface
                                        ),
                                        modifier = Modifier.fillMaxWidth()
                                    )
                                },
                                confirmButton = {
                                    Button(
                                        onClick = {
                                            renameSession(tab.id, textValue)
                                            showRenameDialog = null
                                        },
                                        shape = CircleShape
                                    ) {
                                        Text("Rename")
                                    }
                                },
                                dismissButton = {
                                    TextButton(onClick = { showRenameDialog = null }) {
                                        Text("Cancel")
                                    }
                                }
                            )
                        }

                        SessionSwitcherBar(
                            sessionTabs = sessionTabs,
                            activeSessionId = activeSessionId,
                            onSelectTab = { activeSessionId = it },
                            onCloseTab = { closeSession(it) },
                            onAddTab = { addSession() },
                            onRenameRequest = { showRenameDialog = it },
                            modifier = Modifier.fillMaxWidth()
                        )
                        Box(modifier = Modifier.weight(1f)) {
                            AndroidView(
                                factory = { _ ->
                                    embeddedTerminal.forceDarkTheme = termDark
                                    val view = embeddedTerminal.createView()
                                    embeddedTerminal.startSession(activeSessionId, activeSession.distroId)
                                    view
                                },
                                update = { view ->
                                    embeddedTerminal.refreshTheme(termDark)
                                    embeddedTerminal.attachSession(view, activeSessionId, activeSession.distroId)
                                },
                                modifier = Modifier.fillMaxSize()
                            )
                        }
                        if (imeVisible) {
                            TerminalExtraKeysBar(
                                ctrlActive = activeSession.ctrlActive.value,
                                altActive = activeSession.altActive.value,
                                onCtrlToggle = {
                                    val newVal = !activeSession.ctrlActive.value
                                    activeSession.ctrlActive.value = newVal
                                    embeddedTerminal.setModifierState(activeSessionId, newVal, activeSession.altActive.value)
                                },
                                onAltToggle = {
                                    val newVal = !activeSession.altActive.value
                                    activeSession.altActive.value = newVal
                                    embeddedTerminal.setModifierState(activeSessionId, activeSession.ctrlActive.value, newVal)
                                },
                                onKey = { key ->
                                    embeddedTerminal.sendSpecialKey(key)
                                },
                                modifier = Modifier.fillMaxWidth()
                            )
                        }
                    }
                } else {
                    Column(
                        modifier = Modifier
                            .fillMaxSize()
                            .padding(horizontal = 14.dp)
                            .padding(bottom = 84.dp)
                    ) {
                        Spacer(Modifier.height(6.dp))

                        // Storage gate: without a raw filesystem grant the guest
                        // bind shows empty folders and Run is blocked. The card
                        // only leaves when access is FULL.
                        if (storageAccess != StorageAccess.FULL && selectedTab == DashboardTab.Home) {
                            GlassCard(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .padding(top = 2.dp, bottom = 6.dp),
                                shape = RoundedCornerShape(12.dp)
                            ) {
                                Row(
                                    modifier = Modifier.padding(horizontal = 12.dp, vertical = 10.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(8.dp)
                                ) {
                                    Text(
                                        text = if (storageAccess == StorageAccess.NONE)
                                            "Phone storage is blocked: the desktop will show empty folders until file access is granted. Run stays disabled."
                                        else
                                            "Limited storage: only photos, video and audio are visible. Grant full access for Downloads and documents.",
                                        modifier = Modifier.weight(1f),
                                        color = MaterialTheme.colorScheme.onTertiaryContainer,
                                        style = MaterialTheme.typography.labelLarge
                                    )
                                    Button(onClick = actions.onRequestStorage) {
                                        Text(if (storageAccess == StorageAccess.NONE) "Grant access" else "Grant full")
                                    }
                                }
                            }
                        }

                        if (selectedTab == DashboardTab.Home) {
                            if (isWide) {
                                Row(
                                    modifier = Modifier.fillMaxWidth().weight(1f).padding(bottom = 28.dp),
                                    horizontalArrangement = Arrangement.spacedBy(12.dp)
                                ) {
                                    LogPanel(
                                        displayedLogs = displayedLogs,
                                        logSearchQuery = logSearchQuery,
                                        logsPaused = logsPaused,
                                        onCopyLogs = { clipboard.setText(AnnotatedString(displayedLogs.joinToString("\n"))) },
                                        onToggleLogsPaused = { viewModel.toggleLogsPaused() },
                                        onSearchChange = { viewModel.setLogSearchQuery(it) },
                                        modifier = Modifier.weight(1.4f)
                                    )
                                    LazyColumn(
                                        modifier = Modifier.weight(1f),
                                        verticalArrangement = Arrangement.spacedBy(12.dp)
                                    ) {
                                        items(distros) { distro ->
                                            DistroCard(distro, viewModel, actions)
                                        }
                                    }
                                }
                            } else {
                                LazyColumn(
                                    modifier = Modifier.fillMaxWidth().weight(1f),
                                    contentPadding = PaddingValues(bottom = 28.dp),
                                    verticalArrangement = Arrangement.spacedBy(12.dp)
                                ) {
                                    items(distros) { distro ->
                                        DistroCard(distro, viewModel, actions)
                                    }
                                    item {
                                        LogPanel(
                                            displayedLogs = displayedLogs,
                                            logSearchQuery = logSearchQuery,
                                            logsPaused = logsPaused,
                                            onCopyLogs = { clipboard.setText(AnnotatedString(displayedLogs.joinToString("\n"))) },
                                            onToggleLogsPaused = { viewModel.toggleLogsPaused() },
                                            onSearchChange = { viewModel.setLogSearchQuery(it) },
                                            modifier = Modifier.fillMaxWidth().height(280.dp)
                                        )
                                    }
                                }
                            }
                        } else {
                            SettingsPanel(
                                distros = distros,
                                viewModel = viewModel,
                                followSystemTheme = themeSettings.followSystemTheme,
                                darkModeEnabled = themeSettings.darkModeEnabled,
                                dynamicColorEnabled = themeSettings.dynamicColorEnabled,
                                onDynamicColorChanged = { viewModel.updateDynamicColor(it) },
                                onThemeModeChanged = { followSystem, darkEnabled ->
                                    viewModel.updateThemeMode(followSystem, darkEnabled)
                                },
                                onRequestUsb = actions.onRequestUsb,
                                onStopChroot = { activeDistroId?.let { actions.onDistroStop(it) } },
                                onRestartChroot = { activeDistroId?.let { actions.onDistroRestart(it) } },
                                onDefaultDistroSelected = { distroId ->
                                    viewModel.setActiveDistro(distroId)
                                    val activeTab = sessionTabs.firstOrNull { it.id == activeSessionId }
                                    if (activeTab != null && activeTab.distroId != distroId) {
                                        sessionTabs = sessionTabs.map { tab ->
                                            if (tab.id == activeSessionId) tab.copy(distroId = distroId) else tab
                                        }
                                        embeddedTerminal.releaseSession(activeSessionId)
                                    }
                                },
                                activeDistroId = activeDistroId,
                                controlsEnabled = activeUiOperation == null,
                                modifier = Modifier.fillMaxWidth().weight(1f)
                            )
                        }
                    }
                }

                ModernNavigationBar(
                    selectedTab = selectedTab,
                    onTabSelected = {
                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        viewModel.setSelectedTab(it)
                    },
                    modifier = Modifier.align(Alignment.BottomCenter)
                )
            }
        }
    }
    LaunchBubbleOverlay(visible = launchingDistroName != null, distroName = launchingDistroName.orEmpty(), distroId = launchingDistroId.orEmpty(), centerXpx = launchingCenter?.first, centerYpx = launchingCenter?.second)
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun LogPanel(
    displayedLogs: List<String>,
    logSearchQuery: String,
    logsPaused: Boolean,
    onCopyLogs: () -> Unit,
    onToggleLogsPaused: () -> Unit,
    onSearchChange: (String) -> Unit,
    modifier: Modifier = Modifier
) {
    GlassCard(
        modifier = modifier,
        shape = WinlandCardShape
    ) {
        Column(modifier = Modifier.fillMaxSize().padding(10.dp)) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text("Live Logs", fontWeight = FontWeight.SemiBold)
                Spacer(Modifier.width(8.dp))
                val livePulseAnim = rememberInfiniteTransition(label = "livePulse")
                val livePulse by livePulseAnim.animateFloat(
                    initialValue = 1f,
                    targetValue = 0.35f,
                    animationSpec = infiniteRepeatable(tween(700, easing = LinearEasing), RepeatMode.Reverse),
                    label = "livePulseAlpha"
                )
                Surface(
                    shape = CircleShape,
                    color = if (logsPaused) Color(0xFFF59E0B).copy(alpha = 0.12f)
                    else Color(0xFF10B981).copy(alpha = 0.12f)
                ) {
                    Row(
                        modifier = Modifier.padding(horizontal = 8.dp, vertical = 3.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Box(
                            Modifier
                                .size(6.dp)
                                .clip(CircleShape)
                                .background(if (logsPaused) Color(0xFFF59E0B) else Color(0xFF10B981))
                                .alpha(if (logsPaused) 1f else livePulse)
                        )
                        Spacer(Modifier.width(4.dp))
                        Text(
                            if (logsPaused) "PAUSED" else "LIVE",
                            fontSize = 10.sp,
                            fontWeight = FontWeight.Medium,
                            color = if (logsPaused) Color(0xFFF59E0B) else Color(0xFF10B981)
                        )
                    }
                }
                Spacer(Modifier.weight(1f))
                var logsCopied by remember { mutableStateOf(false) }
                LaunchedEffect(logsCopied) {
                    if (logsCopied) {
                        delay(1500)
                        logsCopied = false
                    }
                }
                Box(
                    Modifier
                        .size(36.dp)
                        .clip(RoundedCornerShape(10.dp))
                        .clickable { onCopyLogs(); logsCopied = true },
                    contentAlignment = Alignment.Center
                ) {
                    Icon(
                        if (logsCopied) Icons.Default.Check else Icons.Default.ContentCopy,
                        "Copy logs",
                        tint = if (logsCopied) Color(0xFF10B981) else MaterialTheme.colorScheme.onSurface,
                        modifier = Modifier.size(20.dp)
                    )
                }
                Box(
                    Modifier
                        .size(30.dp)
                        .shadow(0.dp, RoundedCornerShape(9.dp))
                        .clip(RoundedCornerShape(9.dp))
                        .background(
                            if (logsPaused) MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.12f)
                            else Color.Transparent
                        )
                        .clickable { onToggleLogsPaused() },
                    contentAlignment = Alignment.Center
                ) {
                    Icon(
                        if (logsPaused) Icons.Default.PlayArrow else Icons.Default.Pause,
                        if (logsPaused) "Resume logs" else "Pause logs",
                        tint = if (logsPaused) Color(0xFF60A5FA) else MaterialTheme.colorScheme.onSurface,
                        modifier = Modifier.size(17.dp)
                    )
                }
            }

            var searchFocused by remember { mutableStateOf(false) }
            val searchRot by animateFloatAsState(
                targetValue = if (searchFocused) -12f else 0f,
                animationSpec = tween(300),
                label = "searchRot"
            )
            Spacer(Modifier.height(6.dp))
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(12.dp))
                    .background(MaterialTheme.colorScheme.surfaceContainerLowest)
                    .border(
                        1.dp,
                        if (searchFocused) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.outlineVariant,
                        RoundedCornerShape(12.dp)
                    )
                    .padding(horizontal = 12.dp, vertical = 7.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                BasicTextField(
                    value = logSearchQuery,
                    onValueChange = onSearchChange,
                    modifier = Modifier
                        .weight(1f)
                        .onFocusChanged { searchFocused = it.isFocused },
                    singleLine = true,
                    textStyle = LocalTextStyle.current.copy(
                        color = MaterialTheme.colorScheme.onSurface,
                        fontSize = 12.sp
                    ),
                    cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
                    decorationBox = { inner ->
                        Box {
                            if (logSearchQuery.isEmpty()) {
                                Text(
                                    "Filter logs...",
                                    fontSize = 12.sp,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant
                                )
                            }
                            inner()
                        }
                    }
                )
                Spacer(Modifier.width(8.dp))
                Icon(
                    Icons.Default.Search,
                    "Search logs",
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.size(18.dp).graphicsLayer {
                        rotationZ = searchRot
                        val s = if (searchFocused) 1.08f else 1f
                        scaleX = s
                        scaleY = s
                    }
                )
            }

            val listState = rememberLazyListState()
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(top = 8.dp)
                    .clip(RoundedCornerShape(18.dp))
                    .background(MaterialTheme.colorScheme.surface)
                    .border(1.dp, MaterialTheme.colorScheme.outlineVariant, RoundedCornerShape(18.dp))
            ) {
                if (displayedLogs.isEmpty()) {
                    val cursorAnim = rememberInfiniteTransition(label = "cursorBlink")
                    val cursorAlpha by cursorAnim.animateFloat(
                        initialValue = 1f,
                        targetValue = 0f,
                        animationSpec = infiniteRepeatable(tween(550, easing = LinearEasing), RepeatMode.Reverse),
                        label = "cursorAlpha"
                    )
                    Column(
                        modifier = Modifier.fillMaxSize().padding(24.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.Center
                    ) {
                        Box(
                            modifier = Modifier
                                .size(width = 48.dp, height = 40.dp)
                                .clip(RoundedCornerShape(12.dp))
                                .background(MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.7f)),
                            contentAlignment = Alignment.Center
                        ) {
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Icon(
                                    Icons.Default.Terminal,
                                    contentDescription = null,
                                    tint = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.7f),
                                    modifier = Modifier.size(22.dp)
                                )
                                Spacer(Modifier.width(4.dp))
                                Box(
                                    Modifier
                                        .size(width = 12.dp, height = 3.dp)
                                        .clip(RoundedCornerShape(2.dp))
                                        .background(MaterialTheme.colorScheme.onSurfaceVariant)
                                        .alpha(cursorAlpha)
                                )
                            }
                        }
                        Spacer(Modifier.height(10.dp))
                        Text(
                            "No logs yet",
                            style = MaterialTheme.typography.titleMedium,
                            fontWeight = FontWeight.SemiBold
                        )
                        Spacer(Modifier.height(4.dp))
                        Text(
                            "Run an operation (Install, Setup, Run) and live output will appear here.",
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant
                        )
                    }
                } else {
                    SelectionContainer {
                        LazyColumn(
                            state = listState,
                            modifier = Modifier.fillMaxSize().padding(horizontal = 10.dp, vertical = 6.dp),
                            verticalArrangement = Arrangement.spacedBy(0.dp)
                        ) {
                            items(
                                count = displayedLogs.size,
                                key = { index -> index }
                            ) { index ->
                                val line = displayedLogs[index]
                                Column(modifier = Modifier.animateItemPlacement()) {
                                    Row(modifier = Modifier.padding(bottom = 5.dp)) {
                                        val tsEnd = line.indexOf("] ")
                                        if (tsEnd in 1..12 && line.startsWith("[")) {
                                            Text(
                                                text = line.substring(0, tsEnd + 1),
                                                color = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.75f),
                                                fontFamily = FontFamily.Monospace,
                                                fontSize = 12.sp,
                                                lineHeight = 16.sp
                                            )
                                            Spacer(Modifier.width(6.dp))
                                            Text(
                                                text = line.substring(tsEnd + 2),
                                                color = logLineColor(line, MaterialTheme.colorScheme.onSurface),
                                                fontFamily = FontFamily.Monospace,
                                                fontSize = 12.sp,
                                                lineHeight = 16.sp,
                                                modifier = Modifier.weight(1f)
                                            )
                                        } else {
                                            Text(
                                                text = line,
                                                color = logLineColor(line, MaterialTheme.colorScheme.onSurface),
                                                fontFamily = FontFamily.Monospace,
                                                fontSize = 12.sp,
                                                lineHeight = 16.sp,
                                                modifier = Modifier.weight(1f)
                                            )
                                        }
                                    }
                                    if (index < displayedLogs.lastIndex) {
                                        HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.35f))
                                        Spacer(Modifier.height(5.dp))
                                    }
                                }
                            }
                        }
                    }
                    LaunchedEffect(displayedLogs.size) {
                        if (displayedLogs.isNotEmpty()) {
                            listState.animateScrollToItem(displayedLogs.size - 1)
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun SettingsPanel(
    distros: List<LinuxDistro>,
    viewModel: MainViewModel,
    followSystemTheme: Boolean,
    darkModeEnabled: Boolean,
    dynamicColorEnabled: Boolean,
    onThemeModeChanged: (Boolean, Boolean) -> Unit,
    onDynamicColorChanged: (Boolean) -> Unit,
    onRequestUsb: () -> Unit,
    onStopChroot: () -> Unit,
    onRestartChroot: () -> Unit,
    onDefaultDistroSelected: (String) -> Unit,
    activeDistroId: String?,
    controlsEnabled: Boolean,
    modifier: Modifier = Modifier
) {
    val appContext = LocalContext.current
    var localFollowSystem by remember { mutableStateOf(followSystemTheme) }
    var localDarkMode by remember { mutableStateOf(darkModeEnabled) }
    val installedDistros = remember { appContext.getInstalledDistros() }

    LaunchedEffect(followSystemTheme, darkModeEnabled) {
        localFollowSystem = followSystemTheme
        localDarkMode = darkModeEnabled
    }

    val scroll = rememberScrollState()
    var confirmAction by remember { mutableStateOf<ConfirmAction?>(null) }

    Column(
        modifier = modifier
            .verticalScroll(scroll)
            .padding(start = 4.dp, end = 4.dp, bottom = 28.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp)
    ) {
        Text(
            text = "Settings",
            style = MaterialTheme.typography.headlineMedium,
            fontWeight = FontWeight.SemiBold,
            modifier = Modifier.padding(top = 6.dp)
        )

        GlassCard {
            Column(modifier = Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                SectionHeader(icon = Icons.Default.Home, title = "Default Distro")
                HorizontalDivider(modifier = Modifier.padding(vertical = 2.dp), color = MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.5f))
                distros.forEach { distro ->
                    val isInstalled = distro.id in installedDistros
                    val isActive = distro.id == activeDistroId
                    val canSelect = isInstalled
                    GlassSurface(
                        onClick = { if (canSelect) onDefaultDistroSelected(distro.id) },
                        selected = isActive,
                        enabled = canSelect,
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(horizontal = 16.dp, vertical = 14.dp),
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            RadioButton(
                                selected = isActive,
                                onClick = {},
                                enabled = canSelect
                            )
                            Spacer(Modifier.width(12.dp))
                            Column(modifier = Modifier.weight(1f)) {
                                Text(
                                    text = distro.name,
                                    style = MaterialTheme.typography.bodyLarge,
                                    fontWeight = if (isActive) FontWeight.SemiBold else FontWeight.Normal
                                )
                                Text(
                                    text = if (isInstalled) "Installed" else "Not installed",
                                    style = MaterialTheme.typography.bodySmall,
                                    color = if (isInstalled) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.error
                                )
                            }
                        }
                    }
                }
            }
        }

        GlassCard {
            Column(modifier = Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                SectionHeader(icon = Icons.Default.Security, title = "Execution Mode")
                HorizontalDivider(modifier = Modifier.padding(vertical = 2.dp), color = MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.5f))

                val currentMode by viewModel.executionMode.collectAsState()
                var rootAvailable by remember { mutableStateOf(false) }
                LaunchedEffect(Unit) {
                    rootAvailable = withContext(Dispatchers.IO) { RootUtils.isRootAvailable() }
                }
                var showRestartDialog by remember { mutableStateOf(false) }
                var pendingMode by remember { mutableStateOf<ExecutionMode?>(null) }

                ExecutionMode.entries.forEach { mode ->
                    val isSelected = currentMode == mode
                    val modeEnabled = mode != ExecutionMode.ROOT || rootAvailable
                    GlassSurface(
                        onClick = {
                            if (!modeEnabled) return@GlassSurface
                            if (!isSelected) {
                                pendingMode = mode
                                showRestartDialog = true
                            }
                        },
                        selected = isSelected,
                        enabled = modeEnabled,
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .alpha(if (modeEnabled) 1f else 0.45f)
                                .padding(horizontal = 16.dp, vertical = 14.dp),
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            RadioButton(selected = isSelected, onClick = {}, enabled = modeEnabled)
                            Spacer(Modifier.width(12.dp))
                            Column(modifier = Modifier.weight(1f)) {
                                Text(
                                    text = when (mode) {
                                        ExecutionMode.ROOT -> "Root (chroot)"
                                        ExecutionMode.PROOT -> "Rootless (proot)"
                                    },
                                    style = MaterialTheme.typography.bodyLarge,
                                    fontWeight = if (isSelected) FontWeight.SemiBold else FontWeight.Normal
                                )
                                Text(
                                    text = when (mode) {
                                        ExecutionMode.ROOT -> "Needs a rooted device. Real mounts, full system capabilities."
                                        ExecutionMode.PROOT -> "Works without root. User-space isolation via the bundled proot binary."
                                    },
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant
                                )
                            }
                        }
                    }
                }

                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    var seccompOff by remember {
                        mutableStateOf(!ProotManager.noSeccomp(appContext))
                    }
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            text = "proot seccomp acceleration",
                            style = MaterialTheme.typography.bodyLarge
                        )
                        Text(
                            text = "Experimental: faster syscalls, may fail on some kernels. Restart the desktop to take effect.",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant
                        )
                    }
                    Switch(
                        checked = seccompOff,
                        onCheckedChange = {
                            seccompOff = it
                            ProotManager.setNoSeccomp(appContext, !it)
                        }
                    )
                }

                if (showRestartDialog && pendingMode != null) {
                    val leavingRoot = currentMode == ExecutionMode.ROOT && pendingMode == ExecutionMode.PROOT
                    AlertDialog(
                        onDismissRequest = { showRestartDialog = false; pendingMode = null },
                        title = { Text("Restart required") },
                        text = {
                            Text(
                                if (leavingRoot)
                                    "Switching from Root (chroot) to Rootless (proot): do NOT disable root until the switch and the first proot boot complete. Root is needed to delete the previous session's files (hidden/logs); without it, root-owned leftovers cannot be removed and the next boot may fail. You may disable root afterwards. The app will restart now."
                                else
                                    "Switching execution mode requires restarting the app. Previous session logs/hidden files will be cleaned automatically on next boot (with root when available). The new mode will take effect on next launch."
                            )
                        },
                        confirmButton = {
                            Button(onClick = {
                                val mode = pendingMode!!
                                viewModel.setExecutionMode(mode)
                                pendingMode = null
                                showRestartDialog = false
                                val ctx = appContext
                                val intent = ctx.packageManager.getLaunchIntentForPackage(ctx.packageName)
                                if (intent != null) {
                                    intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TASK)
                                    ctx.startActivity(intent)
                                }
                            }) { Text("Restart now") }
                        },
                        dismissButton = {
                            TextButton(onClick = { showRestartDialog = false; pendingMode = null }) { Text("Cancel") }
                        }
                    )
                }
            }
        }

        GlassCard {
            Column(modifier = Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                SectionHeader(icon = Icons.Default.DarkMode, title = "Appearance")

                Text(
                    text = "Theme",
                    style = MaterialTheme.typography.labelLarge,
                    color = MaterialTheme.colorScheme.onSurfaceVariant
                )

                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp)
                ) {
                    data class ThemeOption(val label: String, val icon: androidx.compose.ui.graphics.vector.ImageVector, val onClick: () -> Unit, val isSelected: () -> Boolean)
                    val themeOptions = listOf(
                        ThemeOption("System", Icons.Default.PhoneAndroid, { localFollowSystem = true; onThemeModeChanged(true, localDarkMode) }, { localFollowSystem }),
                        ThemeOption("Dark", Icons.Default.DarkMode, { localFollowSystem = false; localDarkMode = true; onThemeModeChanged(false, true) }, { !localFollowSystem && localDarkMode }),
                        ThemeOption("Light", Icons.Default.LightMode, { localFollowSystem = false; localDarkMode = false; onThemeModeChanged(false, false) }, { !localFollowSystem && !localDarkMode }),
                    )
                    themeOptions.forEach { option ->
                        val isSelected = option.isSelected()
                        GlassSurface(
                            onClick = option.onClick,
                            selected = isSelected,
                            modifier = Modifier.weight(1f),
                            shape = RoundedCornerShape(12.dp)
                        ) {
                            Column(
                                modifier = Modifier.padding(vertical = 12.dp),
                                horizontalAlignment = Alignment.CenterHorizontally
                            ) {
                                Icon(
                                    imageVector = option.icon,
                                    contentDescription = option.label,
                                    tint = if (isSelected) MaterialTheme.colorScheme.onPrimaryContainer else MaterialTheme.colorScheme.onSurfaceVariant,
                                    modifier = Modifier.size(20.dp)
                                )
                                Spacer(Modifier.height(4.dp))
                                Text(
                                    text = option.label,
                                    style = MaterialTheme.typography.labelLarge,
                                    fontWeight = if (isSelected) FontWeight.SemiBold else FontWeight.Normal
                                )
                            }
                        }
                    }
                }

                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            text = "Dynamic color",
                            style = MaterialTheme.typography.bodyLarge
                        )
                        Text(
                            text = "Follow wallpaper colors on Android 12+",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant
                        )
                    }
                    Switch(
                        checked = dynamicColorEnabled,
                        onCheckedChange = onDynamicColorChanged
                    )
                }

            }
        }

        GlassCard {
            Column(modifier = Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                SectionHeader(icon = Icons.Default.PowerSettingsNew, title = "Runtime Controls")
                val runtimeReady = activeDistroId != null
                val buttonsEnabled = controlsEnabled && runtimeReady

                Text(
                    text = if (runtimeReady) "Active distro: $activeDistroId" else "No active distro. Install and setup first.",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant
                )

                Row(horizontalArrangement = Arrangement.spacedBy(10.dp), modifier = Modifier.fillMaxWidth()) {
                    Button(
                        onClick = { confirmAction = ConfirmAction.STOP },
                        enabled = buttonsEnabled,
                        modifier = Modifier.weight(1f).heightIn(min = 52.dp),
                        colors = ButtonDefaults.buttonColors(containerColor = StopRed, contentColor = Color.White)
                    ) {
                        Text("Stop")
                    }
                    Button(
                        onClick = { confirmAction = ConfirmAction.RESTART },
                        enabled = buttonsEnabled,
                        modifier = Modifier.weight(1f).heightIn(min = 52.dp),
                        colors = ButtonDefaults.buttonColors(containerColor = RestartBlue, contentColor = Color.White)
                    ) {
                        Text("Restart")
                    }
                }
                OutlinedButton(
                    onClick = onRequestUsb,
                    enabled = controlsEnabled,
                    modifier = Modifier.fillMaxWidth().heightIn(min = 52.dp)
                ) {
                    Icon(Icons.Default.Usb, contentDescription = "Request USB")
                    Spacer(Modifier.width(8.dp))
                    Text("USB")
                }
            }
        }
        GlassCard {
            Column(modifier = Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                SectionHeader(icon = Icons.Default.TouchApp, title = "Input Mode")

                Spacer(Modifier.height(4.dp))

                val currentMode by viewModel.inputMode.collectAsState()

                MainViewModel.InputMode.entries.forEach { mode ->
                    val isSelected = currentMode == mode
                    GlassSurface(
                        onClick = { viewModel.updateInputMode(mode) },
                        selected = isSelected,
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(horizontal = 16.dp, vertical = 14.dp),
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            RadioButton(
                                selected = isSelected,
                                onClick = {}
                            )
                            Spacer(Modifier.width(12.dp))
                            Text(
                                text = "${mode.name} Mode",
                                style = MaterialTheme.typography.bodyLarge,
                                fontWeight = if (isSelected) FontWeight.SemiBold else FontWeight.Medium
                            )
                            Spacer(Modifier.weight(1f))
                            Icon(
                                imageVector = when (mode) {
                                    MainViewModel.InputMode.Touch -> Icons.Default.TouchApp
                                    MainViewModel.InputMode.Trackpad -> Icons.Default.Laptop
                                    MainViewModel.InputMode.Mouse -> Icons.Default.Mouse
                                },
                                contentDescription = "${mode.name} mode",
                                tint = if (isSelected) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
                                modifier = Modifier.size(20.dp)
                            )
                        }
                    }
                }
            }
        }

        GlassCard {
            Column(modifier = Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                SectionHeader(icon = Icons.Default.Update, title = "App")
                HorizontalDivider(modifier = Modifier.padding(vertical = 2.dp), color = MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.5f))

                val currentAppVersion = remember {
                    runCatching { appContext.packageManager.getPackageInfo(appContext.packageName, 0).versionName }
                        .getOrNull() ?: "?"
                }
                val updateScope = rememberCoroutineScope()
                var checkingUpdate by remember { mutableStateOf(false) }
                var updateAvailableVersion by remember { mutableStateOf<String?>(null) }
                var updateDownloadUrl by remember { mutableStateOf<String?>(null) }
                var updateSha256 by remember { mutableStateOf<String?>(null) }
                var updateSumsUrl by remember { mutableStateOf<String?>(null) }
                var downloadedApkPath by remember { mutableStateOf<String?>(null) }
                var downloadProgress by remember { mutableStateOf<Float?>(null) }
                var downloadJob by remember { mutableStateOf<Job?>(null) }
                var showUpdateDialog by remember { mutableStateOf(false) }

                suspend fun expectedSha256(): String? {
                    updateSha256?.let { return it }
                    val sumsUrl = updateSumsUrl ?: return null
                    return withContext(Dispatchers.IO) {
                        runCatching {
                            val c = (URL(sumsUrl).openConnection() as HttpURLConnection).apply {
                                connectTimeout = 15000
                                readTimeout = 15000
                                setRequestProperty("User-Agent", "Winland-Android")
                            }
                            try {
                                val text = c.inputStream.bufferedReader().use { it.readText() }
                                text.lineSequence()
                                    .firstOrNull { it.isNotBlank() && it.trim().endsWith("Winland.apk") }
                                    ?.split(Regex("\\s+"))?.firstOrNull()
                            } finally {
                                c.disconnect()
                            }
                        }.getOrNull()
                    }
                }

                fun launchInstall(apkFile: File) {
                    val uri = FileProvider.getUriForFile(
                        appContext, "${appContext.packageName}.fileprovider", apkFile
                    )
                    val intent = Intent(Intent.ACTION_VIEW).apply {
                        setDataAndType(uri, "application/vnd.android.package-archive")
                        addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
                    }
                    runCatching { appContext.startActivity(intent) }
                        .onFailure { viewModel.showMessage("Could not open the installer", true) }
                }

                fun installDownloadedApk() {
                    val path = downloadedApkPath ?: return
                    val file = File(path)
                    if (!file.isFile) {
                        downloadedApkPath = null
                        return
                    }
                    if (!appContext.packageManager.canRequestPackageInstalls()) {
                        viewModel.showMessage(
                            "Allow installs from Winland in system settings, then tap Install again", false
                        )
                        runCatching {
                            appContext.startActivity(
                                Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${appContext.packageName}"))
                                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                            )
                        }
                        return
                    }
                    updateScope.launch {
                        val expected = expectedSha256()
                        val verified = withContext(Dispatchers.IO) {
                            if (expected == null) {
                                true
                            } else {
                                val md = MessageDigest.getInstance("SHA-256")
                                file.inputStream().use { input ->
                                    val buf = ByteArray(16384)
                                    while (true) {
                                        val n = input.read(buf)
                                        if (n < 0) break
                                        md.update(buf, 0, n)
                                    }
                                }
                                md.digest().joinToString("") { "%02x".format(it) }
                                    .equals(expected, ignoreCase = true)
                            }
                        }
                        if (verified) {
                            launchInstall(file)
                        } else {
                            file.delete()
                            downloadedApkPath = null
                            viewModel.showMessage("Downloaded file failed verification (SHA-256 mismatch)", true)
                        }
                    }
                }

                fun startInAppDownload() {
                    val url = updateDownloadUrl ?: run {
                        viewModel.showMessage("Download link unavailable", true)
                        return
                    }
                    if (downloadJob?.isActive == true) return
                    val version = updateAvailableVersion ?: currentAppVersion
                    downloadProgress = 0f
                    downloadJob = updateScope.launch {
                        var outFile: File? = null
                        try {
                            val file = withContext(Dispatchers.IO) {
                                val dir = File(appContext.cacheDir, "updates").apply { mkdirs() }
                                val out = File(dir, "Winland-$version.apk")
                                outFile = out
                                val conn = (URL(url).openConnection() as HttpURLConnection).apply {
                                    connectTimeout = 30000
                                    readTimeout = 60000
                                    setRequestProperty("User-Agent", "Winland-Android")
                                }
                                try {
                                    val code = conn.responseCode
                                    if (code !in 200..299) error("HTTP $code")
                                    val total = conn.contentLengthLong
                                    conn.inputStream.use { input ->
                                        out.outputStream().use { output ->
                                            val buf = ByteArray(16384)
                                            var readTotal = 0L
                                            while (true) {
                                                val n = input.read(buf)
                                                if (n < 0) break
                                                output.write(buf, 0, n)
                                                readTotal += n
                                                if (total > 0) {
                                                    val frac = readTotal.toFloat() / total.toFloat()
                                                    if (downloadProgress == null || frac - (downloadProgress ?: 0f) >= 0.01f) {
                                                        downloadProgress = frac
                                                    }
                                                }
                                            }
                                        }
                                    }
                                } finally {
                                    conn.disconnect()
                                }
                                out
                            }
                            downloadProgress = 1f
                            val expected = expectedSha256()
                            val actual = withContext(Dispatchers.IO) {
                                val md = MessageDigest.getInstance("SHA-256")
                                file.inputStream().use { input ->
                                    val buf = ByteArray(16384)
                                    while (true) {
                                        val n = input.read(buf)
                                        if (n < 0) break
                                        md.update(buf, 0, n)
                                    }
                                }
                                md.digest().joinToString("") { "%02x".format(it) }
                            }
                            if (expected != null && !expected.equals(actual, ignoreCase = true)) {
                                file.delete()
                                downloadProgress = null
                                showUpdateDialog = false
                                viewModel.showMessage("Downloaded file failed verification (SHA-256 mismatch)", true)
                                return@launch
                            }
                            downloadedApkPath = file.absolutePath
                            downloadProgress = null
                            viewModel.showMessage("Update downloaded — tap Install to finish", false)
                        } catch (e: CancellationException) {
                            outFile?.delete()
                            downloadProgress = null
                            throw e
                        } catch (e: Exception) {
                            outFile?.delete()
                            downloadProgress = null
                            showUpdateDialog = false
                            viewModel.showMessage("Download failed: ${e.message ?: "network error"}", true)
                        }
                    }
                }

                fun checkForUpdates() {
                    if (checkingUpdate) return
                    val ratePrefs = appContext.getSharedPreferences("winland_update_check", android.content.Context.MODE_PRIVATE)
                    val limitedUntilMs = ratePrefs.getLong("rate_limited_until_ms", 0L)
                    if (System.currentTimeMillis() < limitedUntilMs) {
                        val whenText = java.text.SimpleDateFormat("HH:mm", java.util.Locale.getDefault()).format(java.util.Date(limitedUntilMs))
                        viewModel.showMessage("GitHub limit reached — try again after $whenText", true)
                        return
                    }
                    checkingUpdate = true
                    updateScope.launch {
                        try {
                            val fetched = withContext(Dispatchers.IO) {
                                val conn = (URL("https://api.github.com/repos/eirkkk/Winalnd/releases/latest").openConnection() as HttpURLConnection).apply {
                                    connectTimeout = 15000
                                    readTimeout = 15000
                                    setRequestProperty("Accept", "application/vnd.github+json")
                                    setRequestProperty("User-Agent", "Winland-Android")
                                }
                                try {
                                    val code = conn.responseCode
                                    val body = (if (code == 200) conn.inputStream else conn.errorStream)
                                        ?.bufferedReader()?.use { it.readText() } ?: ""
                                    val rateRemaining = conn.getHeaderField("X-RateLimit-Remaining")
                                    val rateResetSec = conn.getHeaderField("X-RateLimit-Reset")?.toLongOrNull() ?: 0L
                                    if (code == 403 && rateRemaining == "0" && rateResetSec > 0) {
                                        val resetMs = rateResetSec * 1000L
                                        appContext.getSharedPreferences("winland_update_check", android.content.Context.MODE_PRIVATE)
                                            .edit().putLong("rate_limited_until_ms", resetMs).apply()
                                        val whenText = java.text.SimpleDateFormat("HH:mm", java.util.Locale.getDefault()).format(java.util.Date(resetMs))
                                        error("GitHub limit reached — try again after $whenText")
                                    }
                                    if (code != 200) error("HTTP $code")
                                    val json = JSONObject(body)
                                    val tag = json.optString("tag_name").trim().removePrefix("v")
                                    appContext.getSharedPreferences("winland_update_check", android.content.Context.MODE_PRIVATE)
                                        .edit().remove("rate_limited_until_ms")
                                        .putLong("last_check_ms", System.currentTimeMillis()).apply()
                                    var apkUrl = ""
                                    var apkDigest = ""
                                    var sumsUrl = ""
                                    val assets = json.optJSONArray("assets")
                                    if (assets != null) {
                                        for (i in 0 until assets.length()) {
                                            val asset = assets.getJSONObject(i)
                                            when (asset.optString("name")) {
                                                "Winland.apk" -> {
                                                    apkUrl = asset.optString("browser_download_url")
                                                    apkDigest = asset.optString("digest")
                                                }
                                                "SHA256SUMS" -> sumsUrl = asset.optString("browser_download_url")
                                            }
                                        }
                                    }
                                    listOf(tag, apkUrl, apkDigest, sumsUrl)
                                } finally {
                                    conn.disconnect()
                                }
                            }
                            val latestVersion = fetched[0]
                            val apkUrl = fetched[1]
                            if (latestVersion.isNotEmpty() && isVersionNewer(latestVersion, currentAppVersion)) {
                                updateAvailableVersion = latestVersion
                                updateDownloadUrl = apkUrl.ifEmpty { null }
                                updateSha256 = fetched[2].removePrefix("sha256:").lowercase().ifEmpty { null }
                                updateSumsUrl = fetched[3].ifEmpty { null }
                                val cached = File(appContext.cacheDir, "updates/Winland-$latestVersion.apk")
                                if (cached.isFile && cached.length() > 0) {
                                    downloadedApkPath = cached.absolutePath
                                }
                                showUpdateDialog = true
                            } else {
                                viewModel.showMessage("Winland is up to date (v$currentAppVersion)", false)
                            }
                        } catch (e: Exception) {
                            viewModel.showMessage("Update check failed: ${e.message ?: "network error"}", true)
                        } finally {
                            checkingUpdate = false
                        }
                    }
                }

                val spinAnim = rememberInfiniteTransition(label = "updateSpin")
                val spinRot by spinAnim.animateFloat(
                    initialValue = 0f,
                    targetValue = 360f,
                    animationSpec = infiniteRepeatable(tween(900, easing = LinearEasing), RepeatMode.Restart),
                    label = "updateSpinRot"
                )

                GlassSurface(
                    onClick = {
                        if (downloadedApkPath != null || updateDownloadUrl != null) {
                            showUpdateDialog = true
                        } else {
                            checkForUpdates()
                        }
                    },
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 14.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Box(
                            modifier = Modifier
                                .size(40.dp)
                                .clip(RoundedCornerShape(12.dp))
                                .background(MaterialTheme.colorScheme.primary.copy(alpha = 0.12f)),
                            contentAlignment = Alignment.Center
                        ) {
                            Icon(
                                imageVector = if (checkingUpdate) Icons.Default.Refresh else Icons.Default.Update,
                                contentDescription = null,
                                tint = MaterialTheme.colorScheme.primary,
                                modifier = Modifier.size(20.dp).graphicsLayer {
                                    if (checkingUpdate) rotationZ = spinRot
                                }
                            )
                        }
                        Spacer(Modifier.width(12.dp))
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                text = "Check for updates",
                                style = MaterialTheme.typography.bodyLarge,
                                fontWeight = FontWeight.SemiBold
                            )
                            Text(
                                text = when {
                                    checkingUpdate -> "Checking GitHub releases…"
                                    downloadProgress != null -> "Downloading… ${((downloadProgress ?: 0f) * 100).toInt()}%"
                                    downloadedApkPath != null -> "Update downloaded — tap to install"
                                    updateAvailableVersion != null -> "Version $updateAvailableVersion available — tap to download"
                                    else -> "Installed version $currentAppVersion"
                                },
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant
                            )
                        }
                        if (downloadedApkPath != null || updateDownloadUrl != null) {
                            Spacer(Modifier.width(8.dp))
                            Icon(
                                if (downloadedApkPath != null) Icons.Default.Check else Icons.Default.Download,
                                contentDescription = null,
                                tint = MaterialTheme.colorScheme.primary,
                                modifier = Modifier.size(18.dp)
                            )
                        }
                    }
                }

                if (showUpdateDialog && updateAvailableVersion != null) {
                    val inProgress = downloadProgress != null
                    AlertDialog(
                        onDismissRequest = { if (!inProgress) showUpdateDialog = false },
                        icon = { Icon(Icons.Default.Update, contentDescription = null) },
                        title = { Text(if (downloadedApkPath != null) "Update downloaded" else "Update available") },
                        text = {
                            Column {
                                Text(
                                    if (downloadedApkPath != null)
                                        "Winland $updateAvailableVersion is downloaded. Install it now?"
                                    else
                                        "Winland $updateAvailableVersion is ready to download."
                                )
                                if (inProgress) {
                                    Spacer(Modifier.height(14.dp))
                                    LinearProgressIndicator(
                                        progress = { downloadProgress ?: 0f },
                                        modifier = Modifier.fillMaxWidth()
                                    )
                                    Spacer(Modifier.height(6.dp))
                                    Text(
                                        "Downloading… ${((downloadProgress ?: 0f) * 100).toInt()}%",
                                        style = MaterialTheme.typography.bodySmall,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant
                                    )
                                }
                            }
                        },
                        confirmButton = {
                            if (inProgress) {
                                TextButton(onClick = {
                                    downloadJob?.cancel()
                                    downloadProgress = null
                                    showUpdateDialog = false
                                }) { Text("Cancel") }
                            } else if (downloadedApkPath != null) {
                                Button(onClick = {
                                    showUpdateDialog = false
                                    installDownloadedApk()
                                }) { Text("Install") }
                            } else {
                                Button(onClick = { startInAppDownload() }) { Text("Download") }
                            }
                        },
                        dismissButton = {
                            if (!inProgress) {
                                TextButton(onClick = { showUpdateDialog = false }) { Text("Later") }
                            }
                        }
                    )
                }
            }
        }

        Column(
            modifier = Modifier.fillMaxWidth().padding(top = 6.dp),
            horizontalAlignment = Alignment.CenterHorizontally
        ) {
            IconButton(
                onClick = {
                    runCatching {
                        appContext.startActivity(
                            Intent(Intent.ACTION_VIEW, Uri.parse("https://github.com/eirkkk/Winalnd"))
                                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                        )
                    }.onFailure { viewModel.showMessage("No browser found to open the link", true) }
                },
                modifier = Modifier
                    .size(52.dp)
                    .clip(CircleShape)
                    .background(MaterialTheme.colorScheme.surfaceContainerHigh)
                    .border(1.dp, MaterialTheme.colorScheme.outlineVariant, CircleShape)
            ) {
                Icon(
                    painter = painterResource(R.drawable.ic_github),
                    contentDescription = "GitHub",
                    tint = MaterialTheme.colorScheme.onSurface,
                    modifier = Modifier.size(26.dp)
                )
            }
            Spacer(Modifier.height(6.dp))
            Text(
                text = "GitHub",
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant
            )
        }

        when (confirmAction) {
            ConfirmAction.STOP -> AlertDialog(
                onDismissRequest = { confirmAction = null },
                title = { Text("Stop distro?") },
                text = { Text("This will stop the running Linux desktop environment.") },
                confirmButton = {
                    Button(
                        onClick = { confirmAction = null; onStopChroot() },
                        colors = ButtonDefaults.buttonColors(containerColor = StopRed, contentColor = Color.White)
                    ) { Text("Stop") }
                },
                dismissButton = {
                    TextButton(onClick = { confirmAction = null }) { Text("Cancel") }
                }
            )
            ConfirmAction.RESTART -> AlertDialog(
                onDismissRequest = { confirmAction = null },
                title = { Text("Restart distro?") },
                text = { Text("This will restart the Linux desktop environment.") },
                confirmButton = {
                    Button(
                        onClick = { confirmAction = null; onRestartChroot() },
                        colors = ButtonDefaults.buttonColors(containerColor = RestartBlue, contentColor = Color.White)
                    ) { Text("Restart") }
                },
                dismissButton = {
                    TextButton(onClick = { confirmAction = null }) { Text("Cancel") }
                }
            )
            null -> {}
        }

        Spacer(Modifier.height(20.dp))
    }
}

@Composable
private fun DistroCard(
    distro: LinuxDistro,
    viewModel: MainViewModel,
    actions: WinlandDashboardActions
) {
    val appContext = LocalContext.current
    val haptics = LocalHapticFeedback.current
    val activeUiOperation by viewModel.activeUiOperation.collectAsState()
    val isSettingUp = activeUiOperation == MainViewModel.UiOperation.SETUP
    val distroUiStates by viewModel.distroUiStates.collectAsState()
    val currentUiState = distroUiStates[distro.id] ?: MainViewModel.DistroUiState()
    val progress = currentUiState.progress
    val isDownloading = currentUiState.isDownloading
    val isRunLaunching = currentUiState.isRunLaunching
    val stageText = currentUiState.stageText
    val lastStageUpdate = currentUiState.lastStageUpdate
    val updateStage: (String) -> Unit = { next -> viewModel.updateDistroStage(distro.id, next) }
    val perDistroStates by viewModel.perDistroChrootState.collectAsState()
    val liveDistroId by viewModel.liveDistroId.collectAsState()
    val restartingDistroId by viewModel.restartingDistroId.collectAsState()
    val isLiveDistro = liveDistroId == distro.id
    val refreshSignal by viewModel.perDistroRefreshSignal.collectAsState()
    val distroChrootState = perDistroStates[distro.id]
    val storageAccess by viewModel.storageAccess.collectAsState()
    val updateSpin = rememberInfiniteTransition(label = "distroUpdateSpin")
    val updateSpinRot by updateSpin.animateFloat(
        initialValue = 0f,
        targetValue = 360f,
        animationSpec = infiniteRepeatable(tween(900, easing = LinearEasing), RepeatMode.Restart),
        label = "distroUpdateSpinRot"
    )

    LaunchedEffect(distro.id, refreshSignal) {
        viewModel.refreshChrootRuntimeStateForDistro(distro.id)
    }

    val currentStage = when {
        distroChrootState?.ready == true -> "run"
        distroChrootState?.isExtracted == true -> "setup"
        else -> "install"
    }
    val statusReady = distroChrootState?.ready == true
    val updatePending = distroChrootState?.updatePending == true
    val statusText = distroChrootState?.reason ?: "Checking status..."
    val executionMode by viewModel.executionMode.collectAsState()

    val operationLocked = activeUiOperation != null
    val lockReason = when {
        activeUiOperation == MainViewModel.UiOperation.DOWNLOAD -> "Download in progress"
        activeUiOperation == MainViewModel.UiOperation.SETUP -> "Setup in progress"
        activeUiOperation == MainViewModel.UiOperation.RUN -> "Run in progress"
        else -> null
    }

    LaunchedEffect(currentStage, isDownloading, isSettingUp, isRunLaunching) {
        val nextStage = when {
            isDownloading -> "Downloading and extracting rootfs"
            isSettingUp && updatePending -> "Updating system…"
            isSettingUp -> "Setup in progress (installing packages)"
            isRunLaunching -> "Run launching"
            updatePending -> "Update available"
            currentStage == "setup" -> "Ready for setup"
            currentStage == "run" -> "Ready to run"
            else -> "Waiting for archive download"
        }
        if (stageText != nextStage) {
            updateStage(nextStage)
        }
    }

    LaunchedEffect(isSettingUp) {
        if (!isSettingUp) return@LaunchedEffect
        ChrootInstaller.logFlow.collect {
            viewModel.touchDistroUpdate(distro.id)
        }
    }

    GlassCard(
        modifier = Modifier.fillMaxWidth(),
        shape = RoundedCornerShape(24.dp)
    ) {
        Column(modifier = Modifier.padding(20.dp)) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    Text(distro.name.removeSuffix(" (Anland)"), style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.Bold)
                }
                Column(horizontalAlignment = Alignment.End) {
                    val tone = when {
                        isDownloading || isSettingUp || isRunLaunching -> BadgeTone.Info
                        updatePending -> BadgeTone.Info
                        statusReady || isLiveDistro -> BadgeTone.Success
                        else -> BadgeTone.Neutral
                    }
                    val label = when {
                        isDownloading -> "DOWNLOADING"
                        isSettingUp -> "SETTING UP"
                        isRunLaunching -> "LAUNCHING"
                        isLiveDistro -> "RUNNING"
                        updatePending -> "UPDATE"
                        statusReady -> "READY"
                        else -> "PENDING"
                    }
                    StatusBadge(text = label, tone = tone, pulse = isLiveDistro)
                    Spacer(Modifier.height(4.dp))
                    ExecutionModeBadge(mode = executionMode)
                }
            }

            Spacer(Modifier.height(10.dp))

            if (isDownloading) {
                LinearProgressIndicator(
                    progress = { progress },
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(vertical = 8.dp)
                        .height(6.dp)
                        .clip(CircleShape),
                    color = MaterialTheme.colorScheme.primary,
                    trackColor = MaterialTheme.colorScheme.primary.copy(alpha = 0.1f)
                )
            } else if (isSettingUp) {
                LinearProgressIndicator(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(vertical = 8.dp)
                        .height(6.dp)
                        .clip(CircleShape)
                )
            }

            if (isDownloading) {
                Text(
                    text = formatDownloadDetail(
                        fraction = progress,
                        bytesRead = currentUiState.downloadedBytes,
                        totalBytes = currentUiState.totalBytes,
                        bytesPerSec = currentUiState.speedBps
                    ),
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    fontFamily = FontFamily.Monospace
                )
                Spacer(Modifier.height(4.dp))
            }

            Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                if (currentStage != "run" && !updatePending) {
                    Button(
                        onClick = {
                            haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                            when (currentStage) {
                                "install" -> {
                                    if (operationLocked) {
                                        actions.onShowMessage("Another operation is running. Wait until it finishes.", false)
                                        return@Button
                                    }
                                    actions.onDistroInstall(distro)
                                }

                                "setup" -> {
                                    if (operationLocked || isSettingUp) {
                                        actions.onShowMessage("Another operation is running. Wait until it finishes.", false)
                                        return@Button
                                    }
                                    actions.onDistroSetup(distro.id)
                                }

                                else -> Unit
                            }
                        },
                        enabled = !operationLocked && !isDownloading && !isSettingUp && !isRunLaunching
                    ) {
                        Icon(Icons.Default.Download, "Download/Install")
                        Spacer(Modifier.width(6.dp))
                        Text(
                            when {
                                isDownloading -> "Downloading..."
                                operationLocked && currentStage == "install" -> "Install Locked"
                                operationLocked && currentStage == "setup" -> "Setup Locked"
                                isRunLaunching -> "Launching..."
                                isSettingUp -> "Setup..."
                                currentStage == "setup" -> "Setup"
                                else -> "Install"
                            }
                        )
                    }
                } else if (updatePending) {
                    // APK changed since this rootfs was set up: offer Update
                    // (re-run Setup) instead of Run until it lands. On
                    // success the version stamp clears the pending state
                    // and the normal Stop/Restart/Run row returns.
                    Button(
                        onClick = {
                            haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                            if (operationLocked || isSettingUp) {
                                actions.onShowMessage("Another operation is running. Wait until it finishes.", false)
                                return@Button
                            }
                            actions.onDistroSetup(distro.id)
                        },
                        modifier = Modifier.fillMaxWidth(),
                        shape = CircleShape,
                        contentPadding = PaddingValues(horizontal = 16.dp, vertical = 12.dp),
                        enabled = !operationLocked && !isSettingUp && !isRunLaunching,
                        colors = ButtonDefaults.buttonColors(containerColor = UpdateOrange, contentColor = Color.White, disabledContainerColor = UpdateOrange.copy(alpha = 0.45f), disabledContentColor = Color.White.copy(alpha = 0.85f))
                    ) {
                        Icon(
                            Icons.Default.Refresh,
                            "Update system",
                            modifier = Modifier.graphicsLayer {
                                if (isSettingUp) rotationZ = updateSpinRot
                            }
                        )
                        Spacer(Modifier.width(6.dp))
                        Text("Update", maxLines = 1)
                    }
                } else {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp)
                    ) {
                        Button(
                            onClick = { actions.onDistroStop(distro.id) },
                            modifier = Modifier.weight(1f),
                            shape = CircleShape,
                            contentPadding = PaddingValues(horizontal = 8.dp, vertical = 10.dp),
                            colors = ButtonDefaults.buttonColors(containerColor = StopRed, contentColor = Color.White)
                        ) {
                            Box(
                                Modifier
                                    .size(12.dp)
                                    .clip(RoundedCornerShape(3.dp))
                                    .background(Color.White)
                            )
                            Spacer(Modifier.width(6.dp))
                            Text("Stop", maxLines = 1)
                        }

                        val restartRotation = remember { Animatable(0f) }
                        val isRestarting = restartingDistroId == distro.id
                        LaunchedEffect(isRestarting) {
                            if (isRestarting) {
                                while (true) {
                                    val from = restartRotation.value % 360f
                                    restartRotation.snapTo(from)
                                    restartRotation.animateTo(
                                        from + 360f,
                                        tween(900, easing = LinearEasing)
                                    )
                                }
                            } else if (restartRotation.value % 360f > 0.5f) {
                                val from = restartRotation.value % 360f
                                restartRotation.snapTo(from)
                                val settleMs = ((360f - from) / 360f * 900f).toInt().coerceAtLeast(60)
                                restartRotation.animateTo(360f, tween(settleMs, easing = LinearEasing))
                                restartRotation.snapTo(0f)
                            } else {
                                restartRotation.snapTo(0f)
                            }
                        }
                        Button(
                            onClick = {
                                actions.onDistroRestart(distro.id)
                            },
                            modifier = Modifier.weight(1f),
                            shape = CircleShape,
                            contentPadding = PaddingValues(horizontal = 8.dp, vertical = 10.dp),
                            colors = ButtonDefaults.buttonColors(containerColor = RestartBlue, contentColor = Color.White)
                        ) {
                            Icon(
                                Icons.Default.Refresh,
                                "Restart",
                                modifier = Modifier
                                    .size(16.dp)
                                    .graphicsLayer { rotationZ = restartRotation.value }
                            )
                            Spacer(Modifier.width(6.dp))
                            Text("Restart", maxLines = 1)
                        }

                        val playNudge = rememberInfiniteTransition(label = "playNudge")
                        val playNudgeX by playNudge.animateFloat(
                            initialValue = 0f,
                            targetValue = 2.5f,
                            animationSpec = infiniteRepeatable(tween(600, easing = LinearEasing), RepeatMode.Reverse),
                            label = "playNudgeX"
                        )

                        var runBtnCenter by remember { mutableStateOf<Pair<Float, Float>?>(null) }
                        Button(
                            modifier = Modifier
                                .weight(1f)
                                .onGloballyPositioned { coords ->
                                    val topLeft = coords.positionInWindow()
                                    // Store SCREEN coordinates: positionInWindow is
                                    // relative to this window, whose frame changes
                                    // size/offset when the desktop activity covers
                                    // it (2277px content area below the status bar).
                                    val loc = IntArray(2)
                                    (appContext as? android.app.Activity)?.window?.decorView?.getLocationOnScreen(loc)
                                    val cx = topLeft.x + coords.size.width / 2f + loc[0]
                                    val cy = topLeft.y + coords.size.height / 2f + loc[1]
                                    runBtnCenter = Pair(cx, cy)
                                    // Keep the exit-shrink target fresh for as
                                    // long as the dashboard is laid out.
                                    DashboardTransitionHolder.setButtonCenter(
                                        distro.id, cx, cy,
                                        coords.size.width.toFloat(), coords.size.height.toFloat()
                                    )
                                },
                            shape = CircleShape,
                            contentPadding = PaddingValues(horizontal = 8.dp, vertical = 10.dp),
                            onClick = {
                                haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                // Launch gate (mirrored in PrepareRunUseCase): with
                                // redacted storage the session only shows empty
                                // folders, so route to the grant surface instead.
                                if (storageAccess == StorageAccess.NONE) {
                                    actions.onRequestStorage()
                                    return@Button
                                }
                                if (operationLocked) {
                                    actions.onShowMessage("Download/Setup is running. Wait before Run.", false)
                                    return@Button
                                }
                                if (isRunLaunching) {
                                    actions.onShowMessage("Run is already in progress", false)
                                    return@Button
                                }
                                // Capture the dashboard exactly as it looks now
                                // (before the bubble rises) as the exit backdrop.
                                (appContext as? android.app.Activity)?.let { act ->
                                    DashboardTransitionHolder.captureFrom(act)
                                }
                                // Pin the pre-launch centre now: starting the run
                                // inserts the operation card and shifts the whole
                                // dashboard down, which must not move the target.
                                runBtnCenter?.let { viewModel.runButtonCenters[distro.id] = it }
                                actions.onDistroRun(distro.id)
                            },
                            enabled = !operationLocked && !isRunLaunching && !isDownloading && !isSettingUp,
                            colors = ButtonDefaults.buttonColors(containerColor = RunGreen, contentColor = Color.White)
                        ) {
                            Icon(Icons.Default.PlayArrow, "Run desktop", modifier = Modifier.size(16.dp).graphicsLayer { translationX = if (isLiveDistro) playNudgeX else 0f })
                            Spacer(Modifier.width(6.dp))
                            Text(
                                when {
                                    storageAccess == StorageAccess.NONE -> "Grant access"
                                    isRunLaunching -> "Launching..."
                                    isLiveDistro -> "Resume"
                                    else -> "Run"
                                },
                                maxLines = 1
                            )
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun ExecutionModeBadge(mode: ExecutionMode) {
    val isProot = mode == ExecutionMode.PROOT
    val dark = isSystemInDarkTheme()
    Surface(
        color = if (dark) WinlandPillDark else WinlandPillLightBg,
        shape = RoundedCornerShape(50)
    ) {
        Text(
            text = if (isProot) "ROOTLESS" else "ROOT",
            style = MaterialTheme.typography.labelSmall,
            color = if (dark) WinlandPillText else WinlandPillLightText,
            fontWeight = FontWeight.Bold,
            modifier = Modifier.padding(horizontal = 10.dp, vertical = 5.dp)
        )
    }
}

/* Shared StatusBadge(text, tone) from WinlandComponents.kt is used instead. */

private fun logLineColor(line: String, default: Color): Color {
    val l = line.lowercase()
    return when {
        l.contains("fail") || l.contains("error") || l.contains("exception") ||
            l.contains("stopped") || l.contains("denied") -> Color(0xFFF43F5E)
        l.contains("ready") || l.contains("complete") || l.contains("success") ||
            l.contains("active") || l.contains("done") -> Color(0xFF10B981)
        l.contains("starting") || l.contains("restarting") || l.contains("launching") ||
            l.contains("install") || l.contains("setup") || l.contains("download") -> Color(0xFF3B82F6)
        else -> default
    }
}

private fun isVersionNewer(candidate: String, current: String): Boolean {
    fun parts(v: String) = v.trim().removePrefix("v").split('.', '-', '+')
        .mapNotNull { it.takeWhile { c -> c.isDigit() }.toIntOrNull() }
    val a = parts(candidate)
    val b = parts(current)
    for (i in 0 until maxOf(a.size, b.size)) {
        val x = a.getOrElse(i) { 0 }
        val y = b.getOrElse(i) { 0 }
        if (x != y) return x > y
    }
    return false
}

private fun formatBytes(bytes: Long): String = when {
    bytes < 0 -> "?"
    bytes < 1024L -> "$bytes B"
    bytes < 1024L * 1024L -> "%.1f KB".format(bytes / 1024f)
    bytes < 1024L * 1024L * 1024L -> "%.1f MB".format(bytes / 1048576f)
    else -> "%.2f GB".format(bytes / 1073741824f)
}

private fun formatEta(remainingBytes: Long, bytesPerSec: Long): String {
    if (bytesPerSec <= 0L || remainingBytes <= 0L) return "--:--"
    val totalSec = remainingBytes / bytesPerSec
    return "%02d:%02d".format(totalSec / 60, totalSec % 60)
}

/** "42% • 12.6/30.0 MB • 1.2 MB/s • ETA 00:14" (parts omitted when unknown). */
private fun formatDownloadDetail(fraction: Float, bytesRead: Long, totalBytes: Long, bytesPerSec: Long): String {
    val parts = mutableListOf<String>()
    if (fraction >= 0f) parts.add("${(fraction * 100).toInt()}%")
    if (totalBytes > 0) {
        parts.add("${formatBytes(bytesRead)}/${formatBytes(totalBytes)}")
        parts.add(formatEta(totalBytes - bytesRead, bytesPerSec))
            .let { eta -> "ETA $eta" }
    } else if (bytesRead > 0) {
        parts.add(formatBytes(bytesRead))
    }
    if (bytesPerSec > 0) parts.add("${formatBytes(bytesPerSec)}/s")
    return parts.joinToString(" • ").ifEmpty { "Downloading..." }
}

/**
 * Notification pill matching the reference design: dark rounded bar with a
 * filled status circle (green check / red cross) and message text. Floats
 * above the navigation bar; auto-dismisses via SnackbarHostState.
 */
@Composable
private fun WinlandSnackbar(message: String, isError: Boolean) {
    Surface(
        shape = RoundedCornerShape(16.dp),
        // Fixed dark pill in both themes, matching the reference notification.
        color = Color(0xFF21252E),
        contentColor = Color.White,
        shadowElevation = 8.dp,
        modifier = Modifier.fillMaxWidth()
    ) {
        Row(
            modifier = Modifier.padding(horizontal = 12.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            Box(
                modifier = Modifier
                    .size(26.dp)
                    .clip(CircleShape)
                    .background(if (isError) MaterialTheme.colorScheme.error else Color(0xFF15803D)),
                contentAlignment = Alignment.Center
            ) {
                Icon(
                    imageVector = if (isError) Icons.Default.Close else Icons.Default.Check,
                    contentDescription = null,
                    tint = Color.White,
                    modifier = Modifier.size(15.dp)
                )
            }
            Spacer(Modifier.width(10.dp))
            Text(
                text = message,
                fontSize = 13.sp,
                fontWeight = FontWeight.Medium,
                modifier = Modifier.weight(1f)
            )
        }
    }
}

/**
 * Full-screen black bubble shown while a distro launches: a black circle
 * expands from the pressed button while a full-screen black layer fades
 * in behind it, so the corners are always covered by the end of the
 * expansion. The plain distro logo then appears inside the finished
 * bubble (boot-animation style: fade in, hold fully while the guest
 * loads, fade out), and the desktop activity's black fade reveals
 * the stationary desktop — one bubble, one logo appearance.
 */
@Composable
private fun LaunchBubbleOverlay(visible: Boolean, distroName: String, distroId: String, centerXpx: Float? = null, centerYpx: Float? = null) {
    // Last launching distro: when launching ends distroId clears to "",
    // which would flip the logo to Ubuntu during the fade-out (orange
    // flash on Kali launches) — remember the shown distro instead.
    var shownDistroId by remember { mutableStateOf(distroId) }
    LaunchedEffect(distroId) {
        if (distroId.isNotEmpty()) shownDistroId = distroId
    }
    val isKali = shownDistroId.contains("kali", ignoreCase = true)
    val brand = if (isKali) Color(0xFF8FB4D9) else Color(0xFFE95420)
    val logoRes = if (isKali) R.drawable.ic_distro_kali else R.drawable.ic_distro_ubuntu
    // Boot-logo lifecycle (Kali-style): fade in once the bubble has
    // opened, hold FULLY while the guest loads (however long that
    // takes), then fade out smoothly when launching ends — all inside
    // this one bubble. The black field itself persists until the
    // dashboard pauses (desktop activity fronted), so no dashboard
    // flash shows between bubble and desktop.
    val logoAnim = remember { Animatable(0f) }
    LaunchedEffect(visible) {
        if (!visible) logoAnim.animateTo(0f, tween(500, easing = FastOutSlowInEasing))
    }
    var showBubble by remember { mutableStateOf(false) }
    LaunchedEffect(visible) {
        if (visible) showBubble = true
    }
    val bubbleLifecycleOwner = LocalContext.current as? androidx.activity.ComponentActivity
    DisposableEffect(bubbleLifecycleOwner) {
        val observer = androidx.lifecycle.LifecycleEventObserver { _, event ->
            if (event == androidx.lifecycle.Lifecycle.Event.ON_PAUSE) {
                // Delay the hide until the desktop window's fade-in has
                // mostly covered this window, so the dashboard never
                // flashes through during the hand-off.
                bubbleLifecycleOwner?.window?.decorView?.postDelayed({ showBubble = false }, 800)
            }
        }
        bubbleLifecycleOwner?.lifecycle?.addObserver(observer)
        onDispose { bubbleLifecycleOwner?.lifecycle?.removeObserver(observer) }
    }
    if (showBubble) {
        val progress = remember { Animatable(0f) }
        LaunchedEffect(Unit) {
            progress.snapTo(0f)
            progress.animateTo(1f, tween(750, easing = FastOutSlowInEasing))
        }
        val density = LocalDensity.current
        var originX by remember { mutableStateOf(0f) }
        var originY by remember { mutableStateOf(0f) }
        var originReady by remember { mutableStateOf(false) }
        // Logo fade-in starts only once the bubble is actually shown
        // and laid out — never from dashboard composition time (that
        // pre-armed it, showing the logo over the dashboard at press).
        LaunchedEffect(originReady) {
            if (originReady) {
                delay(550)
                logoAnim.animateTo(1f, tween(400, easing = FastOutSlowInEasing))
            }
        }
        val overlayContext = LocalContext.current
        val decorLoc = remember {
            IntArray(2).also { loc ->
                (overlayContext as? android.app.Activity)?.window?.decorView?.getLocationOnScreen(loc)
            }
        }
        BoxWithConstraints(
            modifier = Modifier
                .fillMaxSize()
                .onGloballyPositioned {
                    val pos = it.positionInWindow()
                    originX = pos.x
                    originY = pos.y
                    if (!originReady) originReady = true
                }
        ) {
            val bubbleSize = maxOf(maxWidth, maxHeight) * 1.45f * progress.value
            // centreX/Y are SCREEN px; convert into this box's coordinates
            // (box origin within the window + the window's screen offset).
            val bubbleOffset = if (centerXpx != null && centerYpx != null) {
                with(density) { (centerXpx - originX - decorLoc[0].toFloat()).toDp() } - maxWidth / 2 to
                    with(density) { (centerYpx - originY - decorLoc[1].toFloat()).toDp() } - maxHeight / 2
            } else {
                0.dp to 0.dp
            }
            // Full-screen black underlay fading in as the bubble expands:
            // the corners are guaranteed covered once expansion ends.
            val blackAlpha = (progress.value * 1.5f - 0.35f).coerceIn(0f, 1f)
            val logoAlpha = logoAnim.value
            Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = blackAlpha)))
            Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                // The expanding black bubble, centred on the pressed Run
                // button when known (exact mirror of the desktop exit shrink).
                Box(
                    Modifier
                        .offset(x = bubbleOffset.first, y = bubbleOffset.second)
                        .size(bubbleSize)
                        .clip(CircleShape)
                        .background(Color.Black)
                )
            }
            // The plain distro logo inside the finished bubble at the
            // true screen centre (no frame/tile/text): fades in after
            // the bubble opens, holds fully while the guest loads, then
            // fades out smoothly before the desktop activity fronts
            // (its black fade then reveals the stationary desktop — no
            // second bubble, no hole). Placed at the BoxWithConstraints
            // level (top-start) so the offset lands centre-screen.
            if (logoAlpha > 0.01f) {
                // Centre of this full-window box = centre of the screen
                // while the dashboard is foreground (displayMetrics on
                // this device report window height, not full display).
                val logoPx = with(density) { 110.dp.toPx() }
                val boxCxPx = with(density) { maxWidth.toPx() }
                val boxCyPx = with(density) { maxHeight.toPx() }
                Icon(
                    painter = painterResource(logoRes),
                    contentDescription = null,
                    tint = brand,
                    modifier = Modifier
                        .offset {
                            IntOffset(
                                ((boxCxPx - logoPx) / 2f).toInt(),
                                ((boxCyPx - logoPx) / 2f).toInt()
                            )
                        }
                        .alpha(logoAlpha)
                        .size(110.dp)
                )
            }
        }
    }
}

@Composable
private fun ProfessionalTopBar(activeOperationText: String?) {
    // Fixed status-bar inset (see WinlandDashboardScreen): never let
    // animated system-bar insets move the dashboard content.
    val ctx = LocalContext.current
    val fixedStatusTop = with(LocalDensity.current) {
        (ctx.resources.getIdentifier("status_bar_height", "dimen", "android")
            .takeIf { it > 0 }
            ?.let { ctx.resources.getDimensionPixelSize(it) } ?: 0).toDp()
    }
    Surface(color = MaterialTheme.colorScheme.surface.copy(alpha = 0.92f)) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(top = fixedStatusTop)
                .padding(horizontal = 16.dp, vertical = 10.dp),
            horizontalAlignment = Alignment.CenterHorizontally
        ) {
            Text("Winland", style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold)
            Text(
                activeOperationText ?: "Linux Desktop Environment",
                style = MaterialTheme.typography.labelSmall,
                color = if (activeOperationText != null) MaterialTheme.colorScheme.primary
                else MaterialTheme.colorScheme.onSurfaceVariant
            )
        }
    }
}

/**
 * Custom terminal glyph for the nav bar, drawn with the design's own
 * geometry (24dp viewBox): a monitor outline wider than tall
 * (x3..21, y4..20, rx3), a `>` chevron and an underscore INSIDE the
 * outline. Only the underscore moves, and only while the Terminal
 * interface is open (hard-step blink); the icon itself never moves
 * and the underscore is steady in every other tab.
 */
@Composable
private fun TerminalNavGlyph(
    color: Color,
    cursorAlpha: Float,
    modifier: Modifier = Modifier
) {
    Canvas(modifier = modifier.size(24.dp)) {
        val strokeW = 2.1.dp.toPx()
        fun ux(v: Float) = v.dp.toPx()
        drawRoundRect(
            color = color,
            topLeft = Offset(ux(3f), ux(4f)),
            size = Size(ux(18f), ux(16f)),
            cornerRadius = CornerRadius(ux(3f)),
            style = Stroke(width = strokeW)
        )
        val chevron = Path().apply {
            moveTo(ux(7f), ux(9f))
            lineTo(ux(10f), ux(12f))
            lineTo(ux(7f), ux(15f))
        }
        drawPath(
            path = chevron,
            color = color,
            style = Stroke(width = strokeW, cap = StrokeCap.Round, join = StrokeJoin.Round)
        )
        if (cursorAlpha > 0.5f) {
            drawLine(
                color = color,
                start = Offset(ux(12f), ux(15f)),
                end = Offset(ux(17f), ux(15f)),
                strokeWidth = strokeW,
                cap = StrokeCap.Round
            )
        }
    }
}

@Composable
private fun ModernNavigationBar(selectedTab: DashboardTab, onTabSelected: (DashboardTab) -> Unit, modifier: Modifier = Modifier) {
    Surface(
        modifier = modifier
            .padding(horizontal = 24.dp, vertical = 12.dp)
            .height(72.dp)
            .fillMaxWidth(),
        color = MaterialTheme.colorScheme.surfaceContainerHigh.copy(alpha = 0.85f),
        shape = RoundedCornerShape(30.dp),
        border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.5f)),
        shadowElevation = 8.dp
    ) {
        Row(
            modifier = Modifier.fillMaxSize(),
            horizontalArrangement = Arrangement.SpaceEvenly,
            verticalAlignment = Alignment.CenterVertically
        ) {
            val tabs = listOf(
                Triple(DashboardTab.Home, Icons.Default.Home, "Home"),
                Triple(DashboardTab.Terminal, Icons.Default.Terminal, "Terminal"),
                Triple(DashboardTab.Settings, Icons.Default.Settings, "Settings")
            )
            tabs.forEach { (tab, icon, label) ->
                val isSelected = selectedTab == tab
                val color by animateColorAsState(
                    targetValue = if (isSelected) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
                    label = "tabColor"
                )
                val homeBounce by animateFloatAsState(
                    targetValue = if (isSelected && tab == DashboardTab.Home) 1f else 0f,
                    animationSpec = spring(
                        dampingRatio = Spring.DampingRatioMediumBouncy,
                        stiffness = Spring.StiffnessMedium
                    ),
                    label = "homeBounce"
                )
                val navAnim = rememberInfiniteTransition(label = "navAnim")
                val gearRot by navAnim.animateFloat(
                    initialValue = 0f,
                    targetValue = 360f,
                    animationSpec = infiniteRepeatable(tween(4000, easing = LinearEasing), RepeatMode.Restart),
                    label = "gearRot"
                )
                val cursorBlink by navAnim.animateFloat(
                    initialValue = 1f,
                    targetValue = 0f,
                    animationSpec = infiniteRepeatable(
                        keyframes {
                            durationMillis = 800
                            1f at 0
                            1f at 390
                            0f at 400
                            0f at 800
                        },
                        RepeatMode.Restart
                    ),
                    label = "cursorBlink"
                )
                Column(
                    horizontalAlignment = Alignment.CenterHorizontally,
                    modifier = Modifier
                        .clip(RoundedCornerShape(20.dp))
                        .then(
                            Modifier
                                .background(
                                    if (isSelected) MaterialTheme.colorScheme.primaryContainer.copy(alpha = 0.35f)
                                    else MaterialTheme.colorScheme.surface.copy(alpha = 0f)
                                )
                                .padding(horizontal = 16.dp, vertical = 6.dp)
                        )
                ) {
                    IconButton(
                        onClick = { onTabSelected(tab) },
                        modifier = Modifier.size(28.dp)
                    ) {
                        Box(modifier = Modifier.size(28.dp), contentAlignment = Alignment.Center) {
                            if (tab == DashboardTab.Terminal) {
                                TerminalNavGlyph(
                                    color = color,
                                    // The underscore blinks only while the Terminal
                                    // interface is open; in every other tab it is steady.
                                    cursorAlpha = if (isSelected) cursorBlink else 1f
                                )
                            } else {
                                Icon(
                                    imageVector = icon,
                                    contentDescription = label,
                                    tint = color,
                                    modifier = Modifier
                                        .size(if (isSelected) 24.dp else 22.dp)
                                        .graphicsLayer {
                                            if (tab == DashboardTab.Home) {
                                                val s = 1f + 0.06f * homeBounce
                                                scaleX = s
                                                scaleY = s
                                                translationY = -3f * homeBounce
                                            }
                                            if (tab == DashboardTab.Settings && isSelected) {
                                                rotationZ = gearRot
                                            }
                                        }
                                )
                            }
                        }
                    }
                    Text(
                        text = label,
                        style = MaterialTheme.typography.labelSmall,
                        color = color,
                        fontWeight = if (isSelected) FontWeight.SemiBold else FontWeight.Normal,
                        fontSize = 10.sp
                    )
                }
            }
        }
    }
}

@Composable
private fun SessionSwitcherBar(
    sessionTabs: List<TerminalSessionTab>,
    activeSessionId: String,
    onSelectTab: (String) -> Unit,
    onCloseTab: (String) -> Unit,
    onAddTab: () -> Unit,
    onRenameRequest: (TerminalSessionTab) -> Unit,
    modifier: Modifier = Modifier
) {
    val activeLabel = sessionTabs.first { it.id == activeSessionId }.label.value
    var expanded by remember { mutableStateOf(false) }

    Row(
        modifier = modifier
            .fillMaxWidth()
            .background(MaterialTheme.colorScheme.surfaceContainerHigh)
            .padding(horizontal = 12.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween
    ) {
        Box {
            Row(
                modifier = Modifier
                    .clip(RoundedCornerShape(12.dp))
                    .background(MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.5f))
                    .clickable { expanded = true }
                    .padding(horizontal = 12.dp, vertical = 7.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                Box(
                    Modifier
                        .size(7.dp)
                        .clip(CircleShape)
                        .background(Color(0xFF10B981))
                )
                Spacer(Modifier.width(8.dp))
                Text(
                    activeLabel,
                    color = MaterialTheme.colorScheme.onSurface,
                    fontWeight = FontWeight.SemiBold,
                    fontFamily = FontFamily.Monospace,
                    fontSize = 14.sp
                )
                Spacer(Modifier.width(4.dp))
                Icon(
                    Icons.Default.KeyboardArrowDown,
                    contentDescription = "Switch session",
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.size(18.dp)
                )
            }

            if (expanded) {
                Popup(
                    onDismissRequest = { expanded = false },
                    properties = PopupProperties(focusable = true)
                ) {
                    Column(
                        modifier = Modifier
                            .padding(top = 44.dp)
                            .width(240.dp)
                            .shadow(8.dp, RoundedCornerShape(18.dp))
                            .clip(RoundedCornerShape(18.dp))
                            .background(MaterialTheme.colorScheme.surfaceContainerHigh)
                            .border(1.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.5f), RoundedCornerShape(18.dp))
                            .padding(vertical = 6.dp)
                    ) {
                        sessionTabs.forEach { tab ->
                            val isActive = tab.id == activeSessionId
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clickable {
                                        onSelectTab(tab.id)
                                        expanded = false
                                    }
                                    .padding(horizontal = 14.dp, vertical = 10.dp),
                                verticalAlignment = Alignment.CenterVertically
                            ) {
                                Box(
                                    Modifier
                                        .size(8.dp)
                                        .clip(CircleShape)
                                        .then(
                                            if (isActive) Modifier.background(MaterialTheme.colorScheme.primary)
                                            else Modifier.border(1.5.dp, MaterialTheme.colorScheme.onSurfaceVariant, CircleShape)
                                        )
                                )
                                Spacer(Modifier.width(10.dp))
                                Text(
                                    tab.label.value,
                                    color = MaterialTheme.colorScheme.onSurface,
                                    fontSize = 13.sp,
                                    fontFamily = FontFamily.Monospace,
                                    modifier = Modifier.weight(1f)
                                )
                                if (sessionTabs.size > 1) {
                                    IconButton(
                                        onClick = { onCloseTab(tab.id) },
                                        modifier = Modifier.size(24.dp)
                                    ) {
                                        Icon(
                                            Icons.Default.Close,
                                            contentDescription = "Close session",
                                            tint = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.7f),
                                            modifier = Modifier.size(16.dp)
                                        )
                                    }
                                }
                            }
                        }
                        HorizontalDivider(
                            modifier = Modifier.padding(horizontal = 14.dp),
                            color = MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.5f)
                        )
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clickable {
                                    onAddTab()
                                    expanded = false
                                }
                                .padding(horizontal = 14.dp, vertical = 10.dp),
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            Icon(
                                Icons.Default.Add,
                                contentDescription = null,
                                tint = MaterialTheme.colorScheme.primary,
                                modifier = Modifier.size(16.dp)
                            )
                            Spacer(Modifier.width(10.dp))
                            Text(
                                "New Session",
                                color = MaterialTheme.colorScheme.primary,
                                fontSize = 13.sp
                            )
                        }
                    }
                }
            }
        }
        Box(
            Modifier
                .size(34.dp)
                .clip(RoundedCornerShape(12.dp))
                .background(MaterialTheme.colorScheme.primary.copy(alpha = 0.12f))
                .clickable {
                    onRenameRequest(sessionTabs.first { it.id == activeSessionId })
                },
            contentAlignment = Alignment.Center
        ) {
            Icon(
                Icons.Default.Edit,
                contentDescription = "Rename session",
                tint = MaterialTheme.colorScheme.primary,
                modifier = Modifier.size(17.dp)
            )
        }
    }
}

@Composable
private fun TerminalExtraKeysBar(
    ctrlActive: Boolean,
    altActive: Boolean,
    onCtrlToggle: () -> Unit,
    onAltToggle: () -> Unit,
    onKey: (String) -> Unit,
    modifier: Modifier = Modifier
) {
    val scrollState = rememberScrollState()
    Row(
        modifier = modifier
            .fillMaxWidth()
            .background(MaterialTheme.colorScheme.surfaceContainerHigh)
            .horizontalScroll(scrollState)
            .padding(horizontal = 6.dp, vertical = 5.dp),
        horizontalArrangement = Arrangement.spacedBy(4.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        ExtraKeyButton("ESC", onKey)
        ExtraKeyToggle("CTL", ctrlActive, onCtrlToggle)
        ExtraKeyToggle("ALT", altActive, onAltToggle)
        ExtraKeyButton("TAB", onKey)
        ExtraKeyButton("/", onKey)
        ExtraKeyButton("-", onKey)
        ExtraKeyButton("|", onKey)
        ExtraKeyButton("~", onKey)
        ExtraKeyButton("◀", onClick = { onKey("LEFT") }, repeatable = true)
        ExtraKeyButton("▲", onClick = { onKey("UP") }, repeatable = true)
        ExtraKeyButton("▼", onClick = { onKey("DOWN") }, repeatable = true)
        ExtraKeyButton("▶", onClick = { onKey("RIGHT") }, repeatable = true)
        ExtraKeyButton("HM", onClick = { onKey("HOME") })
        ExtraKeyButton("EN", onClick = { onKey("END") })
        ExtraKeyButton("PU", onClick = { onKey("PGUP") })
        ExtraKeyButton("PD", onClick = { onKey("PGDN") })
        ExtraKeyButton("DEL", onKey)
    }
}

@Composable
private fun ExtraKeyButton(
    label: String,
    onKey: (String) -> Unit = {},
    onClick: (() -> Unit)? = null,
    repeatable: Boolean = false
) {
    val haptics = LocalHapticFeedback.current
    // Quiet fire shared by tap and repeat paths.
    val fireQuiet = { onClick?.invoke() ?: onKey(label) }
    val fire = {
        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
        fireQuiet()
    }
    // Repeat machinery (arrows only). The press stream is ALWAYS drained so
    // emissions never stall the button; repeat logic runs only when repeatable.
    val interactionSource = remember { MutableInteractionSource() }
    val scope = rememberCoroutineScope()
    var repeatJob: Job? = remember { null }
    var suppressClick by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) {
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
                            fireQuiet()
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
    Surface(
        onClick = {
            if (!repeatable) {
                fire()
            } else {
                // Release after hold: repeats already fired, skip the extra.
                // Quick tap: nothing fired yet, fire exactly once (as before).
                repeatJob?.cancel()
                repeatJob = null
                if (suppressClick) suppressClick = false else fire()
            }
        },
        interactionSource = interactionSource,
        shape = RoundedCornerShape(8.dp),
        color = MaterialTheme.colorScheme.surfaceVariant,
        modifier = Modifier.height(40.dp)
    ) {
        Box(
            contentAlignment = Alignment.Center,
            modifier = Modifier.padding(horizontal = 12.dp)
        ) {
            Text(
                text = label,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                fontSize = 13.sp,
                fontFamily = FontFamily.Monospace,
                fontWeight = FontWeight.SemiBold
            )
        }
    }
}

@Composable
private fun ExtraKeyToggle(
    label: String,
    active: Boolean,
    onClick: () -> Unit
) {
    val haptics = LocalHapticFeedback.current
    val bgColor by animateColorAsState(
        targetValue = if (active) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.surfaceVariant,
        label = "toggleBg"
    )
    val textColor = if (active) MaterialTheme.colorScheme.onPrimary else MaterialTheme.colorScheme.onSurfaceVariant
    Surface(
        onClick = {
            haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
            onClick()
        },
        shape = RoundedCornerShape(8.dp),
        color = bgColor,
        modifier = Modifier.height(40.dp)
    ) {
        Box(
            contentAlignment = Alignment.Center,
            modifier = Modifier.padding(horizontal = 12.dp)
        ) {
            Text(
                text = label,
                color = textColor,
                fontSize = 13.sp,
                fontFamily = FontFamily.Monospace,
                fontWeight = FontWeight.Bold
            )
        }
    }
}
