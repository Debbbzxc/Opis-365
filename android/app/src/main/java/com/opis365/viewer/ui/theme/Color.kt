package com.opis365.viewer.ui.theme

import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.ui.graphics.Color

// Warm Editorial & Tactile Paper palette
val PaperLight = Color(0xFFFAF8F4)
val PaperContainerLowestLight = Color(0xFFFFFFFF)
val PaperContainerLowLight = Color(0xFFF5F1E9)
val PaperContainerLight = Color(0xFFF1ECE3)
val PaperContainerHighLight = Color(0xFFE9E2D4)
val PaperContainerHighestLight = Color(0xFFE0D7C6)

val InkLight = Color(0xFF1C1B18)
val InkMutedLight = Color(0xFF534F47)
val OutlineLight = Color(0xFF837D73)
val OutlineVariantLight = Color(0xFFD3CCC0)

val CobaltLight = Color(0xFF2A5C82)
val OnCobaltLight = Color(0xFFFFFFFF)
val CobaltContainerLight = Color(0xFFD5E6F6)
val OnCobaltContainerLight = Color(0xFF0B2A42)

val TerracottaLight = Color(0xFFB85A3A)
val OnTerracottaLight = Color(0xFFFFFFFF)
val TerracottaContainerLight = Color(0xFFFADDD2)
val OnTerracottaContainerLight = Color(0xFF3E1508)

val SageLight = Color(0xFF4A6B5D)
val OnSageLight = Color(0xFFFFFFFF)
val SageContainerLight = Color(0xFFCDE5DA)
val OnSageContainerLight = Color(0xFF0C261C)

// Deep Ink Dark palette
val InkBackgroundDark = Color(0xFF141311)
val InkSurfaceLowestDark = Color(0xFF0E0D0B)
val InkSurfaceLowDark = Color(0xFF1A1815)
val InkSurfaceDark = Color(0xFF211F1B)
val InkSurfaceHighDark = Color(0xFF2B2823)
val InkSurfaceHighestDark = Color(0xFF35322C)

val PaperTextDark = Color(0xFFEDE9E0)
val PaperMutedDark = Color(0xFFBEB7AA)
val OutlineDark = Color(0xFF8D867A)
val OutlineVariantDark = Color(0xFF444038)

val CobaltDark = Color(0xFF96C4EA)
val OnCobaltDark = Color(0xFF0A304D)
val CobaltContainerDark = Color(0xFF1C4566)
val OnCobaltContainerDark = Color(0xFFD5E6F6)

val TerracottaDark = Color(0xFFEAA085)
val OnTerracottaDark = Color(0xFF4B1A09)
val TerracottaContainerDark = Color(0xFF71301A)
val OnTerracottaContainerDark = Color(0xFFFADDD2)

val SageDark = Color(0xFFA6CBB9)
val OnSageDark = Color(0xFF133326)
val SageContainerDark = Color(0xFF2B4D3E)
val OnSageContainerDark = Color(0xFFCDE5DA)

// Sepia reading palette
val SepiaPaper = Color(0xFFF4ECD8)
val SepiaContainer = Color(0xFFE9DEC3)
val SepiaContainerHigh = Color(0xFFDFD1B0)
val SepiaInk = Color(0xFF3B2F23)
val SepiaInkMuted = Color(0xFF6B5946)

val WarmEditorialLightScheme = lightColorScheme(
    primary = CobaltLight,
    onPrimary = OnCobaltLight,
    primaryContainer = CobaltContainerLight,
    onPrimaryContainer = OnCobaltContainerLight,
    secondary = TerracottaLight,
    onSecondary = OnTerracottaLight,
    secondaryContainer = TerracottaContainerLight,
    onSecondaryContainer = OnTerracottaContainerLight,
    tertiary = SageLight,
    onTertiary = OnSageLight,
    tertiaryContainer = SageContainerLight,
    onTertiaryContainer = OnSageContainerLight,
    background = PaperLight,
    onBackground = InkLight,
    surface = PaperLight,
    onSurface = InkLight,
    surfaceVariant = PaperContainerLight,
    onSurfaceVariant = InkMutedLight,
    surfaceContainerLowest = PaperContainerLowestLight,
    surfaceContainerLow = PaperContainerLowLight,
    surfaceContainer = PaperContainerLight,
    surfaceContainerHigh = PaperContainerHighLight,
    surfaceContainerHighest = PaperContainerHighestLight,
    outline = OutlineLight,
    outlineVariant = OutlineVariantLight,
    error = Color(0xFFBA1A1A),
    onError = Color(0xFFFFFFFF),
)

val WarmEditorialDarkScheme = darkColorScheme(
    primary = CobaltDark,
    onPrimary = OnCobaltDark,
    primaryContainer = CobaltContainerDark,
    onPrimaryContainer = OnCobaltContainerDark,
    secondary = TerracottaDark,
    onSecondary = OnTerracottaDark,
    secondaryContainer = TerracottaContainerDark,
    onSecondaryContainer = OnTerracottaContainerDark,
    tertiary = SageDark,
    onTertiary = OnSageDark,
    tertiaryContainer = SageContainerDark,
    onTertiaryContainer = OnSageContainerDark,
    background = InkBackgroundDark,
    onBackground = PaperTextDark,
    surface = InkBackgroundDark,
    onSurface = PaperTextDark,
    surfaceVariant = InkSurfaceDark,
    onSurfaceVariant = PaperMutedDark,
    surfaceContainerLowest = InkSurfaceLowestDark,
    surfaceContainerLow = InkSurfaceLowDark,
    surfaceContainer = InkSurfaceDark,
    surfaceContainerHigh = InkSurfaceHighDark,
    surfaceContainerHighest = InkSurfaceHighestDark,
    outline = OutlineDark,
    outlineVariant = OutlineVariantDark,
    error = Color(0xFFFFB4AB),
    onError = Color(0xFF690005),
)

val SepiaReadingScheme = lightColorScheme(
    primary = Color(0xFF784B2A),
    onPrimary = Color(0xFFFFFFFF),
    primaryContainer = Color(0xFFE7D3BA),
    onPrimaryContainer = Color(0xFF331C0B),
    secondary = TerracottaLight,
    onSecondary = OnTerracottaLight,
    secondaryContainer = Color(0xFFEBD2C2),
    onSecondaryContainer = Color(0xFF3E1508),
    tertiary = SageLight,
    onTertiary = OnSageLight,
    background = SepiaPaper,
    onBackground = SepiaInk,
    surface = SepiaPaper,
    onSurface = SepiaInk,
    surfaceVariant = SepiaContainer,
    onSurfaceVariant = SepiaInkMuted,
    surfaceContainerLowest = Color(0xFFFAF4E4),
    surfaceContainerLow = Color(0xFFF0E6CF),
    surfaceContainer = SepiaContainer,
    surfaceContainerHigh = SepiaContainerHigh,
    surfaceContainerHighest = Color(0xFFD5C49E),
    outline = Color(0xFF8C7A65),
    outlineVariant = Color(0xFFCEBFA5),
)
