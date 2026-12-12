package com.opis365.viewer.data

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File

class DocumentRepositoryHelpersTest {

    @get:Rule
    val tempFolder = TemporaryFolder()

    @Test
    fun isWithinDirectory_enforcesCanonicalSegmentBoundaries() {
        val root = tempFolder.newFolder("app_data")
        val filesDir = File(root, "files").apply { mkdirs() }
        val siblingLookalike = File(root, "files_evil").apply { mkdirs() }
        val insideFile = File(filesDir, "sub/doc.pdf")
        val lookalikeFile = File(siblingLookalike, "doc.pdf")
        val traversalFile = File(filesDir, "../files_evil/doc.pdf")

        assertTrue(isWithinDirectory(insideFile, filesDir))
        assertTrue(isWithinDirectory(filesDir, filesDir))
        assertFalse(isWithinDirectory(lookalikeFile, filesDir))
        assertFalse(isWithinDirectory(traversalFile, filesDir))
    }

    @Test
    fun isFileUriAccessAllowed_blocksPrivateDirsAndAllowsDebugSamplesOnlyInDebug() {
        val dataDir = tempFolder.newFolder("data")
        val filesDir = File(dataDir, "files").apply { mkdirs() }
        val cacheDir = File(dataDir, "cache").apply { mkdirs() }
        val debugSamplesDir = File(filesDir, "debug_samples").apply { mkdirs() }
        val externalDir = tempFolder.newFolder("external")
        val privateDirs = listOf(dataDir, filesDir, cacheDir)

        val secretDb = File(filesDir, "datastore/opis365_prefs.preferences_pb")
        val cachedDoc = File(cacheDir, "opened_docs/sample.pdf")
        val debugSample = File(debugSamplesDir, "Sample_Report.pdf")
        val traversalFromDebug = File(debugSamplesDir, "../secret.txt")
        val externalDoc = File(externalDir, "report.pdf")

        assertFalse(isFileUriAccessAllowed(secretDb, privateDirs, debugSamplesDir, isDebugBuild = false))
        assertFalse(isFileUriAccessAllowed(secretDb, privateDirs, debugSamplesDir, isDebugBuild = true))
        assertFalse(isFileUriAccessAllowed(cachedDoc, privateDirs, debugSamplesDir, isDebugBuild = true))
        assertFalse(isFileUriAccessAllowed(traversalFromDebug, privateDirs, debugSamplesDir, isDebugBuild = true))

        assertFalse(isFileUriAccessAllowed(debugSample, privateDirs, debugSamplesDir, isDebugBuild = false))
        assertTrue(isFileUriAccessAllowed(debugSample, privateDirs, debugSamplesDir, isDebugBuild = true))

        assertTrue(isFileUriAccessAllowed(externalDoc, privateDirs, debugSamplesDir, isDebugBuild = false))
        assertTrue(isFileUriAccessAllowed(externalDoc, privateDirs, debugSamplesDir, isDebugBuild = true))
    }

    @Test
    fun sanitizeAndTruncateFilename_preservesExtensionAndCapsStem() {
        assertEquals("hello_world__1_.pdf", sanitizeAndTruncateFilename("hello world (1).pdf"))
        assertEquals(".._.._etc_passwd", sanitizeAndTruncateFilename("../../etc/passwd"))
        assertEquals("document", sanitizeAndTruncateFilename(".."))
        assertEquals("document", sanitizeAndTruncateFilename("."))
        assertEquals("document", sanitizeAndTruncateFilename("   "))

        val longStem = "a".repeat(150)
        val truncatedWithExt = sanitizeAndTruncateFilename("$longStem.markdown")
        assertEquals("${"a".repeat(100)}.markdown", truncatedWithExt)

        val truncatedNoExt = sanitizeAndTruncateFilename("b".repeat(150))
        assertEquals("b".repeat(100), truncatedNoExt)
    }

