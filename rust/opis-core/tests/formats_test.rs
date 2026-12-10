use std::fs::File;
use std::io::Write;
use std::path::PathBuf;

use opis_core::{
    detect_format, inspect_pdf, open_spreadsheet, open_text_document, parse_markdown_document,
    parse_presentation, parse_word_document, parse_word_print_document, search_pdf_text,
    unlock_pdf_to_path, CellAlign, DocBlock, DocumentFormat, OpisError, SyntaxKind,
};
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("opis_test_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_zip(path: &PathBuf, entries: &[(&str, &str)]) {
    let file = File::create(path).unwrap();
    let mut zip = ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, content) in entries {
        zip.start_file(*name, opts).unwrap();
        zip.write_all(content.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
}

#[test]
fn test_docx_parsing_and_outline() {
    let dir = temp_dir("docx");
    let docx_path = dir.join("sample.docx");
    let img_dir = dir.join("imgs");

    let core = r#"<?xml version="1.0" encoding="UTF-8"?>
<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/">
  <dc:title>Quarterly Architecture Brief</dc:title>
  <dc:creator>Elena Vance</dc:creator>
</cp:coreProperties>"#;

    let rels = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.org" TargetMode="External"/>
</Relationships>"#;

    let doc = r#"<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <w:body>
    <w:p>
      <w:pPr><w:pStyle w:val="Heading1"/></w:pPr>
      <w:r><w:t>Executive Summary</w:t></w:r>
    </w:p>
    <w:p>
      <w:r><w:rPr><w:b/></w:rPr><w:t>Opis 365</w:t></w:r>
      <w:r><w:t> parses documents natively in Rust. Visit </w:t></w:r>
      <w:hyperlink r:id="rId1"><w:r><w:t>Example</w:t></w:r></w:hyperlink>
    </w:p>
    <w:tbl>
      <w:tr><w:tc><w:p><w:r><w:t>Format</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Engine</w:t></w:r></w:p></w:tc></w:tr>
      <w:tr><w:tc><w:p><w:r><w:t>DOCX</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Rust</w:t></w:r></w:p></w:tc></w:tr>
    </w:tbl>
  </w:body>
</w:document>"#;

    write_zip(
        &docx_path,
        &[
            ("docProps/core.xml", core),
            ("word/_rels/document.xml.rels", rels),
            ("word/document.xml", doc),
        ],
    );

    assert_eq!(
        detect_format(docx_path.to_string_lossy().into(), None),
        DocumentFormat::Docx
    );
    let parsed = parse_word_document(
        docx_path.to_string_lossy().into(),
        img_dir.to_string_lossy().into(),
    )
    .unwrap();
    assert_eq!(
        parsed.metadata.title.as_deref(),
        Some("Quarterly Architecture Brief")
    );
    assert_eq!(parsed.metadata.author.as_deref(), Some("Elena Vance"));
    assert_eq!(parsed.outline.len(), 1);
    assert_eq!(parsed.outline[0].title, "Executive Summary");
    assert!(matches!(parsed.blocks[0], DocBlock::Heading { level: 1, .. }));
    assert!(matches!(parsed.blocks[2], DocBlock::Table { .. }));
}

#[test]
fn test_odt_and_rtf_parsing() {
    let dir = temp_dir("odt_rtf");
    let odt_path = dir.join("notes.odt");
    let content = r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0">
  <office:body><office:text>
    <text:h text:outline-level="1">ODT Heading</text:h>
    <text:p>Hello from OpenDocument Text.</text:p>
  </office:text></office:body>
</office:document-content>"#;
    write_zip(
        &odt_path,
        &[
            ("mimetype", "application/vnd.oasis.opendocument.text"),
            ("content.xml", content),
        ],
    );

    let odt_doc = parse_word_document(
        odt_path.to_string_lossy().into(),
        dir.join("img").to_string_lossy().into(),
    )
    .unwrap();
    assert_eq!(odt_doc.metadata.format, DocumentFormat::Odt);
    assert_eq!(odt_doc.outline.len(), 1);
    assert_eq!(odt_doc.blocks.len(), 2);

    let rtf_path = dir.join("memo.rtf");
    std::fs::write(
        &rtf_path,
        r#"{\rtf1\ansi{\fonttbl{\f0 Georgia;}}\pard \b Bold Title\b0  and \i italic\i0  caf\'e9\u8212?dash\par Second paragraph.\par}"#,
    )
    .unwrap();
    let rtf_doc = parse_word_document(
        rtf_path.to_string_lossy().into(),
        dir.join("img").to_string_lossy().into(),
    )
    .unwrap();
    assert_eq!(rtf_doc.metadata.format, DocumentFormat::Rtf);
    assert_eq!(rtf_doc.blocks.len(), 2);
}

#[test]
fn test_xlsx_ods_and_large_csv_streaming() {
    let dir = temp_dir("sheets");

    // 1. Minimal XLSX
    let xlsx_path = dir.join("budget.xlsx");
    write_zip(
        &xlsx_path,
        &[
            (
                "[Content_Types].xml",
                r#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>
  <Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>
</Types>"#,
            ),
            (
                "_rels/.rels",
                r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>
</Relationships>"#,
            ),
            (
                "xl/workbook.xml",
                r#"<?xml version="1.0" encoding="UTF-8"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <sheets><sheet name="Q1" sheetId="1" r:id="rId1"/></sheets>
</workbook>"#,
            ),
            (
                "xl/_rels/workbook.xml.rels",
                r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>
</Relationships>"#,
            ),
            (
                "xl/worksheets/sheet1.xml",
                r#"<?xml version="1.0" encoding="UTF-8"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <sheetData>
    <row r="1"><c r="A1" t="inlineStr"><is><t>Item</t></is></c><c r="B1" t="inlineStr"><is><t>Cost</t></is></c></row>
    <row r="2"><c r="A2" t="inlineStr"><is><t>Paper</t></is></c><c r="B2"><v>42</v></c></row>
  </sheetData>
</worksheet>"#,
            ),
        ],
    );

    let xlsx_handle = open_spreadsheet(xlsx_path.to_string_lossy().into()).unwrap();
    let metas = xlsx_handle.sheet_metas();
    assert_eq!(metas.len(), 1);
    assert_eq!(metas[0].name, "Q1");
    let chunk = xlsx_handle.get_rows(0, 0, 10).unwrap();
    assert_eq!(chunk.rows[0], vec!["Item", "Cost"]);
    assert_eq!(chunk.rows[1], vec!["Paper", "42"]);

    // 2. Minimal ODS
    let ods_path = dir.join("calc.ods");
    write_zip(
        &ods_path,
        &[
            ("mimetype", "application/vnd.oasis.opendocument.spreadsheet"),
            (
                "META-INF/manifest.xml",
                r#"<?xml version="1.0" encoding="UTF-8"?>
<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0">
  <manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.spreadsheet"/>
  <manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/>
</manifest:manifest>"#,
            ),
            (
                "content.xml",
                r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0">
  <office:body><office:spreadsheet>
    <table:table table:name="Ledger">
      <table:table-row><table:table-cell office:value-type="string"><text:p>Month</text:p></table:table-cell><table:table-cell office:value-type="float" office:value="1200"><text:p>1200</text:p></table:table-cell></table:table-row>
    </table:table>
  </office:spreadsheet></office:body>
</office:document-content>"#,
            ),
        ],
    );
    let ods_handle = open_spreadsheet(ods_path.to_string_lossy().into()).unwrap();
    assert_eq!(ods_handle.sheet_metas()[0].name, "Ledger");

    // 3. 20,000-row CSV streaming test
    let csv_path = dir.join("events.csv");
    {
        let mut f = File::create(&csv_path).unwrap();
        writeln!(f, "id,event,value").unwrap();
        for i in 1..=20_000 {
            writeln!(f, "{i},row_event_{i},{}", i * 3).unwrap();
        }
    }
    let csv_handle = open_spreadsheet(csv_path.to_string_lossy().into()).unwrap();
    assert_eq!(csv_handle.sheet_metas()[0].row_count, 20_001);
    let window = csv_handle.get_rows(0, 15_050, 5).unwrap();
    assert_eq!(window.rows.len(), 5);
    assert_eq!(window.rows[0][0], "15050");
    assert_eq!(window.rows[0][1], "row_event_15050");
    let styled_window = csv_handle.get_styled_rows(0, 15_050, 2).unwrap();
    assert_eq!(styled_window.rows.len(), 2);
    assert_eq!(styled_window.rows[0].cells[0].text, "15050");
    assert_eq!(styled_window.rows[0].cells[0].col_span, 1);
    let hits = csv_handle.search("row_event_19999".into(), 5).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].row, 19_999);

    // 4. TSV
    let tsv_path = dir.join("data.tsv");
    std::fs::write(&tsv_path, "a\tb\n1\t2\n").unwrap();
    let tsv_handle = open_spreadsheet(tsv_path.to_string_lossy().into()).unwrap();
    assert_eq!(tsv_handle.get_rows(0, 1, 5).unwrap().rows[0], vec!["1", "2"]);
}

