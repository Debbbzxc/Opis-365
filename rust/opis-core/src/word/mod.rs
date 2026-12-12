mod doc_legacy;
mod docx;
mod docx_math;
mod docx_print;
mod docx_render;
mod docx_styles;
mod docx_table;
mod html;
mod odt;
mod odt_print;
mod rtf;

pub use doc_legacy::ole_cfb_has_stream;

use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use quick_xml::events::Event;
use quick_xml::Reader;
use zip::ZipArchive;

use crate::detect::base_metadata;
use crate::model::{
    DocBlock, DocumentFormat, DocumentMetadata, OpisError, PrintDocument, TextRun, WordDocument,
};

pub fn parse_word_document_impl(
    path: &str,
    image_cache_dir: &str,
) -> Result<WordDocument, OpisError> {
    let mut meta = base_metadata(path, None)?;
    match meta.format {
        DocumentFormat::Doc => doc_legacy::parse_doc(path, &mut meta),
        DocumentFormat::Docx => docx::parse_docx(path, image_cache_dir, &mut meta),
        DocumentFormat::Odt => odt::parse_odt(path, image_cache_dir, &mut meta),
        DocumentFormat::Rtf => rtf::parse_rtf(path, &mut meta),
        other => Err(OpisError::UnsupportedFormat {
            detail: format!("Expected Word/RTF format, got {other:?}"),
        }),
    }
}

pub fn parse_word_print_document_impl(
    path: &str,
    image_cache_dir: &str,
) -> Result<PrintDocument, OpisError> {
    let mut meta = base_metadata(path, None)?;
    match meta.format {
        DocumentFormat::Doc => doc_legacy::parse_doc_print(path, image_cache_dir, &mut meta),
        DocumentFormat::Docx => docx_print::parse_docx_print(path, image_cache_dir, &mut meta),
        DocumentFormat::Odt => odt_print::parse_odt_print(path, image_cache_dir, &mut meta),
        DocumentFormat::Rtf => {
            let doc = rtf::parse_rtf(path, &mut meta)?;
            Ok(html::word_doc_to_print_doc(doc, image_cache_dir))
        }
        other => Err(OpisError::UnsupportedFormat {
            detail: format!("Expected Word/RTF format, got {other:?}"),
        }),
    }
}

pub(super) fn local_name(bytes: &[u8]) -> &[u8] {
    match bytes.iter().rposition(|&b| b == b':') {
        Some(pos) => &bytes[pos + 1..],
        None => bytes,
    }
}

pub(super) fn attr_value(
    e: &quick_xml::events::BytesStart<'_>,
    target_local: &[u8],
) -> Option<String> {
    for attr in e.attributes().flatten() {
        if local_name(attr.key.as_ref()) == target_local {
            if let Ok(v) = attr.unescape_value() {
                return Some(v.into_owned());
            }
        }
    }
    None
}

pub(super) fn read_zip_entry_string(
    archive: &mut ZipArchive<BufReader<File>>,
    name: &str,
) -> Option<String> {
    crate::zip_safe::read_zip_string_limited(archive, name, crate::zip_safe::MAX_ZIP_TEXT_BYTES)
}

pub(super) fn extract_zip_media(
    archive: &mut ZipArchive<BufReader<File>>,
    zip_path: &str,
    out_dir: &Path,
) -> Option<String> {
    {
        let entry = archive.by_name(zip_path).ok()?;
        if entry.size() > crate::zip_safe::MAX_ZIP_MEDIA_BYTES {
            return None;
        }
    }
    std::fs::create_dir_all(out_dir).ok()?;
    let safe_name = zip_path.replace(['/', '\\'], "_");
    let dest = out_dir.join(safe_name);
    if !crate::zip_safe::write_zip_entry_limited(
        archive,
        zip_path,
        &dest,
        crate::zip_safe::MAX_ZIP_MEDIA_BYTES,
    ) {
        return None;
    }
    Some(dest.to_string_lossy().into_owned())
}

pub(super) fn count_words(blocks: &[DocBlock]) -> u64 {
    let mut count = 0u64;
    for b in blocks {
        match b {
            DocBlock::Heading { runs, .. }
            | DocBlock::Paragraph { runs }
            | DocBlock::ListItem { runs, .. }
            | DocBlock::Quote { runs } => {
                for r in runs {
                    count += r.text.split_whitespace().count() as u64;
                }
            }
            DocBlock::CodeBlock { code, .. } => {
                count += code.split_whitespace().count() as u64;
            }
            DocBlock::Table { headers, rows } => {
                for h in headers {
                    count += h.split_whitespace().count() as u64;
                }
                for row in rows {
                    for c in &row.cells {
                        count += c.split_whitespace().count() as u64;
                    }
                }
            }
            DocBlock::Image { .. } | DocBlock::Divider => {}
        }
    }
    count
}

pub(super) fn plain_text_from_runs(runs: &[TextRun]) -> String {
    let mut out = String::new();
    for r in runs {
        out.push_str(&r.text);
    }
    out.trim().to_string()
}

pub(super) fn merge_adjacent_runs(runs: Vec<TextRun>) -> Vec<TextRun> {
    let mut out: Vec<TextRun> = Vec::new();
    for r in runs {
        if r.text.is_empty() {
            continue;
        }
        if let Some(last) = out.last_mut() {
            if last.bold == r.bold
                && last.italic == r.italic
                && last.underline == r.underline
                && last.strikethrough == r.strikethrough
                && last.code == r.code
                && last.link_url == r.link_url
                && last.color_hex == r.color_hex
            {
                last.text.push_str(&r.text);
                continue;
            }
        }
        out.push(r);
    }
    out
}

pub(super) fn parse_dublin_core(xml: &str, meta: &mut DocumentMetadata) {
    let mut reader = Reader::from_str(xml);
    let mut cur_tag = String::new();
    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => {
                cur_tag = String::from_utf8_lossy(local_name(e.name().as_ref())).into_owned();
            }
            Ok(Event::Text(e)) => {
                if let Ok(t) = e.unescape() {
                    let v = t.trim().to_string();
                    if !v.is_empty() {
                        if cur_tag == "title" && meta.title.is_none() {
                            meta.title = Some(v);
                        } else if (cur_tag == "creator" || cur_tag == "initial-creator")
                            && meta.author.is_none()
                        {
                            meta.author = Some(v);
                        }
                    }
                }
            }
            Ok(Event::End(_)) => cur_tag.clear(),
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
}
