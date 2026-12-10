use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;
use zip::ZipArchive;

use crate::model::{DocumentCategory, DocumentFormat, DocumentMetadata, OpisError};

pub fn category_for_format(format: DocumentFormat) -> DocumentCategory {
    match format {
        DocumentFormat::Pdf => DocumentCategory::Pdf,
        DocumentFormat::Doc
        | DocumentFormat::Docx
        | DocumentFormat::Odt
        | DocumentFormat::Rtf => DocumentCategory::Word,
        DocumentFormat::Xlsx
        | DocumentFormat::Xls
        | DocumentFormat::Ods
        | DocumentFormat::Csv
        | DocumentFormat::Tsv => DocumentCategory::Spreadsheet,
        DocumentFormat::Pptx | DocumentFormat::Odp => DocumentCategory::Presentation,
        DocumentFormat::Txt
        | DocumentFormat::Md
        | DocumentFormat::Json
        | DocumentFormat::Xml
        | DocumentFormat::Log => DocumentCategory::Text,
        DocumentFormat::Unknown => DocumentCategory::Unknown,
    }
}

pub fn mime_for_format(format: DocumentFormat) -> &'static str {
    match format {
        DocumentFormat::Pdf => "application/pdf",
        DocumentFormat::Doc => "application/msword",
        DocumentFormat::Docx => {
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
        }
        DocumentFormat::Odt => "application/vnd.oasis.opendocument.text",
        DocumentFormat::Rtf => "application/rtf",
        DocumentFormat::Xlsx => {
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
        }
        DocumentFormat::Xls => "application/vnd.ms-excel",
        DocumentFormat::Ods => "application/vnd.oasis.opendocument.spreadsheet",
        DocumentFormat::Csv => "text/csv",
        DocumentFormat::Tsv => "text/tab-separated-values",
        DocumentFormat::Pptx => {
            "application/vnd.openxmlformats-officedocument.presentationml.presentation"
        }
        DocumentFormat::Odp => "application/vnd.oasis.opendocument.presentation",
        DocumentFormat::Txt => "text/plain",
        DocumentFormat::Md => "text/markdown",
        DocumentFormat::Json => "application/json",
        DocumentFormat::Xml => "application/xml",
        DocumentFormat::Log => "text/plain",
        DocumentFormat::Unknown => "application/octet-stream",
    }
}

pub fn format_from_extension(ext: &str) -> DocumentFormat {
    match ext.to_ascii_lowercase().as_str() {
        "pdf" => DocumentFormat::Pdf,
        "doc" => DocumentFormat::Doc,
        "docx" => DocumentFormat::Docx,
        "odt" => DocumentFormat::Odt,
        "rtf" => DocumentFormat::Rtf,
        "xlsx" => DocumentFormat::Xlsx,
        "xls" => DocumentFormat::Xls,
        "ods" => DocumentFormat::Ods,
        "csv" => DocumentFormat::Csv,
        "tsv" => DocumentFormat::Tsv,
        "pptx" => DocumentFormat::Pptx,
        "odp" => DocumentFormat::Odp,
        "txt" => DocumentFormat::Txt,
        "md" | "markdown" => DocumentFormat::Md,
        "json" => DocumentFormat::Json,
        "xml" => DocumentFormat::Xml,
        "log" => DocumentFormat::Log,
        _ => DocumentFormat::Unknown,
    }
}

pub fn format_from_mime(mime: &str) -> DocumentFormat {
    let base = mime.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    match base.as_str() {
        "application/pdf" => DocumentFormat::Pdf,
        "application/msword" => DocumentFormat::Doc,
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document" => {
            DocumentFormat::Docx
        }
        "application/vnd.oasis.opendocument.text" => DocumentFormat::Odt,
        "application/rtf" | "text/rtf" => DocumentFormat::Rtf,
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" => {
            DocumentFormat::Xlsx
        }
        "application/vnd.ms-excel" => DocumentFormat::Xls,
        "application/vnd.oasis.opendocument.spreadsheet" => DocumentFormat::Ods,
        "text/csv" | "text/comma-separated-values" | "application/csv" => DocumentFormat::Csv,
        "text/tab-separated-values" | "text/tsv" => DocumentFormat::Tsv,
        "application/vnd.openxmlformats-officedocument.presentationml.presentation" => {
            DocumentFormat::Pptx
        }
        "application/vnd.oasis.opendocument.presentation" => DocumentFormat::Odp,
        "text/markdown" | "text/x-markdown" => DocumentFormat::Md,
        "application/json" | "text/json" => DocumentFormat::Json,
        "application/xml" | "text/xml" => DocumentFormat::Xml,
        "text/x-log" => DocumentFormat::Log,
        "text/plain" => DocumentFormat::Txt,
        _ => DocumentFormat::Unknown,
    }
}