#[test]
fn test_pptx_and_odp_presentations() {
    let dir = temp_dir("slides");
    let pptx_path = dir.join("deck.pptx");
    let pres_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <p:sldIdLst>
    <p:sldId id="256" r:id="rId1"/>
  </p:sldIdLst>
  <p:sldSz cx="12192000" cy="6858000"/>
</p:presentation>"#;
    let pres_rels = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide1.xml"/>
</Relationships>"#;
    let theme1 = r#"<?xml version="1.0" encoding="UTF-8"?>
<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <a:themeElements>
    <a:clrScheme name="OpisTheme">
      <a:dk1><a:srgbClr val="1C1B18"/></a:dk1>
      <a:lt1><a:srgbClr val="FFFFFF"/></a:lt1>
      <a:accent1><a:srgbClr val="2A5C82"/></a:accent1>
    </a:clrScheme>
    <a:fontScheme name="OpisFonts">
      <a:majorFont><a:latin typeface="Calibri"/></a:majorFont>
      <a:minorFont><a:latin typeface="Arial"/></a:minorFont>
    </a:fontScheme>
  </a:themeElements>
</a:theme>"#;
    let layout1 = r#"<?xml version="1.0" encoding="UTF-8"?>
<p:sldLayout xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree>
    <p:sp>
      <p:nvSpPr><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr>
      <p:spPr><a:xfrm><a:off x="635000" y="381000"/><a:ext cx="10922000" cy="1143000"/></a:xfrm></p:spPr>
    </p:sp>
  </p:spTree></p:cSld>
</p:sldLayout>"#;
    let slide1 = r#"<?xml version="1.0" encoding="UTF-8"?>
<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <p:cSld>
    <p:bg><p:bgPr><a:solidFill><a:srgbClr val="F4EFE6"/></a:solidFill></p:bgPr></p:bg>
    <p:spTree>
      <p:sp>
        <p:nvSpPr><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr>
        <p:txBody><a:p><a:r><a:rPr sz="3600" b="1"><a:solidFill><a:schemeClr val="accent1"/></a:solidFill><a:latin typeface="+mj-lt"/></a:rPr><a:t>Roadmap 2027</a:t></a:r></a:p></p:txBody>
      </p:sp>
      <p:sp>
        <p:nvSpPr><p:nvPr/></p:nvSpPr>
        <p:spPr><a:xfrm><a:off x="635000" y="1905000"/><a:ext cx="6350000" cy="2540000"/></a:xfrm><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill></p:spPr>
        <p:txBody><a:p><a:r><a:t>Rust core engine shipping</a:t></a:r></a:p></p:txBody>
      </p:sp>
      <p:pic>
        <p:blipFill><a:blip r:embed="rId2"/></p:blipFill>
        <p:spPr><a:xfrm><a:off x="7620000" y="1905000"/><a:ext cx="3810000" cy="2540000"/></a:xfrm></p:spPr>
      </p:pic>
    </p:spTree>
  </p:cSld>
</p:sld>"#;
    let rels1 = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide" Target="../notesSlides/notesSlide1.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="../media/chart.png"/>
  <Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/>
</Relationships>"#;
    let notes1 = r#"<?xml version="1.0" encoding="UTF-8"?>
<p:notes xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree><p:sp><p:txBody><a:p><a:r><a:t>Mention memory safety.</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld>
</p:notes>"#;

    write_zip(
        &pptx_path,
        &[
            ("ppt/presentation.xml", pres_xml),
            ("ppt/_rels/presentation.xml.rels", pres_rels),
            ("ppt/theme/theme1.xml", theme1),
            ("ppt/slideLayouts/slideLayout1.xml", layout1),
            ("ppt/slides/slide1.xml", slide1),
            ("ppt/slides/_rels/slide1.xml.rels", rels1),
            ("ppt/notesSlides/notesSlide1.xml", notes1),
            ("ppt/media/chart.png", "PNG_STUB"),
        ],
    );
    let img_dir = dir.join("img");
    let pptx = parse_presentation(
        pptx_path.to_string_lossy().into(),
        img_dir.to_string_lossy().into(),
    )
    .unwrap();
    assert_eq!(pptx.slides.len(), 1);
    assert!((pptx.slide_width_pt - 960.0).abs() < 0.5);
    assert!((pptx.slide_height_pt - 540.0).abs() < 0.5);
    assert_eq!(pptx.slides[0].title.as_deref(), Some("Roadmap 2027"));
    assert_eq!(
        pptx.slides[0].notes.as_deref(),
        Some("Mention memory safety.")
    );
    assert_eq!(pptx.slides[0].background_css, "#F4EFE6");
    assert!(pptx.slides[0].html_canvas.contains("left:50.00pt;top:30.00pt;"));
    assert!(pptx.slides[0].html_canvas.contains("#2A5C82"));
    assert!(pptx.slides[0].html_canvas.contains("Calibri"));
    assert!(pptx.slides[0].html_canvas.contains("ppt_media_chart.png"));
    assert!(img_dir.join("ppt_media_chart.png").exists());

    let odp_path = dir.join("deck.odp");
    let odp_styles = r##"<?xml version="1.0" encoding="UTF-8"?>
<office:document-styles xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0">
  <office:automatic-styles>
    <style:page-layout style:name="PM1">
      <style:page-layout-properties fo:page-width="28cm" fo:page-height="21cm"/>
    </style:page-layout>
    <style:style style:name="dp1" style:family="drawing-page">
      <style:drawing-page-properties draw:fill="solid" draw:fill-color="#1E293B"/>
    </style:style>
  </office:automatic-styles>
</office:document-styles>"##;
    let odp_content = r##"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:presentation="urn:oasis:names:tc:opendocument:xmlns:presentation:1.0">
  <office:automatic-styles>
    <style:style style:name="T1" style:family="text">
      <style:text-properties fo:color="#F8FAFC" fo:font-size="24pt" fo:font-weight="bold"/>
    </style:style>
  </office:automatic-styles>
  <office:body><office:presentation>
    <draw:page draw:name="page1" draw:style-name="dp1">
      <draw:frame svg:x="2cm" svg:y="2cm" svg:width="20cm" svg:height="3cm"><draw:text-box><text:p><text:span text:style-name="T1">Slide One</text:span></text:p></draw:text-box></draw:frame>
      <draw:frame svg:x="2cm" svg:y="6cm" svg:width="20cm" svg:height="8cm"><draw:text-box><text:list><text:list-item><text:p>Bullet point A</text:p></text:list-item></text:list></draw:text-box></draw:frame>
      <presentation:notes><draw:frame><draw:text-box><text:p>Speaker note 1</text:p></draw:text-box></draw:frame></presentation:notes>
    </draw:page>
  </office:presentation></office:body>
</office:document-content>"##;
    write_zip(
        &odp_path,
        &[
            ("mimetype", "application/vnd.oasis.opendocument.presentation"),
            ("styles.xml", odp_styles),
            ("content.xml", odp_content),
        ],
    );
    let odp = parse_presentation(
        odp_path.to_string_lossy().into(),
        dir.join("img2").to_string_lossy().into(),
    )
    .unwrap();
    assert_eq!(odp.slides.len(), 1);
    assert!((odp.slide_width_pt - 793.7).abs() < 1.0);
    assert_eq!(odp.slides[0].background_css, "#1E293B");
    assert_eq!(odp.slides[0].title.as_deref(), Some("Slide One"));
    assert_eq!(odp.slides[0].notes.as_deref(), Some("Speaker note 1"));
    assert!(odp.slides[0].html_canvas.contains("#F8FAFC"));
    assert!(odp.slides[0].html_canvas.contains("Bullet point A"));
}

