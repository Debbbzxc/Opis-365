package com.opis365.viewer.data

import android.content.Context
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.net.Uri
import android.provider.OpenableColumns
import android.webkit.MimeTypeMap
import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.booleanPreferencesKey
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.floatPreferencesKey
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.datastore.preferences.preferencesDataStore
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import uniffi.opis_core.DocumentFormat
import uniffi.opis_core.DocumentMetadata
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.security.MessageDigest

private val Context.opisDataStore: DataStore<Preferences> by preferencesDataStore(name = "opis365_prefs")

class DocumentRepository(private val context: Context) {
    private val json = Json { ignoreUnknownKeys = true }

    private object Keys {
        val RECENTS = stringPreferencesKey("recent_documents_json")
        val READING_THEME = stringPreferencesKey("reading_theme")
        val DYNAMIC_COLOR = booleanPreferencesKey("use_dynamic_color")
        val INVERT_PDF_DARK = booleanPreferencesKey("invert_pdf_dark")
        val FONT_SCALE = floatPreferencesKey("font_scale")
        val WRAP_CODE = booleanPreferencesKey("wrap_code_lines")
        val DEBUG_SAMPLES_SEEDED = booleanPreferencesKey("debug_samples_seeded_v1")
    }

    val preferencesFlow: Flow<AppPreferences> = context.opisDataStore.data.map { prefs ->
        val theme = when (val raw = prefs[Keys.READING_THEME]) {
            null, "SEPIA" -> ReadingTheme.SYSTEM
            else -> runCatching { ReadingTheme.valueOf(raw) }.getOrDefault(ReadingTheme.SYSTEM)
        }
        AppPreferences(
            readingTheme = theme,
            useDynamicColor = prefs[Keys.DYNAMIC_COLOR] ?: false,
            invertPdfInDark = prefs[Keys.INVERT_PDF_DARK] ?: false,
            fontScale = (prefs[Keys.FONT_SCALE] ?: 1.0f).coerceIn(0.8f, 1.8f),
            wrapCodeLines = prefs[Keys.WRAP_CODE] ?: false,
        )
    }

    val recentDocumentsFlow: Flow<List<RecentDocument>> = context.opisDataStore.data.map { prefs ->
        val raw = prefs[Keys.RECENTS] ?: return@map emptyList()
        runCatching { json.decodeFromString<List<RecentDocument>>(raw) }
            .getOrDefault(emptyList())
            .sortedWith(compareByDescending<RecentDocument> { it.isPinned }.thenByDescending { it.lastOpenedMillis })
    }

    suspend fun setReadingTheme(theme: ReadingTheme) {
        context.opisDataStore.edit { it[Keys.READING_THEME] = theme.name }
    }

    suspend fun setDynamicColor(enabled: Boolean) {
        context.opisDataStore.edit { it[Keys.DYNAMIC_COLOR] = enabled }
    }

    suspend fun setInvertPdfInDark(enabled: Boolean) {
        context.opisDataStore.edit { it[Keys.INVERT_PDF_DARK] = enabled }
    }

    suspend fun setFontScale(scale: Float) {
        context.opisDataStore.edit { it[Keys.FONT_SCALE] = scale.coerceIn(0.8f, 1.8f) }
    }

    suspend fun setWrapCodeLines(wrap: Boolean) {
        context.opisDataStore.edit { it[Keys.WRAP_CODE] = wrap }
    }

