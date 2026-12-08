use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

use encoding_rs::WINDOWS_1252;
use quick_xml::events::Event;
use quick_xml::Reader;
use zip::ZipArchive;

use crate::detect::{base_metadata, is_ole_cfb_file};
use crate::model::{
    DocBlock, DocumentFormat, DocumentMetadata, OpisError, OutlineItem, PrintDocument, TableRow,
    TextRun, WordDocument,
};

pub fn parse_word_document_impl(
    path: &str,
    image_cache_dir: &str,
) -> Result<WordDocument, OpisError> {
    let mut meta = base_metadata(path, None)?;
    match meta.format {
        DocumentFormat::Docx => parse_docx(path, image_cache_dir, &mut meta),
        DocumentFormat::Odt => parse_odt(path, image_cache_dir, &mut meta),
        DocumentFormat::Rtf => parse_rtf(path, &mut meta),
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
        DocumentFormat::Docx => parse_docx_print(path, image_cache_dir, &mut meta),
        DocumentFormat::Odt => {
            let doc = parse_odt(path, image_cache_dir, &mut meta)?;
            Ok(word_doc_to_print_doc(doc, image_cache_dir))
        }
        DocumentFormat::Rtf => {
            let doc = parse_rtf(path, &mut meta)?;
            Ok(word_doc_to_print_doc(doc, image_cache_dir))
        }
        other => Err(OpisError::UnsupportedFormat {
            detail: format!("Expected Word/RTF format, got {other:?}"),
        }),
    }
}

fn local_name(bytes: &[u8]) -> &[u8] {
    match bytes.iter().rposition(|&b| b == b':') {
        Some(pos) => &bytes[pos + 1..],
        None => bytes,
    }
}

fn attr_value(e: &quick_xml::events::BytesStart<'_>, target_local: &[u8]) -> Option<String> {
    for attr in e.attributes().flatten() {
        if local_name(attr.key.as_ref()) == target_local {
            if let Ok(v) = attr.unescape_value() {
                return Some(v.into_owned());
            }
        }
    }
    None
}

fn read_zip_entry_string(archive: &mut ZipArchive<BufReader<File>>, name: &str) -> Option<String> {
    let mut entry = archive.by_name(name).ok()?;
    let mut s = String::new();
    entry.read_to_string(&mut s).ok()?;
    Some(s)
}

fn extract_zip_media(
    archive: &mut ZipArchive<BufReader<File>>,
    zip_path: &str,
    out_dir: &Path,
) -> Option<String> {
    let mut entry = archive.by_name(zip_path).ok()?;
    if entry.size() > 20 * 1024 * 1024 {
        return None;
    }
    std::fs::create_dir_all(out_dir).ok()?;
    let safe_name = zip_path.replace(['/', '\\'], "_");
    let dest = out_dir.join(safe_name);
    let mut out = File::create(&dest).ok()?;
    std::io::copy(&mut entry, &mut out).ok()?;
    Some(dest.to_string_lossy().into_owned())
}

