package com.opis365.viewer.ui.previews

import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.tooling.preview.Preview
import com.opis365.viewer.data.AppPreferences
import com.opis365.viewer.data.ReadingTheme
import com.opis365.viewer.data.RecentDocument
import com.opis365.viewer.data.RustDocumentEngine
import com.opis365.viewer.data.SavedReadingPosition
import com.opis365.viewer.ui.home.HomeScreen
import com.opis365.viewer.ui.theme.Opis365Theme
import com.opis365.viewer.ui.viewer.LoadedDocumentContent
import com.opis365.viewer.ui.viewer.ViewerScreen
import com.opis365.viewer.ui.viewer.ViewerUiState
import uniffi.opis_core.DocBlock
import uniffi.opis_core.DocumentCategory
import uniffi.opis_core.DocumentFormat
import uniffi.opis_core.DocumentMetadata
import uniffi.opis_core.OutlineItem
import uniffi.opis_core.PresentationDocument
import uniffi.opis_core.SlideModel
import uniffi.opis_core.TableRow
import uniffi.opis_core.TextRun
import uniffi.opis_core.WordDocument

private fun sampleRecentDocuments(): List<RecentDocument> {
    val now = 1_796_720_000_000L
    return listOf(
        RecentDocument(
            uriString = "content://com.android.providers.downloads.documents/document/101",
            displayName = "Q4_Financial_Audit_2026.pdf",
            formatName = DocumentFormat.PDF.name,
            categoryName = DocumentCategory.PDF.name,
            sizeBytes = 2_485_120L,
            mimeType = "application/pdf",
            lastOpenedMillis = now - 420_000L,
            isPinned = true,
            lastPageOrRow = 4,
        ),
        RecentDocument(
            uriString = "content://com.android.providers.downloads.documents/document/102",
            displayName = "Architecture_Specification_v3.docx",
            formatName = DocumentFormat.DOCX.name,
            categoryName = DocumentCategory.WORD.name,
            sizeBytes = 642_300L,
            mimeType = "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            lastOpenedMillis = now - 3_600_000L,
            isPinned = true,
            lastPageOrRow = 2,
        ),
        RecentDocument(
            uriString = "content://com.android.providers.downloads.documents/document/103",
            displayName = "Hardware_BOM_RevC.xlsx",
            formatName = DocumentFormat.XLSX.name,
            categoryName = DocumentCategory.SPREADSHEET.name,
            sizeBytes = 184_960L,
            mimeType = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            lastOpenedMillis = now - 14_400_000L,
            isPinned = false,
            lastPageOrRow = 12,
            lastSheetIndex = 1,
        ),
        RecentDocument(
            uriString = "content://com.android.providers.downloads.documents/document/104",
            displayName = "Offline_Storage_Roadmap.pptx",
            formatName = DocumentFormat.PPTX.name,
            categoryName = DocumentCategory.PRESENTATION.name,
            sizeBytes = 3_910_400L,
            mimeType = "application/vnd.openxmlformats-officedocument.presentationml.presentation",
            lastOpenedMillis = now - 86_400_000L,
            isPinned = false,
            lastPageOrRow = 1,
        ),
        RecentDocument(
            uriString = "content://com.android.providers.downloads.documents/document/105",
            displayName = "RELEASE_CHECKLIST.md",
            formatName = DocumentFormat.MD.name,
            categoryName = DocumentCategory.TEXT.name,
            sizeBytes = 18_432L,
            mimeType = "text/markdown",
            lastOpenedMillis = now - 172_800_000L,
            isPinned = false,
        ),
        RecentDocument(
            uriString = "content://com.android.providers.downloads.documents/document/106",
            displayName = "workspace_schema.json",
            formatName = DocumentFormat.JSON.name,
            categoryName = DocumentCategory.TEXT.name,
            sizeBytes = 9_216L,
            mimeType = "application/json",
            lastOpenedMillis = now - 259_200_000L,
            isPinned = false,
        ),
    )
}

private fun plainRun(text: String): TextRun = TextRun(
    text = text,
    bold = false,
    italic = false,
    underline = false,
    strikethrough = false,
    code = false,
    linkUrl = null,
    colorHex = null,
)

private fun boldRun(text: String): TextRun = TextRun(
    text = text,
    bold = true,
    italic = false,
    underline = false,
    strikethrough = false,
    code = false,
    linkUrl = null,
    colorHex = null,
)

private fun codeRun(text: String): TextRun = TextRun(
    text = text,
    bold = false,
    italic = false,
    underline = false,
    strikethrough = false,
    code = true,
    linkUrl = null,
    colorHex = null,
)

private fun italicRun(text: String): TextRun = TextRun(
    text = text,
    bold = false,
    italic = true,
    underline = false,
    strikethrough = false,
    code = false,
    linkUrl = null,
    colorHex = null,
)