#[test]
fn test_text_markdown_json_xml_log() {
    let dir = temp_dir("text");

    let md_path = dir.join("readme.md");
    std::fs::write(
        &md_path,
        "# Opis 365\n\nA **fast** viewer with `Rust`.\n\n| Col1 | Col2 |\n| --- | --- |\n| A | B |\n",
    )
    .unwrap();
    let md = parse_markdown_document(md_path.to_string_lossy().into()).unwrap();
    assert_eq!(md.metadata.format, DocumentFormat::Md);
    assert_eq!(md.outline[0].title, "Opis 365");

    let json_path = dir.join("config.json");
    std::fs::write(&json_path, r#"{"app":"Opis 365","year":365,"ok":true}"#).unwrap();
    let json_h = open_text_document(json_path.to_string_lossy().into()).unwrap();
    let lines = json_h.get_lines(0, 20).unwrap();
    assert!(lines.lines.len() >= 4);
    assert!(lines.lines[1]
        .spans
        .iter()
        .any(|s| s.kind == SyntaxKind::Key));

    let xml_path = dir.join("manifest.xml");
    std::fs::write(&xml_path, "<root><item id=\"1\">Value</item></root>").unwrap();
    let xml_h = open_text_document(xml_path.to_string_lossy().into()).unwrap();
    let xml_lines = xml_h.get_lines(0, 20).unwrap();
    assert!(xml_lines.lines[0]
        .spans
        .iter()
        .any(|s| s.kind == SyntaxKind::Tag));

    let log_path = dir.join("server.log");
    {
        let mut f = File::create(&log_path).unwrap();
        for i in 1..=2500 {
            writeln!(f, "2026-12-08T10:00:00Z INFO line_{i}").unwrap();
        }
    }
    let log_h = open_text_document(log_path.to_string_lossy().into()).unwrap();
    assert_eq!(log_h.total_lines(), 2500);
    let chunk = log_h.get_lines(2199, 5).unwrap();
    assert_eq!(chunk.lines[0].line_number, 2200);
    assert!(chunk.lines[0].text.contains("line_2200"));
    let log_hits = log_h.search("line_2499".into(), 5).unwrap();
    assert_eq!(log_hits[0].line_number, 2499);
}

#[test]
fn test_pdf_inspect_and_search() {
    let dir = temp_dir("pdf");
    let pdf_path = dir.join("sample.pdf");

    use lopdf::content::{Content, Operation};
    use lopdf::{dictionary, Document, Object, Stream};

    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
    });
    let resources_id = doc.add_object(dictionary! {
        "Font" => dictionary! { "F1" => font_id },
    });
    let content = Content {
        operations: vec![
            Operation::new("BT", vec![]),
            Operation::new("Tf", vec!["F1".into(), 14.into()]),
            Operation::new("Td", vec![72.into(), 720.into()]),
            Operation::new("Tj", vec![Object::string_literal("Opis 365 PDF Test")]),
            Operation::new("ET", vec![]),
        ],
    };
    let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
    let page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "Contents" => content_id,
    });
    let pages = dictionary! {
        "Type" => "Pages",
        "Kids" => vec![page_id.into()],
        "Count" => 1,
        "Resources" => resources_id,
        "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
    };
    doc.objects.insert(pages_id, Object::Dictionary(pages));
    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);
    doc.save(&pdf_path).unwrap();

    let info = inspect_pdf(pdf_path.to_string_lossy().into()).unwrap();
    assert_eq!(info.page_count, 1);
    assert!(!info.is_encrypted);

    let hits = search_pdf_text(pdf_path.to_string_lossy().into(), "Opis 365".into(), 10, None).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].page_index, 0);

    // Also ensure wrong password on unencrypted save path behaves cleanly
    let unlocked_out = dir.join("unlocked.pdf");
    let unlocked = unlock_pdf_to_path(
        pdf_path.to_string_lossy().into(),
        "".into(),
        unlocked_out.to_string_lossy().into(),
    )
    .unwrap();
    assert_eq!(unlocked.page_count, 1);
    let _ = OpisError::PasswordRequired;
}


#[test]
fn test_word_print_document_layout_and_styles() {
    let dir = temp_dir("docx_print");
    let docx_path = dir.join("styled.docx");
    let img_dir = dir.join("imgs");

    let rels = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rIdH1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml"/>
  <Relationship Id="rIdF1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footer1.xml"/>
</Relationships>"#;

    let styles = r#"<?xml version="1.0" encoding="UTF-8"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:docDefaults>
    <w:rPrDefault><w:rPr><w:rFonts w:ascii="Georgia"/><w:sz w:val="24"/></w:rPr></w:rPrDefault>
  </w:docDefaults>
  <w:style w:type="paragraph" w:styleId="Heading1">
    <w:name w:val="heading 1"/>
    <w:rPr><w:b/><w:sz w:val="36"/><w:color w:val="1E3A8A"/></w:rPr>
  </w:style>
</w:styles>"#;

    let header = r#"<?xml version="1.0" encoding="UTF-8"?>
<w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:p><w:pPr><w:jc w:val="right"/></w:pPr><w:r><w:t>Confidential Draft</w:t></w:r></w:p>
</w:hdr>"#;

    let footer = r#"<?xml version="1.0" encoding="UTF-8"?>
<w:ftr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:p><w:pPr><w:jc w:val="center"/></w:pPr><w:r><w:t>Opis 365 Print Layout</w:t></w:r></w:p>
</w:ftr>"#;

    let doc = r#"<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <w:body>
    <w:p>
      <w:pPr><w:pStyle w:val="Heading1"/><w:jc w:val="center"/></w:pPr>
      <w:r><w:t>Annual Report</w:t></w:r>
    </w:p>
    <w:p>
      <w:pPr><w:jc w:val="both"/><w:ind w:firstLine="360"/></w:pPr>
      <w:r><w:rPr><w:color w:val="B91C1C"/><w:b/></w:rPr><w:t>Important</w:t></w:r>
      <w:r><w:t> body text.</w:t></w:r>
    </w:p>
    <w:p><w:r><w:br w:type="page"/></w:r></w:p>
    <w:tbl>
      <w:tr><w:tc><w:tcPr><w:shd w:fill="E2E8F0"/></w:tcPr><w:p><w:r><w:t>Quarter</w:t></w:r></w:p></w:tc></w:tr>
      <w:tr><w:tc><w:p><w:r><w:t>Q4</w:t></w:r></w:p></w:tc></w:tr>
    </w:tbl>
    <w:sectPr>
      <w:headerReference w:type="default" r:id="rIdH1"/>
      <w:footerReference w:type="default" r:id="rIdF1"/>
      <w:pgSz w:w="11906" w:h="16838"/>
      <w:pgMar w:top="1440" w:right="1080" w:bottom="1440" w:left="1080"/>
    </w:sectPr>
  </w:body>
</w:document>"#;

    write_zip(
        &docx_path,
        &[
            ("word/_rels/document.xml.rels", rels),
            ("word/styles.xml", styles),
            ("word/header1.xml", header),
            ("word/footer1.xml", footer),
            ("word/document.xml", doc),
        ],
    );

    let print_doc = parse_word_print_document(
        docx_path.to_string_lossy().into(),
        img_dir.to_string_lossy().into(),
    )
    .unwrap();

    assert!((print_doc.page_width_pt - 595.3).abs() < 0.2);
    assert!((print_doc.page_height_pt - 841.9).abs() < 0.2);
    assert!((print_doc.margin_left_pt - 54.0).abs() < 0.1);
    assert_eq!(print_doc.outline.len(), 1);
    assert_eq!(print_doc.outline[0].title, "Annual Report");
    assert!(print_doc.html_body.contains("id=\"h-0\""));
    assert!(print_doc.html_body.contains("text-align:center"));
    assert!(print_doc.html_body.contains("text-align:justify"));
    assert!(print_doc.html_body.contains("#B91C1C"));
    assert!(print_doc.html_body.contains("class=\"page-break\""));
    assert!(print_doc.html_body.contains("class=\"doc-table\""));
    assert!(print_doc
        .header_html
        .as_deref()
        .unwrap_or("")
        .contains("Confidential Draft"));
    assert!(print_doc
        .footer_html
        .as_deref()
        .unwrap_or("")
        .contains("Opis 365 Print Layout"));
}


#[test]
fn test_debug_sample_xls_opens_with_calamine() {
    let xls_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../android/app/src/debug/assets/samples/sample_legacy.xls");
    assert!(xls_path.exists(), "Missing {:?}", xls_path);
    let handle = open_spreadsheet(xls_path.to_string_lossy().into()).unwrap();
    let metas = handle.sheet_metas();
    assert_eq!(metas.len(), 1);
    assert_eq!(metas[0].name, "Legacy");
    let chunk = handle.get_rows(0, 0, 10).unwrap();
    assert_eq!(chunk.rows[0], vec!["Item", "Category", "Qty", "Unit Price"]);
    assert_eq!(chunk.rows[1][0], "Archival Paper Ream");
}

