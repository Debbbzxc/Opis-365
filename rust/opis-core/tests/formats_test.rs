use std::fs::File;
use std::io::Write;
use std::path::PathBuf;

use opis_core::{
    detect_format, inspect_pdf, open_spreadsheet, open_text_document, parse_markdown_document,
    parse_presentation, parse_word_document, parse_word_print_document, search_pdf_text,
    unlock_pdf_to_path, DocBlock, DocumentFormat, OpisError, SyntaxKind,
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
    let slide1 = r#"<?xml version="1.0" encoding="UTF-8"?>
<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree>
    <p:sp><p:nvSpPr><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>Roadmap 2027</a:t></a:r></a:p></p:txBody></p:sp>
    <p:sp><p:nvSpPr><p:nvPr/></p:nvSpPr><p:txBody><a:p><a:r><a:t>Rust core engine shipping</a:t></a:r></a:p></p:txBody></p:sp>
  </p:spTree></p:cSld>
</p:sld>"#;
    let rels1 = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide" Target="../notesSlides/notesSlide1.xml"/>
</Relationships>"#;
    let notes1 = r#"<?xml version="1.0" encoding="UTF-8"?>
<p:notes xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree><p:sp><p:txBody><a:p><a:r><a:t>Mention memory safety.</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld>
</p:notes>"#;

    write_zip(
        &pptx_path,
        &[
            ("ppt/presentation.xml", "<p:presentation/>"),
            ("ppt/slides/slide1.xml", slide1),
            ("ppt/slides/_rels/slide1.xml.rels", rels1),
            ("ppt/notesSlides/notesSlide1.xml", notes1),
        ],
    );
    let pptx = parse_presentation(
        pptx_path.to_string_lossy().into(),
        dir.join("img").to_string_lossy().into(),
    )
    .unwrap();
    assert_eq!(pptx.slides.len(), 1);
    assert_eq!(pptx.slides[0].title.as_deref(), Some("Roadmap 2027"));
    assert_eq!(
        pptx.slides[0].notes.as_deref(),
        Some("Mention memory safety.")
    );

    let odp_path = dir.join("deck.odp");
    let odp_content = r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:presentation="urn:oasis:names:tc:opendocument:xmlns:presentation:1.0">
  <office:body><office:presentation>
    <draw:page draw:name="page1">
      <draw:frame><draw:text-box><text:p>Slide One</text:p></draw:text-box></draw:frame>
      <draw:frame><draw:text-box><text:p>Bullet point A</text:p></draw:text-box></draw:frame>
      <presentation:notes><draw:frame><draw:text-box><text:p>Speaker note 1</text:p></draw:text-box></draw:frame></presentation:notes>
    </draw:page>
  </office:presentation></office:body>
</office:document-content>"#;
    write_zip(
        &odp_path,
        &[
            ("mimetype", "application/vnd.oasis.opendocument.presentation"),
            ("content.xml", odp_content),
        ],
    );
    let odp = parse_presentation(
        odp_path.to_string_lossy().into(),
        dir.join("img2").to_string_lossy().into(),
    )
    .unwrap();
    assert_eq!(odp.slides.len(), 1);
    assert_eq!(odp.slides[0].title.as_deref(), Some("Slide One"));
    assert_eq!(odp.slides[0].notes.as_deref(), Some("Speaker note 1"));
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