private fun sampleWordDocument(): WordDocument {
    val metadata = DocumentMetadata(
        format = DocumentFormat.MD,
        category = DocumentCategory.TEXT,
        fileName = "Architecture_Overview.md",
        fileSizeBytes = 14_820uL,
        mimeType = "text/markdown",
        title = "Opis 365 Architecture",
        author = "Engineering",
        pageOrSheetCount = 1u,
        wordOrRowCount = 640uL,
        isEncrypted = false,
    )
    val blocks = listOf(
        DocBlock.Heading(
            level = 1u,
            runs = listOf(plainRun("Opis 365 Native Architecture")),
            anchorId = "opis-365-native-architecture",
        ),
        DocBlock.Paragraph(
            runs = listOf(
                plainRun("Opis 365 combines a "),
                boldRun("Jetpack Compose"),
                plainRun(" reading surface with a memory-safe "),
                codeRun("opis-core"),
                plainRun(" Rust engine bridged over UniFFI. Every document stays strictly local on-device with "),
                italicRun("zero network permissions"),
                plainRun("."),
            ),
        ),
        DocBlock.Quote(
            runs = listOf(
                plainRun("Designed around warm tactile typography, fast binary parsing, and predictable offline reliability."),
            ),
        ),
        DocBlock.Heading(
            level = 2u,
            runs = listOf(plainRun("Parsing Pipeline")),
            anchorId = "parsing-pipeline",
        ),
        DocBlock.ListItem(
            ordered = false,
            index = 0u,
            depth = 0u,
            runs = listOf(
                boldRun("Container & Format Detection: "),
                plainRun("Sniffs magic bytes and MIME hints before dispatching to specialized parsers."),
            ),
        ),
        DocBlock.ListItem(
            ordered = false,
            index = 1u,
            depth = 0u,
            runs = listOf(
                boldRun("Paginated Print Layout: "),
                plainRun("Renders DOCX, ODT, and RTF documents with headings, tables, and embedded media."),
            ),
        ),
        DocBlock.CodeBlock(
            language = "rust",
            code = "pub fn detect_format(path: String) -> DocumentFormat {\n    detect::detect_format_impl(&path, None)\n}",
        ),
        DocBlock.Table(
            headers = listOf("Category", "Formats", "Engine"),
            rows = listOf(
                TableRow(cells = listOf("PDF", ".pdf", "lopdf")),
                TableRow(cells = listOf("Word", ".docx, .odt", "quick-xml")),
                TableRow(cells = listOf("Sheets", ".xlsx, .ods", "calamine")),
            ),
        ),
    )
    val outline = listOf(
        OutlineItem(title = "Opis 365 Native Architecture", level = 1u, targetIndex = 0u),
        OutlineItem(title = "Parsing Pipeline", level = 2u, targetIndex = 3u),
    )
    return WordDocument(
        metadata = metadata,
        blocks = blocks,
        outline = outline,
    )
}

