package com.opis365.viewer.ui.theme

import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color

// Tactile Folio Material 3 Expressive Light palette
val FolioAlabasterLight = Color(0xFFF9F6F1)
val FolioSurfaceLowestLight = Color(0xFFFFFFFF)
val FolioSurfaceLowLight = Color(0xFFF3EFE7)
val FolioSurfaceLight = Color(0xFFECE6DC)
val FolioSurfaceHighLight = Color(0xFFE4DDD1)
val FolioSurfaceHighestLight = Color(0xFFDBD3C4)

val FolioInkLight = Color(0xFF18171C)
val FolioInkMutedLight = Color(0xFF4E4C56)
val FolioOutlineLight = Color(0xFF7E7B86)
val FolioOutlineVariantLight = Color(0xFFCFCBC2)

val CobaltIndigoLight = Color(0xFF2254B3)
val OnCobaltIndigoLight = Color(0xFFFFFFFF)
val CobaltIndigoContainerLight = Color(0xFFD8E4FF)
val OnCobaltIndigoContainerLight = Color(0xFF001A4D)

val PersimmonLight = Color(0xFFC24B24)
val OnPersimmonLight = Color(0xFFFFFFFF)
val PersimmonContainerLight = Color(0xFFFFDBD0)
val OnPersimmonContainerLight = Color(0xFF3D0E00)

val BotanicalJadeLight = Color(0xFF186A50)
val OnBotanicalJadeLight = Color(0xFFFFFFFF)
val BotanicalJadeContainerLight = Color(0xFFB7F1D8)
val OnBotanicalJadeContainerLight = Color(0xFF002116)

// Tactile Folio Material 3 Expressive Dark palette
val FolioObsidianDark = Color(0xFF121216)
val FolioSurfaceLowestDark = Color(0xFF0C0C0F)
val FolioSurfaceLowDark = Color(0xFF1A1A20)
val FolioSurfaceDark = Color(0xFF212129)
val FolioSurfaceHighDark = Color(0xFF2B2B35)
val FolioSurfaceHighestDark = Color(0xFF363642)

val FolioPaperDark = Color(0xFFECEAEF)
val FolioPaperMutedDark = Color(0xFFC5C2CE)
val FolioOutlineDark = Color(0xFF8E8B98)
val FolioOutlineVariantDark = Color(0xFF43414C)

val CobaltIndigoDark = Color(0xFFACC7FF)
val OnCobaltIndigoDark = Color(0xFF002E6E)
val CobaltIndigoContainerDark = Color(0xFF173E8C)
val OnCobaltIndigoContainerDark = Color(0xFFDCE6FF)

val PersimmonDark = Color(0xFFFFB59D)
val OnPersimmonDark = Color(0xFF621A02)
val PersimmonContainerDark = Color(0xFF8C2F10)
val OnPersimmonContainerDark = Color(0xFFFFDBD0)

val BotanicalJadeDark = Color(0xFF8CDAB8)
val OnBotanicalJadeDark = Color(0xFF003827)
val BotanicalJadeContainerDark = Color(0xFF0B513B)
val OnBotanicalJadeContainerDark = Color(0xFFB7F1D8)

@Immutable
data class CategoryPalette(
    val container: Color,
    val onContainer: Color,
    val accent: Color,
)

@Immutable
data class OpisExtendedColors(
    val pdf: CategoryPalette,
    val word: CategoryPalette,
    val spreadsheet: CategoryPalette,
    val presentation: CategoryPalette,
    val text: CategoryPalette,
)

val ExpressiveExtendedLight = OpisExtendedColors(
    pdf = CategoryPalette(
        container = Color(0xFFFFE0D6),
        onContainer = Color(0xFF6E1B08),
        accent = Color(0xFFC24B24),
    ),
    word = CategoryPalette(
        container = Color(0xFFD8E4FF),
        onContainer = Color(0xFF0E2C66),
        accent = Color(0xFF2254B3),
    ),
    spreadsheet = CategoryPalette(
        container = Color(0xFFC6F3DC),
        onContainer = Color(0xFF08422B),
        accent = Color(0xFF186A50),
    ),
    presentation = CategoryPalette(
        container = Color(0xFFFFE5B8),
        onContainer = Color(0xFF5A3600),
        accent = Color(0xFFA86800),
    ),
    text = CategoryPalette(
        container = Color(0xFFEBDDFE),
        onContainer = Color(0xFF3B1A66),
        accent = Color(0xFF6E45A8),
    ),
)

