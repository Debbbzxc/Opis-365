package com.opis365.viewer.data

import kotlinx.serialization.Serializable
import uniffi.opis_core.DocumentCategory
import uniffi.opis_core.DocumentFormat

enum class ReadingTheme(val label: String) {
    SYSTEM("System"),
    LIGHT("Light"),
    DARK("Dark"),
}

enum class HomeCategoryFilter(val label: String, val category: DocumentCategory?) {
    ALL("All", null),
    PDF("PDF", DocumentCategory.PDF),
    DOCS("Docs", DocumentCategory.WORD),
    SHEETS("Sheets", DocumentCategory.SPREADSHEET),
    SLIDES("Slides", DocumentCategory.PRESENTATION),
    TEXT("Text", DocumentCategory.TEXT),
}

@Serializable
data class RecentDocument(
    val uriString: String,
    val displayName: String,
    val formatName: String,
    val categoryName: String,
    val sizeBytes: Long,
    val mimeType: String,
    val lastOpenedMillis: Long,
    val isPinned: Boolean = false,
    val cachedFallbackPath: String? = null,
    val lastPageOrRow: Int = 0,
    val lastScrollOffset: Int = 0,
    val lastSheetIndex: Int = 0,
) {
    val format: DocumentFormat
        get() = runCatching { DocumentFormat.valueOf(formatName) }.getOrDefault(DocumentFormat.UNKNOWN)

    val category: DocumentCategory
        get() = runCatching { DocumentCategory.valueOf(categoryName) }.getOrDefault(DocumentCategory.UNKNOWN)
}

data class SavedReadingPosition(
    val pageOrRow: Int = 0,
    val scrollOffset: Int = 0,
    val sheetIndex: Int = 0,
)

val SUPPORTED_DOCUMENT_MIME_TYPES: Array<String> = arrayOf(
    "application/pdf",
    "application/msword",
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    "application/vnd.oasis.opendocument.text",
    "application/rtf",
    "text/rtf",
    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    "application/vnd.ms-excel",
    "application/vnd.oasis.opendocument.spreadsheet",
    "text/csv",
    "text/comma-separated-values",
    "application/csv",
    "text/tab-separated-values",
    "text/tsv",
    "application/vnd.openxmlformats-officedocument.presentationml.presentation",
    "application/vnd.oasis.opendocument.presentation",
    "text/plain",
    "text/markdown",
    "text/x-markdown",
    "application/json",
    "text/json",
    "application/xml",
    "text/xml",
)

data class AppPreferences(
    val readingTheme: ReadingTheme = ReadingTheme.SYSTEM,
    val useDynamicColor: Boolean = false,
    val invertPdfInDark: Boolean = false,
    val fontScale: Float = 1.0f,
    val wrapCodeLines: Boolean = false,
)

data class ResolvedDocumentFile(
    val localPath: String,
    val displayName: String,
    val sizeBytes: Long,
    val mimeType: String,
    val uriString: String,
    val isPersistable: Boolean,
)