private fun samplePresentationDocument(): PresentationDocument {
    val metadata = DocumentMetadata(
        format = DocumentFormat.PPTX,
        category = DocumentCategory.PRESENTATION,
        fileName = "Offline_Storage_Roadmap.pptx",
        fileSizeBytes = 3_910_400uL,
        mimeType = "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        title = "Offline Document Engine",
        author = "Opis Core Team",
        pageOrSheetCount = 4u,
        wordOrRowCount = null,
        isEncrypted = false,
    )
    val slides = listOf(
        SlideModel(
            index = 0u,
            title = "Offline Document Engine",
            blocks = listOf(
                DocBlock.Heading(
                    level = 2u,
                    runs = listOf(plainRun("Rust + Jetpack Compose on Android")),
                    anchorId = "slide-1-sub",
                ),
                DocBlock.ListItem(
                    ordered = false,
                    index = 0u,
                    depth = 0u,
                    runs = listOf(
                        boldRun("Zero Network Access: "),
                        plainRun("No INTERNET permission declared in the manifest."),
                    ),
                ),
                DocBlock.ListItem(
                    ordered = false,
                    index = 1u,
                    depth = 0u,
                    runs = listOf(
                        boldRun("Fast Native Parsers: "),
                        plainRun("Streams large spreadsheets and extracts slide decks via UniFFI."),
                    ),
                ),
                DocBlock.Table(
                    headers = listOf("Subsystem", "Crate", "ABI"),
                    rows = listOf(
                        TableRow(cells = listOf("PDF Engine", "lopdf 0.34", "arm64")),
                        TableRow(cells = listOf("Sheets", "calamine 0.26", "arm64")),
                        TableRow(cells = listOf("Slides", "quick-xml", "arm64")),
                    ),
                ),
            ),
            notes = "Highlight zero-permission architecture and native arm64-v8a / x86_64 support.",
            htmlCanvas = """<div class="s-el" style="left:48pt;top:36pt;width:864pt;height:72pt;"><p style="font-size:32pt;font-weight:700;color:#1C1B18;">Offline Document Engine</p></div><div class="s-el" style="left:48pt;top:128pt;width:864pt;height:360pt;"><p style="font-size:20pt;color:#2A5C82;">Rust + Jetpack Compose on Android</p></div>""",
            backgroundCss = "#FFFFFF",
        ),
        SlideModel(
            index = 1u,
            title = "Reading Surfaces",
            blocks = listOf(
                DocBlock.Paragraph(
                    runs = listOf(plainRun("System, Light, Dark, and Material You Dynamic themes.")),
                ),
            ),
            notes = null,
            htmlCanvas = """<div class="s-el" style="left:48pt;top:36pt;width:864pt;height:72pt;"><p style="font-size:32pt;font-weight:700;color:#1C1B18;">Reading Surfaces</p></div>""",
            backgroundCss = "#FFFFFF",
        ),
        SlideModel(
            index = 2u,
            title = "Unified Zoom & Search",
            blocks = listOf(
                DocBlock.Paragraph(
                    runs = listOf(plainRun("Consistent pinch-to-zoom and match-by-match search across viewers.")),
                ),
            ),
            notes = null,
            htmlCanvas = """<div class="s-el" style="left:48pt;top:36pt;width:864pt;height:72pt;"><p style="font-size:32pt;font-weight:700;color:#1C1B18;">Unified Zoom &amp; Search</p></div>""",
            backgroundCss = "#FFFFFF",
        ),
        SlideModel(
            index = 3u,
            title = "System Integration",
            blocks = listOf(
                DocBlock.Paragraph(
                    runs = listOf(plainRun("Open documents directly from any Android file manager.")),
                ),
            ),
            notes = null,
            htmlCanvas = """<div class="s-el" style="left:48pt;top:36pt;width:864pt;height:72pt;"><p style="font-size:32pt;font-weight:700;color:#1C1B18;">System Integration</p></div>""",
            backgroundCss = "#FFFFFF",
        ),
    )
    return PresentationDocument(
        metadata = metadata,
        slides = slides,
        slideWidthPt = 960f,
        slideHeightPt = 540f,
        imageCacheDir = "",
    )
}

@Preview(showSystemUi = false, showBackground = true, widthDp = 412, heightDp = 892)
@Composable
fun HomeLibraryLightPreview() {
    Opis365Theme(readingTheme = ReadingTheme.LIGHT, useDynamicColor = false) {
        HomeScreen(
            recents = sampleRecentDocuments(),
            preferences = AppPreferences(readingTheme = ReadingTheme.LIGHT, useDynamicColor = false),
            onOpenDocumentPicker = {},
            onOpenRecent = {},
            onTogglePin = {},
            onRemoveRecent = {},
            onSelectTheme = {},
            onToggleDynamicColor = {},
            onToggleInvertPdf = {},
            onChangeFontScale = {},
        )
    }
}

@Preview(showSystemUi = false, showBackground = true, widthDp = 412, heightDp = 892)
@Composable
fun HomeLibraryDarkPreview() {
    Opis365Theme(readingTheme = ReadingTheme.DARK, useDynamicColor = false) {
        HomeScreen(
            recents = sampleRecentDocuments(),
            preferences = AppPreferences(readingTheme = ReadingTheme.DARK, useDynamicColor = false),
            onOpenDocumentPicker = {},
            onOpenRecent = {},
            onTogglePin = {},
            onRemoveRecent = {},
            onSelectTheme = {},
            onToggleDynamicColor = {},
            onToggleInvertPdf = {},
            onChangeFontScale = {},
        )
    }
}

@Preview(showSystemUi = false, showBackground = true, widthDp = 412, heightDp = 892)
@Composable
fun RichDocumentLightPreview() {
    val context = LocalContext.current
    val engine = remember { RustDocumentEngine(context) }
    val doc = remember { sampleWordDocument() }
    Opis365Theme(readingTheme = ReadingTheme.LIGHT, useDynamicColor = false) {
        ViewerScreen(
            state = ViewerUiState.Ready(
                localPath = "/cache/Architecture_Overview.md",
                metadata = doc.metadata,
                content = LoadedDocumentContent.RichText(doc),
                initialPosition = SavedReadingPosition(),
            ),
            preferences = AppPreferences(readingTheme = ReadingTheme.LIGHT, useDynamicColor = false),
            launchedExternally = false,
            isPinned = true,
            engine = engine,
            onNavigateBack = {},
            onOpenHome = {},
            onTogglePin = {},
            onUnlockWithPassword = {},
            onShareFile = { _, _ -> },
            onPrintPdf = null,
            onSelectTheme = {},
            onToggleDynamicColor = {},
            onToggleInvertPdf = {},
            onChangeFontScale = {},
            onToggleWrapCode = {},
            onSavePosition = {},
            onImmersiveChanged = {},
        )
    }
}

