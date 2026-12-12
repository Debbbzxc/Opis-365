package com.opis365.viewer.data

import android.content.Context
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import uniffi.opis_core.DocumentFormat
import uniffi.opis_core.DocumentMetadata
import uniffi.opis_core.PdfInfo
import uniffi.opis_core.PdfSearchHit
import uniffi.opis_core.PresentationDocument
import uniffi.opis_core.PrintDocument
import uniffi.opis_core.RowChunk
import uniffi.opis_core.SheetLayoutInfo
import uniffi.opis_core.SheetSearchHit
import uniffi.opis_core.SpreadsheetHandle
import uniffi.opis_core.StyledRowChunk
import uniffi.opis_core.TextHandle
import uniffi.opis_core.TextLineChunk
import uniffi.opis_core.TextSearchHit
import uniffi.opis_core.WordDocument
import uniffi.opis_core.detectFormat
import uniffi.opis_core.inspectMetadata
import uniffi.opis_core.inspectPdf
import uniffi.opis_core.openSpreadsheet
import uniffi.opis_core.openTextDocument
import uniffi.opis_core.parseMarkdownDocument
import uniffi.opis_core.parsePresentation
import uniffi.opis_core.parseWordDocument
import uniffi.opis_core.parseWordPrintDocument
import uniffi.opis_core.searchPdfText
import uniffi.opis_core.unlockPdfToPath
import java.io.File
import java.security.MessageDigest

class RustDocumentEngine(private val context: Context) {

    private fun imageCacheDirFor(path: String): String {
        val dir = File(context.cacheDir, "doc_media/${sha256Short(path)}")
        dir.mkdirs()
        return dir.absolutePath
    }

    private fun sha256Short(input: String): String {
        val digest = MessageDigest.getInstance("SHA-256").digest(input.toByteArray(Charsets.UTF_8))
        return digest.take(6).joinToString("") { "%02x".format(it) }
    }

    fun deleteUnlockedPdf(path: String) {
        val target = File(path)
        val unlockedDir = File(context.cacheDir, "unlocked_pdfs")
        if (isWithinDirectory(target, unlockedDir) &&
            runCatching { target.canonicalFile != unlockedDir.canonicalFile }.getOrDefault(false)
        ) {
            runCatching { target.delete() }
        }
    }

    suspend fun pruneCaches(maxAgeMillis: Long = 7L * 24 * 60 * 60 * 1000) = withContext(Dispatchers.IO) {
        val cutoff = System.currentTimeMillis() - maxAgeMillis

        val unlockedDir = File(context.cacheDir, "unlocked_pdfs")
        unlockedDir.listFiles()?.forEach { entry ->
            runCatching { entry.deleteRecursively() }
        }

        val openedDir = File(context.cacheDir, "opened_docs")
        openedDir.listFiles()?.forEach { entry ->
            if (entry.lastModified() < cutoff) {
                runCatching { entry.deleteRecursively() }
            }
        }

        val mediaDir = File(context.cacheDir, "doc_media")
        mediaDir.listFiles()?.forEach { entry ->
            if (entry.isDirectory) {
                entry.listFiles()?.forEach { child ->
                    if (child.lastModified() < cutoff) {
                        runCatching { child.deleteRecursively() }
                    }
                }
                if (entry.listFiles().isNullOrEmpty()) {
                    runCatching { entry.delete() }
                }
            } else if (entry.lastModified() < cutoff) {
                runCatching { entry.delete() }
            }
        }
    }

    suspend fun detect(path: String, mimeHint: String?): DocumentFormat = withContext(Dispatchers.IO) {
        detectFormat(path, mimeHint)
    }

    suspend fun inspectMeta(path: String, mimeHint: String?): DocumentMetadata = withContext(Dispatchers.IO) {
        inspectMetadata(path, mimeHint)
    }

    suspend fun loadPdfInfo(path: String): PdfInfo = withContext(Dispatchers.IO) {
        inspectPdf(path)
    }

    suspend fun unlockPdf(inputPath: String, password: String): Pair<String, PdfInfo> = withContext(Dispatchers.IO) {
        val dir = File(context.cacheDir, "unlocked_pdfs").apply { mkdirs() }
        val out = File(dir, "${System.currentTimeMillis()}_${File(inputPath).name}")
        val info = unlockPdfToPath(inputPath, password, out.absolutePath)
        out.absolutePath to info
    }

    suspend fun searchPdf(path: String, query: String, password: String? = null): List<PdfSearchHit> =
        withContext(Dispatchers.IO) {
            searchPdfText(path, query, 100u, password)
        }

    suspend fun loadWord(path: String): WordDocument = withContext(Dispatchers.IO) {
        parseWordDocument(path, imageCacheDirFor(path))
    }

    suspend fun loadWordPrint(path: String): PrintDocument = withContext(Dispatchers.IO) {
        parseWordPrintDocument(path, imageCacheDirFor(path))
    }

    suspend fun loadMarkdown(path: String): WordDocument = withContext(Dispatchers.IO) {
        parseMarkdownDocument(path)
    }

    suspend fun loadPresentation(path: String): PresentationDocument = withContext(Dispatchers.IO) {
        parsePresentation(path, imageCacheDirFor(path))
    }

    suspend fun openSheetHandle(path: String): SpreadsheetHandle = withContext(Dispatchers.IO) {
        openSpreadsheet(path)
    }

    suspend fun fetchSheetRows(
        handle: SpreadsheetHandle,
        sheetIndex: Int,
        startRow: Long,
        limit: Int,
    ): RowChunk = withContext(Dispatchers.IO) {
        handle.getRows(sheetIndex.toUInt(), startRow.toULong(), limit.toUInt())
    }

    suspend fun fetchSheetLayout(
        handle: SpreadsheetHandle,
        sheetIndex: Int,
    ): SheetLayoutInfo = withContext(Dispatchers.IO) {
        handle.getSheetLayout(sheetIndex.toUInt())
    }

    suspend fun fetchStyledSheetRows(
        handle: SpreadsheetHandle,
        sheetIndex: Int,
        startRow: Long,
        limit: Int,
    ): StyledRowChunk = withContext(Dispatchers.IO) {
        handle.getStyledRows(sheetIndex.toUInt(), startRow.toULong(), limit.toUInt())
    }

    suspend fun searchSheet(handle: SpreadsheetHandle, query: String): List<SheetSearchHit> =
        withContext(Dispatchers.IO) {
            handle.search(query, 150u)
        }

    suspend fun openTextHandle(path: String): TextHandle = withContext(Dispatchers.IO) {
        openTextDocument(path)
    }

    suspend fun fetchTextLines(
        handle: TextHandle,
        startLine: Long,
        limit: Int,
    ): TextLineChunk = withContext(Dispatchers.IO) {
        handle.getLines(startLine.toULong(), limit.toUInt())
    }

    suspend fun searchText(handle: TextHandle, query: String): List<TextSearchHit> =
        withContext(Dispatchers.IO) {
            handle.search(query, 150u)
        }
}
