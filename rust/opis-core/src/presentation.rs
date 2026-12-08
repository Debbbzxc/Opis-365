use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

use quick_xml::events::Event;
use quick_xml::Reader;
use zip::ZipArchive;

use crate::detect::{base_metadata, is_ole_cfb_file};
use crate::model::{
    DocBlock, DocumentFormat, DocumentMetadata, OpisError, PresentationDocument, SlideModel,
    TableRow, TextRun,
};

pub fn parse_presentation_impl(
    path: &str,
    image_cache_dir: &str,
) -> Result<PresentationDocument, OpisError> {
    let mut meta = base_metadata(path, None)?;
    match meta.format {
        DocumentFormat::Pptx => parse_pptx(path, image_cache_dir, &mut meta),
        DocumentFormat::Odp => parse_odp(path, image_cache_dir, &mut meta),
        other => Err(OpisError::UnsupportedFormat {
            detail: format!("Expected PPTX/ODP format, got {other:?}"),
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

fn read_zip_string(archive: &mut ZipArchive<BufReader<File>>, name: &str) -> Option<String> {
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

fn natural_slide_key(name: &str) -> (usize, String) {
    let digits: String = name.chars().filter(|c| c.is_ascii_digit()).collect();
    let num = digits.parse::<usize>().unwrap_or(usize::MAX);
    (num, name.to_string())
}

fn parse_pptx(
    path: &str,
    image_cache_dir: &str,
    meta: &mut DocumentMetadata,
) -> Result<PresentationDocument, OpisError> {
    let p = Path::new(path);
    if is_ole_cfb_file(p) {
        meta.is_encrypted = true;
        return Err(OpisError::PasswordRequired);
    }

    let file = File::open(p)?;
    let mut archive = ZipArchive::new(BufReader::new(file)).map_err(|e| OpisError::ParseError {
        detail: format!("Invalid PPTX archive: {e}"),
    })?;

    if let Some(core_xml) = read_zip_string(&mut archive, "docProps/core.xml") {
        let mut r = Reader::from_str(&core_xml);
        let mut tag = String::new();
        loop {
            match r.read_event() {
                Ok(Event::Start(ref e)) => {
                    tag = String::from_utf8_lossy(local_name(e.name().as_ref())).into_owned();
                }
                Ok(Event::Text(e)) => {
                    if let Ok(t) = e.unescape() {
                        let v = t.trim().to_string();
                        if !v.is_empty() {
                            if tag == "title" && meta.title.is_none() {
                                meta.title = Some(v);
                            } else if tag == "creator" && meta.author.is_none() {
                                meta.author = Some(v);
                            }
                        }
                    }
                }
                Ok(Event::End(_)) => tag.clear(),
                Ok(Event::Eof) | Err(_) => break,
                _ => {}
            }
        }
    }

    let mut slide_names: Vec<String> = Vec::new();
    for i in 0..archive.len() {
        if let Ok(entry) = archive.by_index(i) {
            let name = entry.name();
            if name.starts_with("ppt/slides/slide") && name.ends_with(".xml") {
                slide_names.push(name.to_string());
            }
        }
    }
    slide_names.sort_by_key(|s| natural_slide_key(s));

    let cache_path = Path::new(image_cache_dir);
    let mut slides: Vec<SlideModel> = Vec::with_capacity(slide_names.len());

    for (idx, slide_path) in slide_names.iter().enumerate() {
        let file_stem = Path::new(slide_path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("");
        let rels_path = format!("ppt/slides/_rels/{file_stem}.rels");

        let mut images_map: HashMap<String, String> = HashMap::new();
        let mut notes_path: Option<String> = None;

        if let Some(rels_xml) = read_zip_string(&mut archive, &rels_path) {
            let mut rr = Reader::from_str(&rels_xml);
            loop {
                match rr.read_event() {
                    Ok(Event::Empty(ref e)) | Ok(Event::Start(ref e)) => {
                        if local_name(e.name().as_ref()) == b"Relationship" {
                            let id = attr_value(e, b"Id").unwrap_or_default();
                            let target = attr_value(e, b"Target").unwrap_or_default();
                            let rtype = attr_value(e, b"Type").unwrap_or_default();
                            if rtype.ends_with("/image") && !id.is_empty() {
                                let normalized = target.replace("../", "ppt/");
                                let zip_target = if normalized.starts_with("ppt/") {
                                    normalized
                                } else {
                                    format!("ppt/slides/{}", normalized.trim_start_matches('/'))
                                };
                                images_map.insert(id, zip_target);
                            } else if rtype.ends_with("/notesSlide") && !target.is_empty() {
                                let normalized = target.replace("../", "ppt/");
                                notes_path = Some(normalized);
                            }
                        }
                    }
                    Ok(Event::Eof) | Err(_) => break,
                    _ => {}
                }
            }
        }

        let slide_xml = read_zip_string(&mut archive, slide_path).unwrap_or_default();
        let mut reader = Reader::from_str(&slide_xml);

        let mut slide_title: Option<String> = None;
        let mut blocks: Vec<DocBlock> = Vec::new();

        let mut in_table = false;
        let mut table_rows: Vec<Vec<String>> = Vec::new();
        let mut cur_row: Vec<String> = Vec::new();
        let mut in_cell = false;
        let mut cur_cell_text = String::new();

        let mut in_sp = false;
        let mut is_title_shape = false;
        let mut in_para = false;
        let mut para_runs: Vec<TextRun> = Vec::new();
        let mut in_run = false;
        let mut run_bold = false;
        let mut run_italic = false;
        let mut in_text = false;

        loop {
            match reader.read_event() {
                Ok(Event::Start(ref e)) => {
                    let ln = local_name(e.name().as_ref()).to_vec();
                    match ln.as_slice() {
                        b"sp" => {
                            in_sp = true;
                            is_title_shape = false;
                        }
                        b"ph" if in_sp => {
                            if let Some(t) = attr_value(e, b"type") {
                                if t == "title" || t == "ctrTitle" {
                                    is_title_shape = true;
                                }
                            }
                        }
                        b"tbl" => {
                            in_table = true;
                            table_rows.clear();
                        }
                        b"tr" if in_table => cur_row.clear(),
                        b"tc" if in_table => {
                            in_cell = true;
                            cur_cell_text.clear();
                        }
                        b"p" => {
                            in_para = true;
                            para_runs.clear();
                        }
                        b"r" if in_para => {
                            in_run = true;
                            run_bold = false;
                            run_italic = false;
                        }
                        b"rPr" if in_run => {
                            run_bold = attr_value(e, b"b").as_deref() == Some("1");
                            run_italic = attr_value(e, b"i").as_deref() == Some("1");
                        }
                        b"t" if in_run => in_text = true,
                        b"blip" => {
                            if let Some(rid) = attr_value(e, b"embed") {
                                if let Some(zip_img) = images_map.get(&rid) {
                                    if let Some(saved) =
                                        extract_zip_media(&mut archive, zip_img, cache_path)
                                    {
                                        blocks.push(DocBlock::Image {
                                            file_path: saved,
                                            caption: None,
                                        });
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
                        b"ph" if in_sp => {
                            if let Some(t) = attr_value(e, b"type") {
                                if t == "title" || t == "ctrTitle" {
                                    is_title_shape = true;
                                }
                            }
                        }
                        b"rPr" if in_run => {
                            run_bold = attr_value(e, b"b").as_deref() == Some("1");
                            run_italic = attr_value(e, b"i").as_deref() == Some("1");
                        }
                        b"blip" => {
                            if let Some(rid) = attr_value(e, b"embed") {
                                if let Some(zip_img) = images_map.get(&rid) {
                                    if let Some(saved) =
                                        extract_zip_media(&mut archive, zip_img, cache_path)
                                    {
                                        blocks.push(DocBlock::Image {
                                            file_path: saved,
                                            caption: None,
                                        });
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
                                    bold: run_bold,
                                    italic: run_italic,
                                    underline: false,
                                    strikethrough: false,
                                    code: false,
                                    link_url: None,
                                    color_hex: None,
                                });
                            }
                        }
                    }
                }
                Ok(Event::End(ref e)) => {
                    let ln = local_name(e.name().as_ref()).to_vec();
                    match ln.as_slice() {
                        b"t" => in_text = false,
                        b"r" => in_run = false,
                        b"p" if in_para => {
                            in_para = false;
                            if in_cell {
                                if !cur_cell_text.is_empty() && !cur_cell_text.ends_with('\n') {
                                    cur_cell_text.push('\n');
                                }
                            } else {
                                let plain: String =
                                    para_runs.iter().map(|r| r.text.as_str()).collect();
                                let trimmed = plain.trim();
                                if !trimmed.is_empty() {
                                    if is_title_shape && slide_title.is_none() {
                                        slide_title = Some(trimmed.to_string());
                                    } else {
                                        blocks.push(DocBlock::Paragraph {
                                            runs: std::mem::take(&mut para_runs),
                                        });
                                    }
                                }
                            }
                        }
                        b"sp" => {
                            in_sp = false;
                            is_title_shape = false;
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
                Ok(Event::Eof) | Err(_) => break,
                _ => {}
            }
        }

        let notes = notes_path
            .as_deref()
            .and_then(|np| read_zip_string(&mut archive, np))
            .map(|xml| extract_plain_xml_text(&xml))
            .filter(|s| !s.is_empty());

        slides.push(SlideModel {
            index: idx as u32,
            title: slide_title,
            blocks,
            notes,
        });
    }

    meta.page_or_sheet_count = Some(slides.len() as u32);
    Ok(PresentationDocument {
        metadata: meta.clone(),
        slides,
    })
}

fn extract_plain_xml_text(xml: &str) -> String {
    let mut r = Reader::from_str(xml);
    let mut out = String::new();
    let mut in_t = false;
    loop {
        match r.read_event() {
            Ok(Event::Start(ref e)) if local_name(e.name().as_ref()) == b"t" => in_t = true,
            Ok(Event::Text(e)) if in_t => {
                if let Ok(t) = e.unescape() {
                    out.push_str(&t);
                }
            }
            Ok(Event::End(ref e)) => {
                let name = e.name();
                let ln = local_name(name.as_ref());
                if ln == b"t" {
                    in_t = false;
                } else if ln == b"p" && !out.is_empty() && !out.ends_with('\n') {
                    out.push('\n');
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    out.trim().to_string()
}

fn parse_odp(
    path: &str,
    image_cache_dir: &str,
    meta: &mut DocumentMetadata,
) -> Result<PresentationDocument, OpisError> {
    let file = File::open(path)?;
    let mut archive = ZipArchive::new(BufReader::new(file)).map_err(|e| OpisError::ParseError {
        detail: format!("Invalid ODP archive: {e}"),
    })?;

    if let Some(manifest) = read_zip_string(&mut archive, "META-INF/manifest.xml") {
        if manifest.contains("encryption-data") {
            meta.is_encrypted = true;
            return Err(OpisError::PasswordRequired);
        }
    }

    let content_xml =
        read_zip_string(&mut archive, "content.xml").ok_or_else(|| OpisError::ParseError {
            detail: "Missing content.xml in ODP".to_string(),
        })?;

    let cache_path = Path::new(image_cache_dir);
    let mut reader = Reader::from_str(&content_xml);
    let mut slides: Vec<SlideModel> = Vec::new();

    let mut in_page = false;
    let mut in_notes = false;
    let mut cur_title: Option<String> = None;
    let mut cur_blocks: Vec<DocBlock> = Vec::new();
    let mut cur_notes = String::new();
    let mut in_para = false;
    let mut cur_text = String::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => {
                let ln = local_name(e.name().as_ref()).to_vec();
                match ln.as_slice() {
                    b"page" => {
                        in_page = true;
                        in_notes = false;
                        cur_title = None;
                        cur_blocks.clear();
                        cur_notes.clear();
                    }
                    b"notes" if in_page => {
                        in_notes = true;
                    }
                    b"p" if in_page => {
                        in_para = true;
                        cur_text.clear();
                    }
                    b"image" if in_page => {
                        if let Some(href) = attr_value(e, b"href") {
                            if let Some(saved) = extract_zip_media(&mut archive, &href, cache_path)
                            {
                                cur_blocks.push(DocBlock::Image {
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
                if in_page && local_name(e.name().as_ref()) == b"image" {
                    if let Some(href) = attr_value(e, b"href") {
                        if let Some(saved) = extract_zip_media(&mut archive, &href, cache_path) {
                            cur_blocks.push(DocBlock::Image {
                                file_path: saved,
                                caption: None,
                            });
                        }
                    }
                }
            }
            Ok(Event::Text(e)) => {
                if in_para {
                    if let Ok(t) = e.unescape() {
                        cur_text.push_str(&t);
                    }
                }
            }
            Ok(Event::End(ref e)) => {
                let ln = local_name(e.name().as_ref()).to_vec();
                match ln.as_slice() {
                    b"p" if in_para => {
                        in_para = false;
                        let trimmed = cur_text.trim();
                        if !trimmed.is_empty() {
                            if in_notes {
                                if !cur_notes.is_empty() {
                                    cur_notes.push('\n');
                                }
                                cur_notes.push_str(trimmed);
                            } else if cur_title.is_none() {
                                cur_title = Some(trimmed.to_string());
                            } else {
                                cur_blocks.push(DocBlock::Paragraph {
                                    runs: vec![TextRun {
                                        text: trimmed.to_string(),
                                        bold: false,
                                        italic: false,
                                        underline: false,
                                        strikethrough: false,
                                        code: false,
                                        link_url: None,
                                        color_hex: None,
                                    }],
                                });
                            }
                        }
                    }
                    b"notes" => in_notes = false,
                    b"page" if in_page => {
                        in_page = false;
                        let idx = slides.len() as u32;
                        slides.push(SlideModel {
                            index: idx,
                            title: cur_title.take(),
                            blocks: std::mem::take(&mut cur_blocks),
                            notes: if cur_notes.trim().is_empty() {
                                None
                            } else {
                                Some(cur_notes.trim().to_string())
                            },
                        });
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }

    meta.page_or_sheet_count = Some(slides.len() as u32);
    Ok(PresentationDocument {
        metadata: meta.clone(),
        slides,
    })
}