#[test]
fn test_xlsx_and_ods_styled_spreadsheet() {
    let dir = temp_dir("styled_sheets");

    // 1. Styled XLSX with theme, borders, fills, number formats, col widths, frozen pane, and merges
    let xlsx_path = dir.join("styled.xlsx");
    write_zip(
        &xlsx_path,
        &[
            (
                "[Content_Types].xml",
                r#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>
  <Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>
  <Override PartName="/xl/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/>
  <Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>
</Types>"#,
            ),
            (
                "_rels/.rels",
                r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>
</Relationships>"#,
            ),
            (
                "xl/workbook.xml",
                r#"<?xml version="1.0" encoding="UTF-8"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <sheets><sheet name="Summary" sheetId="1" r:id="rId1"/></sheets>
</workbook>"#,
            ),
            (
                "xl/_rels/workbook.xml.rels",
                r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>
</Relationships>"#,
            ),
            (
                "xl/theme/theme1.xml",
                r#"<?xml version="1.0" encoding="UTF-8"?>
<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <a:themeElements><a:clrScheme name="Office">
    <a:dk1><a:srgbClr val="000000"/></a:dk1>
    <a:lt1><a:srgbClr val="FFFFFF"/></a:lt1>
    <a:accent1><a:srgbClr val="2A5C82"/></a:accent1>
  </a:clrScheme></a:themeElements>
</a:theme>"#,
            ),
            (
                "xl/styles.xml",
                r#"<?xml version="1.0" encoding="UTF-8"?>
<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <numFmts count="1">
    <numFmt numFmtId="164" formatCode="$#,##0.00"/>
  </numFmts>
  <fonts count="2">
    <font><sz val="11"/><color rgb="FF111111"/></font>
    <font><b/><sz val="12"/><color rgb="FFFFFFFF"/></font>
  </fonts>
  <fills count="3">
    <fill><patternFill patternType="none"/></fill>
    <fill><patternFill patternType="gray125"/></fill>
    <fill><patternFill patternType="solid"><fgColor theme="4"/></patternFill></fill>
  </fills>
  <borders count="2">
    <border><left/><right/><top/><bottom/></border>
    <border><left style="thin"><color rgb="FFCBD5E1"/></left><right style="thin"><color rgb="FFCBD5E1"/></right><top style="thin"><color rgb="FFCBD5E1"/></top><bottom style="thin"><color rgb="FFCBD5E1"/></bottom></border>
  </borders>
  <cellXfs count="4">
    <xf numFmtId="0" fontId="0" fillId="0" borderId="0"/>
    <xf numFmtId="0" fontId="1" fillId="2" borderId="1"><alignment horizontal="center" vertical="center"/></xf>
    <xf numFmtId="164" fontId="0" fillId="0" borderId="1"><alignment horizontal="right"/></xf>
    <xf numFmtId="10" fontId="0" fillId="0" borderId="1"><alignment horizontal="right"/></xf>
  </cellXfs>
</styleSheet>"#,
            ),
            (
                "xl/worksheets/sheet1.xml",
                r#"<?xml version="1.0" encoding="UTF-8"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <sheetViews><sheetView workbookViewId="0"><pane ySplit="1" state="frozen"/></sheetView></sheetViews>
  <sheetFormatPr defaultRowHeight="19"/>
  <cols>
    <col min="1" max="1" width="24"/>
    <col min="2" max="2" width="16"/>
  </cols>
  <sheetData>
    <row r="1" ht="26"><c r="A1" s="1" t="inlineStr"><is><t>Quarter Report</t></is></c><c r="B1" s="1"/></row>
    <row r="2"><c r="A2" s="2"><v>1234.5</v></c><c r="B2" s="3"><v>0.255</v></c></row>
  </sheetData>
  <mergeCells count="1"><mergeCell ref="A1:B1"/></mergeCells>
</worksheet>"#,
            ),
        ],
    );

    let handle = open_spreadsheet(xlsx_path.to_string_lossy().into()).unwrap();
    let layout = handle.get_sheet_layout(0).unwrap();
    assert_eq!(layout.frozen_rows, 1);
    assert!((layout.default_row_height_pt - 19.0).abs() < 0.1);
    assert!(layout.column_widths_dp[0] > layout.column_widths_dp[1]);

    let rows = handle.get_styled_rows(0, 0, 10).unwrap();
    assert_eq!(rows.rows.len(), 2);
    assert_eq!(rows.rows[0].height_pt, Some(26.0));
    let a1 = &rows.rows[0].cells[0];
    assert_eq!(a1.text, "Quarter Report");
    assert_eq!(a1.col_span, 2);
    assert_eq!(a1.row_span, 1);
    assert!(!a1.merged_hidden);
    let a1_style = &layout.styles[a1.style_id.unwrap() as usize];
    assert_eq!(a1_style.bg_hex.as_deref(), Some("#2A5C82"));
    assert_eq!(a1_style.fg_hex.as_deref(), Some("#FFFFFF"));
    assert!(a1_style.bold);
    assert_eq!(a1_style.h_align, CellAlign::Center);
    assert_eq!(a1_style.border_bottom.as_deref(), Some("#CBD5E1"));

    let b1 = &rows.rows[0].cells[1];
    assert!(b1.merged_hidden);

    assert_eq!(rows.rows[1].cells[0].text, "$1,234.50");
    assert_eq!(rows.rows[1].cells[1].text, "25.50%");

    // 2. Styled ODS
    let ods_path = dir.join("styled.ods");
    write_zip(
        &ods_path,
        &[
            ("mimetype", "application/vnd.oasis.opendocument.spreadsheet"),
            (
                "META-INF/manifest.xml",
                r#"<?xml version="1.0" encoding="UTF-8"?>
<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0">
  <manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.spreadsheet"/>
  <manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/>
</manifest:manifest>"#,
            ),
            (
                "content.xml",
                r##"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0">
  <office:automatic-styles>
    <style:style style:name="ce1" style:family="table-cell">
      <style:table-cell-properties fo:background-color="#E0F2FE" fo:border="0.5pt solid #0284C7"/>
      <style:text-properties fo:font-weight="bold" fo:color="#0369A1"/>
    </style:style>
  </office:automatic-styles>
  <office:body><office:spreadsheet>
    <table:table table:name="StyledTab">
      <table:table-row><table:table-cell table:style-name="ce1" table:number-columns-spanned="2" office:value-type="string"><text:p>Header Span</text:p></table:table-cell><table:covered-table-cell/></table:table-row>
    </table:table>
  </office:spreadsheet></office:body>
</office:document-content>"##,
            ),
        ],
    );
    let ods = open_spreadsheet(ods_path.to_string_lossy().into()).unwrap();
    let ods_layout = ods.get_sheet_layout(0).unwrap();
    let ods_rows = ods.get_styled_rows(0, 0, 10).unwrap();
    assert_eq!(ods_rows.rows[0].cells[0].col_span, 2);
    assert!(ods_rows.rows[0].cells[1].merged_hidden);
    let ods_st = &ods_layout.styles[ods_rows.rows[0].cells[0].style_id.unwrap() as usize];
    assert_eq!(ods_st.bg_hex.as_deref(), Some("#E0F2FE"));
    assert_eq!(ods_st.fg_hex.as_deref(), Some("#0369A1"));
    assert!(ods_st.bold);
    assert_eq!(ods_st.border_top.as_deref(), Some("#0284C7"));
}

#[test]
fn test_word_and_odt_print_fidelity() {
    let dir = temp_dir("word_odt_fidelity");

    // 1. DOCX with theme colors/fonts, numbering.xml, borderless tblGrid table, and header image rels
    let docx_path = dir.join("fidelity.docx");
    let theme1 = r#"<?xml version="1.0" encoding="UTF-8"?>
<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <a:themeElements>
    <a:clrScheme name="Opis">
      <a:dk1><a:srgbClr val="111111"/></a:dk1>
      <a:lt1><a:srgbClr val="FFFFFF"/></a:lt1>
      <a:accent1><a:srgbClr val="2A5C82"/></a:accent1>
    </a:clrScheme>
    <a:fontScheme name="OpisFonts">
      <a:majorFont><a:latin typeface="Cambria"/></a:majorFont>
      <a:minorFont><a:latin typeface="Calibri"/></a:minorFont>
    </a:fontScheme>
  </a:themeElements>
</a:theme>"#;
    let numbering = r#"<?xml version="1.0" encoding="UTF-8"?>
<w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:abstractNum w:abstractNumId="1">
    <w:lvl w:ilvl="0">
      <w:numFmt w:val="decimal"/>
      <w:lvlText w:val="%1."/>
    </w:lvl>
  </w:abstractNum>
  <w:num w:numId="10">
    <w:abstractNumId w:val="1"/>
  </w:num>
</w:numbering>"#;
    let doc_rels = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rIdH1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml"/>
</Relationships>"#;
    let hdr_rels = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rIdImg" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/logo.png"/>
</Relationships>"#;
    let header1 = r#"<?xml version="1.0" encoding="UTF-8"?>
<w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <w:p><w:r><w:t>Header Brand </w:t></w:r><w:r><w:drawing><a:blip r:embed="rIdImg"/></w:drawing></w:r></w:p>
</w:hdr>"#;
    let doc_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <w:body>
    <w:p>
      <w:r><w:rPr><w:rFonts w:asciiTheme="majorHAnsi"/><w:color w:themeColor="accent1"/></w:rPr><w:t>Themed Heading</w:t></w:r>
    </w:p>
    <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="10"/></w:numPr></w:pPr><w:r><w:t>First step</w:t></w:r></w:p>
    <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="10"/></w:numPr></w:pPr><w:r><w:t>Second step</w:t></w:r></w:p>
    <w:tbl>
      <w:tblPr>
        <w:tblBorders>
          <w:top w:val="none"/><w:bottom w:val="none"/><w:left w:val="none"/><w:right w:val="none"/><w:insideH w:val="none"/><w:insideV w:val="none"/>
        </w:tblBorders>
      </w:tblPr>
      <w:tblGrid><w:gridCol w:w="3000"/><w:gridCol w:w="6000"/></w:tblGrid>
      <w:tr><w:tc><w:p><w:r><w:t>Left</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Right</w:t></w:r></w:p></w:tc></w:tr>
    </w:tbl>
    <w:sectPr>
      <w:headerReference w:type="default" r:id="rIdH1"/>
    </w:sectPr>
  </w:body>
</w:document>"#;
    write_zip(
        &docx_path,
        &[
            ("word/theme/theme1.xml", theme1),
            ("word/numbering.xml", numbering),
            ("word/_rels/document.xml.rels", doc_rels),
            ("word/_rels/header1.xml.rels", hdr_rels),
            ("word/header1.xml", header1),
            ("word/media/logo.png", "PNG_STUB"),
            ("word/document.xml", doc_xml),
        ],
    );
    let img_dir = dir.join("imgs");
    let docx_print = parse_word_print_document(
        docx_path.to_string_lossy().into(),
        img_dir.to_string_lossy().into(),
    )
    .unwrap();
    assert!(docx_print.html_body.contains("#2A5C82"));
    assert!(docx_print.html_body.contains("Cambria"));
    assert!(docx_print.html_body.contains("1."));
    assert!(docx_print.html_body.contains("2."));
    assert!(docx_print.html_body.contains("class=\"doc-table borderless fixed-cols\""));
    assert!(docx_print.html_body.contains("<colgroup>"));
    assert!(docx_print
        .header_html
        .as_deref()
        .unwrap_or("")
        .contains("word_media_logo.png"));

    // 2. Direct ODT print HTML with A4 page setup and colored heading/table
    let odt_path = dir.join("fidelity.odt");
    let odt_styles = r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-styles xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0">
  <office:automatic-styles>
    <style:page-layout style:name="Mpm1">
      <style:page-layout-properties fo:page-width="21cm" fo:page-height="29.7cm" fo:margin-top="2cm" fo:margin-bottom="2cm" fo:margin-left="2cm" fo:margin-right="2cm"/>
    </style:page-layout>
  </office:automatic-styles>
</office:document-styles>"#;
    let odt_content = r##"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0">
  <office:automatic-styles>
    <style:style style:name="H1" style:family="paragraph">
      <style:text-properties fo:color="#B85A3A" fo:font-size="22pt" fo:font-weight="bold"/>
    </style:style>
    <style:style style:name="CellAccent" style:family="table-cell">
      <style:table-cell-properties fo:background-color="#E8F1F8"/>
    </style:style>
  </office:automatic-styles>
  <office:body><office:text>
    <text:h text:outline-level="1" text:style-name="H1">ODT Print Title</text:h>
    <text:p>Styled ODT paragraph.</text:p>
    <table:table>
      <table:table-row><table:table-cell table:style-name="CellAccent"><text:p>Cell A</text:p></table:table-cell></table:table-row>
    </table:table>
  </office:text></office:body>
</office:document-content>"##;
    write_zip(
        &odt_path,
        &[
            ("mimetype", "application/vnd.oasis.opendocument.text"),
            ("styles.xml", odt_styles),
            ("content.xml", odt_content),
        ],
    );
    let odt_print = parse_word_print_document(
        odt_path.to_string_lossy().into(),
        dir.join("odt_imgs").to_string_lossy().into(),
    )
    .unwrap();
    assert!((odt_print.page_width_pt - 595.28).abs() < 1.0);
    assert!((odt_print.page_height_pt - 841.89).abs() < 1.0);
    assert_eq!(odt_print.outline.len(), 1);
    assert_eq!(odt_print.outline[0].title, "ODT Print Title");
    assert!(odt_print.html_body.contains("#B85A3A"));
    assert!(odt_print.html_body.contains("#E8F1F8"));
}

