package com.winland.server.ui.theme

import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Shapes
import androidx.compose.ui.unit.dp

// Unified corner radii (concentric): cards = 26dp outer, controls and
// inner boxes = 18dp, badges and nav pills = full circle.
val WinlandShapes = Shapes(
    extraSmall = RoundedCornerShape(4.dp),
    small = RoundedCornerShape(12.dp),
    medium = RoundedCornerShape(18.dp),
    large = RoundedCornerShape(24.dp),
    extraLarge = RoundedCornerShape(28.dp),
)

/** Standard card shape used by WinlandCard/GlassCard. */
val WinlandCardShape = RoundedCornerShape(26.dp)

/** Standard shape for action buttons and selectable rows. */
val WinlandControlShape = RoundedCornerShape(18.dp)
