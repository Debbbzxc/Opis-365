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
    DocBlock, DocumentFormat, DocumentMetadata, OpisError, OutlineItem, TableRow, TextRun,
    WordDocument,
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
