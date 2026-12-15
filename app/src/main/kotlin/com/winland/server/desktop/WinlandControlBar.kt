package com.winland.server.desktop

import android.os.Build
import android.view.HapticFeedbackConstants
import android.view.View
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.PressInteraction
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Keyboard
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SmallFloatingActionButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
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
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/**
 * Winland's original on-screen control bar, copied from the reference
 * `winland-Android/.../DisplayActivity.kt`. Same buttons, colours, order,
 * animation and haptics — no redesigned look.
 */
@Composable
fun WinlandControlBar(
    ctrlActive: Boolean,
    altActive: Boolean,
    shiftActive: Boolean,
    onModifierToggle: (key: String, active: Boolean) -> Unit,
    onShiftToggle: (active: Boolean) -> Unit,
    onKey: (String) -> Unit,
    onHideBar: () -> Unit,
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
                    onHideBar()
                },
                contentPadding = PaddingValues(horizontal = 8.dp, vertical = 4.dp),
                colors = ButtonDefaults.buttonColors(
                    containerColor = MaterialTheme.colorScheme.primary.copy(alpha = 0.7f)
                )
            ) {
                Icon(Icons.Default.Close, contentDescription = "Hide keys", tint = Color.White)
            }
        }

        item {
            val bgColor = if (ctrlActive) Color(0xFF00BCD4) else Color.DarkGray
            Button(
                onClick = {
                    view.hapticTap()
                    onModifierToggle("CTRL", !ctrlActive)
                },
                contentPadding = PaddingValues(horizontal = 8.dp, vertical = 4.dp),
                colors = ButtonDefaults.buttonColors(containerColor = bgColor)
            ) {
                Text(
                    "CTRL", color = Color.White, style = MaterialTheme.typography.labelSmall,
                    fontWeight = if (ctrlActive) FontWeight.Bold else FontWeight.Normal
                )
            }
        }

        item {
            val bgColor = if (altActive) Color(0xFFFF9800) else Color.DarkGray
            Button(
                onClick = {
                    view.hapticTap()
                    onModifierToggle("ALT", !altActive)
                },
                contentPadding = PaddingValues(horizontal = 8.dp, vertical = 4.dp),
                colors = ButtonDefaults.buttonColors(containerColor = bgColor)
            ) {
                Text(
                    "ALT", color = Color.White, style = MaterialTheme.typography.labelSmall,
                    fontWeight = if (altActive) FontWeight.Bold else FontWeight.Normal
                )
            }
        }

        item {
            val bgColor = if (shiftActive) Color(0xFF4CAF50) else Color.DarkGray
            Button(
                onClick = {
                    view.hapticTap()
                    onShiftToggle(!shiftActive)
                },
                contentPadding = PaddingValues(horizontal = 8.dp, vertical = 4.dp),
                colors = ButtonDefaults.buttonColors(containerColor = bgColor)
            ) {
                Text(
                    "SHIFT", color = Color.White, style = MaterialTheme.typography.labelSmall,
                    fontWeight = if (shiftActive) FontWeight.Bold else FontWeight.Normal
                )
            }
        }

        items(regularKeys) { key ->
            val repeatable = key == "↑" || key == "↓" || key == "←" || key == "→"
            val keyInteractionSource = remember { MutableInteractionSource() }
            val keyScope = rememberCoroutineScope()
            var keyRepeatJob: Job? by remember { mutableStateOf(null) }
            var keySuppressClick by remember { mutableStateOf(false) }
            LaunchedEffect(Unit) {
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
                                    onKey(key)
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
                        onKey(key)
                    } else {
                        keyRepeatJob?.cancel()
                        keyRepeatJob = null
                        if (keySuppressClick) keySuppressClick = false
                        else {
                            view.hapticTap()
                            onKey(key)
                        }
                    }
                },
                interactionSource = keyInteractionSource,
                contentPadding = PaddingValues(horizontal = 8.dp, vertical = 4.dp),
                colors = ButtonDefaults.buttonColors(containerColor = Color.DarkGray)
            ) {
                Text(key, color = Color.White, style = MaterialTheme.typography.labelSmall)
            }
        }
    }
}

/**
 * Floating keyboard button: tapping it opens the Android IME, and the
 * extra-keys bar slides in above the keyboard. The bar only injects evdev
 * edges, so it does not add a second Winland keyboard.
 */
@Composable
fun WinlandOverlay(
    keyboardVisible: Boolean,
    ctrlActive: Boolean,
    altActive: Boolean,
    shiftActive: Boolean,
    onModifierToggle: (String, Boolean) -> Unit,
    onShiftToggle: (Boolean) -> Unit,
    onKey: (String) -> Unit,
    onToggleKeyboard: () -> Unit,
    onHideKeyboard: () -> Unit,
) {
    Box(
        modifier = Modifier.wrapContentWidth()
    ) {
        AnimatedVisibility(
            visible = keyboardVisible,
            enter = slideInVertically { it },
            exit = slideOutVertically { it },
            modifier = Modifier
                .align(Alignment.BottomStart)
                .imePadding()
        ) {
            WinlandControlBar(
                ctrlActive = ctrlActive,
                altActive = altActive,
                shiftActive = shiftActive,
                onModifierToggle = onModifierToggle,
                onShiftToggle = onShiftToggle,
                onKey = onKey,
                onHideBar = onHideKeyboard,
            )
        }

        SmallFloatingActionButton(
            onClick = onToggleKeyboard,
            modifier = Modifier
                .align(Alignment.BottomEnd)
                .padding(16.dp),
            containerColor = MaterialTheme.colorScheme.primary.copy(alpha = 0.5f)
        ) {
            Icon(Icons.Default.Keyboard, contentDescription = "Toggle keyboard")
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