#[test]
fn test_word_pc_print_layout_fidelity() {
    let dir = temp_dir("word_pc_fidelity");
    let docx_path = dir.join("pc_fidelity.docx");
    let img_dir = dir.join("imgs");

    let rels = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rIdHDefault" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml"/>
  <Relationship Id="rIdHFirst" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header2.xml"/>
  <Relationship Id="rIdFDefault" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footer1.xml"/>
  <Relationship Id="rIdImg" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/figure.png"/>
</Relationships>"#;

    let numbering = r#"<?xml version="1.0" encoding="UTF-8"?>
<w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:abstractNum w:abstractNumId="2">
    <w:lvl w:ilvl="0">
      <w:numFmt w:val="decimal"/>
      <w:lvlText w:val="%1."/>
      <w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr>
    </w:lvl>
  </w:abstractNum>
  <w:num w:numId="20">
    <w:abstractNumId w:val="2"/>
  </w:num>
</w:numbering>"#;

    let header_default = r#"<?xml version="1.0" encoding="UTF-8"?>
<w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:p>
    <w:pPr><w:tabs><w:tab w:val="right"/></w:tabs></w:pPr>
    <w:r><w:t>Running Header</w:t></w:r>
    <w:r><w:tab/></w:r>
    <w:fldSimple w:instr=" PAGE "><w:r><w:t>99</w:t></w:r></w:fldSimple>
  </w:p>
</w:hdr>"#;

    let header_first = r#"<?xml version="1.0" encoding="UTF-8"?>
<w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:p><w:r><w:t>Cover First Header</w:t></w:r></w:p>
</w:hdr>"#;

    let footer_default = r#"<?xml version="1.0" encoding="UTF-8"?>
<w:ftr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:p>
    <w:r><w:t>Page </w:t></w:r>
    <w:r><w:fldChar w:fldCharType="begin"/></w:r>
    <w:r><w:instrText xml:space="preserve"> PAGE </w:instrText></w:r>
    <w:r><w:fldChar w:fldCharType="separate"/></w:r>
    <w:r><w:t>77</w:t></w:r>
    <w:r><w:fldChar w:fldCharType="end"/></w:r>
    <w:r><w:t> of </w:t></w:r>
    <w:r><w:fldChar w:fldCharType="begin"/></w:r>
    <w:r><w:instrText xml:space="preserve"> NUMPAGES </w:instrText></w:r>
    <w:r><w:fldChar w:fldCharType="end"/></w:r>
  </w:p>
</w:ftr>"#;

    let doc_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<w:document
  xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
  xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"
  xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"
  xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"
  xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"
  xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape">
  <w:body>
    <w:p>
      <w:pPr>
        <w:keepNext/>
        <w:keepLines/>
        <w:pBdr>
          <w:top w:val="single" w:sz="4" w:color="112233"/>
          <w:bottom w:val="single" w:sz="8" w:color="445566"/>
          <w:left w:val="single" w:sz="4" w:color="112233"/>
          <w:right w:val="single" w:sz="4" w:color="112233"/>
        </w:pBdr>
      </w:pPr>
      <w:r><w:rPr><w:caps/><w:spacing w:val="40"/></w:rPr><w:t>Kept Heading</w:t></w:r>
      <w:del><w:r><w:delText>DELETED_TEXT_MUST_NOT_APPEAR</w:delText></w:r></w:del>
    </w:p>

    <w:p>
      <w:r><w:rPr><w:smallCaps/></w:rPr><w:t>Anchored Figure</w:t></w:r>
      <w:r>
        <w:drawing>
          <wp:anchor>
            <wp:positionH relativeFrom="column"><wp:align>right</wp:align></wp:positionH>
            <wp:extent cx="1270000" cy="635000"/>
            <wp:wrapSquare wrapText="bothSides"/>
            <a:graphic><a:graphicData><a:blip r:embed="rIdImg"/></a:graphicData></a:graphic>
          </wp:anchor>
        </w:drawing>
      </w:r>
    </w:p>

    <w:p>
      <w:r>
        <mc:AlternateContent>
          <mc:Choice Requires="wps">
            <w:drawing>
              <wp:anchor>
                <wps:txbx>
                  <w:txbxContent>
                    <w:p><w:r><w:t>Inside Textbox Choice</w:t></w:r></w:p>
                  </w:txbxContent>
                </wps:txbx>
              </wp:anchor>
            </w:drawing>
          </mc:Choice>
          <mc:Fallback>
            <w:pict><w:t>DUPLICATE_FALLBACK_TEXT</w:t></w:pict>
          </mc:Fallback>
        </mc:AlternateContent>
      </w:r>
    </w:p>

    <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="20"/></w:numPr></w:pPr><w:r><w:t>Numbered item</w:t></w:r></w:p>

    <w:p>
      <w:pPr><w:tabs><w:tab w:val="right" w:leader="dot"/></w:tabs></w:pPr>
      <w:r><w:t>Chapter 1</w:t></w:r><w:r><w:tab/></w:r><w:r><w:t>12</w:t></w:r>
    </w:p>

    <w:p><w:r><w:t>Before</w:t><w:br w:type="page"/><w:t>After</w:t></w:r></w:p>
    <w:p><w:r><w:br w:type="page"/></w:r></w:p>

    <w:tbl>
      <w:tblPr>
        <w:tblW w:w="5000" w:type="pct"/>
        <w:jc w:val="center"/>
        <w:tblBorders>
          <w:top w:val="single" w:sz="8" w:color="000000"/>
          <w:bottom w:val="single" w:sz="8" w:color="000000"/>
          <w:left w:val="none"/>
          <w:right w:val="none"/>
          <w:insideH w:val="single" w:sz="4" w:color="CCCCCC"/>
          <w:insideV w:val="single" w:sz="4" w:color="CCCCCC"/>
        </w:tblBorders>
        <w:tblCellMar><w:top w:w="80" w:type="dxa"/><w:left w:w="120" w:type="dxa"/></w:tblCellMar>
      </w:tblPr>
      <w:tr>
        <w:trPr><w:tblHeader/><w:trHeight w:val="400" w:hRule="exact"/></w:trPr>
        <w:tc><w:tcPr><w:tcBorders><w:top w:val="double" w:sz="12" w:color="224466"/></w:tcBorders></w:tcPr><w:p><w:r><w:t>Group</w:t></w:r></w:p></w:tc>
        <w:tc><w:p><w:r><w:t>Value</w:t></w:r></w:p></w:tc>
      </w:tr>
      <w:tr>
        <w:tc><w:tcPr><w:vMerge w:val="restart"/></w:tcPr><w:p><w:r><w:t>Alpha</w:t></w:r></w:p></w:tc>
        <w:tc><w:p><w:r><w:t>100</w:t></w:r></w:p></w:tc>
      </w:tr>
      <w:tr>
        <w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc>
        <w:tc><w:p><w:r><w:t>200</w:t></w:r></w:p></w:tc>
      </w:tr>
    </w:tbl>

    <w:p>
      <w:pPr>
        <w:sectPr>
          <w:titlePg/>
          <w:headerReference w:type="default" r:id="rIdHDefault"/>
          <w:headerReference w:type="first" r:id="rIdHFirst"/>
          <w:footerReference w:type="default" r:id="rIdFDefault"/>
          <w:pgSz w:w="12240" w:h="15840"/>
          <w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="540" w:footer="540"/>
        </w:sectPr>
      </w:pPr>
      <w:r><w:t>End of section 1</w:t></w:r>
    </w:p>

    <w:p><w:r><w:t>Landscape section 2</w:t></w:r></w:p>
    <w:sectPr>
      <w:pgSz w:w="12240" w:h="15840" w:orient="landscape"/>
      <w:pgMar w:top="1080" w:right="1080" w:bottom="1080" w:left="1080" w:header="720" w:footer="720"/>
    </w:sectPr>
  </w:body>
</w:document>"#;

    write_zip(
        &docx_path,
        &[
            ("word/_rels/document.xml.rels", rels),
            ("word/numbering.xml", numbering),
            ("word/header1.xml", header_default),
            ("word/header2.xml", header_first),
            ("word/footer1.xml", footer_default),
            ("word/media/figure.png", "PNG_STUB"),
            ("word/document.xml", doc_xml),
        ],
    );

    let print_doc = parse_word_print_document(
        docx_path.to_string_lossy().into(),
        img_dir.to_string_lossy().into(),
    )
    .unwrap();

    // 1. Tracked deletions & mc:Fallback skipped
    assert!(!print_doc.html_body.contains("DELETED_TEXT_MUST_NOT_APPEAR"));
    assert!(!print_doc.html_body.contains("DUPLICATE_FALLBACK_TEXT"));
    assert!(print_doc.html_body.contains("Inside Textbox Choice"));
    assert!(print_doc.html_body.contains("class=\"docx-textbox\""));

    // Also verify reflowable parse_word_document skips deletions and fallback
    let word_doc = parse_word_document(
        docx_path.to_string_lossy().into(),
        img_dir.to_string_lossy().into(),
    )
    .unwrap();
    let all_word_text: String = word_doc
        .blocks
        .iter()
        .filter_map(|b| match b {
            DocBlock::Paragraph { runs } | DocBlock::Heading { runs, .. } => {
                Some(runs.iter().map(|r| r.text.as_str()).collect::<String>())
            }
            _ => None,
        })
        .collect::<Vec<_>>()
        .join(" ");
    assert!(!all_word_text.contains("DELETED_TEXT_MUST_NOT_APPEAR"));
    assert!(!all_word_text.contains("DUPLICATE_FALLBACK_TEXT"));

    // 2. Paragraph & run fidelity
    assert!(print_doc.html_body.contains("data-keep-next=\"1\""));
    assert!(print_doc.html_body.contains("break-inside:avoid;"));
    assert!(print_doc.html_body.contains("border-top:0.50pt solid #112233;"));
    assert!(print_doc.html_body.contains("border-left:0.50pt solid #112233;"));
    assert!(print_doc.html_body.contains("border-right:0.50pt solid #112233;"));
    assert!(print_doc.html_body.contains("text-transform:uppercase;"));
    assert!(print_doc.html_body.contains("font-variant:small-caps;"));
    assert!(print_doc.html_body.contains("letter-spacing:2.00pt;"));

    // 3. Floating anchored image (float right)
    assert!(print_doc.html_body.contains("float:right;margin:0 0 6pt 10pt;"));

    // 4. List indentation not double-counted (720 twips = 36.0pt, not 36 + 18 = 54pt)
    assert!(print_doc.html_body.contains("margin-left:36.0pt;"));
    assert!(!print_doc.html_body.contains("margin-left:54.0pt;"));

    // 5. Right-aligned tab stop with dotted leader
    assert!(print_doc.html_body.contains("justify-content:space-between"));
    assert!(print_doc.html_body.contains("border-bottom:1pt dotted currentColor"));

    // 6. Explicit inline page break and standalone page break
    assert!(print_doc.html_body.contains("<span class=\"inline-page-break\"></span>"));
    assert!(print_doc.html_body.contains("<div class=\"page-break\"></div>"));

    // 7. Exact MS Word tables: vMerge rowspan, per-cell borders, thead/tbody, no fake #f8fafc
    assert!(!print_doc.html_body.contains("#f8fafc"));
    assert!(print_doc.html_body.contains("rowspan=\"2\""));
    assert!(print_doc.html_body.contains("<thead>"));
    assert!(print_doc.html_body.contains("<tbody>"));
    assert!(print_doc.html_body.contains("1.50pt double #224466"));
    assert!(print_doc.html_body.contains("padding-top:4.0pt;"));
    assert!(print_doc.html_body.contains("height:20.0pt;"));
    assert!(print_doc.html_body.contains("width:100.00%;"));

    // 8. Word fields (PAGE / NUMPAGES) in headers/footers, no raw instrText leaked
    let hdr = print_doc.header_html.as_deref().unwrap_or("");
    let ftr = print_doc.footer_html.as_deref().unwrap_or("");
    assert!(hdr.contains("class=\"docx-field-page\""));
    assert!(!hdr.contains(">99<"));
    assert!(ftr.contains("class=\"docx-field-page\""));
    assert!(ftr.contains("class=\"docx-field-numpages\""));
    assert!(!ftr.contains("NUMPAGES"));
    assert!(!ftr.contains(">77<"));

    // 9. Multi-section geometry, header/footer dist, titlePg, and landscape orientation
    assert!(print_doc.html_body.contains("data-hdr-dist=\"27.0\""));
    assert!(print_doc.html_body.contains("data-title-pg=\"1\""));
    assert!(print_doc.html_body.contains("<template class=\"sec-hdr-first\">"));
    assert!(print_doc.html_body.contains("Cover First Header"));
    assert!(print_doc.html_body.contains("data-w=\"792.0\" data-h=\"612.0\""));
}

