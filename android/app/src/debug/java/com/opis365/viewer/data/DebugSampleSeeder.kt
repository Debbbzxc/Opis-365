package com.opis365.viewer.data

import android.content.Context
import android.content.pm.ApplicationInfo
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Typeface
import android.graphics.pdf.PdfDocument
import android.net.Uri
import kotlinx.coroutines.runBlocking
import uniffi.opis_core.DocumentCategory
import uniffi.opis_core.DocumentFormat
import java.io.File
import java.io.FileOutputStream
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream

object DebugSampleSeeder {

    @JvmStatic
    fun seedIfNeededBlocking(context: Context, repository: DocumentRepository) {
        val isDebug = (context.applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE) != 0
        if (!isDebug) return

        runBlocking {
            val dir = File(context.filesDir, "debug_samples")
            if (repository.hasSeededDebugSamples() && dir.exists() && (dir.listFiles()?.size ?: 0) >= 16) {
                return@runBlocking
            }
            dir.mkdirs()

            val now = System.currentTimeMillis()
            val entries = mutableListOf<RecentDocument>()
            var offsetMinutes = 0L

            fun register(
                file: File,
                format: DocumentFormat,
                category: DocumentCategory,
                mimeType: String,
                pinned: Boolean = false,
            ) {
                if (!file.exists()) return
                entries += RecentDocument(
                    uriString = Uri.fromFile(file).toString(),
                    displayName = file.name,
                    formatName = format.name,
                    categoryName = category.name,
                    sizeBytes = file.length(),
                    mimeType = mimeType,
                    lastOpenedMillis = now - (offsetMinutes * 60_000L),
                    isPinned = pinned,
                    cachedFallbackPath = file.absolutePath,
                )
                offsetMinutes += 7
            }

            // 1. PDF (3-page rendered document)
            val pdfFile = File(dir, "Sample_Report.pdf")
            writeSamplePdf(pdfFile)
            register(pdfFile, DocumentFormat.PDF, DocumentCategory.PDF, "application/pdf", pinned = true)

            // 2. DOCX (Print-layout Word document with styles, headers, footers, page break, table)
            val docxFile = File(dir, "Sample_Brief.docx")
            writeSampleDocx(docxFile)
            register(
                docxFile,
                DocumentFormat.DOCX,
                DocumentCategory.WORD,
                "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
                pinned = true,
            )

            // 3. ODT
            val odtFile = File(dir, "Sample_Notes.odt")
            writeSampleOdt(odtFile)
            register(odtFile, DocumentFormat.ODT, DocumentCategory.WORD, "application/vnd.oasis.opendocument.text")

            // 4. RTF
            val rtfFile = File(dir, "Sample_Memo.rtf")
            writeSampleRtf(rtfFile)
            register(rtfFile, DocumentFormat.RTF, DocumentCategory.WORD, "application/rtf")

            // 5. XLSX (Multi-sheet workbook)
            val xlsxFile = File(dir, "Sample_Budget.xlsx")
            writeSampleXlsx(xlsxFile)
            register(
                xlsxFile,
                DocumentFormat.XLSX,
                DocumentCategory.SPREADSHEET,
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            )

            // 6. XLS (Legacy BIFF8 workbook from debug assets)
            val xlsFile = File(dir, "Sample_Legacy.xls")
            runCatching {
                context.assets.open("samples/sample_legacy.xls").use { input ->
                    FileOutputStream(xlsFile).use { output -> input.copyTo(output) }
                }
            }
            register(xlsFile, DocumentFormat.XLS, DocumentCategory.SPREADSHEET, "application/vnd.ms-excel")

            // 7. ODS
            val odsFile = File(dir, "Sample_Ledger.ods")
            writeSampleOds(odsFile)
            register(odsFile, DocumentFormat.ODS, DocumentCategory.SPREADSHEET, "application/vnd.oasis.opendocument.spreadsheet")

            // 8. CSV
            val csvFile = File(dir, "Sample_Sales.csv")
            writeSampleCsv(csvFile)
            register(csvFile, DocumentFormat.CSV, DocumentCategory.SPREADSHEET, "text/csv")

            // 9. TSV
            val tsvFile = File(dir, "Sample_Metrics.tsv")
            writeSampleTsv(tsvFile)
            register(tsvFile, DocumentFormat.TSV, DocumentCategory.SPREADSHEET, "text/tab-separated-values")

            // 10. PPTX
            val pptxFile = File(dir, "Sample_Roadmap.pptx")
            writeSamplePptx(pptxFile)
            register(
                pptxFile,
                DocumentFormat.PPTX,
                DocumentCategory.PRESENTATION,
                "application/vnd.openxmlformats-officedocument.presentationml.presentation",
            )

            // 11. ODP
            val odpFile = File(dir, "Sample_Deck.odp")
            writeSampleOdp(odpFile)
            register(odpFile, DocumentFormat.ODP, DocumentCategory.PRESENTATION, "application/vnd.oasis.opendocument.presentation")

            // 12. TXT
            val txtFile = File(dir, "Sample_Readme.txt")
            writeSampleTxt(txtFile)
            register(txtFile, DocumentFormat.TXT, DocumentCategory.TEXT, "text/plain")

            // 13. MD
            val mdFile = File(dir, "Sample_Guide.md")
            writeSampleMd(mdFile)
            register(mdFile, DocumentFormat.MD, DocumentCategory.TEXT, "text/markdown")

            // 14. JSON
            val jsonFile = File(dir, "Sample_Config.json")
            writeSampleJson(jsonFile)
            register(jsonFile, DocumentFormat.JSON, DocumentCategory.TEXT, "application/json")

            // 15. XML
            val xmlFile = File(dir, "Sample_Manifest.xml")
            writeSampleXml(xmlFile)
            register(xmlFile, DocumentFormat.XML, DocumentCategory.TEXT, "application/xml")

            // 16. LOG
            val logFile = File(dir, "Sample_Server.log")
            writeSampleLog(logFile)
            register(logFile, DocumentFormat.LOG, DocumentCategory.TEXT, "text/plain")

            repository.seedDebugDocuments(entries)
        }
    }