@Preview(showSystemUi = false, showBackground = true, widthDp = 412, heightDp = 892)
@Composable
fun PresentationDarkPreview() {
    val context = LocalContext.current
    val engine = remember { RustDocumentEngine(context) }
    val presentation = remember { samplePresentationDocument() }
    Opis365Theme(readingTheme = ReadingTheme.DARK, useDynamicColor = false) {
        ViewerScreen(
            state = ViewerUiState.Ready(
                localPath = "/cache/Offline_Storage_Roadmap.pptx",
                metadata = presentation.metadata,
                content = LoadedDocumentContent.Slides(presentation),
                initialPosition = SavedReadingPosition(),
            ),
            preferences = AppPreferences(readingTheme = ReadingTheme.DARK, useDynamicColor = false),
            launchedExternally = false,
            isPinned = false,
            engine = engine,
            onNavigateBack = {},
            onOpenHome = {},
            onTogglePin = {},
            onUnlockWithPassword = {},
            onShareFile = { _, _ -> },
            onPrintPdf = null,
            onSelectTheme = {},
            onToggleDynamicColor = {},
            onToggleInvertPdf = {},
            onChangeFontScale = {},
            onToggleWrapCode = {},
            onSavePosition = {},
            onImmersiveChanged = {},
        )
    }
}

@Preview(showSystemUi = false, showBackground = true, widthDp = 412, heightDp = 892)
@Composable
fun HomeEmptyLightPreview() {
    Opis365Theme(readingTheme = ReadingTheme.LIGHT, useDynamicColor = false) {
        HomeScreen(
            recents = emptyList(),
            preferences = AppPreferences(readingTheme = ReadingTheme.LIGHT, useDynamicColor = false),
            onOpenDocumentPicker = {},
            onOpenRecent = {},
            onTogglePin = {},
            onRemoveRecent = {},
            onSelectTheme = {},
            onToggleDynamicColor = {},
            onToggleInvertPdf = {},
            onChangeFontScale = {},
        )
    }
}

@Preview(showSystemUi = false, showBackground = true, widthDp = 412, heightDp = 892)
@Composable
fun ViewerLockedLightPreview() {
    val context = LocalContext.current
    val engine = remember { RustDocumentEngine(context) }
    Opis365Theme(readingTheme = ReadingTheme.LIGHT, useDynamicColor = false) {
        ViewerScreen(
            state = ViewerUiState.PasswordPrompt(
                fileName = "Confidential_Board_Deck_2026.pdf",
                errorText = null,
                isSubmitting = false,
            ),
            preferences = AppPreferences(readingTheme = ReadingTheme.LIGHT, useDynamicColor = false),
            launchedExternally = false,
            isPinned = false,
            engine = engine,
            onNavigateBack = {},
            onOpenHome = {},
            onTogglePin = {},
            onUnlockWithPassword = {},
            onShareFile = { _, _ -> },
            onPrintPdf = null,
            onSelectTheme = {},
            onToggleDynamicColor = {},
            onToggleInvertPdf = {},
            onChangeFontScale = {},
            onToggleWrapCode = {},
            onSavePosition = {},
            onImmersiveChanged = {},
        )
    }
}

@Preview(showSystemUi = false, showBackground = true, widthDp = 412, heightDp = 892)
@Composable
fun ViewerErrorLightPreview() {
    val context = LocalContext.current
    val engine = remember { RustDocumentEngine(context) }
    Opis365Theme(readingTheme = ReadingTheme.LIGHT, useDynamicColor = false) {
        ViewerScreen(
            state = ViewerUiState.Error(
                title = "Unable to open document",
                detail = "Access to this file has expired. Reopen it from your file manager or use Open file in Opis 365.",
            ),
            preferences = AppPreferences(readingTheme = ReadingTheme.LIGHT, useDynamicColor = false),
            launchedExternally = false,
            isPinned = false,
            engine = engine,
            onNavigateBack = {},
            onOpenHome = {},
            onTogglePin = {},
            onUnlockWithPassword = {},
            onShareFile = { _, _ -> },
            onPrintPdf = null,
            onSelectTheme = {},
            onToggleDynamicColor = {},
            onToggleInvertPdf = {},
            onChangeFontScale = {},
            onToggleWrapCode = {},
            onSavePosition = {},
            onImmersiveChanged = {},
        )
    }
}
