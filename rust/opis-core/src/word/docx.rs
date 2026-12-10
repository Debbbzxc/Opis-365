use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use quick_xml::events::Event;
use quick_xml::Reader;
use zip::ZipArchive;

use crate::detect::is_ole_cfb_file;
use crate::model::{
    DocBlock, DocumentMetadata, OpisError, OutlineItem, TableRow, TextRun, WordDocument,
};

use super::{
    attr_value, count_words, extract_zip_media, local_name, merge_adjacent_runs, parse_dublin_core,
    plain_text_from_runs, read_zip_entry_string,
};

pub(super) fn parse_docx(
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
    let mut del_depth: usize = 0;
    let mut fallback_depth: usize = 0;

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => {
                let ln = local_name(e.name().as_ref()).to_vec();
                if ln.as_slice() == b"Fallback" {
                    fallback_depth += 1;
                    continue;
                }
                if fallback_depth > 0 {
                    continue;
                }
                if ln.as_slice() == b"del" {
                    del_depth += 1;
                    continue;
                }
                if del_depth > 0 {
                    continue;
                }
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
                    b"t" if in_run => {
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
                if fallback_depth > 0 || del_depth > 0 {
                    continue;
                }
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
                if fallback_depth == 0 && del_depth == 0 && in_text && in_run {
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
                if ln.as_slice() == b"Fallback" {
                    fallback_depth = fallback_depth.saturating_sub(1);
                    continue;
                }
                if fallback_depth > 0 {
                    continue;
                }
                if ln.as_slice() == b"del" {
                    del_depth = del_depth.saturating_sub(1);
                    continue;
                }
                if del_depth > 0 {
                    continue;
                }
                match ln.as_slice() {
                    b"t" => in_text = false,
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