    suspend fun resolveUriToLocalFile(
        uri: Uri,
        intentMimeType: String?,
    ): ResolvedDocumentFile = withContext(Dispatchers.IO) {
        if (uri.scheme.equals("file", ignoreCase = true) && !uri.path.isNullOrBlank()) {
            val f = File(uri.path!!)
            val isDebugBuild = (context.applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE) != 0
            val privateDirs = listOfNotNull(context.dataDir, context.filesDir, context.cacheDir)
            val debugSamplesDir = File(context.filesDir, "debug_samples")
            if (!isFileUriAccessAllowed(f, privateDirs, debugSamplesDir, isDebugBuild)) {
                throw SecurityException("Access to private application files is not permitted.")
            }
            if (f.exists() && f.canRead()) {
                val ext = f.extension.lowercase()
                val mime = intentMimeType
                    ?: MimeTypeMap.getSingleton().getMimeTypeFromExtension(ext)
                    ?: "application/octet-stream"
                return@withContext ResolvedDocumentFile(
                    localPath = f.canonicalPath,
                    displayName = f.name,
                    sizeBytes = f.length(),
                    mimeType = mime,
                    uriString = uri.toString(),
                    isPersistable = true,
                )
            }
        }

        var isPersistable = false
        try {
            context.contentResolver.takePersistableUriPermission(
                uri,
                Intent.FLAG_GRANT_READ_URI_PERMISSION,
            )
            isPersistable = true
        } catch (_: SecurityException) {
            // Ephemeral Open-With grants (Gmail, WhatsApp, etc.) are non-persistable.
        } catch (_: Throwable) {
        }

        val mime = runCatching { context.contentResolver.getType(uri) }.getOrNull()
            ?: intentMimeType
            ?: "application/octet-stream"

        var displayName = queryDisplayName(uri)
            ?: uri.lastPathSegment?.substringAfterLast('/')
            ?: "Document"
        val reportedSize = queryFileSize(uri)

        if (!displayName.contains('.')) {
            val ext = extensionForMime(mime)
            if (ext != null) {
                displayName = "$displayName.$ext"
            }
        }

        val cacheDir = File(context.cacheDir, "opened_docs").apply { mkdirs() }
        val safeName = sanitizeAndTruncateFilename(displayName)
        val hash = sha256Short(uri.toString())
        val targetFile = File(cacheDir, "${hash}_$safeName")
        val tempFile = File(cacheDir, "${targetFile.name}.${System.nanoTime()}.tmp")

        var committed = false
        try {
            context.contentResolver.openInputStream(uri)?.use { input ->
                FileOutputStream(tempFile).use { output ->
                    input.copyTo(output, bufferSize = 64 * 1024)
                }
            } ?: throw IllegalStateException("Unable to open stream for URI")

            if (!tempFile.renameTo(targetFile)) {
                if (targetFile.exists()) {
                    targetFile.delete()
                }
                if (!tempFile.renameTo(targetFile)) {
                    throw IOException("Unable to finalize cached file ${targetFile.name}")
                }
            }
            committed = true
        } catch (e: Exception) {
            if (e is CancellationException) throw e
            val recentMatch = findRecentByUri(uri.toString())
            val fbPath = recentMatch?.cachedFallbackPath
            if (fbPath != null) {
                val fb = File(fbPath)
                val isDebugBuild = (context.applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE) != 0
                val recentCacheDir = File(context.filesDir, "recent_cache")
                val debugSamplesDir = File(context.filesDir, "debug_samples")
                val allowedFallback = isWithinDirectory(fb, recentCacheDir) ||
                    (isDebugBuild && isWithinDirectory(fb, debugSamplesDir))
                if (allowedFallback && fb.isFile && fb.canRead()) {
                    val restoredName = recentMatch.displayName.ifBlank { displayName }
                    val restoredMime = if (mime == "application/octet-stream" && recentMatch.mimeType.isNotBlank()) {
                        recentMatch.mimeType
                    } else {
                        mime
                    }
                    return@withContext ResolvedDocumentFile(
                        localPath = fb.canonicalPath,
                        displayName = restoredName,
                        sizeBytes = fb.length(),
                        mimeType = restoredMime,
                        uriString = uri.toString(),
                        isPersistable = false,
                    )
                }
            }
            throw e
        } finally {
            if (!committed) {
                runCatching { tempFile.delete() }
            }
        }

        val finalSize = if (targetFile.length() > 0L) targetFile.length() else reportedSize
        ResolvedDocumentFile(
            localPath = targetFile.absolutePath,
            displayName = displayName,
            sizeBytes = finalSize,
            mimeType = mime,
            uriString = uri.toString(),
            isPersistable = isPersistable,
        )
    }

