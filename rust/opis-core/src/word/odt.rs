use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use quick_xml::events::Event;
use quick_xml::Reader;
use zip::ZipArchive;

use crate::model::{
    DocBlock, DocumentMetadata, OpisError, OutlineItem, TableRow, TextRun, WordDocument,
};

use super::{
    attr_value, count_words, extract_zip_media, local_name, merge_adjacent_runs, parse_dublin_core,
    plain_text_from_runs, read_zip_entry_string,
};

pub(super) fn parse_odt(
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
