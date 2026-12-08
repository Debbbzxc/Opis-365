package com.opis365.viewer.data

import kotlinx.serialization.Serializable
import uniffi.opis_core.DocumentCategory
import uniffi.opis_core.DocumentFormat

enum class ReadingTheme(val label: String) {
    SYSTEM("System"),
    LIGHT("Paper"),
    DARK("Ink"),
    SEPIA("Sepia"),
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
) {
    val format: DocumentFormat
        get() = runCatching { DocumentFormat.valueOf(formatName) }.getOrDefault(DocumentFormat.UNKNOWN)

    val category: DocumentCategory
        get() = runCatching { DocumentCategory.valueOf(categoryName) }.getOrDefault(DocumentCategory.UNKNOWN)
}

data class AppPreferences(
    val readingTheme: ReadingTheme = ReadingTheme.SYSTEM,
    val useDynamicColor: Boolean = false,
    val invertPdfInDark: Boolean = true,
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