fn build_synthetic_ole_doc(ansi_part: &str, utf16_part: &str) -> Vec<u8> {
    // Build WordDocument stream with Word 97-2003 FIB (0xA5EC) + compressed CP1252 piece + UTF-16LE piece
    let fib_size = 512usize;
    let ansi_bytes = ansi_part.as_bytes();
    let utf16_units: Vec<u16> = utf16_part.encode_utf16().collect();
    let mut utf16_bytes = Vec::with_capacity(utf16_units.len() * 2);
    for u in &utf16_units {
        utf16_bytes.extend_from_slice(&u.to_le_bytes());
    }

    let ansi_off = fib_size;
    let utf16_off = ansi_off + ansi_bytes.len();
    let total_chars = ansi_bytes.len() + utf16_units.len();

    let mut wd = vec![0u8; utf16_off + utf16_bytes.len()];
    wd[0..2].copy_from_slice(&0xA5ECu16.to_le_bytes()); // wIdent
    wd[2..4].copy_from_slice(&0x00C1u16.to_le_bytes()); // nFib
    wd[0x0A..0x0C].copy_from_slice(&0x0200u16.to_le_bytes()); // fWhichTblStm = 1Table
    wd[0x20..0x22].copy_from_slice(&14u16.to_le_bytes()); // csw
    wd[62..64].copy_from_slice(&22u16.to_le_bytes()); // cslw
    wd[64 + 12..64 + 16].copy_from_slice(&(total_chars as u32).to_le_bytes()); // ccpText
    wd[152..154].copy_from_slice(&34u16.to_le_bytes()); // cbRgFcLcb (> 33)

    // Build Clx (Pcdt + PlcPcd with 2 pieces) in 1Table
    let piece_count = 2usize;
    let lcb_pcdt = (4 * (piece_count + 1) + 8 * piece_count) as u32;
    let mut t1 = Vec::new();
    t1.push(0x02); // Pcdt
    t1.extend_from_slice(&lcb_pcdt.to_le_bytes());
    // CPs: 0, ansi_len, total_chars
    t1.extend_from_slice(&0u32.to_le_bytes());
    t1.extend_from_slice(&(ansi_bytes.len() as u32).to_le_bytes());
    t1.extend_from_slice(&(total_chars as u32).to_le_bytes());
    // Pcd[0]: compressed CP1252 (fc = (ansi_off * 2) | 0x4000_0000)
    t1.extend_from_slice(&0u16.to_le_bytes());
    t1.extend_from_slice(&(((ansi_off as u32) * 2) | 0x4000_0000).to_le_bytes());
    t1.extend_from_slice(&0u16.to_le_bytes());
    // Pcd[1]: UTF-16LE (fc = utf16_off)
    t1.extend_from_slice(&0u16.to_le_bytes());
    t1.extend_from_slice(&(utf16_off as u32).to_le_bytes());
    t1.extend_from_slice(&0u16.to_le_bytes());

    let clx_pos = 154 + 33 * 8;
    wd[clx_pos..clx_pos + 4].copy_from_slice(&0u32.to_le_bytes()); // fcClx = 0
    wd[clx_pos + 4..clx_pos + 8].copy_from_slice(&(t1.len() as u32).to_le_bytes()); // lcbClx
    wd[ansi_off..utf16_off].copy_from_slice(ansi_bytes);
    wd[utf16_off..].copy_from_slice(&utf16_bytes);

    // Pad streams to >= 4096 so they live in regular 512-byte FAT sectors cleanly
    let pad_to_sectors = |buf: &mut Vec<u8>| {
        let min_len = 4096usize.max(buf.len());
        let sectors = (min_len + 511) / 512;
        buf.resize(sectors * 512, 0);
        sectors
    };
    let wd_orig_len = wd.len();
    let t1_orig_len = t1.len();
    let wd_sectors = pad_to_sectors(&mut wd);
    let t1_sectors = pad_to_sectors(&mut t1);

    // Sector layout:
    // sector 0: Directory (512 bytes = 4 entries of 128 bytes)
    // sector 1: FAT (128 u32 entries)
    // sectors 2 .. 2+wd_sectors: WordDocument
    // sectors 2+wd_sectors .. 2+wd_sectors+t1_sectors: 1Table
    let wd_start = 2usize;
    let t1_start = wd_start + wd_sectors;
    let total_sectors = t1_start + t1_sectors;

    let mut out = vec![0u8; 512 + total_sectors * 512];
    // OLE2 Header
    out[0..8].copy_from_slice(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]);
    out[0x18..0x1A].copy_from_slice(&0x003Eu16.to_le_bytes()); // minor version
    out[0x1A..0x1C].copy_from_slice(&0x0003u16.to_le_bytes()); // major version 3
    out[0x1C..0x1E].copy_from_slice(&0xFFFEu16.to_le_bytes()); // little-endian BOM
    out[0x1E..0x20].copy_from_slice(&9u16.to_le_bytes()); // sector shift = 9 (512B)
    out[0x20..0x22].copy_from_slice(&6u16.to_le_bytes()); // mini sector shift = 6
    out[0x2C..0x30].copy_from_slice(&1u32.to_le_bytes()); // csectFat = 1
    out[0x30..0x34].copy_from_slice(&0u32.to_le_bytes()); // sectDirStart = 0
    out[0x38..0x3C].copy_from_slice(&4096u32.to_le_bytes()); // mini cutoff
    out[0x3C..0x40].copy_from_slice(&0xFFFF_FFFEu32.to_le_bytes()); // sectMiniFatStart = ENDOFCHAIN
    out[0x44..0x48].copy_from_slice(&0xFFFF_FFFEu32.to_le_bytes()); // sectDifatStart = ENDOFCHAIN
    for i in 0..109 {
        let val = if i == 0 { 1u32 } else { 0xFFFF_FFFFu32 };
        out[0x4C + i * 4..0x4C + (i + 1) * 4].copy_from_slice(&val.to_le_bytes());
    }

    // Directory entries at sector 0 (offset 512)
    let write_dir_entry = |buf: &mut [u8], idx: usize, name: &str, obj_type: u8, start: u32, size: u32| {
        let off = 512 + idx * 128;
        let units: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        for (j, u) in units.iter().enumerate() {
            buf[off + j * 2..off + j * 2 + 2].copy_from_slice(&u.to_le_bytes());
        }
        buf[off + 0x40..off + 0x42].copy_from_slice(&((units.len() * 2) as u16).to_le_bytes());
        buf[off + 0x42] = obj_type;
        buf[off + 0x74..off + 0x78].copy_from_slice(&start.to_le_bytes());
        buf[off + 0x78..off + 0x7C].copy_from_slice(&size.to_le_bytes());
    };
    write_dir_entry(&mut out, 0, "Root Entry", 5, 0xFFFF_FFFE, 0);
    write_dir_entry(&mut out, 1, "WordDocument", 2, wd_start as u32, wd_orig_len as u32);
    write_dir_entry(&mut out, 2, "1Table", 2, t1_start as u32, t1_orig_len as u32);

    // FAT at sector 1 (offset 1024)
    let fat_off = 512 + 512;
    for i in 0..128 {
        out[fat_off + i * 4..fat_off + (i + 1) * 4].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
    }
    let set_fat = |buf: &mut [u8], sect: usize, next: u32| {
        buf[fat_off + sect * 4..fat_off + (sect + 1) * 4].copy_from_slice(&next.to_le_bytes());
    };
    set_fat(&mut out, 0, 0xFFFF_FFFE); // Dir end
    set_fat(&mut out, 1, 0xFFFF_FFFD); // FATSECT
    for s in 0..wd_sectors {
        let next = if s + 1 < wd_sectors {
            (wd_start + s + 1) as u32
        } else {
            0xFFFF_FFFE
        };
        set_fat(&mut out, wd_start + s, next);
    }
    for s in 0..t1_sectors {
        let next = if s + 1 < t1_sectors {
            (t1_start + s + 1) as u32
        } else {
            0xFFFF_FFFE
        };
        set_fat(&mut out, t1_start + s, next);
    }

    // Stream payloads
    let wd_file_off = 512 + wd_start * 512;
    out[wd_file_off..wd_file_off + wd.len()].copy_from_slice(&wd);
    let t1_file_off = 512 + t1_start * 512;
    out[t1_file_off..t1_file_off + t1.len()].copy_from_slice(&t1);

    out
}