    suspend fun recordOpenedDocument(
        resolved: ResolvedDocumentFile,
        metadata: DocumentMetadata,
    ) {
        val permanentFallback = if (!resolved.isPersistable && resolved.sizeBytes <= 25 * 1024 * 1024) {
            withContext(Dispatchers.IO) {
                val dir = File(context.filesDir, "recent_cache")
                copyToFallbackCache(File(resolved.localPath), dir)?.absolutePath
            }
        } else {
            null
        }

        var evictedFallbackPaths: List<String> = emptyList()
        context.opisDataStore.edit { prefs ->
            val current = prefs[Keys.RECENTS]?.let {
                runCatching { json.decodeFromString<List<RecentDocument>>(it) }.getOrNull()
            }.orEmpty().toMutableList()

            val existing = current.find { it.uriString == resolved.uriString }
            current.removeAll { it.uriString == resolved.uriString }

            val entry = RecentDocument(
                uriString = resolved.uriString,
                displayName = resolved.displayName,
                formatName = metadata.format.name,
                categoryName = metadata.category.name,
                sizeBytes = resolved.sizeBytes,
                mimeType = resolved.mimeType,
                lastOpenedMillis = System.currentTimeMillis(),
                isPinned = existing?.isPinned ?: false,
                cachedFallbackPath = permanentFallback ?: existing?.cachedFallbackPath,
                lastPageOrRow = existing?.lastPageOrRow ?: 0,
                lastScrollOffset = existing?.lastScrollOffset ?: 0,
                lastSheetIndex = existing?.lastSheetIndex ?: 0,
            )
            current.add(0, entry)
            val trimResult = trimRecentDocuments(current)
            evictedFallbackPaths = trimResult.evicted.mapNotNull { it.cachedFallbackPath }
            prefs[Keys.RECENTS] = json.encodeToString(trimResult.kept)
        }

        if (evictedFallbackPaths.isNotEmpty()) {
            withContext(Dispatchers.IO) {
                val recentCacheDir = File(context.filesDir, "recent_cache")
                evictedFallbackPaths.forEach { path ->
                    val candidate = File(path)
                    if (isWithinDirectory(candidate, recentCacheDir)) {
                        runCatching { candidate.delete() }
                    }
                }
            }
        }
    }

    suspend fun getSavedPosition(uriString: String): SavedReadingPosition {
        val recents = recentDocumentsFlow.first()
        val match = recents.find { it.uriString == uriString } ?: return SavedReadingPosition()
        return SavedReadingPosition(
            pageOrRow = match.lastPageOrRow.coerceAtLeast(0),
            scrollOffset = match.lastScrollOffset.coerceAtLeast(0),
            sheetIndex = match.lastSheetIndex.coerceAtLeast(0),
        )
    }

    suspend fun saveReadingPosition(uriString: String, position: SavedReadingPosition) {
        context.opisDataStore.edit { prefs ->
            val current = prefs[Keys.RECENTS]?.let {
                runCatching { json.decodeFromString<List<RecentDocument>>(it) }.getOrNull()
            }.orEmpty()
            var changed = false
            val updated = current.map { doc ->
                if (doc.uriString == uriString) {
                    if (doc.lastPageOrRow != position.pageOrRow ||
                        doc.lastScrollOffset != position.scrollOffset ||
                        doc.lastSheetIndex != position.sheetIndex
                    ) {
                        changed = true
                        doc.copy(
                            lastPageOrRow = position.pageOrRow,
                            lastScrollOffset = position.scrollOffset,
                            lastSheetIndex = position.sheetIndex,
                        )
                    } else {
                        doc
                    }
                } else {
                    doc
                }
            }
            if (changed) {
                prefs[Keys.RECENTS] = json.encodeToString(updated)
            }
        }
    }

    suspend fun hasSeededDebugSamples(): Boolean {
        return context.opisDataStore.data.first()[Keys.DEBUG_SAMPLES_SEEDED] ?: false
    }

    suspend fun seedDebugDocuments(entries: List<RecentDocument>) {
        if (entries.isEmpty()) return
        var evictedFallbackPaths: List<String> = emptyList()
        context.opisDataStore.edit { prefs ->
            val current = prefs[Keys.RECENTS]?.let {
                runCatching { json.decodeFromString<List<RecentDocument>>(it) }.getOrNull()
            }.orEmpty().toMutableList()

            val existingUris = current.mapTo(mutableSetOf()) { it.uriString }
            for (entry in entries) {
                if (entry.uriString !in existingUris) {
                    current.add(entry)
                    existingUris += entry.uriString
                }
            }
            val trimResult = trimRecentDocuments(current)
            evictedFallbackPaths = trimResult.evicted.mapNotNull { it.cachedFallbackPath }
            prefs[Keys.RECENTS] = json.encodeToString(trimResult.kept)
            prefs[Keys.DEBUG_SAMPLES_SEEDED] = true
        }
        if (evictedFallbackPaths.isNotEmpty()) {
            withContext(Dispatchers.IO) {
                val recentCacheDir = File(context.filesDir, "recent_cache")
                evictedFallbackPaths.forEach { path ->
                    val candidate = File(path)
                    if (isWithinDirectory(candidate, recentCacheDir)) {
                        runCatching { candidate.delete() }
                    }
                }
            }
        }
    }