    @Test
    fun trimRecentDocuments_neverEvictsPinnedAndDropsOldestUnpinned() {
        val entries = buildList {
            for (i in 1..5) {
                add(
                    RecentDocument(
                        uriString = "content://pinned/$i",
                        displayName = "Pinned $i.pdf",
                        formatName = "PDF",
                        categoryName = "PDF",
                        sizeBytes = 100L,
                        mimeType = "application/pdf",
                        lastOpenedMillis = i.toLong(),
                        isPinned = true,
                        cachedFallbackPath = "/recent_cache/pinned_$i.pdf",
                    ),
                )
            }
            for (i in 1..40) {
                add(
                    RecentDocument(
                        uriString = "content://unpinned/$i",
                        displayName = "Unpinned $i.pdf",
                        formatName = "PDF",
                        categoryName = "PDF",
                        sizeBytes = 100L,
                        mimeType = "application/pdf",
                        lastOpenedMillis = (100 + i).toLong(),
                        isPinned = false,
                        cachedFallbackPath = "/recent_cache/unpinned_$i.pdf",
                    ),
                )
            }
        }

        val result = trimRecentDocuments(entries, maxTotal = 40)
        assertEquals(40, result.kept.size)
        assertEquals(5, result.evicted.size)
        assertTrue(result.kept.count { it.isPinned } == 5)
        assertEquals(
            setOf(
                "content://unpinned/1",
                "content://unpinned/2",
                "content://unpinned/3",
                "content://unpinned/4",
                "content://unpinned/5",
            ),
            result.evicted.map { it.uriString }.toSet(),
        )
    }

    @Test
    fun trimRecentDocuments_keepsAllPinnedEvenOverLimit() {
        val entries = (1..42).map { i ->
            RecentDocument(
                uriString = "content://pinned/$i",
                displayName = "Pinned $i.pdf",
                formatName = "PDF",
                categoryName = "PDF",
                sizeBytes = 10L,
                mimeType = "application/pdf",
                lastOpenedMillis = i.toLong(),
                isPinned = true,
            )
        } + RecentDocument(
            uriString = "content://unpinned/latest",
            displayName = "Latest.pdf",
            formatName = "PDF",
            categoryName = "PDF",
            sizeBytes = 10L,
            mimeType = "application/pdf",
            lastOpenedMillis = 999L,
            isPinned = false,
        )

        val result = trimRecentDocuments(entries, maxTotal = 40)
        assertEquals(42, result.kept.size)
        assertTrue(result.kept.all { it.isPinned })
        assertEquals(listOf("content://unpinned/latest"), result.evicted.map { it.uriString })
    }

    @Test
    fun copyToFallbackCache_preservesExistingFileWhenAlreadyInRecentCache() {
        val recentCacheDir = tempFolder.newFolder("recent_cache")
        val existingFile = File(recentCacheDir, "abc123_report.pdf").apply {
            writeText("persisted-pdf-bytes")
        }

        val result = copyToFallbackCache(existingFile, recentCacheDir)
        assertEquals(existingFile.canonicalFile, result)
        assertTrue(existingFile.exists())
        assertEquals("persisted-pdf-bytes", existingFile.readText())
        assertTrue(recentCacheDir.listFiles()?.none { it.name.endsWith(".tmp") } == true)
    }

    @Test
    fun copyToFallbackCache_copiesFromExternalCacheAtomically() {
        val openedDir = tempFolder.newFolder("opened_docs")
        val recentCacheDir = tempFolder.newFolder("recent_cache")
        val sourceFile = File(openedDir, "abc123_memo.docx").apply {
            writeText("docx-content")
        }

        val result = copyToFallbackCache(sourceFile, recentCacheDir)
        val expectedDest = File(recentCacheDir, "abc123_memo.docx").canonicalFile
        assertEquals(expectedDest, result)
        assertTrue(expectedDest.exists())
        assertEquals("docx-content", expectedDest.readText())
        assertTrue(recentCacheDir.listFiles()?.none { it.name.endsWith(".tmp") } == true)
    }
}