#[test]
fn test_legacy_binary_doc_and_fallbacks() {
    let dir = temp_dir("legacy_doc");

    // 1. Real OLE2 CFB Word 97-2003 binary .doc (and extensionless sniff)
    let ansi = "Legacy Intro\r\u{0013} PAGE \u{0014}1\u{0015} HeaderA\u{0007}HeaderB\u{0007}\u{0007}Val1\u{0007}Val2\u{0007}\u{0007}\u{000C}";
    let utf16 = "Unicode π résumé\r";
    let ole_bytes = build_synthetic_ole_doc(ansi, utf16);

    let doc_path = dir.join("legacy.doc");
    std::fs::write(&doc_path, &ole_bytes).unwrap();
    let no_ext_path = dir.join("sniffed_ole_doc");
    std::fs::write(&no_ext_path, &ole_bytes).unwrap();

    assert_eq!(
        detect_format(doc_path.to_string_lossy().into(), None),
        DocumentFormat::Doc
    );
    assert_eq!(
        detect_format(no_ext_path.to_string_lossy().into(), None),
        DocumentFormat::Doc
    );

    let word_doc = parse_word_document(
        doc_path.to_string_lossy().into(),
        dir.join("img").to_string_lossy().into(),
    )
    .unwrap();
    assert_eq!(word_doc.metadata.format, DocumentFormat::Doc);
    assert!(matches!(word_doc.blocks[0], DocBlock::Paragraph { .. }));
    assert!(matches!(word_doc.blocks[1], DocBlock::Table { .. }));
    assert!(matches!(word_doc.blocks[2], DocBlock::Divider));
    if let DocBlock::Paragraph { ref runs } = word_doc.blocks[3] {
        assert!(runs[0].text.contains("Unicode π résumé"));
    } else {
        panic!("Expected trailing UTF-16LE paragraph");
    }

    let print_doc = parse_word_print_document(
        doc_path.to_string_lossy().into(),
        dir.join("img").to_string_lossy().into(),
    )
    .unwrap();
    assert!(print_doc.html_body.contains("Legacy Intro"));
    assert!(!print_doc.html_body.contains("PAGE"));
    assert!(print_doc.html_body.contains("class=\"doc-table default-grid\""));
    assert!(print_doc.html_body.contains("class=\"page-break\""));
    assert!(print_doc.html_body.contains("Unicode π résumé"));

    // 2. .doc file that is actually RTF
    let rtf_doc_path = dir.join("fake_rtf.doc");
    std::fs::write(&rtf_doc_path, r#"{\rtf1\ansi\pard RTF inside .doc\par}"#).unwrap();
    assert_eq!(
        detect_format(rtf_doc_path.to_string_lossy().into(), None),
        DocumentFormat::Rtf
    );
    let rtf_parsed = parse_word_document(
        rtf_doc_path.to_string_lossy().into(),
        dir.join("img").to_string_lossy().into(),
    )
    .unwrap();
    assert_eq!(rtf_parsed.blocks.len(), 1);

    // 3. .doc file that is actually HTML
    let html_doc_path = dir.join("html_export.doc");
    std::fs::write(
        &html_doc_path,
        "<html><body><p>Exported HTML paragraph</p></body></html>",
    )
    .unwrap();
    let html_parsed = parse_word_print_document(
        html_doc_path.to_string_lossy().into(),
        dir.join("img").to_string_lossy().into(),
    )
    .unwrap();
    assert!(html_parsed.html_body.contains("Exported HTML paragraph"));
}

#[test]
fn test_docx_table_banding_pg_borders_footnotes_and_math() {
    let dir = temp_dir("docx_extras");
    let docx_path = dir.join("extras.docx");
    let img_dir = dir.join("imgs");

    let styles = r#"<?xml version="1.0" encoding="UTF-8"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:style w:type="table" w:styleId="BlueGrid">
    <w:tblPr>
      <w:tblBorders>
        <w:top w:val="single" w:sz="4" w:color="1D4ED8"/>
        <w:bottom w:val="single" w:sz="4" w:color="1D4ED8"/>
        <w:insideH w:val="single" w:sz="4" w:color="93C5FD"/>
      </w:tblBorders>
    </w:tblPr>
    <w:tblStylePr w:type="firstRow">
      <w:rPr><w:b/><w:color w:val="FFFFFF"/></w:rPr>
      <w:tcPr><w:shd w:val="clear" w:fill="1D4ED8"/></w:tcPr>
    </w:tblStylePr>
    <w:tblStylePr w:type="band1Horz">
      <w:tcPr><w:shd w:val="clear" w:fill="EFF6FF"/></w:tcPr>
    </w:tblStylePr>
  </w:style>
</w:styles>"#;

    let footnotes = r#"<?xml version="1.0" encoding="UTF-8"?>
<w:footnotes xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:footnote w:type="separator" w:id="-1"><w:p><w:r><w:t>---</w:t></w:r></w:p></w:footnote>
  <w:footnote w:type="continuationSeparator" w:id="0"><w:p><w:r><w:t>...</w:t></w:r></w:p></w:footnote>
  <w:footnote w:id="1"><w:p><w:r><w:footnoteRef/><w:t>Verified audit note.</w:t></w:r></w:p></w:footnote>
</w:footnotes>"#;

    let doc_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<w:document
  xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
  xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math">
  <w:background w:color="FEF9C3"/>
  <w:body>
    <w:p>
      <w:r><w:t>Revenue claim</w:t><w:footnoteReference w:id="1"/></w:r>
    </w:p>
    <w:p>
      <w:r><w:t>Formula: </w:t></w:r>
      <m:oMath>
        <m:f><m:num><m:r><m:t>a</m:t></m:r></m:num><m:den><m:r><m:t>b</m:t></m:r></m:den></m:f>
        <m:r><m:t>+</m:t></m:r>
        <m:sSup><m:e><m:r><m:t>x</m:t></m:r></m:e><m:sup><m:r><m:t>2</m:t></m:r></m:sup></m:sSup>
      </m:oMath>
    </w:p>
    <m:oMathPara>
      <m:oMath><m:sSub><m:e><m:r><m:t>y</m:t></m:r></m:e><m:sub><m:r><m:t>0</m:t></m:r></m:sub></m:sSub></m:oMath>
    </m:oMathPara>
    <w:tbl>
      <w:tblPr>
        <w:tblStyle w:val="BlueGrid"/>
        <w:tblLook w:firstRow="1" w:noHBand="0"/>
      </w:tblPr>
      <w:tr><w:tc><w:p><w:r><w:t>Header</w:t></w:r></w:p></w:tc></w:tr>
      <w:tr><w:tc><w:p><w:r><w:t>BandRow1</w:t></w:r></w:p></w:tc></w:tr>
      <w:tr><w:tc><w:tcPr><w:shd w:fill="DCFCE7"/></w:tcPr><w:p><w:r><w:t>OverrideRow2</w:t></w:r></w:p></w:tc></w:tr>
    </w:tbl>
    <w:sectPr>
      <w:pgBorders>
        <w:top w:val="single" w:sz="12" w:color="1E3A8A"/>
        <w:left w:val="single" w:sz="8" w:color="1E3A8A"/>
      </w:pgBorders>
    </w:sectPr>
  </w:body>
</w:document>"#;

    write_zip(
        &docx_path,
        &[
            ("word/styles.xml", styles),
            ("word/footnotes.xml", footnotes),
            ("word/document.xml", doc_xml),
        ],
    );

    let print_doc = parse_word_print_document(
        docx_path.to_string_lossy().into(),
        img_dir.to_string_lossy().into(),
    )
    .unwrap();

    // Table style & banding + override
    assert!(print_doc.html_body.contains("background-color:#1D4ED8;"));
    assert!(print_doc.html_body.contains("color:#FFFFFF;"));
    assert!(print_doc.html_body.contains("background-color:#EFF6FF;"));
    assert!(print_doc.html_body.contains("background-color:#DCFCE7;"));

    // Page background & page borders
    assert!(print_doc.html_body.contains("data-page-bg=\"#FEF9C3\""));
    assert!(print_doc
        .html_body
        .contains("data-page-bdr-top=\"1.50pt solid #1E3A8A\""));
    assert!(print_doc
        .html_body
        .contains("data-page-bdr-left=\"1.00pt solid #1E3A8A\""));

    // Footnotes (skip separator, emit superscript ref + footnotes block)
    assert!(print_doc.html_body.contains("<sup class=\"docx-fn-ref\">1</sup>"));
    assert!(print_doc.html_body.contains("class=\"docx-footnotes\""));
    assert!(print_doc.html_body.contains("Verified audit note."));
    assert!(!print_doc.html_body.contains(">---<"));

    // OMML Math
    assert!(print_doc.html_body.contains("class=\"docx-math\""));
    assert!(print_doc.html_body.contains("<sup>2</sup>"));
    assert!(print_doc.html_body.contains("class=\"docx-math-block\""));
    assert!(print_doc.html_body.contains("<sub>0</sub>"));
}

#[test]
fn test_docx_vml_imagedata_line_behind_doc_and_fixed_cols() {
    let dir = temp_dir("docx_vml");
    let docx_path = dir.join("vml.docx");
    let img_dir = dir.join("imgs");

    let doc_rels = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rIdH1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml"/>
  <Relationship Id="rIdBg" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/watermark.png"/>
</Relationships>"#;

    let hdr_rels = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rIdVmlLogo" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/univ_crest.png"/>
</Relationships>"#;

    let header1 = r##"<?xml version="1.0" encoding="UTF-8"?>
<w:hdr
  xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
  xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"
  xmlns:v="urn:schemas-microsoft-com:vml"
  xmlns:o="urn:schemas-microsoft-com:office:office">
  <w:p>
    <w:r>
      <w:pict>
        <v:shape style="width:72pt;height:36pt;mso-position-horizontal:left">
          <v:imagedata r:id="rIdVmlLogo" o:title="Crest"/>
        </v:shape>
      </w:pict>
    </w:r>
    <w:r><w:t>University Letterhead</w:t></w:r>
  </w:p>
  <w:p>
    <w:r>
      <w:pict>
        <v:line strokecolor="#1E3A8A" strokeweight="1.5pt"/>
      </w:pict>
    </w:r>
  </w:p>
</w:hdr>"##;

    let doc_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<w:document
  xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
  xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"
  xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"
  xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <w:body>
    <w:p>
      <w:r>
        <w:drawing>
          <wp:anchor behindDoc="1">
            <wp:extent cx="914400" cy="914400"/>
            <wp:wrapNone/>
            <a:graphic><a:graphicData><a:blip r:embed="rIdBg"/></a:graphicData></a:graphic>
          </wp:anchor>
        </w:drawing>
      </w:r>
      <w:r><w:t>Foreground content</w:t></w:r>
    </w:p>
    <w:tbl>
      <w:tblGrid><w:gridCol w:w="2880"/><w:gridCol w:w="5760"/></w:tblGrid>
      <w:tr><w:tc><w:p><w:r><w:t>Col1</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>https://example.org/very/long/url/without/spaces</w:t></w:r></w:p></w:tc></w:tr>
    </w:tbl>
    <w:sectPr>
      <w:headerReference w:type="default" r:id="rIdH1"/>
    </w:sectPr>
  </w:body>
</w:document>"#;

    write_zip(
        &docx_path,
        &[
            ("word/_rels/document.xml.rels", doc_rels),
            ("word/_rels/header1.xml.rels", hdr_rels),
            ("word/header1.xml", header1),
            ("word/media/univ_crest.png", "PNG_CREST"),
            ("word/media/watermark.png", "PNG_WM"),
            ("word/document.xml", doc_xml),
        ],
    );

    let print_doc = parse_word_print_document(
        docx_path.to_string_lossy().into(),
        img_dir.to_string_lossy().into(),
    )
    .unwrap();

    let hdr = print_doc.header_html.as_deref().unwrap_or("");
    assert!(hdr.contains("word_media_univ_crest.png"));
    assert!(hdr.contains("width=\"96\" height=\"48\""));
    assert!(hdr.contains("float:left;margin:0 10pt 6pt 0;"));
    assert!(hdr.contains("border-top:1.50pt solid #1E3A8A"));
    assert!(img_dir.join("word_media_univ_crest.png").exists());

    assert!(print_doc.html_body.contains("word_media_watermark.png"));
    assert!(print_doc.html_body.contains("width=\"96\" height=\"96\""));
    assert!(print_doc
        .html_body
        .contains("position:absolute;left:0;top:0;z-index:0;pointer-events:none;"));
    assert!(print_doc.html_body.contains("class=\"doc-table fixed-cols\""));
}