    private fun writeZip(target: File, entries: List<Pair<String, String>>) {
        ZipOutputStream(FileOutputStream(target)).use { zos ->
            for ((name, body) in entries) {
                zos.putNextEntry(ZipEntry(name))
                zos.write(body.toByteArray(Charsets.UTF_8))
                zos.closeEntry()
            }
        }
    }

    private fun writeSamplePdf(target: File) {
        val doc = PdfDocument()
        val titlePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.rgb(24, 34, 56)
            textSize = 24f
            typeface = Typeface.create(Typeface.SERIF, Typeface.BOLD)
        }
        val subtitlePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.rgb(75, 85, 99)
            textSize = 13f
            typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.NORMAL)
        }
        val bodyPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.rgb(31, 41, 55)
            textSize = 13f
            typeface = Typeface.create(Typeface.SERIF, Typeface.NORMAL)
        }
        val accentPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.rgb(226, 232, 240)
        }
        val barPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.rgb(30, 64, 175)
        }

        for (pageNum in 1..3) {
            val info = PdfDocument.PageInfo.Builder(612, 792, pageNum).create()
            val page = doc.startPage(info)
            val c = page.canvas
            c.drawColor(Color.WHITE)

            c.drawRect(54f, 54f, 558f, 58f, barPaint)
            c.drawText("Opis 365 — Field Architecture Report", 54f, 92f, titlePaint)
            c.drawText("Page $pageNum of 3  ·  Debug Sample PDF", 54f, 114f, subtitlePaint)

            c.drawRect(54f, 134f, 558f, 204f, accentPaint)
            c.drawText("Pinch-to-zoom or double-tap any region to inspect crisp high-DPI text.", 72f, 166f, bodyPaint)
            c.drawText("Single-tap toggles immersive reading mode; swipe or scroll naturally.", 72f, 186f, bodyPaint)

            var y = 244f
            val lines = listOf(
                "1. Offline-first document rendering across PDF, Word, Excel, PowerPoint, and logs.",
                "2. Native Rust parsing ensures fast startup and consistent metadata inspection.",
                "3. High-DPI PDF tile re-rendering keeps small annotations and diagrams sharp.",
                "4. Reading positions are automatically remembered when you return to a document.",
                "5. Page $pageNum continues the technical overview with sample layout blocks below.",
            )
            for (line in lines) {
                c.drawText(line, 54f, y, bodyPaint)
                y += 28f
            }

            c.drawText("Section $pageNum Metrics", 54f, y + 24f, titlePaint.apply { textSize = 16f })
            titlePaint.textSize = 24f
            for (b in 0..3) {
                val top = y + 44f + b * 42f
                c.drawRect(54f, top, 54f + (140f + ((b + pageNum) * 75f) % 340f), top + 24f, barPaint)
            }
            doc.finishPage(page)
        }
        FileOutputStream(target).use { doc.writeTo(it) }
        doc.close()
    }

    private fun writeSampleDocx(target: File) {
        val core = """<?xml version="1.0" encoding="UTF-8"?>
<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/">
  <dc:title>Quarterly Architecture Brief</dc:title>
  <dc:creator>Opis 365 Editorial Team</dc:creator>
</cp:coreProperties>"""

        val rels = """<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rIdH1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml"/>
  <Relationship Id="rIdF1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footer1.xml"/>
  <Relationship Id="rIdL1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.org" TargetMode="External"/>
</Relationships>"""

        val styles = """<?xml version="1.0" encoding="UTF-8"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:docDefaults>
    <w:rPrDefault><w:rPr><w:rFonts w:ascii="Georgia"/><w:sz w:val="22"/></w:rPr></w:rPrDefault>
  </w:docDefaults>
  <w:style w:type="paragraph" w:styleId="Title">
    <w:name w:val="Title"/>
    <w:pPr><w:jc w:val="center"/><w:spacing w:after="160"/></w:pPr>
    <w:rPr><w:b/><w:sz w:val="44"/><w:color w:val="1E3A8A"/></w:rPr>
  </w:style>
  <w:style w:type="paragraph" w:styleId="Heading1">
    <w:name w:val="heading 1"/>
    <w:pPr><w:spacing w:before="200" w:after="100"/><w:pBdr><w:bottom w:val="single" w:sz="6" w:color="CBD5E1"/></w:pBdr></w:pPr>
    <w:rPr><w:b/><w:sz w:val="30"/><w:color w:val="0F172A"/></w:rPr>
  </w:style>
</w:styles>"""

        val header = """<?xml version="1.0" encoding="UTF-8"?>
<w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:p><w:pPr><w:jc w:val="right"/></w:pPr><w:r><w:rPr><w:i/><w:color w:val="64748B"/></w:rPr><w:t>Opis 365 · Print Layout Sample</w:t></w:r></w:p>
</w:hdr>"""

        val footer = """<?xml version="1.0" encoding="UTF-8"?>
<w:ftr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:p><w:pPr><w:jc w:val="left"/></w:pPr><w:r><w:rPr><w:color w:val="64748B"/></w:rPr><w:t>Internal Architecture Brief</w:t></w:r></w:p>
</w:ftr>"""

        val doc = """<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <w:body>
    <w:p><w:pPr><w:pStyle w:val="Title"/></w:pPr><w:r><w:t>Quarterly Architecture Brief</w:t></w:r></w:p>
    <w:p><w:pPr><w:jc w:val="center"/><w:spacing w:after="240"/></w:pPr><w:r><w:rPr><w:i/><w:color w:val="475569"/></w:rPr><w:t>Prepared for Print-Layout Verification on Mobile</w:t></w:r></w:p>
    <w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>1. Executive Summary</w:t></w:r></w:p>
    <w:p>
      <w:pPr><w:jc w:val="both"/><w:ind w:firstLine="360"/></w:pPr>
      <w:r><w:t>This document renders on paginated white paper sheets preserving margins, justification, typography, colors, and table layouts. </w:t></w:r>
      <w:r><w:rPr><w:b/><w:color w:val="B91C1C"/></w:rPr><w:t>Highlighted notices</w:t></w:r>
      <w:r><w:t> and </w:t></w:r>
      <w:hyperlink r:id="rIdL1"><w:r><w:t>reference links</w:t></w:r></w:hyperlink>
      <w:r><w:t> remain interactive.</w:t></w:r>
    </w:p>
    <w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>2. Supported Capabilities</w:t></w:r></w:p>
    <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/></w:numPr></w:pPr><w:r><w:t>Exact US Letter / A4 page dimensions and margin insets</w:t></w:r></w:p>
    <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/></w:numPr></w:pPr><w:r><w:t>Shaded tables with cell borders and header styling</w:t></w:r></w:p>
    <w:tbl>
      <w:tr>
        <w:tc><w:tcPr><w:shd w:fill="E2E8F0"/></w:tcPr><w:p><w:r><w:rPr><w:b/></w:rPr><w:t>Component</w:t></w:r></w:p></w:tc>
        <w:tc><w:tcPr><w:shd w:fill="E2E8F0"/></w:tcPr><w:p><w:r><w:rPr><w:b/></w:rPr><w:t>Engine</w:t></w:r></w:p></w:tc>
        <w:tc><w:tcPr><w:shd w:fill="E2E8F0"/></w:tcPr><w:p><w:r><w:rPr><w:b/></w:rPr><w:t>Status</w:t></w:r></w:p></w:tc>
      </w:tr>
      <w:tr>
        <w:tc><w:p><w:r><w:t>Print Layout</w:t></w:r></w:p></w:tc>
        <w:tc><w:p><w:r><w:t>Rust + WebView</w:t></w:r></w:p></w:tc>
        <w:tc><w:p><w:r><w:rPr><w:color w:val="15803D"/><w:b/></w:rPr><w:t>Active</w:t></w:r></w:p></w:tc>
      </w:tr>
      <w:tr>
        <w:tc><w:p><w:r><w:t>Spreadsheets</w:t></w:r></w:p></w:tc>
        <w:tc><w:p><w:r><w:t>Calamine + CSV</w:t></w:r></w:p></w:tc>
        <w:tc><w:p><w:r><w:rPr><w:color w:val="15803D"/><w:b/></w:rPr><w:t>Active</w:t></w:r></w:p></w:tc>
      </w:tr>
    </w:tbl>
    <w:p><w:r><w:br w:type="page"/></w:r></w:p>
    <w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>3. Page Two Continuation</w:t></w:r></w:p>
    <w:p><w:r><w:t>Explicit page breaks start a fresh white sheet cleanly. Pinch to zoom in up to 5x or tap the zoom pill to reset.</w:t></w:r></w:p>
    <w:sectPr>
      <w:headerReference w:type="default" r:id="rIdH1"/>
      <w:footerReference w:type="default" r:id="rIdF1"/>
      <w:pgSz w:w="12240" w:h="15840"/>
      <w:pgMar w:top="1440" w:right="1080" w:bottom="1440" w:left="1080"/>
    </w:sectPr>
  </w:body>
</w:document>"""

        writeZip(
            target,
            listOf(
                "[Content_Types].xml" to """<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/></Types>""",
                "_rels/.rels" to """<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>""",
                "docProps/core.xml" to core,
                "word/_rels/document.xml.rels" to rels,
                "word/styles.xml" to styles,
                "word/header1.xml" to header,
                "word/footer1.xml" to footer,
                "word/document.xml" to doc,
            ),
        )
    }

    private fun writeSampleOdt(target: File) {
        val content = """<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0">
  <office:body><office:text>
    <text:h text:outline-level="1">OpenDocument Text Sample</text:h>
    <text:p>Opis 365 renders ODT files onto white print-layout pages with outline navigation.</text:p>
    <text:h text:outline-level="2">Key Highlights</text:h>
    <text:list><text:list-item><text:p>Preserves headings, lists, and tables offline.</text:p></text:list-item><text:list-item><text:p>Supports pinch-to-zoom and text search.</text:p></text:list-item></text:list>
    <table:table>
      <table:table-row><table:table-cell><text:p>Format</text:p></table:table-cell><table:table-cell><text:p>Standard</text:p></table:table-cell></table:table-row>
      <table:table-row><table:table-cell><text:p>ODT</text:p></table:table-cell><table:table-cell><text:p>OASIS OpenDocument 1.2</text:p></table:table-cell></table:table-row>
    </table:table>
  </office:text></office:body>
</office:document-content>"""
        writeZip(
            target,
            listOf(
                "mimetype" to "application/vnd.oasis.opendocument.text",
                "META-INF/manifest.xml" to """<?xml version="1.0" encoding="UTF-8"?><manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0"><manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.text"/><manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/></manifest:manifest>""",
                "content.xml" to content,
            ),
        )
    }

    private fun writeSampleRtf(target: File) {
        val rtf = """{\rtf1\ansi{\fonttbl{\f0 Georgia;}}\pard \b Rich Text Format (RTF) Sample\b0\par\par This memo demonstrates \b bold\b0, \i italic\i0, and \ul underlined\ulnone  formatting rendered on a clean white print-layout page.\par\par Everything is decoded locally in Rust with Windows-1252 and Unicode escape support (caf\'e9 \u8212? offline).\par}"""
        target.writeText(rtf, Charsets.UTF_8)
    }

    private fun writeSampleXlsx(target: File) {
        val s1Rows = StringBuilder()
        s1Rows.append("""<row r="1"><c r="A1" t="inlineStr"><is><t>Department</t></is></c><c r="B1" t="inlineStr"><is><t>Line Item</t></is></c><c r="C1" t="inlineStr"><is><t>Allocated (USD)</t></is></c><c r="D1" t="inlineStr"><is><t>Spent (USD)</t></is></c><c r="E1" t="inlineStr"><is><t>Owner</t></is></c></row>""")
        val depts = listOf("Engineering", "Design", "Operations", "Research", "Security")
        val owners = listOf("Elena Vance", "Marcus Chen", "Priya Nair", "Lucas Meyer", "Hannah Kim")
        for (i in 2..30) {
            val d = depts[i % depts.size]
            val o = owners[i % owners.size]
            val alloc = 12000 + i * 450
            val spent = 8500 + i * 310
            s1Rows.append("""<row r="$i"><c r="A$i" t="inlineStr"><is><t>$d</t></is></c><c r="B$i" t="inlineStr"><is><t>Infrastructure Initiative #$i</t></is></c><c r="C$i"><v>$alloc</v></c><c r="D$i"><v>$spent</v></c><c r="E$i" t="inlineStr"><is><t>$o</t></is></c></row>""")
        }

        writeZip(
            target,
            listOf(
                "[Content_Types].xml" to """<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/><Override PartName="/xl/worksheets/sheet2.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>""",
                "_rels/.rels" to """<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>""",
                "xl/workbook.xml" to """<?xml version="1.0" encoding="UTF-8"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Q1 Budget" sheetId="1" r:id="rId1"/><sheet name="Summary" sheetId="2" r:id="rId2"/></sheets></workbook>""",
                "xl/_rels/workbook.xml.rels" to """<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet2.xml"/></Relationships>""",
                "xl/worksheets/sheet1.xml" to """<?xml version="1.0" encoding="UTF-8"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>$s1Rows</sheetData></worksheet>""",
                "xl/worksheets/sheet2.xml" to """<?xml version="1.0" encoding="UTF-8"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>Quarter</t></is></c><c r="B1" t="inlineStr"><is><t>Total Planned</t></is></c><c r="C1" t="inlineStr"><is><t>Variance</t></is></c></row><row r="2"><c r="A2" t="inlineStr"><is><t>Q1 2026</t></is></c><c r="B2"><v>540000</v></c><c r="C2"><v>14250</v></c></row></sheetData></worksheet>""",
            ),
        )
    }

    private fun writeSampleOds(target: File) {
        val content = """<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0">
  <office:body><office:spreadsheet>
    <table:table table:name="Ledger">
      <table:table-row><table:table-cell office:value-type="string"><text:p>Month</text:p></table:table-cell><table:table-cell office:value-type="string"><text:p>Revenue</text:p></table:table-cell><table:table-cell office:value-type="string"><text:p>Expenses</text:p></table:table-cell></table:table-row>
      <table:table-row><table:table-cell office:value-type="string"><text:p>January</text:p></table:table-cell><table:table-cell office:value-type="float" office:value="48200"><text:p>48200</text:p></table:table-cell><table:table-cell office:value-type="float" office:value="31400"><text:p>31400</text:p></table:table-cell></table:table-row>
      <table:table-row><table:table-cell office:value-type="string"><text:p>February</text:p></table:table-cell><table:table-cell office:value-type="float" office:value="52900"><text:p>52900</text:p></table:table-cell><table:table-cell office:value-type="float" office:value="33100"><text:p>33100</text:p></table:table-cell></table:table-row>
      <table:table-row><table:table-cell office:value-type="string"><text:p>March</text:p></table:table-cell><table:table-cell office:value-type="float" office:value="61500"><text:p>61500</text:p></table:table-cell><table:table-cell office:value-type="float" office:value="35900"><text:p>35900</text:p></table:table-cell></table:table-row>
    </table:table>
  </office:spreadsheet></office:body>
</office:document-content>"""
        writeZip(
            target,
            listOf(
                "mimetype" to "application/vnd.oasis.opendocument.spreadsheet",
                "META-INF/manifest.xml" to """<?xml version="1.0" encoding="UTF-8"?><manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0"><manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.spreadsheet"/><manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/></manifest:manifest>""",
                "content.xml" to content,
            ),
        )
    }

    private fun writeSampleCsv(target: File) {
        val sb = StringBuilder("Order ID,Region,Product Name,Units,Revenue\n")
        val regions = listOf("North America", "Europe", "Asia-Pacific", "Latin America")
        val products = listOf("Archival Notebook", "Drafting Pen Set", "Leather Folio Case", "Studio Desk Lamp")
        for (i in 1..60) {
            val reg = regions[i % regions.size]
            val prod = products[i % products.size]
            val units = 5 + (i * 3) % 45
            val rev = units * 24.5
            sb.append("ORD-${1000 + i},$reg,$prod,$units,$rev\n")
        }
        target.writeText(sb.toString(), Charsets.UTF_8)
    }

    private fun writeSampleTsv(target: File) {
        val sb = StringBuilder("Metric\tService\tP50 (ms)\tP95 (ms)\tStatus\n")
        val services = listOf("pdf-inspector", "word-parser", "sheet-streamer", "text-indexer")
        for (i in 1..30) {
            val svc = services[i % services.size]
            sb.append("bench_run_$i\t$svc\t${4 + i % 7}\t${12 + i % 15}\tOK\n")
        }
        target.writeText(sb.toString(), Charsets.UTF_8)
    }

    private fun writeSamplePptx(target: File) {
        val slide1 = """<?xml version="1.0" encoding="UTF-8"?>
<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree>
    <p:sp><p:nvSpPr><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>Opis 365 Product Roadmap</a:t></a:r></a:p></p:txBody></p:sp>
    <p:sp><p:nvSpPr><p:nvPr/></p:nvSpPr><p:txBody><a:p><a:r><a:t>Fast, offline-first mobile document reading powered by Rust.</a:t></a:r></a:p></p:txBody></p:sp>
  </p:spTree></p:cSld>
</p:sld>"""
        val slide2 = """<?xml version="1.0" encoding="UTF-8"?>
<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree>
    <p:sp><p:nvSpPr><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>Architecture Highlights</a:t></a:r></a:p></p:txBody></p:sp>
    <p:sp><p:nvSpPr><p:nvPr/></p:nvSpPr><p:txBody>
      <a:p><a:r><a:t>• Streaming spreadsheets &amp; multi-megabyte log files</a:t></a:r></a:p>
      <a:p><a:r><a:t>• Paginated Print Layout for Word, ODT, and RTF</a:t></a:r></a:p>
    </a:txBody></p:sp>
  </p:spTree></p:cSld>
</p:sld>"""
        val slide3 = """<?xml version="1.0" encoding="UTF-8"?>
<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree>
    <p:sp><p:nvSpPr><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>Thank You</a:t></a:r></a:p></p:txBody></p:sp>
    <p:sp><p:nvSpPr><p:nvPr/></p:nvSpPr><p:txBody><a:p><a:r><a:t>Pinch to zoom any slide or open Speaker Notes below.</a:t></a:r></a:p></p:txBody></p:sp>
  </p:spTree></p:cSld>
</p:sld>"""
        val rels1 = """<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide" Target="../notesSlides/notesSlide1.xml"/></Relationships>"""
        val notes1 = """<?xml version="1.0" encoding="UTF-8"?><p:notes xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><p:cSld><p:spTree><p:sp><p:txBody><a:p><a:r><a:t>Welcome! Highlight offline zero-permission privacy and instant load times.</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:notes>"""

        writeZip(
            target,
            listOf(
                "ppt/presentation.xml" to "<p:presentation/>",
                "ppt/slides/slide1.xml" to slide1,
                "ppt/slides/_rels/slide1.xml.rels" to rels1,
                "ppt/notesSlides/notesSlide1.xml" to notes1,
                "ppt/slides/slide2.xml" to slide2,
                "ppt/slides/slide3.xml" to slide3,
            ),
        )
    }

    private fun writeSampleOdp(target: File) {
        val content = """<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:presentation="urn:oasis:names:tc:opendocument:xmlns:presentation:1.0">
  <office:body><office:presentation>
    <draw:page draw:name="page1">
      <draw:frame><draw:text-box><text:p>OpenDocument Presentation</text:p></draw:text-box></draw:frame>
      <draw:frame><draw:text-box><text:p>Slide 1: Clean horizontal paging and speaker notes.</text:p></draw:text-box></draw:frame>
      <presentation:notes><draw:frame><draw:text-box><text:p>Speaker note for ODP Slide 1.</text:p></draw:text-box></draw:frame></presentation:notes>
    </draw:page>
    <draw:page draw:name="page2">
      <draw:frame><draw:text-box><text:p>Next Steps</text:p></draw:text-box></draw:frame>
      <draw:frame><draw:text-box><text:p>Swipe left/right between slides or tap to toggle fullscreen.</text:p></draw:text-box></draw:frame>
    </draw:page>
  </office:presentation></office:body>
</office:document-content>"""
        writeZip(
            target,
            listOf(
                "mimetype" to "application/vnd.oasis.opendocument.presentation",
                "META-INF/manifest.xml" to """<?xml version="1.0" encoding="UTF-8"?><manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0"><manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.presentation"/><manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/></manifest:manifest>""",
                "content.xml" to content,
            ),
        )
    }

    private fun writeSampleTxt(target: File) {
        target.writeText(
            """
            OPIS 365 — RELEASE NOTES (DEBUG SAMPLE)
            ========================================

            Opis 365 is an offline-first document viewer for Android.

            Supported formats:
              - Documents: PDF, DOCX, ODT, RTF
              - Spreadsheets: XLSX, XLS, ODS, CSV, TSV
              - Presentations: PPTX, ODP
              - Text & Code: TXT, MD, JSON, XML, LOG

            Tips:
              * Pinch or double-tap to zoom in any viewer.
              * Tap once anywhere on a document to toggle immersive fullscreen.
              * Your reading position is saved automatically per file.
            """.trimIndent(),
            Charsets.UTF_8,
        )
    }

    private fun writeSampleMd(target: File) {
        target.writeText(
            """
            # Opis 365 Markdown Guide

            Welcome to the **Markdown** sample! Markdown stays in clean reflowable reading mode with full *pinch-to-zoom* support.

            ## Key Features

            - **Offline Engine**: Powered by `opis-core` in Rust
            - **Fast Search**: Jump between matches immediately
            - **Immersive Mode**: Single-tap to hide toolbars

            > "Read documents cleanly, offline — without clutter or network permissions."

            ```kotlin
            fun greet(name: String) {
                println("Hello from Opis 365, ${'$'}name!")
            }
            ```

            | Format | Viewer Mode | Zoom |
            | --- | --- | --- |
            | PDF | High-DPI Canvas | 1x–5x |
            | DOCX / ODT / RTF | Paginated Print Layout | Native WebView |
            | Markdown | Reflowable Prose | 1x–4x |
            """.trimIndent(),
            Charsets.UTF_8,
        )
    }

    private fun writeSampleJson(target: File) {
        target.writeText(
            """
            {
              "app": "Opis 365",
              "version": "1.0.0",
              "offlineOnly": true,
              "features": {
                "printLayout": ["docx", "odt", "rtf"],
                "spreadsheets": ["xlsx", "xls", "ods", "csv", "tsv"],
                "presentations": ["pptx", "odp"],
                "universalZoom": true,
                "rememberPosition": true
              },
              "themeDefaults": {
                "readingSurface": "system",
                "fontScale": 1.0
              }
            }
            """.trimIndent(),
            Charsets.UTF_8,
        )
    }

    private fun writeSampleXml(target: File) {
        target.writeText(
            """
            <?xml version="1.0" encoding="UTF-8"?>
            <!-- Opis 365 Sample XML Manifest -->
            <opis-manifest version="1.0">
              <engine name="opis-core" language="Rust" binding="UniFFI" />
              <capabilities>
                <viewer format="PDF" zoom="5.0" highDpi="true" />
                <viewer format="DOCX" mode="PrintLayout" alwaysWhitePaper="true" />
                <viewer format="XLSX" autoFitColumns="true" frozenHeader="true" />
              </capabilities>
            </opis-manifest>
            """.trimIndent(),
            Charsets.UTF_8,
        )
    }

    private fun writeSampleLog(target: File) {
        val sb = StringBuilder()
        val levels = listOf("INFO", "DEBUG", "WARN", "INFO", "INFO")
        val events = listOf(
            "Initialized RustDocumentEngine via UniFFI",
            "Loaded cached recent documents from DataStore",
            "Rendered PDF page tile at 2.5x DPI bucket",
            "Auto-fitted spreadsheet column widths for chunk 0..120",
            "Saved reading position checkpoint",
        )
        for (i in 1..120) {
            val lvl = levels[i % levels.size]
            val evt = events[i % events.size]
            val sec = (i % 60).toString().padStart(2, '0')
            val min = ((i / 60) + 10).toString().padStart(2, '0')
            sb.append("2026-12-08T17:$min:${sec}Z [$lvl] #${i.toString().padStart(3, '0')} $evt\n")
        }
        target.writeText(sb.toString(), Charsets.UTF_8)
    }
}
