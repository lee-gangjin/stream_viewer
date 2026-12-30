package com.streamviewer.app

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp

// Matched to real CHZZK dark charcoal theme & UI_GUIDELINES.md tokens
object SvColors {
    val BgApp = Color(0xFF141517)
    val BgPanel = Color(0xFF141517)
    val BgSurface = Color(0xFF212224)
    val BgHover = Color(0xFF2E3033)
    val BgOverlay = Color(0xD70C0D0F)
    val BorderHairline = Color(0x14FFFFFF)

    val TextPrimary = Color(0xFFEEF0F2)
    val TextSecondary = Color(0xFFA5A9AF)
    val TextMuted = Color(0xFF70757C)

    val Accent = Color(0xFF00FFA3)
    val AccentSoft = Color(0x2000FFA3)
    val LiveRed = Color(0xFFE02020)
    val Danger = Color(0xFFFF5C6C)
    val DangerSoft = Color(0x1CFF5C6C)
}

object SvSpacing {
    val S1 = 4.dp
    val S2 = 8.dp
    val S3 = 12.dp
    val S4 = 16.dp
    val S6 = 24.dp
}

private val DarkColors = darkColorScheme(
    primary = SvColors.Accent,
    onPrimary = SvColors.BgApp,
    background = SvColors.BgApp,
    onBackground = SvColors.TextPrimary,
    surface = SvColors.BgSurface,
    onSurface = SvColors.TextPrimary,
    surfaceVariant = SvColors.BgHover,
    onSurfaceVariant = SvColors.TextSecondary,
    error = SvColors.Danger,
)

@Composable
fun StreamViewerTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = DarkColors,
        content = content,
    )
}