    suspend fun togglePin(uriString: String) {
        context.opisDataStore.edit { prefs ->
            val current = prefs[Keys.RECENTS]?.let {
                runCatching { json.decodeFromString<List<RecentDocument>>(it) }.getOrNull()
            }.orEmpty()
            val updated = current.map {
                if (it.uriString == uriString) it.copy(isPinned = !it.isPinned) else it
            }
            prefs[Keys.RECENTS] = json.encodeToString(updated)
        }
    }

    suspend fun removeRecent(uriString: String) {
        var pathToDelete: String? = null
        context.opisDataStore.edit { prefs ->
            val current = prefs[Keys.RECENTS]?.let {
                runCatching { json.decodeFromString<List<RecentDocument>>(it) }.getOrNull()
            }.orEmpty()
            val removed = current.find { it.uriString == uriString }
            pathToDelete = removed?.cachedFallbackPath
            val updated = current.filterNot { it.uriString == uriString }
            prefs[Keys.RECENTS] = json.encodeToString(updated)
        }
        pathToDelete?.let { path ->
            withContext(Dispatchers.IO) {
                val file = File(path)
                val recentCacheDir = File(context.filesDir, "recent_cache")
                if (isWithinDirectory(file, recentCacheDir)) {
                    runCatching { file.delete() }
                }
            }
        }
    }

    private suspend fun findRecentByUri(uriString: String): RecentDocument? {
        val raw = context.opisDataStore.data.first()[Keys.RECENTS] ?: return null
        return runCatching { json.decodeFromString<List<RecentDocument>>(raw) }
            .getOrNull()
            ?.find { it.uriString == uriString }
    }

    private fun queryDisplayName(uri: Uri): String? {
        return runCatching {
            context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
                ?.use { cursor ->
                    if (cursor.moveToFirst()) {
                        val idx = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                        if (idx >= 0) cursor.getString(idx) else null
                    } else null
                }
        }.getOrNull()
    }

    private fun queryFileSize(uri: Uri): Long {
        return runCatching {
            context.contentResolver.query(uri, arrayOf(OpenableColumns.SIZE), null, null, null)
                ?.use { cursor ->
                    if (cursor.moveToFirst()) {
                        val idx = cursor.getColumnIndex(OpenableColumns.SIZE)
                        if (idx >= 0) cursor.getLong(idx) else 0L
                    } else 0L
                }
        }.getOrNull() ?: 0L
    }

    private fun extensionForMime(mime: String): String? {
        return when (mime.substringBefore(';').trim().lowercase()) {
            "application/pdf" -> "pdf"
            "application/msword" -> "doc"
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document" -> "docx"
            "application/vnd.oasis.opendocument.text" -> "odt"
            "application/rtf", "text/rtf" -> "rtf"
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" -> "xlsx"
            "application/vnd.ms-excel" -> "xls"
            "application/vnd.oasis.opendocument.spreadsheet" -> "ods"
            "text/csv", "text/comma-separated-values", "application/csv" -> "csv"
            "text/tab-separated-values", "text/tsv" -> "tsv"
            "application/vnd.openxmlformats-officedocument.presentationml.presentation" -> "pptx"
            "application/vnd.oasis.opendocument.presentation" -> "odp"
            "text/markdown", "text/x-markdown" -> "md"
            "application/json", "text/json" -> "json"
            "application/xml", "text/xml" -> "xml"
            "text/plain" -> "txt"
            else -> MimeTypeMap.getSingleton().getExtensionFromMimeType(mime)
        }
    }

    private fun sha256Short(input: String): String {
        val digest = MessageDigest.getInstance("SHA-256").digest(input.toByteArray())
        return digest.take(6).joinToString("") { "%02x".format(it) }
    }
}

internal data class RecentTrimResult(
    val kept: List<RecentDocument>,
    val evicted: List<RecentDocument>,
)