val ExpressiveExtendedDark = OpisExtendedColors(
    pdf = CategoryPalette(
        container = Color(0xFF5C2214),
        onContainer = Color(0xFFFFD5C8),
        accent = Color(0xFFFFB59D),
    ),
    word = CategoryPalette(
        container = Color(0xFF193A7A),
        onContainer = Color(0xFFD8E4FF),
        accent = Color(0xFFACC7FF),
    ),
    spreadsheet = CategoryPalette(
        container = Color(0xFF134A34),
        onContainer = Color(0xFFC6F3DC),
        accent = Color(0xFF8CDAB8),
    ),
    presentation = CategoryPalette(
        container = Color(0xFF5A3B08),
        onContainer = Color(0xFFFFE5B8),
        accent = Color(0xFFF4C368),
    ),
    text = CategoryPalette(
        container = Color(0xFF422869),
        onContainer = Color(0xFFEBDDFE),
        accent = Color(0xFFD4BBFF),
    ),
)

val LocalOpisExtendedColors = staticCompositionLocalOf { ExpressiveExtendedLight }

val ExpressiveFolioLightScheme = lightColorScheme(
    primary = CobaltIndigoLight,
    onPrimary = OnCobaltIndigoLight,
    primaryContainer = CobaltIndigoContainerLight,
    onPrimaryContainer = OnCobaltIndigoContainerLight,
    secondary = PersimmonLight,
    onSecondary = OnPersimmonLight,
    secondaryContainer = PersimmonContainerLight,
    onSecondaryContainer = OnPersimmonContainerLight,
    tertiary = BotanicalJadeLight,
    onTertiary = OnBotanicalJadeLight,
    tertiaryContainer = BotanicalJadeContainerLight,
    onTertiaryContainer = OnBotanicalJadeContainerLight,
    background = FolioAlabasterLight,
    onBackground = FolioInkLight,
    surface = FolioAlabasterLight,
    onSurface = FolioInkLight,
    surfaceVariant = FolioSurfaceLight,
    onSurfaceVariant = FolioInkMutedLight,
    surfaceContainerLowest = FolioSurfaceLowestLight,
    surfaceContainerLow = FolioSurfaceLowLight,
    surfaceContainer = FolioSurfaceLight,
    surfaceContainerHigh = FolioSurfaceHighLight,
    surfaceContainerHighest = FolioSurfaceHighestLight,
    outline = FolioOutlineLight,
    outlineVariant = FolioOutlineVariantLight,
    error = Color(0xFFBA1A1A),
    onError = Color(0xFFFFFFFF),
    errorContainer = Color(0xFFFFDAD6),
    onErrorContainer = Color(0xFF410002),
)

val ExpressiveFolioDarkScheme = darkColorScheme(
    primary = CobaltIndigoDark,
    onPrimary = OnCobaltIndigoDark,
    primaryContainer = CobaltIndigoContainerDark,
    onPrimaryContainer = OnCobaltIndigoContainerDark,
    secondary = PersimmonDark,
    onSecondary = OnPersimmonDark,
    secondaryContainer = PersimmonContainerDark,
    onSecondaryContainer = OnPersimmonContainerDark,
    tertiary = BotanicalJadeDark,
    onTertiary = OnBotanicalJadeDark,
    tertiaryContainer = BotanicalJadeContainerDark,
    onTertiaryContainer = OnBotanicalJadeContainerDark,
    background = FolioObsidianDark,
    onBackground = FolioPaperDark,
    surface = FolioObsidianDark,
    onSurface = FolioPaperDark,
    surfaceVariant = FolioSurfaceDark,
    onSurfaceVariant = FolioPaperMutedDark,
    surfaceContainerLowest = FolioSurfaceLowestDark,
    surfaceContainerLow = FolioSurfaceLowDark,
    surfaceContainer = FolioSurfaceDark,
    surfaceContainerHigh = FolioSurfaceHighDark,
    surfaceContainerHighest = FolioSurfaceHighestDark,
    outline = FolioOutlineDark,
    outlineVariant = FolioOutlineVariantDark,
    error = Color(0xFFFFB4AB),
    onError = Color(0xFF690005),
    errorContainer = Color(0xFF93000A),
    onErrorContainer = Color(0xFFFFDAD6),
)
