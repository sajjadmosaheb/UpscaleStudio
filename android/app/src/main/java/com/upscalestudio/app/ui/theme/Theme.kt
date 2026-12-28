package com.upscalestudio.app.ui.theme

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color

object UpsColors {
    val Bg = Color(0xFF060913)
    val BgCard = Color(0xFF0E1426)
    val BgCardElevated = Color(0xFF131B33)
    val Border = Color(0x1FFFFFFF)
    val BorderActive = Color(0x8C2DD4BF)
    val Text = Color(0xFFEEF2FF)
    val Muted = Color(0xFF97A3C2)
    val Muted2 = Color(0xFF6C7998)
    val Teal = Color(0xFF2DD4BF)
    val TealSoft = Color(0xFF99F6E4)
    val Indigo = Color(0xFF6366F1)
    val IndigoSoft = Color(0xFFA5B4FC)
    val Violet = Color(0xFFA855F7)
    val VioletSoft = Color(0xFFD8B4FE)
    val Ok = Color(0xFF34D399)
    val Warn = Color(0xFFFBBF24)
    val Danger = Color(0xFFFB7185)
}

private val UpscaleDarkScheme = darkColorScheme(
    primary = UpsColors.Teal,
    onPrimary = Color(0xFF042622),
    secondary = UpsColors.Indigo,
    onSecondary = Color.White,
    tertiary = UpsColors.Violet,
    background = UpsColors.Bg,
    onBackground = UpsColors.Text,
    surface = UpsColors.BgCard,
    onSurface = UpsColors.Text,
    surfaceVariant = UpsColors.BgCardElevated,
    onSurfaceVariant = UpsColors.Muted,
    error = UpsColors.Danger,
)

@Composable
fun UpscaleStudioTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = UpscaleDarkScheme,
        content = content,
    )
}