pub fn detect_format_impl(path: &str, mime_hint: Option<&str>) -> DocumentFormat {
    let p = Path::new(path);
    let ext_format = p
        .extension()
        .and_then(|e| e.to_str())
        .map(format_from_extension)
        .unwrap_or(DocumentFormat::Unknown);

    // Sniff magic bytes when file exists
    if let Ok(mut f) = File::open(p) {
        let mut header = [0u8; 64];
        if let Ok(n) = f.read(&mut header) {
            let head = &header[..n];
            if head.starts_with(b"%PDF-") {
                return DocumentFormat::Pdf;
            }
            if head.starts_with(b"{\\rtf") {
                return DocumentFormat::Rtf;
            }
            // ZIP container: distinguish DOCX/XLSX/PPTX/ODT/ODS/ODP
            if head.starts_with(b"PK\x03\x04") || head.starts_with(b"PK\x05\x06") {
                if let Some(zip_fmt) = sniff_zip_format(p) {
                    return zip_fmt;
                }
            }
            // OLE/CFB compound document (.doc, .xls, or encrypted OOXML)
            if head.starts_with(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]) {
                if crate::word::ole_cfb_has_stream(p, "WordDocument") {
                    return DocumentFormat::Doc;
                }
                if ext_format != DocumentFormat::Unknown {
                    return ext_format;
                }
                if let Some(m) = mime_hint {
                    let mf = format_from_mime(m);
                    if mf != DocumentFormat::Unknown {
                        return mf;
                    }
                }
                return DocumentFormat::Xls;
            }
        }
    }

    if ext_format != DocumentFormat::Unknown {
        return ext_format;
    }

    if let Some(m) = mime_hint {
        let mf = format_from_mime(m);
        if mf != DocumentFormat::Unknown {
            return mf;
        }
    }

    // Content heuristic for text formats without extension
    if let Ok(mut f) = File::open(p) {
        let mut buf = [0u8; 512];
        if let Ok(n) = f.read(&mut buf) {
            let sample = String::from_utf8_lossy(&buf[..n]);
            let trimmed = sample.trim_start();
            if trimmed.starts_with('{') || trimmed.starts_with('[') {
                return DocumentFormat::Json;
            }
            if trimmed.starts_with("<?xml") || trimmed.starts_with('<') {
                return DocumentFormat::Xml;
            }
            if !buf[..n].contains(&0) {
                return DocumentFormat::Txt;
            }
        }
    }

    DocumentFormat::Unknown
}

fn sniff_zip_format(path: &Path) -> Option<DocumentFormat> {
    let file = File::open(path).ok()?;
    let mut archive = ZipArchive::new(BufReader::new(file)).ok()?;

    if let Ok(mut mime_entry) = archive.by_name("mimetype") {
        let mut s = String::new();
        if mime_entry.read_to_string(&mut s).is_ok() {
            let trimmed = s.trim();
            if trimmed == "application/vnd.oasis.opendocument.text" {
                return Some(DocumentFormat::Odt);
            }
            if trimmed == "application/vnd.oasis.opendocument.spreadsheet" {
                return Some(DocumentFormat::Ods);
            }
            if trimmed == "application/vnd.oasis.opendocument.presentation" {
                return Some(DocumentFormat::Odp);
            }
        }
    }

    for i in 0..archive.len() {
        if let Ok(entry) = archive.by_index(i) {
            let name = entry.name();
            if name == "word/document.xml" {
                return Some(DocumentFormat::Docx);
            }
            if name == "xl/workbook.xml" {
                return Some(DocumentFormat::Xlsx);
            }
            if name == "ppt/presentation.xml" {
                return Some(DocumentFormat::Pptx);
            }
        }
    }
    None
}

pub fn is_ole_cfb_file(path: &Path) -> bool {
    if let Ok(mut f) = File::open(path) {
        let mut head = [0u8; 8];
        if let Ok(n) = f.read(&mut head) {
            return n == 8 && head == [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
        }
    }
    false
}

pub fn base_metadata(path: &str, mime_hint: Option<&str>) -> Result<DocumentMetadata, OpisError> {
    let p = Path::new(path);
    let meta = std::fs::metadata(p)?;
    let format = detect_format_impl(path, mime_hint);
    let file_name = p
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Document")
        .to_string();
    Ok(DocumentMetadata {
        format,
        category: category_for_format(format),
        file_name,
        file_size_bytes: meta.len(),
        mime_type: mime_for_format(format).to_string(),
        title: None,
        author: None,
        page_or_sheet_count: None,
        word_or_row_count: None,
        is_encrypted: false,
    })
}
