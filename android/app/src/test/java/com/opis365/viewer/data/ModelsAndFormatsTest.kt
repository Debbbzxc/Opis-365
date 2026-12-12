package com.opis365.viewer.data

import org.junit.Assert.assertEquals
import org.junit.Test
import uniffi.opis_core.DocumentCategory
import uniffi.opis_core.DocumentFormat

class ModelsAndFormatsTest {

    @Test
    fun recentDocument_resolvesValidEnumsAndFallsBackToUnknown() {
        val valid = RecentDocument(
            uriString = "content://doc/1",
            displayName = "sheet.xlsx",
            formatName = DocumentFormat.XLSX.name,
            categoryName = DocumentCategory.SPREADSHEET.name,
            sizeBytes = 1024L,
            mimeType = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            lastOpenedMillis = 1234L,
        )
        assertEquals(DocumentFormat.XLSX, valid.format)
        assertEquals(DocumentCategory.SPREADSHEET, valid.category)

        val invalid = valid.copy(formatName = "FUTURE_FORMAT", categoryName = "FUTURE_CAT")
        assertEquals(DocumentFormat.UNKNOWN, invalid.format)
        assertEquals(DocumentCategory.UNKNOWN, invalid.category)
    }

    @Test
    fun documentFormat_shortBadgeMapsAllFormats() {
        assertEquals("PDF", DocumentFormat.PDF.shortBadge())
        assertEquals("DOC", DocumentFormat.DOC.shortBadge())
        assertEquals("DOCX", DocumentFormat.DOCX.shortBadge())
        assertEquals("ODT", DocumentFormat.ODT.shortBadge())
        assertEquals("RTF", DocumentFormat.RTF.shortBadge())
        assertEquals("XLSX", DocumentFormat.XLSX.shortBadge())
        assertEquals("XLS", DocumentFormat.XLS.shortBadge())
        assertEquals("ODS", DocumentFormat.ODS.shortBadge())
        assertEquals("CSV", DocumentFormat.CSV.shortBadge())
        assertEquals("TSV", DocumentFormat.TSV.shortBadge())
        assertEquals("PPTX", DocumentFormat.PPTX.shortBadge())
        assertEquals("ODP", DocumentFormat.ODP.shortBadge())
        assertEquals("TXT", DocumentFormat.TXT.shortBadge())
        assertEquals("MD", DocumentFormat.MD.shortBadge())
        assertEquals("JSON", DocumentFormat.JSON.shortBadge())
        assertEquals("XML", DocumentFormat.XML.shortBadge())
        assertEquals("LOG", DocumentFormat.LOG.shortBadge())
        assertEquals("FILE", DocumentFormat.UNKNOWN.shortBadge())
    }
}