internal fun copyToFallbackCache(src: File, cacheDir: File): File? {
    if (!src.isFile || !src.canRead()) return null
    return runCatching {
        val canonicalCacheDir = cacheDir.apply { mkdirs() }.canonicalFile
        val canonicalSrc = src.canonicalFile
        val dest = File(canonicalCacheDir, canonicalSrc.name).canonicalFile
        if (!isWithinDirectory(dest, canonicalCacheDir)) return@runCatching null
        if (canonicalSrc == dest) {
            return@runCatching dest
        }
        val tempFile = File(canonicalCacheDir, "${dest.name}.${System.nanoTime()}.tmp")
        var committed = false
        try {
            canonicalSrc.inputStream().use { input ->
                FileOutputStream(tempFile).use { output ->
                    input.copyTo(output, bufferSize = 64 * 1024)
                }
            }
            if (!tempFile.renameTo(dest)) {
                if (dest.exists()) {
                    dest.delete()
                }
                if (!tempFile.renameTo(dest)) {
                    throw IOException("Unable to finalize fallback cache file ${dest.name}")
                }
            }
            committed = true
            dest
        } finally {
            if (!committed) {
                runCatching { tempFile.delete() }
            }
        }
    }.getOrNull()
}

internal fun isWithinDirectory(candidate: File, directory: File): Boolean {
    return runCatching {
        candidate.canonicalFile.toPath().startsWith(directory.canonicalFile.toPath())
    }.getOrDefault(false)
}

internal fun isFileUriAccessAllowed(
    file: File,
    privateDirs: List<File>,
    debugSamplesDir: File?,
    isDebugBuild: Boolean,
): Boolean {
    if (isDebugBuild && debugSamplesDir != null && isWithinDirectory(file, debugSamplesDir)) {
        return true
    }
    return privateDirs.none { dir -> isWithinDirectory(file, dir) }
}

internal fun sanitizeAndTruncateFilename(displayName: String, maxStemLength: Int = 100): String {
    val trimmed = displayName.trim()
    if (trimmed.isEmpty() || trimmed == "." || trimmed == "..") {
        return "document"
    }
    val sanitized = trimmed.replace(Regex("[^a-zA-Z0-9._-]"), "_")
    if (sanitized.isBlank() || sanitized == "." || sanitized == "..") {
        return "document"
    }
    val lastDot = sanitized.lastIndexOf('.')
    return if (lastDot > 0 && lastDot < sanitized.length - 1) {
        val ext = sanitized.substring(lastDot)
        val stem = sanitized.substring(0, lastDot).take(maxStemLength).let {
            if (it.isEmpty() || it == "." || it == "..") "document" else it
        }
        "$stem$ext"
    } else {
        sanitized.take(maxStemLength).let {
            if (it.isEmpty() || it == "." || it == "..") "document" else it
        }
    }
}

internal fun trimRecentDocuments(
    entries: List<RecentDocument>,
    maxTotal: Int = 40,
): RecentTrimResult {
    val (pinned, unpinned) = entries.partition { it.isPinned }
    val unpinnedSorted = unpinned.sortedByDescending { it.lastOpenedMillis }
    val unpinnedQuota = (maxTotal - pinned.size).coerceAtLeast(0)
    val keptUnpinned = unpinnedSorted.take(unpinnedQuota)
    val evicted = unpinnedSorted.drop(unpinnedQuota)
    val kept = pinned.sortedByDescending { it.lastOpenedMillis } + keptUnpinned
    return RecentTrimResult(kept = kept, evicted = evicted)
}

fun DocumentFormat.shortBadge(): String = when (this) {
    DocumentFormat.PDF -> "PDF"
    DocumentFormat.DOC -> "DOC"
    DocumentFormat.DOCX -> "DOCX"
    DocumentFormat.ODT -> "ODT"
    DocumentFormat.RTF -> "RTF"
    DocumentFormat.XLSX -> "XLSX"
    DocumentFormat.XLS -> "XLS"
    DocumentFormat.ODS -> "ODS"
    DocumentFormat.CSV -> "CSV"
    DocumentFormat.TSV -> "TSV"
    DocumentFormat.PPTX -> "PPTX"
    DocumentFormat.ODP -> "ODP"
    DocumentFormat.TXT -> "TXT"
    DocumentFormat.MD -> "MD"
    DocumentFormat.JSON -> "JSON"
    DocumentFormat.XML -> "XML"
    DocumentFormat.LOG -> "LOG"
    DocumentFormat.UNKNOWN -> "FILE"
}