fn count_words(blocks: &[DocBlock]) -> u64 {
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

fn plain_text_from_runs(runs: &[TextRun]) -> String {
    let mut out = String::new();
    for r in runs {
        out.push_str(&r.text);
    }
    out.trim().to_string()
}

fn merge_adjacent_runs(runs: Vec<TextRun>) -> Vec<TextRun> {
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

fn parse_docx(
    path: &str,
    image_cache_dir: &str,
    meta: &mut DocumentMetadata,
) -> Result<WordDocument, OpisError> {
    let p = Path::new(path);
    if is_ole_cfb_file(p) {
        meta.is_encrypted = true;
        return Err(OpisError::PasswordRequired);
    }

    let file = File::open(p)?;
    let mut archive = ZipArchive::new(BufReader::new(file)).map_err(|e| OpisError::ParseError {
        detail: format!("Invalid DOCX archive: {e}"),
    })?;

    if let Some(core_xml) = read_zip_entry_string(&mut archive, "docProps/core.xml") {
        parse_dublin_core(&core_xml, meta);
    }

    let mut rel_targets: HashMap<String, (String, bool)> = HashMap::new(); // id -> (target, is_image)
    if let Some(rels_xml) = read_zip_entry_string(&mut archive, "word/_rels/document.xml.rels") {
        let mut r_reader = Reader::from_str(&rels_xml);
        loop {
            match r_reader.read_event() {
                Ok(Event::Empty(ref e)) | Ok(Event::Start(ref e)) => {
                    if local_name(e.name().as_ref()) == b"Relationship" {
                        let id = attr_value(e, b"Id").unwrap_or_default();
                        let target = attr_value(e, b"Target").unwrap_or_default();
                        let rel_type = attr_value(e, b"Type").unwrap_or_default();
                        let is_img = rel_type.ends_with("/image");
                        if !id.is_empty() && !target.is_empty() {
                            rel_targets.insert(id, (target, is_img));
                        }
                    }
                }
                Ok(Event::Eof) => break,
                Err(_) => break,
                _ => {}
            }
        }
    }

    let doc_xml =
        read_zip_entry_string(&mut archive, "word/document.xml").ok_or_else(|| {
            OpisError::ParseError {
                detail: "Missing word/document.xml".to_string(),
            }
        })?;

    let cache_path = Path::new(image_cache_dir);
    let mut blocks: Vec<DocBlock> = Vec::new();
    let mut outline: Vec<OutlineItem> = Vec::new();
    let mut list_counters: HashMap<u8, u32> = HashMap::new();

    #[derive(Default)]
    struct RunStyle {
        bold: bool,
        italic: bool,
        underline: bool,
        strike: bool,
        color_hex: Option<String>,
    }

    let mut reader = Reader::from_str(&doc_xml);
    let mut in_table = false;
    let mut table_rows: Vec<Vec<String>> = Vec::new();
    let mut cur_row: Vec<String> = Vec::new();
    let mut in_cell = false;
    let mut cur_cell_text = String::new();

    let mut in_para = false;
    let mut para_style: Option<String> = None;
    let mut is_list = false;
    let mut list_depth: u8 = 0;
    let mut para_runs: Vec<TextRun> = Vec::new();
    let mut para_images: Vec<String> = Vec::new();

    let mut in_run = false;
    let mut in_rpr = false;
    let mut run_style = RunStyle::default();
    let mut in_text = false;
    let mut cur_link: Option<String> = None;

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => {
                let ln = local_name(e.name().as_ref()).to_vec();
                match ln.as_slice() {
                    b"tbl" if !in_table => {
                        in_table = true;
                        table_rows.clear();
                    }
                    b"tr" if in_table => {
                        cur_row.clear();
                    }
                    b"tc" if in_table => {
                        in_cell = true;
                        cur_cell_text.clear();
                    }
                    b"p" => {
                        in_para = true;
                        para_style = None;
                        is_list = false;
                        list_depth = 0;
                        para_runs.clear();
                        para_images.clear();
                    }
                    b"pStyle" if in_para => {
                        para_style = attr_value(e, b"val");
                    }
                    b"numPr" if in_para => {
                        is_list = true;
                    }
                    b"ilvl" if in_para && is_list => {
                        if let Some(v) = attr_value(e, b"val").and_then(|s| s.parse::<u8>().ok()) {
                            list_depth = v;
                        }
                    }
                    b"hyperlink" if in_para => {
                        if let Some(rid) = attr_value(e, b"id") {
                            if let Some((target, false)) = rel_targets.get(&rid) {
                                cur_link = Some(target.clone());
                            }
                        }
                    }
                    b"r" if in_para => {
                        in_run = true;
                        run_style = RunStyle::default();
                    }
                    b"rPr" if in_run => {
                        in_rpr = true;
                    }
                    b"b" if in_rpr => {
                        run_style.bold = attr_value(e, b"val").as_deref() != Some("0");
                    }
                    b"i" if in_rpr => {
                        run_style.italic = attr_value(e, b"val").as_deref() != Some("0");
                    }
                    b"u" if in_rpr => {
                        run_style.underline = attr_value(e, b"val").as_deref() != Some("none");
                    }
                    b"strike" if in_rpr => {
                        run_style.strike = attr_value(e, b"val").as_deref() != Some("0");
                    }
                    b"color" if in_rpr => {
                        if let Some(v) = attr_value(e, b"val") {
                            if v != "auto" && v.len() == 6 {
                                run_style.color_hex = Some(format!("#{v}"));
                            }
                        }
                    }
                    b"t" | b"delText" if in_run => {
                        in_text = true;
                    }
                    b"blip" if in_para => {
                        if let Some(rid) = attr_value(e, b"embed") {
                            if let Some((target, true)) = rel_targets.get(&rid) {
                                let zip_path = if target.starts_with("word/") {
                                    target.clone()
                                } else {
                                    format!("word/{}", target.trim_start_matches('/'))
                                };
                                if let Some(saved) =
                                    extract_zip_media(&mut archive, &zip_path, cache_path)
                                {
                                    para_images.push(saved);
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(ref e)) => {
                let ln = local_name(e.name().as_ref()).to_vec();
                match ln.as_slice() {
                    b"pStyle" if in_para => {
                        para_style = attr_value(e, b"val");
                    }
                    b"ilvl" if in_para => {
                        if let Some(v) = attr_value(e, b"val").and_then(|s| s.parse::<u8>().ok()) {
                            list_depth = v;
                        }
                    }
                    b"b" if in_rpr => {
                        run_style.bold = attr_value(e, b"val").as_deref() != Some("0");
                    }
                    b"i" if in_rpr => {
                        run_style.italic = attr_value(e, b"val").as_deref() != Some("0");
                    }
                    b"u" if in_rpr => {
                        run_style.underline = attr_value(e, b"val").as_deref() != Some("none");
                    }
                    b"strike" if in_rpr => {
                        run_style.strike = attr_value(e, b"val").as_deref() != Some("0");
                    }
                    b"color" if in_rpr => {
                        if let Some(v) = attr_value(e, b"val") {
                            if v != "auto" && v.len() == 6 {
                                run_style.color_hex = Some(format!("#{v}"));
                            }
                        }
                    }
                    b"tab" if in_run => {
                        if in_cell {
                            cur_cell_text.push(' ');
                        } else {
                            para_runs.push(TextRun {
                                text: "    ".to_string(),
                                bold: run_style.bold,
                                italic: run_style.italic,
                                underline: run_style.underline,
                                strikethrough: run_style.strike,
                                code: false,
                                link_url: cur_link.clone(),
                                color_hex: run_style.color_hex.clone(),
                            });
                        }
                    }
                    b"br" if in_run => {
                        if in_cell {
                            cur_cell_text.push('\n');
                        } else {
                            para_runs.push(TextRun {
                                text: "\n".to_string(),
                                bold: false,
                                italic: false,
                                underline: false,
                                strikethrough: false,
                                code: false,
                                link_url: None,
                                color_hex: None,
                            });
                        }
                    }
                    b"blip" if in_para => {
                        if let Some(rid) = attr_value(e, b"embed") {
                            if let Some((target, true)) = rel_targets.get(&rid) {
                                let zip_path = if target.starts_with("word/") {
                                    target.clone()
                                } else {
                                    format!("word/{}", target.trim_start_matches('/'))
                                };
                                if let Some(saved) =
                                    extract_zip_media(&mut archive, &zip_path, cache_path)
                                {
                                    para_images.push(saved);
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(e)) => {
                if in_text && in_run {
                    if let Ok(t) = e.unescape() {
                        let s = t.into_owned();
                        if in_cell {
                            cur_cell_text.push_str(&s);
                        } else {
                            para_runs.push(TextRun {
                                text: s,
                                bold: run_style.bold,
                                italic: run_style.italic,
                                underline: run_style.underline,
                                strikethrough: run_style.strike,
                                code: false,
                                link_url: cur_link.clone(),
                                color_hex: run_style.color_hex.clone(),
                            });
                        }
                    }
                }
            }
            Ok(Event::End(ref e)) => {
                let ln = local_name(e.name().as_ref()).to_vec();
                match ln.as_slice() {
                    b"t" | b"delText" => in_text = false,
                    b"rPr" => in_rpr = false,
                    b"r" => in_run = false,
                    b"hyperlink" => cur_link = None,
                    b"p" if in_para => {
                        in_para = false;
                        if in_cell {
                            if !cur_cell_text.is_empty() && !cur_cell_text.ends_with('\n') {
                                cur_cell_text.push('\n');
                            }
                        } else {
                            let merged = merge_adjacent_runs(std::mem::take(&mut para_runs));
                            let heading_level = para_style.as_deref().and_then(|st| {
                                let lower = st.to_ascii_lowercase();
                                if lower == "title" {
                                    Some(1u8)
                                } else if lower == "subtitle" {
                                    Some(2u8)
                                } else if let Some(num) = lower.strip_prefix("heading") {
                                    num.trim().parse::<u8>().ok().map(|n| n.clamp(1, 6))
                                } else {
                                    None
                                }
                            });
                            let plain = plain_text_from_runs(&merged);

                            if !merged.is_empty() {
                                if let Some(lvl) = heading_level {
                                    let idx = blocks.len() as u32;
                                    let anchor = format!("h_{idx}");
                                    if !plain.is_empty() {
                                        outline.push(OutlineItem {
                                            title: plain,
                                            level: lvl,
                                            target_index: idx,
                                        });
                                    }
                                    blocks.push(DocBlock::Heading {
                                        level: lvl,
                                        runs: merged,
                                        anchor_id: anchor,
                                    });
                                } else if is_list {
                                    let cnt = list_counters.entry(list_depth).or_insert(0);
                                    *cnt += 1;
                                    blocks.push(DocBlock::ListItem {
                                        ordered: false,
                                        index: *cnt,
                                        depth: list_depth,
                                        runs: merged,
                                    });
                                } else if para_style
                                    .as_deref()
                                    .map(|s| s.to_ascii_lowercase().contains("quote"))
                                    .unwrap_or(false)
                                {
                                    blocks.push(DocBlock::Quote { runs: merged });
                                } else {
                                    blocks.push(DocBlock::Paragraph { runs: merged });
                                }
                            }
                            for img_path in para_images.drain(..) {
                                blocks.push(DocBlock::Image {
                                    file_path: img_path,
                                    caption: None,
                                });
                            }
                        }
                    }
                    b"tc" if in_table && in_cell => {
                        in_cell = false;
                        cur_row.push(cur_cell_text.trim().to_string());
                    }
                    b"tr" if in_table => {
                        if !cur_row.is_empty() {
                            table_rows.push(std::mem::take(&mut cur_row));
                        }
                    }
                    b"tbl" if in_table => {
                        in_table = false;
                        if !table_rows.is_empty() {
                            let headers = table_rows.remove(0);
                            let rows = table_rows
                                .drain(..)
                                .map(|cells| TableRow { cells })
                                .collect();
                            blocks.push(DocBlock::Table { headers, rows });
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => {
                return Err(OpisError::ParseError {
                    detail: format!("DOCX XML parse error: {e}"),
                })
            }
            _ => {}
        }
    }

    meta.word_or_row_count = Some(count_words(&blocks));
    Ok(WordDocument {
        metadata: meta.clone(),
        blocks,
        outline,
    })
}

fn parse_dublin_core(xml: &str, meta: &mut DocumentMetadata) {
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

fn parse_odt(
    path: &str,
    image_cache_dir: &str,
    meta: &mut DocumentMetadata,
) -> Result<WordDocument, OpisError> {
    let file = File::open(path)?;
    let mut archive = ZipArchive::new(BufReader::new(file)).map_err(|e| OpisError::ParseError {
        detail: format!("Invalid ODT archive: {e}"),
    })?;

    if let Some(manifest) = read_zip_entry_string(&mut archive, "META-INF/manifest.xml") {
        if manifest.contains("encryption-data") {
            meta.is_encrypted = true;
            return Err(OpisError::PasswordRequired);
        }
    }

    if let Some(meta_xml) = read_zip_entry_string(&mut archive, "meta.xml") {
        parse_dublin_core(&meta_xml, meta);
    }

    let content_xml =
        read_zip_entry_string(&mut archive, "content.xml").ok_or_else(|| OpisError::ParseError {
            detail: "Missing content.xml in ODT".to_string(),
        })?;

    let cache_path = Path::new(image_cache_dir);
    let mut reader = Reader::from_str(&content_xml);
    let mut blocks: Vec<DocBlock> = Vec::new();
    let mut outline: Vec<OutlineItem> = Vec::new();

    let mut in_table = false;
    let mut table_rows: Vec<Vec<String>> = Vec::new();
    let mut cur_row: Vec<String> = Vec::new();
    let mut in_cell = false;
    let mut cur_cell_text = String::new();

    let mut list_depth: u8 = 0;
    let mut in_para = false;
    let mut heading_level: Option<u8> = None;
    let mut para_runs: Vec<TextRun> = Vec::new();
    let mut cur_link: Option<String> = None;

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => {
                let ln = local_name(e.name().as_ref()).to_vec();
                match ln.as_slice() {
                    b"table" => {
                        in_table = true;
                        table_rows.clear();
                    }
                    b"table-row" if in_table => cur_row.clear(),
                    b"table-cell" if in_table => {
                        in_cell = true;
                        cur_cell_text.clear();
                    }
                    b"list" => {
                        list_depth = list_depth.saturating_add(1);
                    }
                    b"h" => {
                        in_para = true;
                        heading_level = attr_value(e, b"outline-level")
                            .and_then(|s| s.parse::<u8>().ok())
                            .map(|n| n.clamp(1, 6))
                            .or(Some(1));
                        para_runs.clear();
                    }
                    b"p" => {
                        in_para = true;
                        heading_level = None;
                        para_runs.clear();
                    }
                    b"a" if in_para => {
                        cur_link = attr_value(e, b"href");
                    }
                    b"image" => {
                        if let Some(href) = attr_value(e, b"href") {
                            if let Some(saved) = extract_zip_media(&mut archive, &href, cache_path)
                            {
                                blocks.push(DocBlock::Image {
                                    file_path: saved,
                                    caption: None,
                                });
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(ref e)) => {
                let ln = local_name(e.name().as_ref()).to_vec();
                match ln.as_slice() {
                    b"s" if in_para => {
                        let c = attr_value(e, b"c")
                            .and_then(|s| s.parse::<usize>().ok())
                            .unwrap_or(1)
                            .min(32);
                        let spaces = " ".repeat(c);
                        if in_cell {
                            cur_cell_text.push_str(&spaces);
                        } else {
                            para_runs.push(TextRun {
                                text: spaces,
                                bold: false,
                                italic: false,
                                underline: false,
                                strikethrough: false,
                                code: false,
                                link_url: cur_link.clone(),
                                color_hex: None,
                            });
                        }
                    }
                    b"tab" if in_para => {
                        if in_cell {
                            cur_cell_text.push(' ');
                        } else {
                            para_runs.push(TextRun {
                                text: "    ".to_string(),
                                bold: false,
                                italic: false,
                                underline: false,
                                strikethrough: false,
                                code: false,
                                link_url: cur_link.clone(),
                                color_hex: None,
                            });
                        }
                    }
                    b"line-break" if in_para => {
                        if in_cell {
                            cur_cell_text.push('\n');
                        } else {
                            para_runs.push(TextRun {
                                text: "\n".to_string(),
                                bold: false,
                                italic: false,
                                underline: false,
                                strikethrough: false,
                                code: false,
                                link_url: None,
                                color_hex: None,
                            });
                        }
                    }
                    b"image" => {
                        if let Some(href) = attr_value(e, b"href") {
                            if let Some(saved) = extract_zip_media(&mut archive, &href, cache_path)
                            {
                                blocks.push(DocBlock::Image {
                                    file_path: saved,
                                    caption: None,
                                });
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(e)) => {
                if in_para {
                    if let Ok(t) = e.unescape() {
                        let s = t.into_owned();
                        if in_cell {
                            cur_cell_text.push_str(&s);
                        } else {
                            para_runs.push(TextRun {
                                text: s,
                                bold: false,
                                italic: false,
                                underline: false,
                                strikethrough: false,
                                code: false,
                                link_url: cur_link.clone(),
                                color_hex: None,
                            });
                        }
                    }
                }
            }
            Ok(Event::End(ref e)) => {
                let ln = local_name(e.name().as_ref()).to_vec();
                match ln.as_slice() {
                    b"a" => cur_link = None,
                    b"h" | b"p" if in_para => {
                        in_para = false;
                        if in_cell {
                            if !cur_cell_text.is_empty() && !cur_cell_text.ends_with('\n') {
                                cur_cell_text.push('\n');
                            }
                        } else {
                            let merged = merge_adjacent_runs(std::mem::take(&mut para_runs));
                            if !merged.is_empty() {
                                if let Some(lvl) = heading_level.take() {
                                    let idx = blocks.len() as u32;
                                    let plain = plain_text_from_runs(&merged);
                                    if !plain.is_empty() {
                                        outline.push(OutlineItem {
                                            title: plain,
                                            level: lvl,
                                            target_index: idx,
                                        });
                                    }
                                    blocks.push(DocBlock::Heading {
                                        level: lvl,
                                        runs: merged,
                                        anchor_id: format!("h_{idx}"),
                                    });
                                } else if list_depth > 0 {
                                    blocks.push(DocBlock::ListItem {
                                        ordered: false,
                                        index: 1,
                                        depth: list_depth.saturating_sub(1),
                                        runs: merged,
                                    });
                                } else {
                                    blocks.push(DocBlock::Paragraph { runs: merged });
                                }
                            }
                        }
                    }
                    b"list" => list_depth = list_depth.saturating_sub(1),
                    b"table-cell" if in_table && in_cell => {
                        in_cell = false;
                        cur_row.push(cur_cell_text.trim().to_string());
                    }
                    b"table-row" if in_table => {
                        if !cur_row.is_empty() {
                            table_rows.push(std::mem::take(&mut cur_row));
                        }
                    }
                    b"table" if in_table => {
                        in_table = false;
                        if !table_rows.is_empty() {
                            let headers = table_rows.remove(0);
                            let rows = table_rows
                                .drain(..)
                                .map(|cells| TableRow { cells })
                                .collect();
                            blocks.push(DocBlock::Table { headers, rows });
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => {
                return Err(OpisError::ParseError {
                    detail: format!("ODT XML parse error: {e}"),
                })
            }
            _ => {}
        }
    }

    meta.word_or_row_count = Some(count_words(&blocks));
    Ok(WordDocument {
        metadata: meta.clone(),
        blocks,
        outline,
    })
}

fn parse_rtf(path: &str, meta: &mut DocumentMetadata) -> Result<WordDocument, OpisError> {
    let bytes = std::fs::read(path)?;
    let (decoded, _, _) = WINDOWS_1252.decode(&bytes);
    let src = decoded.as_bytes();

    #[derive(Clone)]
    struct RtfState {
        bold: bool,
        italic: bool,
        underline: bool,
        strike: bool,
        skip: bool,
        uc: usize,
    }

    let mut stack: Vec<RtfState> = vec![RtfState {
        bold: false,
        italic: false,
        underline: false,
        strike: false,
        skip: false,
        uc: 1,
    }];

    let mut blocks: Vec<DocBlock> = Vec::new();
    let mut cur_runs: Vec<TextRun> = Vec::new();
    let mut i = 0usize;
    let mut skip_chars = 0usize;

    let push_text = |runs: &mut Vec<TextRun>, st: &RtfState, txt: &str| {
        if st.skip || txt.is_empty() {
            return;
        }
        runs.push(TextRun {
            text: txt.to_string(),
            bold: st.bold,
            italic: st.italic,
            underline: st.underline,
            strikethrough: st.strike,
            code: false,
            link_url: None,
            color_hex: None,
        });
    };

    let flush_para = |blocks: &mut Vec<DocBlock>, runs: &mut Vec<TextRun>| {
        let merged = merge_adjacent_runs(std::mem::take(runs));
        if !merged.is_empty() {
            let text_only = plain_text_from_runs(&merged);
            if !text_only.is_empty() {
                blocks.push(DocBlock::Paragraph { runs: merged });
            }
        }
    };

    while i < src.len() {
        let b = src[i];
        match b {
            b'{' => {
                let top = stack.last().cloned().unwrap_or(RtfState {
                    bold: false,
                    italic: false,
                    underline: false,
                    strike: false,
                    skip: false,
                    uc: 1,
                });
                stack.push(top);
                i += 1;
            }
            b'}' => {
                if stack.len() > 1 {
                    stack.pop();
                }
                i += 1;
            }
            b'\r' | b'\n' => {
                i += 1;
            }
            b'\\' => {
                i += 1;
                if i >= src.len() {
                    break;
                }
                let next = src[i];
                if next == b'*' {
                    if let Some(st) = stack.last_mut() {
                        st.skip = true;
                    }
                    i += 1;
                } else if next == b'\\' || next == b'{' || next == b'}' {
                    if skip_chars > 0 {
                        skip_chars -= 1;
                    } else if let Some(st) = stack.last() {
                        let ch = next as char;
                        push_text(&mut cur_runs, st, &ch.to_string());
                    }
                    i += 1;
                } else if next == b'\'' {
                    // Hex escape \'hh
                    i += 1;
                    if i + 2 <= src.len() {
                        if let Ok(val) =
                            u8::from_str_radix(std::str::from_utf8(&src[i..i + 2]).unwrap_or(""), 16)
                        {
                            if skip_chars > 0 {
                                skip_chars -= 1;
                            } else if let Some(st) = stack.last() {
                                let byte_arr = [val];
                                let (cow, _, _) = WINDOWS_1252.decode(&byte_arr);
                                push_text(&mut cur_runs, st, &cow);
                            }
                        }
                        i += 2;
                    }
                } else if next == b'~' {
                    if let Some(st) = stack.last() {
                        push_text(&mut cur_runs, st, " ");
                    }
                    i += 1;
                } else if next.is_ascii_alphabetic() {
                    let word_start = i;
                    while i < src.len() && src[i].is_ascii_alphabetic() {
                        i += 1;
                    }
                    let word = std::str::from_utf8(&src[word_start..i]).unwrap_or("");
                    let mut param: Option<i32> = None;
                    if i < src.len() && (src[i] == b'-' || src[i].is_ascii_digit()) {
                        let num_start = i;
                        if src[i] == b'-' {
                            i += 1;
                        }
                        while i < src.len() && src[i].is_ascii_digit() {
                            i += 1;
                        }
                        param = std::str::from_utf8(&src[num_start..i])
                            .ok()
                            .and_then(|s| s.parse::<i32>().ok());
                    }
                    if i < src.len() && src[i] == b' ' {
                        i += 1;
                    }

                    let flag_on = param.unwrap_or(1) != 0;
                    match word {
                        "fonttbl" | "colortbl" | "stylesheet" | "info" | "pict" | "object"
                        | "header" | "footer" | "headerl" | "headerr" | "headerf" | "footerl"
                        | "footerr" | "footerf" => {
                            if let Some(st) = stack.last_mut() {
                                st.skip = true;
                            }
                        }
                        "b" => {
                            if let Some(st) = stack.last_mut() {
                                st.bold = flag_on;
                            }
                        }
                        "i" => {
                            if let Some(st) = stack.last_mut() {
                                st.italic = flag_on;
                            }
                        }
                        "ul" => {
                            if let Some(st) = stack.last_mut() {
                                st.underline = flag_on;
                            }
                        }
                        "ulnone" => {
                            if let Some(st) = stack.last_mut() {
                                st.underline = false;
                            }
                        }
                        "strike" => {
                            if let Some(st) = stack.last_mut() {
                                st.strike = flag_on;
                            }
                        }
                        "plain" => {
                            if let Some(st) = stack.last_mut() {
                                st.bold = false;
                                st.italic = false;
                                st.underline = false;
                                st.strike = false;
                            }
                        }
                        "par" => {
                            if !stack.last().map(|s| s.skip).unwrap_or(false) {
                                flush_para(&mut blocks, &mut cur_runs);
                            }
                        }
                        "line" => {
                            if let Some(st) = stack.last() {
                                push_text(&mut cur_runs, st, "\n");
                            }
                        }
                        "tab" => {
                            if let Some(st) = stack.last() {
                                push_text(&mut cur_runs, st, "    ");
                            }
                        }
                        "uc" => {
                            if let Some(st) = stack.last_mut() {
                                st.uc = param.unwrap_or(1).max(0) as usize;
                            }
                        }
                        "u" => {
                            if let Some(code) = param {
                                let cp = if code < 0 {
                                    (code + 65536) as u32
                                } else {
                                    code as u32
                                };
                                if let Some(ch) = char::from_u32(cp) {
                                    if let Some(st) = stack.last() {
                                        push_text(&mut cur_runs, st, &ch.to_string());
                                        skip_chars = st.uc;
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                } else {
                    i += 1;
                }
            }
            _ => {
                if skip_chars > 0 {
                    skip_chars -= 1;
                    i += 1;
                } else {
                    let start = i;
                    while i < src.len()
                        && src[i] != b'{'
                        && src[i] != b'}'
                        && src[i] != b'\\'
                        && src[i] != b'\r'
                        && src[i] != b'\n'
                    {
                        i += 1;
                    }
                    if let Some(st) = stack.last() {
                        if let Ok(txt) = std::str::from_utf8(&src[start..i]) {
                            push_text(&mut cur_runs, st, txt);
                        }
                    }
                }
            }
        }
    }

    flush_para(&mut blocks, &mut cur_runs);
    meta.word_or_row_count = Some(count_words(&blocks));

    Ok(WordDocument {
        metadata: meta.clone(),
        blocks,
        outline: Vec::new(),
    })
}


fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn sanitize_hex_color(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_start_matches('#');
    if trimmed.eq_ignore_ascii_case("auto") || trimmed.eq_ignore_ascii_case("none") {
        return None;
    }
    if trimmed.len() == 6 && trimmed.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(format!("#{trimmed}"))
    } else {
        None
    }
}

fn highlight_to_hex(name: &str) -> Option<&'static str> {
    match name.to_ascii_lowercase().as_str() {
        "yellow" => Some("#FFFF00"),
        "green" => Some("#00FF00"),
        "cyan" => Some("#00FFFF"),
        "magenta" => Some("#FF00FF"),
        "blue" => Some("#0000FF"),
        "red" => Some("#FF0000"),
        "darkblue" => Some("#00008B"),
        "darkcyan" => Some("#008B8B"),
        "darkgreen" => Some("#006400"),
        "darkmagenta" => Some("#8B008B"),
        "darkred" => Some("#8B0000"),
        "darkyellow" => Some("#808000"),
        "darkgray" => Some("#A9A9A9"),
        "lightgray" => Some("#D3D3D3"),
        "black" => Some("#000000"),
        _ => None,
    }
}

fn word_doc_to_print_doc(doc: WordDocument, image_cache_dir: &str) -> PrintDocument {
    let mut html = String::new();
    let mut outline_out: Vec<OutlineItem> = Vec::new();
    let mut heading_idx = 0u32;

    let render_runs = |runs: &[TextRun], out: &mut String| {
        for r in runs {
            let mut style = String::new();
            if r.bold {
                style.push_str("font-weight:700;");
            }
            if r.italic {
                style.push_str("font-style:italic;");
            }
            let mut decos = Vec::new();
            if r.underline || r.link_url.is_some() {
                decos.push("underline");
            }
            if r.strikethrough {
                decos.push("line-through");
            }
            if !decos.is_empty() {
                style.push_str("text-decoration:");
                style.push_str(&decos.join(" "));
                style.push(';');
            }
            if r.code {
                style.push_str("font-family:monospace;background:#f3f4f6;padding:1pt 3pt;border-radius:2pt;");
            }
            if let Some(ref c) = r.color_hex {
                if let Some(clean) = sanitize_hex_color(c) {
                    style.push_str(&format!("color:{clean};"));
                }
            } else if r.link_url.is_some() {
                style.push_str("color:#1a56db;");
            }

            let escaped = escape_html(&r.text).replace('\n', "<br/>");
            if let Some(ref url) = r.link_url {
                out.push_str(&format!(
                    "<a href=\"{}\" style=\"{}\">{}</a>",
                    escape_html(url),
                    style,
                    escaped
                ));
            } else if !style.is_empty() {
                out.push_str(&format!("<span style=\"{}\">{}</span>", style, escaped));
            } else {
                out.push_str(&escaped);
            }
        }
    };

    for block in &doc.blocks {
        match block {
            DocBlock::Heading { level, runs, .. } => {
                let lvl = (*level).clamp(1, 6);
                let size_pt = match lvl {
                    1 => 20.0,
                    2 => 16.0,
                    3 => 13.5,
                    4 => 12.0,
                    _ => 11.0,
                };
                let plain = plain_text_from_runs(runs);
                let anchor_idx = heading_idx;
                heading_idx += 1;
                if !plain.is_empty() {
                    outline_out.push(OutlineItem {
                        title: plain,
                        level: lvl,
                        target_index: anchor_idx,
                    });
                }
                html.push_str(&format!(
                    "<h{lvl} id=\"h-{anchor_idx}\" style=\"font-size:{size_pt}pt;margin:10pt 0 4pt 0;font-weight:700;line-height:1.25;\">"
                ));
                render_runs(runs, &mut html);
                html.push_str(&format!("</h{lvl}>"));
            }
            DocBlock::Paragraph { runs } => {
                html.push_str("<p style=\"margin:0 0 8pt 0;\">");
                render_runs(runs, &mut html);
                html.push_str("</p>");
            }
            DocBlock::ListItem {
                ordered,
                index,
                depth,
                runs,
            } => {
                let indent_pt = ((*depth as f32) + 1.0) * 18.0;
                let marker = if *ordered {
                    format!("{index}.")
                } else {
                    "&#8226;".to_string()
                };
                html.push_str(&format!(
                    "<p style=\"margin:0 0 4pt {indent_pt}pt;text-indent:-12pt;\"><span style=\"display:inline-block;width:12pt;text-indent:0;\">{marker}</span>"
                ));
                render_runs(runs, &mut html);
                html.push_str("</p>");
            }
            DocBlock::Quote { runs } => {
                html.push_str("<blockquote style=\"margin:6pt 0 8pt 12pt;padding-left:10pt;border-left:2.5pt solid #9ca3af;color:#374151;font-style:italic;\">");
                render_runs(runs, &mut html);
                html.push_str("</blockquote>");
            }
            DocBlock::CodeBlock { code, .. } => {
                html.push_str(&format!(
                    "<pre style=\"background:#f3f4f6;padding:8pt;border-radius:3pt;font-family:monospace;font-size:9.5pt;white-space:pre-wrap;margin:6pt 0;\">{}</pre>",
                    escape_html(code)
                ));
            }
            DocBlock::Table { headers, rows } => {
                html.push_str("<table class=\"doc-table\">");
                if !headers.is_empty() {
                    html.push_str("<thead><tr>");
                    for h in headers {
                        html.push_str(&format!(
                            "<th style=\"background:#f3f4f6;font-weight:700;\">{}</th>",
                            escape_html(h).replace('\n', "<br/>")
                        ));
                    }
                    html.push_str("</tr></thead>");
                }
                html.push_str("<tbody>");
                for row in rows {
                    html.push_str("<tr>");
                    for c in &row.cells {
                        html.push_str(&format!("<td>{}</td>", escape_html(c).replace('\n', "<br/>")));
                    }
                    html.push_str("</tr>");
                }
                html.push_str("</tbody></table>");
            }
            DocBlock::Image { file_path, caption } => {
                let file_name = Path::new(file_path)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or(file_path);
                html.push_str(&format!(
                    "<div style=\"text-align:center;margin:8pt 0;\"><img src=\"{}\" style=\"max-width:100%;height:auto;\"/>",
                    escape_html(file_name)
                ));
                if let Some(cap) = caption {
                    html.push_str(&format!(
                        "<div style=\"font-size:9pt;color:#4b5563;margin-top:3pt;\">{}</div>",
                        escape_html(cap)
                    ));
                }
                html.push_str("</div>");
            }
            DocBlock::Divider => {
                html.push_str("<hr style=\"border:none;border-top:0.75pt solid #d1d5db;margin:10pt 0;\"/>");
            }
        }
    }

    PrintDocument {
        metadata: doc.metadata,
        html_body: html,
        page_width_pt: 612.0,
        page_height_pt: 792.0,
        margin_top_pt: 72.0,
        margin_right_pt: 72.0,
        margin_bottom_pt: 72.0,
        margin_left_pt: 72.0,
        header_html: None,
        footer_html: None,
        outline: outline_out,
        image_cache_dir: image_cache_dir.to_string(),
    }
}

#[derive(Clone, Default)]
struct DocxParaProps {
    style_id: Option<String>,
    jc: Option<String>,
    indent_left_pt: Option<f32>,
    indent_right_pt: Option<f32>,
    indent_first_pt: Option<f32>,
    space_before_pt: Option<f32>,
    space_after_pt: Option<f32>,
    line_height_css: Option<String>,
    bg_hex: Option<String>,
    border_bottom_css: Option<String>,
    page_break_before: bool,
    is_list: bool,
    list_depth: u8,
}

impl DocxParaProps {
    fn merge_from(&mut self, child: &DocxParaProps) {
        if child.style_id.is_some() {
            self.style_id = child.style_id.clone();
        }
        if child.jc.is_some() {
            self.jc = child.jc.clone();
        }
        if child.indent_left_pt.is_some() {
            self.indent_left_pt = child.indent_left_pt;
        }
        if child.indent_right_pt.is_some() {
            self.indent_right_pt = child.indent_right_pt;
        }
        if child.indent_first_pt.is_some() {
            self.indent_first_pt = child.indent_first_pt;
        }
        if child.space_before_pt.is_some() {
            self.space_before_pt = child.space_before_pt;
        }
        if child.space_after_pt.is_some() {
            self.space_after_pt = child.space_after_pt;
        }
        if child.line_height_css.is_some() {
            self.line_height_css = child.line_height_css.clone();
        }
        if child.bg_hex.is_some() {
            self.bg_hex = child.bg_hex.clone();
        }
        if child.border_bottom_css.is_some() {
            self.border_bottom_css = child.border_bottom_css.clone();
        }
        if child.page_break_before {
            self.page_break_before = true;
        }
        if child.is_list {
            self.is_list = true;
            self.list_depth = child.list_depth;
        }
    }
}

#[derive(Clone, Default)]
struct DocxRunProps {
    font_family: Option<String>,
    font_size_pt: Option<f32>,
    bold: Option<bool>,
    italic: Option<bool>,
    underline: Option<bool>,
    strike: Option<bool>,
    color_hex: Option<String>,
    bg_hex: Option<String>,
    vert_align: Option<String>,
}

impl DocxRunProps {
    fn merge_from(&mut self, child: &DocxRunProps) {
        if child.font_family.is_some() {
            self.font_family = child.font_family.clone();
        }
        if child.font_size_pt.is_some() {
            self.font_size_pt = child.font_size_pt;
        }
        if child.bold.is_some() {
            self.bold = child.bold;
        }
        if child.italic.is_some() {
            self.italic = child.italic;
        }
        if child.underline.is_some() {
            self.underline = child.underline;
        }
        if child.strike.is_some() {
            self.strike = child.strike;
        }
        if child.color_hex.is_some() {
            self.color_hex = child.color_hex.clone();
        }
        if child.bg_hex.is_some() {
            self.bg_hex = child.bg_hex.clone();
        }
        if child.vert_align.is_some() {
            self.vert_align = child.vert_align.clone();
        }
    }
}

#[derive(Clone, Default)]
struct DocxStyleDef {
    name: Option<String>,
    based_on: Option<String>,
    p_props: DocxParaProps,
    r_props: DocxRunProps,
}

struct DocxStyles {
    default_p: DocxParaProps,
    default_r: DocxRunProps,
    styles: HashMap<String, DocxStyleDef>,
}

impl DocxStyles {
    fn resolve(&self, style_id: Option<&str>) -> (DocxParaProps, DocxRunProps, Option<u8>) {
        let mut p = self.default_p.clone();
        let mut r = self.default_r.clone();
        let mut heading_lvl: Option<u8> = None;

        if let Some(sid) = style_id {
            let mut chain: Vec<&DocxStyleDef> = Vec::new();
            let mut cur = Some(sid.to_string());
            let mut depth = 0;
            while let Some(id) = cur {
                if depth >= 8 {
                    break;
                }
                depth += 1;
                if let Some(def) = self.styles.get(&id) {
                    if heading_lvl.is_none() {
                        heading_lvl = detect_heading_level(&id, def.name.as_deref());
                    }
                    chain.push(def);
                    cur = def.based_on.clone();
                } else {
                    if heading_lvl.is_none() {
                        heading_lvl = detect_heading_level(&id, None);
                    }
                    break;
                }
            }
            for def in chain.into_iter().rev() {
                p.merge_from(&def.p_props);
                r.merge_from(&def.r_props);
            }
        }
        (p, r, heading_lvl)
    }
}

fn detect_heading_level(style_id: &str, style_name: Option<&str>) -> Option<u8> {
    for candidate in [Some(style_id), style_name].into_iter().flatten() {
        let lower = candidate.trim().to_ascii_lowercase();
        if lower == "title" {
            return Some(1);
        } else if lower == "subtitle" {
            return Some(2);
        } else if let Some(num) = lower
            .strip_prefix("heading")
            .or_else(|| lower.strip_prefix("heading "))
        {
            if let Ok(n) = num.trim().parse::<u8>() {
                return Some(n.clamp(1, 6));
            }
        }
    }
    None
}

fn apply_ppr_tag(ln: &[u8], e: &quick_xml::events::BytesStart<'_>, p: &mut DocxParaProps) {
    match ln {
        b"pStyle" => p.style_id = attr_value(e, b"val"),
        b"jc" => {
            if let Some(v) = attr_value(e, b"val") {
                p.jc = Some(match v.as_str() {
                    "center" => "center".to_string(),
                    "right" | "end" => "right".to_string(),
                    "both" | "distribute" => "justify".to_string(),
                    _ => "left".to_string(),
                });
            }
        }
        b"ind" => {
            if let Some(v) = attr_value(e, b"left").or_else(|| attr_value(e, b"start")) {
                if let Ok(tw) = v.parse::<f32>() {
                    p.indent_left_pt = Some(tw / 20.0);
                }
            }
            if let Some(v) = attr_value(e, b"right").or_else(|| attr_value(e, b"end")) {
                if let Ok(tw) = v.parse::<f32>() {
                    p.indent_right_pt = Some(tw / 20.0);
                }
            }
            if let Some(v) = attr_value(e, b"firstLine") {
                if let Ok(tw) = v.parse::<f32>() {
                    p.indent_first_pt = Some(tw / 20.0);
                }
            } else if let Some(v) = attr_value(e, b"hanging") {
                if let Ok(tw) = v.parse::<f32>() {
                    p.indent_first_pt = Some(-tw / 20.0);
                }
            }
        }
        b"spacing" => {
            if let Some(v) = attr_value(e, b"before") {
                if let Ok(tw) = v.parse::<f32>() {
                    p.space_before_pt = Some((tw / 20.0).max(0.0));
                }
            }
            if let Some(v) = attr_value(e, b"after") {
                if let Ok(tw) = v.parse::<f32>() {
                    p.space_after_pt = Some((tw / 20.0).max(0.0));
                }
            }
            if let Some(v) = attr_value(e, b"line") {
                if let Ok(val) = v.parse::<f32>() {
                    let rule = attr_value(e, b"lineRule").unwrap_or_else(|| "auto".to_string());
                    if rule == "exact" || rule == "atLeast" {
                        p.line_height_css = Some(format!("{:.1}pt", (val / 20.0).max(8.0)));
                    } else {
                        let mult = (val / 240.0).clamp(0.85, 3.0);
                        p.line_height_css = Some(format!("{mult:.2}"));
                    }
                }
            }
        }
        b"shd" => {
            if let Some(fill) = attr_value(e, b"fill").and_then(|f| sanitize_hex_color(&f)) {
                p.bg_hex = Some(fill);
            }
        }
        b"bottom" => {
            let color = attr_value(e, b"color")
                .and_then(|c| sanitize_hex_color(&c))
                .unwrap_or_else(|| "#6b7280".to_string());
            let sz_pt = attr_value(e, b"sz")
                .and_then(|s| s.parse::<f32>().ok())
                .map(|s| (s / 8.0).clamp(0.5, 6.0))
                .unwrap_or(0.75);
            if attr_value(e, b"val").as_deref() != Some("none") {
                p.border_bottom_css = Some(format!("{sz_pt:.2}pt solid {color}"));
            }
        }
        b"pageBreakBefore" => {
            if attr_value(e, b"val").as_deref() != Some("0") {
                p.page_break_before = true;
            }
        }
        b"numPr" => p.is_list = true,
        b"ilvl" => {
            if let Some(v) = attr_value(e, b"val").and_then(|s| s.parse::<u8>().ok()) {
                p.list_depth = v;
            }
        }
        _ => {}
    }
}

fn apply_rpr_tag(ln: &[u8], e: &quick_xml::events::BytesStart<'_>, r: &mut DocxRunProps) {
    match ln {
        b"rFonts" => {
            if let Some(f) = attr_value(e, b"ascii")
                .or_else(|| attr_value(e, b"hAnsi"))
                .or_else(|| attr_value(e, b"cs"))
            {
                if !f.trim().is_empty() {
                    r.font_family = Some(f);
                }
            }
        }
        b"sz" => {
            if let Some(hp) = attr_value(e, b"val").and_then(|s| s.parse::<f32>().ok()) {
                r.font_size_pt = Some((hp / 2.0).clamp(5.0, 96.0));
            }
        }
        b"b" => r.bold = Some(attr_value(e, b"val").as_deref() != Some("0")),
        b"i" => r.italic = Some(attr_value(e, b"val").as_deref() != Some("0")),
        b"u" => r.underline = Some(attr_value(e, b"val").as_deref() != Some("none")),
        b"strike" | b"dstrike" => r.strike = Some(attr_value(e, b"val").as_deref() != Some("0")),
        b"color" => {
            if let Some(v) = attr_value(e, b"val").and_then(|c| sanitize_hex_color(&c)) {
                r.color_hex = Some(v);
            }
        }
        b"highlight" => {
            if let Some(v) = attr_value(e, b"val").and_then(|h| highlight_to_hex(&h)) {
                r.bg_hex = Some(v.to_string());
            }
        }
        b"shd" => {
            if let Some(fill) = attr_value(e, b"fill").and_then(|f| sanitize_hex_color(&f)) {
                r.bg_hex = Some(fill);
            }
        }
        b"vertAlign" => r.vert_align = attr_value(e, b"val"),
        _ => {}
    }
}

fn parse_docx_styles(xml: &str) -> DocxStyles {
    let mut out = DocxStyles {
        default_p: DocxParaProps {
            space_after_pt: Some(6.0),
            line_height_css: Some("1.15".to_string()),
            ..Default::default()
        },
        default_r: DocxRunProps {
            font_size_pt: Some(11.0),
            ..Default::default()
        },
        styles: HashMap::new(),
    };

    let mut reader = Reader::from_str(xml);
    let mut in_doc_defaults = false;
    let mut cur_style_id: Option<String> = None;
    let mut cur_style = DocxStyleDef::default();
    let mut in_ppr = false;
    let mut in_rpr = false;

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => {
                let ln = local_name(e.name().as_ref()).to_vec();
                match ln.as_slice() {
                    b"docDefaults" => in_doc_defaults = true,
                    b"style" => {
                        cur_style_id = attr_value(e, b"styleId");
                        cur_style = DocxStyleDef::default();
                    }
                    b"name" if cur_style_id.is_some() => {
                        cur_style.name = attr_value(e, b"val");
                    }
                    b"basedOn" if cur_style_id.is_some() => {
                        cur_style.based_on = attr_value(e, b"val");
                    }
                    b"pPr" => in_ppr = true,
                    b"rPr" => in_rpr = true,
                    _ if in_ppr => {
                        if in_doc_defaults {
                            apply_ppr_tag(ln.as_slice(), e, &mut out.default_p);
                        } else if cur_style_id.is_some() {
                            apply_ppr_tag(ln.as_slice(), e, &mut cur_style.p_props);
                        }
                    }
                    _ if in_rpr => {
                        if in_doc_defaults {
                            apply_rpr_tag(ln.as_slice(), e, &mut out.default_r);
                        } else if cur_style_id.is_some() {
                            apply_rpr_tag(ln.as_slice(), e, &mut cur_style.r_props);
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(ref e)) => {
                let ln = local_name(e.name().as_ref()).to_vec();
                match ln.as_slice() {
                    b"name" if cur_style_id.is_some() => {
                        cur_style.name = attr_value(e, b"val");
                    }
                    b"basedOn" if cur_style_id.is_some() => {
                        cur_style.based_on = attr_value(e, b"val");
                    }
                    _ if in_ppr => {
                        if in_doc_defaults {
                            apply_ppr_tag(ln.as_slice(), e, &mut out.default_p);
                        } else if cur_style_id.is_some() {
                            apply_ppr_tag(ln.as_slice(), e, &mut cur_style.p_props);
                        }
                    }
                    _ if in_rpr => {
                        if in_doc_defaults {
                            apply_rpr_tag(ln.as_slice(), e, &mut out.default_r);
                        } else if cur_style_id.is_some() {
                            apply_rpr_tag(ln.as_slice(), e, &mut cur_style.r_props);
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::End(ref e)) => {
                let ln = local_name(e.name().as_ref()).to_vec();
                match ln.as_slice() {
                    b"docDefaults" => in_doc_defaults = false,
                    b"pPr" => in_ppr = false,
                    b"rPr" => in_rpr = false,
                    b"style" => {
                        if let Some(id) = cur_style_id.take() {
                            out.styles.insert(id, std::mem::take(&mut cur_style));
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DocxRelKind {
    Image,
    Hyperlink,
    Header,
    Footer,
    Other,
}

fn parse_docx_rels(xml: &str) -> HashMap<String, (String, DocxRelKind)> {
    let mut map = HashMap::new();
    let mut reader = Reader::from_str(xml);
    loop {
        match reader.read_event() {
            Ok(Event::Empty(ref e)) | Ok(Event::Start(ref e)) => {
                if local_name(e.name().as_ref()) == b"Relationship" {
                    let id = attr_value(e, b"Id").unwrap_or_default();
                    let target = attr_value(e, b"Target").unwrap_or_default();
                    let rel_type = attr_value(e, b"Type").unwrap_or_default();
                    let kind = if rel_type.ends_with("/image") {
                        DocxRelKind::Image
                    } else if rel_type.ends_with("/hyperlink") {
                        DocxRelKind::Hyperlink
                    } else if rel_type.ends_with("/header") {
                        DocxRelKind::Header
                    } else if rel_type.ends_with("/footer") {
                        DocxRelKind::Footer
                    } else {
                        DocxRelKind::Other
                    };
                    if !id.is_empty() && !target.is_empty() {
                        map.insert(id, (target, kind));
                    }
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    map
}

struct DocxPageSetup {
    width_pt: f32,
    height_pt: f32,
    margin_top_pt: f32,
    margin_right_pt: f32,
    margin_bottom_pt: f32,
    margin_left_pt: f32,
    header_rid: Option<String>,
    footer_rid: Option<String>,
}

impl Default for DocxPageSetup {
    fn default() -> Self {
        Self {
            width_pt: 612.0,
            height_pt: 792.0,
            margin_top_pt: 72.0,
            margin_right_pt: 72.0,
            margin_bottom_pt: 72.0,
            margin_left_pt: 72.0,
            header_rid: None,
            footer_rid: None,
        }
    }
}

fn render_docx_xml_body(
    xml: &str,
    styles: &DocxStyles,
    rels: &HashMap<String, (String, DocxRelKind)>,
    archive: &mut ZipArchive<BufReader<File>>,
    cache_path: &Path,
    collect_outline: bool,
) -> Result<(String, Vec<OutlineItem>, u64, DocxPageSetup), OpisError> {
    let mut html = String::new();
    let mut outline: Vec<OutlineItem> = Vec::new();
    let mut word_count = 0u64;
    let mut page_setup = DocxPageSetup::default();

    struct TableState {
        rows_html: Vec<String>,
        cur_row_cells: Vec<String>,
        in_cell: bool,
        cell_buf: String,
        cell_colspan: u32,
        cell_bg: Option<String>,
        cell_valign: Option<String>,
        cell_width_pt: Option<f32>,
        is_first_row: bool,
        is_header_row: bool,
    }

    let mut table_stack: Vec<TableState> = Vec::new();
    let mut in_sect_pr = false;
    let mut in_para = false;
    let mut para_props = DocxParaProps::default();
    let mut para_html = String::new();
    let mut para_plain = String::new();
    let mut para_has_content = false;

    let mut in_run = false;
    let mut in_rpr = false;
    let mut in_ppr = false;
    let mut in_tc_pr = false;
    let mut in_tr_pr = false;
    let mut run_props = DocxRunProps::default();
    let mut run_text = String::new();
    let mut in_text = false;
    let mut cur_link: Option<String> = None;
    let mut pending_img_extent_pt: Option<(f32, f32)> = None;

    let push_target = |chunk: &str, table_stack: &mut Vec<TableState>, html: &mut String| {
        if let Some(tbl) = table_stack.last_mut() {
            if tbl.in_cell {
                tbl.cell_buf.push_str(chunk);
                return;
            }
        }
        html.push_str(chunk);
    };

    let flush_run_text = |run_text: &mut String,
                          run_props: &DocxRunProps,
                          base_r: &DocxRunProps,
                          cur_link: &Option<String>,
                          para_html: &mut String,
                          para_plain: &mut String,
                          para_has_content: &mut bool,
                          word_count: &mut u64| {
        if run_text.is_empty() {
            return;
        }
        let txt = std::mem::take(run_text);
        *word_count += txt.split_whitespace().count() as u64;
        para_plain.push_str(&txt);
        *para_has_content = true;

        let mut merged = base_r.clone();
        merged.merge_from(run_props);

        let mut style = String::new();
        if let Some(ref ff) = merged.font_family {
            style.push_str(&format!("font-family:'{}',serif;", escape_html(ff)));
        }
        if let Some(sz) = merged.font_size_pt {
            style.push_str(&format!("font-size:{sz:.1}pt;"));
        }
        if merged.bold == Some(true) {
            style.push_str("font-weight:700;");
        }
        if merged.italic == Some(true) {
            style.push_str("font-style:italic;");
        }
        let mut decos = Vec::new();
        if merged.underline == Some(true) || cur_link.is_some() {
            decos.push("underline");
        }
        if merged.strike == Some(true) {
            decos.push("line-through");
        }
        if !decos.is_empty() {
            style.push_str("text-decoration:");
            style.push_str(&decos.join(" "));
            style.push(';');
        }
        if let Some(ref c) = merged.color_hex {
            style.push_str(&format!("color:{c};"));
        } else if cur_link.is_some() {
            style.push_str("color:#1a56db;");
        }
        if let Some(ref bg) = merged.bg_hex {
            style.push_str(&format!("background-color:{bg};"));
        }
        if let Some(ref va) = merged.vert_align {
            if va == "superscript" {
                style.push_str("vertical-align:super;font-size:0.75em;");
            } else if va == "subscript" {
                style.push_str("vertical-align:sub;font-size:0.75em;");
            }
        }

        let escaped = escape_html(&txt);
        if let Some(ref url) = cur_link {
            para_html.push_str(&format!(
                "<a href=\"{}\" style=\"{}\">{}</a>",
                escape_html(url),
                style,
                escaped
            ));
        } else if !style.is_empty() {
            para_html.push_str(&format!("<span style=\"{}\">{}</span>", style, escaped));
        } else {
            para_html.push_str(&escaped);
        }
    };

    let mut reader = Reader::from_str(xml);
    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => {
                let ln = local_name(e.name().as_ref()).to_vec();
                match ln.as_slice() {
                    b"sectPr" => in_sect_pr = true,
                    b"tbl" => {
                        table_stack.push(TableState {
                            rows_html: Vec::new(),
                            cur_row_cells: Vec::new(),
                            in_cell: false,
                            cell_buf: String::new(),
                            cell_colspan: 1,
                            cell_bg: None,
                            cell_valign: None,
                            cell_width_pt: None,
                            is_first_row: true,
                            is_header_row: false,
                        });
                    }
                    b"tr" if !table_stack.is_empty() => {
                        if let Some(tbl) = table_stack.last_mut() {
                            tbl.cur_row_cells.clear();
                            tbl.is_header_row = false;
                        }
                    }
                    b"trPr" if !table_stack.is_empty() => in_tr_pr = true,
                    b"tblHeader" if in_tr_pr => {
                        if let Some(tbl) = table_stack.last_mut() {
                            tbl.is_header_row = true;
                        }
                    }
                    b"tc" if !table_stack.is_empty() => {
                        if let Some(tbl) = table_stack.last_mut() {
                            tbl.in_cell = true;
                            tbl.cell_buf.clear();
                            tbl.cell_colspan = 1;
                            tbl.cell_bg = None;
                            tbl.cell_valign = None;
                            tbl.cell_width_pt = None;
                        }
                    }
                    b"tcPr" if table_stack.last().map(|t| t.in_cell).unwrap_or(false) => {
                        in_tc_pr = true;
                    }
                    b"p" if !in_para => {
                        in_para = true;
                        para_props = DocxParaProps::default();
                        para_html.clear();
                        para_plain.clear();
                        para_has_content = false;
                    }
                    b"pPr" if in_para && !in_run => in_ppr = true,
                    b"r" if in_para => {
                        in_run = true;
                        run_props = DocxRunProps::default();
                        run_text.clear();
                        pending_img_extent_pt = None;
                    }
                    b"rPr" if in_run => in_rpr = true,
                    b"hyperlink" if in_para => {
                        if let Some(rid) = attr_value(e, b"id") {
                            if let Some((target, DocxRelKind::Hyperlink)) = rels.get(&rid) {
                                cur_link = Some(target.clone());
                            }
                        }
                    }
                    b"t" | b"delText" if in_run => in_text = true,
                    _ if in_ppr => apply_ppr_tag(ln.as_slice(), e, &mut para_props),
                    _ if in_rpr => apply_rpr_tag(ln.as_slice(), e, &mut run_props),
                    _ if in_tc_pr => {
                        if let Some(tbl) = table_stack.last_mut() {
                            match ln.as_slice() {
                                b"gridSpan" => {
                                    tbl.cell_colspan = attr_value(e, b"val")
                                        .and_then(|s| s.parse::<u32>().ok())
                                        .unwrap_or(1)
                                        .max(1);
                                }
                                b"shd" => {
                                    tbl.cell_bg = attr_value(e, b"fill")
                                        .and_then(|f| sanitize_hex_color(&f));
                                }
                                b"vAlign" => tbl.cell_valign = attr_value(e, b"val"),
                                b"tcW" => {
                                    if attr_value(e, b"type").as_deref().unwrap_or("dxa") == "dxa" {
                                        if let Some(w) = attr_value(e, b"w")
                                            .and_then(|s| s.parse::<f32>().ok())
                                        {
                                            tbl.cell_width_pt = Some((w / 20.0).max(12.0));
                                        }
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(ref e)) => {
                let ln = local_name(e.name().as_ref()).to_vec();
                if in_sect_pr {
                    match ln.as_slice() {
                        b"pgSz" => {
                            if let Some(w) =
                                attr_value(e, b"w").and_then(|s| s.parse::<f32>().ok())
                            {
                                page_setup.width_pt = (w / 20.0).clamp(200.0, 2000.0);
                            }
                            if let Some(h) =
                                attr_value(e, b"h").and_then(|s| s.parse::<f32>().ok())
                            {
                                page_setup.height_pt = (h / 20.0).clamp(200.0, 2400.0);
                            }
                        }
                        b"pgMar" => {
                            if let Some(v) =
                                attr_value(e, b"top").and_then(|s| s.parse::<f32>().ok())
                            {
                                page_setup.margin_top_pt = (v / 20.0).clamp(12.0, 200.0);
                            }
                            if let Some(v) =
                                attr_value(e, b"right").and_then(|s| s.parse::<f32>().ok())
                            {
                                page_setup.margin_right_pt = (v / 20.0).clamp(12.0, 200.0);
                            }
                            if let Some(v) =
                                attr_value(e, b"bottom").and_then(|s| s.parse::<f32>().ok())
                            {
                                page_setup.margin_bottom_pt = (v / 20.0).clamp(12.0, 200.0);
                            }
                            if let Some(v) =
                                attr_value(e, b"left").and_then(|s| s.parse::<f32>().ok())
                            {
                                page_setup.margin_left_pt = (v / 20.0).clamp(12.0, 200.0);
                            }
                        }
                        b"headerReference" => {
                            if attr_value(e, b"type").as_deref().unwrap_or("default") == "default"
                            {
                                page_setup.header_rid = attr_value(e, b"id");
                            }
                        }
                        b"footerReference" => {
                            if attr_value(e, b"type").as_deref().unwrap_or("default") == "default"
                            {
                                page_setup.footer_rid = attr_value(e, b"id");
                            }
                        }
                        _ => {}
                    }
                    continue;
                }

                match ln.as_slice() {
                    b"tblHeader" if in_tr_pr => {
                        if let Some(tbl) = table_stack.last_mut() {
                            tbl.is_header_row = true;
                        }
                    }
                    b"gridSpan" if in_tc_pr => {
                        if let Some(tbl) = table_stack.last_mut() {
                            tbl.cell_colspan = attr_value(e, b"val")
                                .and_then(|s| s.parse::<u32>().ok())
                                .unwrap_or(1)
                                .max(1);
                        }
                    }
                    b"shd" if in_tc_pr => {
                        if let Some(tbl) = table_stack.last_mut() {
                            tbl.cell_bg =
                                attr_value(e, b"fill").and_then(|f| sanitize_hex_color(&f));
                        }
                    }
                    b"vAlign" if in_tc_pr => {
                        if let Some(tbl) = table_stack.last_mut() {
                            tbl.cell_valign = attr_value(e, b"val");
                        }
                    }
                    b"tcW" if in_tc_pr => {
                        if let Some(tbl) = table_stack.last_mut() {
                            if attr_value(e, b"type").as_deref().unwrap_or("dxa") == "dxa" {
                                if let Some(w) =
                                    attr_value(e, b"w").and_then(|s| s.parse::<f32>().ok())
                                {
                                    tbl.cell_width_pt = Some((w / 20.0).max(12.0));
                                }
                            }
                        }
                    }
                    _ if in_ppr => apply_ppr_tag(ln.as_slice(), e, &mut para_props),
                    _ if in_rpr => apply_rpr_tag(ln.as_slice(), e, &mut run_props),
                    b"tab" if in_run => {
                        let (_, base_r, _) = styles.resolve(para_props.style_id.as_deref());
                        flush_run_text(
                            &mut run_text,
                            &run_props,
                            &base_r,
                            &cur_link,
                            &mut para_html,
                            &mut para_plain,
                            &mut para_has_content,
                            &mut word_count,
                        );
                        para_html.push_str("<span style=\"display:inline-block;width:24pt;\"></span>");
                        para_has_content = true;
                    }
                    b"br" if in_run => {
                        let (_, base_r, _) = styles.resolve(para_props.style_id.as_deref());
                        flush_run_text(
                            &mut run_text,
                            &run_props,
                            &base_r,
                            &cur_link,
                            &mut para_html,
                            &mut para_plain,
                            &mut para_has_content,
                            &mut word_count,
                        );
                        if attr_value(e, b"type").as_deref() == Some("page") {
                            para_html.push_str("<div class=\"page-break\"></div>");
                            para_has_content = true;
                        } else {
                            para_html.push_str("<br/>");
                            para_has_content = true;
                        }
                    }
                    b"lastRenderedPageBreak" if in_run && table_stack.is_empty() => {
                        para_html.push_str("<div class=\"page-break\"></div>");
                        para_has_content = true;
                    }
                    b"extent" if in_run => {
                        if let (Some(cx), Some(cy)) = (
                            attr_value(e, b"cx").and_then(|s| s.parse::<f32>().ok()),
                            attr_value(e, b"cy").and_then(|s| s.parse::<f32>().ok()),
                        ) {
                            pending_img_extent_pt =
                                Some(((cx / 12700.0).max(8.0), (cy / 12700.0).max(8.0)));
                        }
                    }
                    b"blip" if in_para => {
                        if let Some(rid) = attr_value(e, b"embed") {
                            if let Some((target, DocxRelKind::Image)) = rels.get(&rid) {
                                let zip_path = if target.starts_with("word/") {
                                    target.clone()
                                } else {
                                    format!("word/{}", target.trim_start_matches('/'))
                                };
                                if let Some(saved) =
                                    extract_zip_media(archive, &zip_path, cache_path)
                                {
                                    let file_name = Path::new(&saved)
                                        .file_name()
                                        .and_then(|s| s.to_str())
                                        .unwrap_or(&saved);
                                    let dim_style = if let Some((w, _h)) = pending_img_extent_pt {
                                        format!("width:{w:.1}pt;max-width:100%;height:auto;")
                                    } else {
                                        "max-width:100%;height:auto;".to_string()
                                    };
                                    para_html.push_str(&format!(
                                        "<img src=\"{}\" style=\"{dim_style}vertical-align:middle;\"/>",
                                        escape_html(file_name)
                                    ));
                                    para_has_content = true;
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(e)) => {
                if in_text && in_run {
                    if let Ok(t) = e.unescape() {
                        run_text.push_str(&t);
                    }
                }
            }
            Ok(Event::End(ref e)) => {
                let ln = local_name(e.name().as_ref()).to_vec();
                match ln.as_slice() {
                    b"sectPr" => in_sect_pr = false,
                    b"trPr" => in_tr_pr = false,
                    b"tcPr" => in_tc_pr = false,
                    b"t" | b"delText" => {
                        if in_text && in_run {
                            let (_, base_r, _) = styles.resolve(para_props.style_id.as_deref());
                            flush_run_text(
                                &mut run_text,
                                &run_props,
                                &base_r,
                                &cur_link,
                                &mut para_html,
                                &mut para_plain,
                                &mut para_has_content,
                                &mut word_count,
                            );
                        }
                        in_text = false;
                    }
                    b"rPr" => in_rpr = false,
                    b"pPr" => in_ppr = false,
                    b"r" => {
                        let (_, base_r, _) = styles.resolve(para_props.style_id.as_deref());
                        flush_run_text(
                            &mut run_text,
                            &run_props,
                            &base_r,
                            &cur_link,
                            &mut para_html,
                            &mut para_plain,
                            &mut para_has_content,
                            &mut word_count,
                        );
                        in_run = false;
                    }
                    b"hyperlink" => cur_link = None,
                    b"p" if in_para => {
                        in_para = false;
                        let (mut resolved_p, resolved_r, heading_lvl) =
                            styles.resolve(para_props.style_id.as_deref());
                        resolved_p.merge_from(&para_props);

                        if resolved_p.page_break_before && table_stack.is_empty() {
                            push_target("<div class=\"page-break\"></div>", &mut table_stack, &mut html);
                        }

                        let mut p_style = String::new();
                        if let Some(ref jc) = resolved_p.jc {
                            p_style.push_str(&format!("text-align:{jc};"));
                        }
                        let base_indent = if resolved_p.is_list {
                            ((resolved_p.list_depth as f32) + 1.0) * 18.0
                        } else {
                            0.0
                        };
                        let left_pt = resolved_p.indent_left_pt.unwrap_or(0.0) + base_indent;
                        if left_pt > 0.0 {
                            p_style.push_str(&format!("margin-left:{left_pt:.1}pt;"));
                        }
                        if let Some(right_pt) = resolved_p.indent_right_pt {
                            p_style.push_str(&format!("margin-right:{right_pt:.1}pt;"));
                        }
                        let first_pt = if resolved_p.is_list && resolved_p.indent_first_pt.is_none()
                        {
                            -14.0
                        } else {
                            resolved_p.indent_first_pt.unwrap_or(0.0)
                        };
                        if first_pt.abs() > 0.1 {
                            p_style.push_str(&format!("text-indent:{first_pt:.1}pt;"));
                        }
                        let sb = resolved_p.space_before_pt.unwrap_or(0.0);
                        let sa = resolved_p
                            .space_after_pt
                            .unwrap_or(if !table_stack.is_empty() { 2.0 } else { 6.0 });
                        p_style.push_str(&format!("margin-top:{sb:.1}pt;margin-bottom:{sa:.1}pt;"));
                        if let Some(ref lh) = resolved_p.line_height_css {
                            p_style.push_str(&format!("line-height:{lh};"));
                        }
                        if let Some(ref bg) = resolved_p.bg_hex {
                            p_style.push_str(&format!("background-color:{bg};padding:3pt 5pt;"));
                        }
                        if let Some(ref bb) = resolved_p.border_bottom_css {
                            p_style.push_str(&format!("border-bottom:{bb};padding-bottom:3pt;"));
                        }
                        if let Some(ref ff) = resolved_r.font_family {
                            p_style.push_str(&format!("font-family:'{}',serif;", escape_html(ff)));
                        }
                        if let Some(sz) = resolved_r.font_size_pt {
                            p_style.push_str(&format!("font-size:{sz:.1}pt;"));
                        }
                        if let Some(ref c) = resolved_r.color_hex {
                            p_style.push_str(&format!("color:{c};"));
                        }

                        let inner = if para_has_content {
                            std::mem::take(&mut para_html)
                        } else {
                            "&nbsp;".to_string()
                        };

                        let bullet_prefix = if resolved_p.is_list {
                            "<span style=\"display:inline-block;width:14pt;text-indent:0;\">&#8226;</span>"
                        } else {
                            ""
                        };

                        let out_chunk = if let (true, Some(lvl)) = (collect_outline, heading_lvl) {
                            let title = para_plain.trim().to_string();
                            let idx = outline.len() as u32;
                            if !title.is_empty() {
                                outline.push(OutlineItem {
                                    title,
                                    level: lvl,
                                    target_index: idx,
                                });
                            }
                            format!(
                                "<h{lvl} id=\"h-{idx}\" style=\"{p_style}\">{bullet_prefix}{inner}</h{lvl}>"
                            )
                        } else {
                            format!("<p style=\"{p_style}\">{bullet_prefix}{inner}</p>")
                        };
                        push_target(&out_chunk, &mut table_stack, &mut html);
                    }
                    b"tc" if !table_stack.is_empty() => {
                        if let Some(tbl) = table_stack.last_mut() {
                            if tbl.in_cell {
                                tbl.in_cell = false;
                                let mut td_style = String::new();
                                if let Some(ref bg) = tbl.cell_bg {
                                    td_style.push_str(&format!("background-color:{bg};"));
                                } else if tbl.is_header_row || tbl.is_first_row {
                                    td_style.push_str("background-color:#f8fafc;");
                                }
                                if let Some(ref va) = tbl.cell_valign {
                                    let css_va = match va.as_str() {
                                        "center" => "middle",
                                        "bottom" => "bottom",
                                        _ => "top",
                                    };
                                    td_style.push_str(&format!("vertical-align:{css_va};"));
                                }
                                if let Some(w) = tbl.cell_width_pt {
                                    td_style.push_str(&format!("width:{w:.1}pt;"));
                                }
                                let colspan_attr = if tbl.cell_colspan > 1 {
                                    format!(" colspan=\"{}\"", tbl.cell_colspan)
                                } else {
                                    String::new()
                                };
                                let tag = if tbl.is_header_row { "th" } else { "td" };
                                let cell_html = format!(
                                    "<{tag}{colspan_attr} style=\"{td_style}\">{}</{tag}>",
                                    std::mem::take(&mut tbl.cell_buf)
                                );
                                tbl.cur_row_cells.push(cell_html);
                            }
                        }
                    }
                    b"tr" if !table_stack.is_empty() => {
                        if let Some(tbl) = table_stack.last_mut() {
                            let cells = std::mem::take(&mut tbl.cur_row_cells);
                            if !cells.is_empty() {
                                tbl.rows_html
                                    .push(format!("<tr>{}</tr>", cells.join("")));
                            }
                            tbl.is_first_row = false;
                        }
                    }
                    b"tbl" if !table_stack.is_empty() => {
                        if let Some(tbl) = table_stack.pop() {
                            if !tbl.rows_html.is_empty() {
                                let table_html = format!(
                                    "<table class=\"doc-table\">{}</table>",
                                    tbl.rows_html.join("")
                                );
                                push_target(&table_html, &mut table_stack, &mut html);
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => {
                return Err(OpisError::ParseError {
                    detail: format!("DOCX XML parse error: {e}"),
                })
            }
            _ => {}
        }
    }

    Ok((html, outline, word_count, page_setup))
}

fn parse_docx_print(
    path: &str,
    image_cache_dir: &str,
    meta: &mut DocumentMetadata,
) -> Result<PrintDocument, OpisError> {
    let p = Path::new(path);
    if is_ole_cfb_file(p) {
        meta.is_encrypted = true;
        return Err(OpisError::PasswordRequired);
    }

    let file = File::open(p)?;
    let mut archive = ZipArchive::new(BufReader::new(file)).map_err(|e| OpisError::ParseError {
        detail: format!("Invalid DOCX archive: {e}"),
    })?;

    if let Some(core_xml) = read_zip_entry_string(&mut archive, "docProps/core.xml") {
        parse_dublin_core(&core_xml, meta);
    }

    let rels = read_zip_entry_string(&mut archive, "word/_rels/document.xml.rels")
        .map(|x| parse_docx_rels(&x))
        .unwrap_or_default();

    let styles = read_zip_entry_string(&mut archive, "word/styles.xml")
        .map(|x| parse_docx_styles(&x))
        .unwrap_or_else(|| parse_docx_styles(""));

    let doc_xml =
        read_zip_entry_string(&mut archive, "word/document.xml").ok_or_else(|| {
            OpisError::ParseError {
                detail: "Missing word/document.xml".to_string(),
            }
        })?;

    let cache_path = Path::new(image_cache_dir);
    let _ = std::fs::create_dir_all(cache_path);

    let (html_body, outline, word_count, page_setup) = render_docx_xml_body(
        &doc_xml,
        &styles,
        &rels,
        &mut archive,
        cache_path,
        true,
    )?;

    let mut load_part = |rid_opt: &Option<String>, expected: DocxRelKind| -> Option<String> {
        let rid = rid_opt.as_ref()?;
        let (target, kind) = rels.get(rid)?;
        if *kind != expected {
            return None;
        }
        let zip_path = if target.starts_with("word/") {
            target.clone()
        } else {
            format!("word/{}", target.trim_start_matches('/'))
        };
        let xml = read_zip_entry_string(&mut archive, &zip_path)?;
        let (part_html, _, _, _) =
            render_docx_xml_body(&xml, &styles, &rels, &mut archive, cache_path, false).ok()?;
        let trimmed = part_html.trim().to_string();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        }
    };

    let header_html = load_part(&page_setup.header_rid, DocxRelKind::Header);
    let footer_html = load_part(&page_setup.footer_rid, DocxRelKind::Footer);

    meta.word_or_row_count = Some(word_count);

    Ok(PrintDocument {
        metadata: meta.clone(),
        html_body,
        page_width_pt: page_setup.width_pt,
        page_height_pt: page_setup.height_pt,
        margin_top_pt: page_setup.margin_top_pt,
        margin_right_pt: page_setup.margin_right_pt,
        margin_bottom_pt: page_setup.margin_bottom_pt,
        margin_left_pt: page_setup.margin_left_pt,
        header_html,
        footer_html,
        outline,
        image_cache_dir: image_cache_dir.to_string(),
    })
}
