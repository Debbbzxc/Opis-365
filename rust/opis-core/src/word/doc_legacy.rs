use std::fs::File;
use std::io::Read;
use std::path::Path;

use encoding_rs::WINDOWS_1252;

use crate::model::{
    DocBlock, DocumentMetadata, OpisError, OutlineItem, PrintDocument, TableRow, TextRun,
    WordDocument,
};

use super::html::{escape_html, word_doc_to_print_doc};
use super::count_words;

const OLE_MAGIC: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
const FREESECT: u32 = 0xFFFF_FFFF;
const ENDOFCHAIN: u32 = 0xFFFF_FFFE;
const MAXREGSECT: u32 = 0xFFFF_FFFA;

fn read_u16_le(buf: &[u8], off: usize) -> Option<u16> {
    buf.get(off..off + 2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
}

fn read_u32_le(buf: &[u8], off: usize) -> Option<u32> {
    buf.get(off..off + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

struct OleDirEntry {
    name: String,
    obj_type: u8,
    start_sect: u32,
    size: usize,
}

struct OleCfb<'a> {
    data: &'a [u8],
    sector_size: usize,
    mini_sector_size: usize,
    mini_cutoff: usize,
    fat: Vec<u32>,
    mini_fat: Vec<u32>,
    mini_stream: Vec<u8>,
    entries: Vec<OleDirEntry>,
}

impl<'a> OleCfb<'a> {
    fn parse(data: &'a [u8]) -> Result<Self, OpisError> {
        if data.len() < 512 || !data.starts_with(&OLE_MAGIC) {
            return Err(OpisError::ParseError {
                detail: "Not a valid OLE2 CFB file".to_string(),
            });
        }

        let sector_shift = read_u16_le(data, 0x1E).unwrap_or(9);
        if !(9..=12).contains(&sector_shift) {
            return Err(OpisError::ParseError {
                detail: format!("Invalid OLE2 sector shift: {sector_shift}"),
            });
        }
        let sector_size = 1usize << sector_shift;

        let mini_shift = read_u16_le(data, 0x20).unwrap_or(6);
        let mini_sector_size = if (4..=8).contains(&mini_shift) {
            1usize << mini_shift
        } else {
            64
        };

        let csect_fat = read_u32_le(data, 0x2C).unwrap_or(0) as usize;
        let sect_dir_start = read_u32_le(data, 0x30).unwrap_or(ENDOFCHAIN);
        let mini_cutoff = read_u32_le(data, 0x38).unwrap_or(4096) as usize;
        let sect_mini_fat_start = read_u32_le(data, 0x3C).unwrap_or(ENDOFCHAIN);
        let csect_mini_fat = read_u32_le(data, 0x40).unwrap_or(0) as usize;
        let sect_difat_start = read_u32_le(data, 0x44).unwrap_or(ENDOFCHAIN);
        let csect_difat = read_u32_le(data, 0x48).unwrap_or(0) as usize;

        let mut fat_sectors: Vec<u32> = Vec::with_capacity(csect_fat.min(4096));
        for i in 0..109 {
            if let Some(s) = read_u32_le(data, 0x4C + i * 4) {
                if s <= MAXREGSECT {
                    fat_sectors.push(s);
                }
            }
        }

        if csect_difat > 0 && sect_difat_start <= MAXREGSECT {
            let mut cur_difat = sect_difat_start;
            let entries_per_sect = (sector_size / 4).saturating_sub(1);
            for _ in 0..csect_difat.min(1024) {
                if cur_difat > MAXREGSECT {
                    break;
                }
                let off = 512usize.saturating_add((cur_difat as usize) * sector_size);
                if off + sector_size > data.len() {
                    break;
                }
                for j in 0..entries_per_sect {
                    if let Some(s) = read_u32_le(data, off + j * 4) {
                        if s <= MAXREGSECT {
                            fat_sectors.push(s);
                        }
                    }
                }
                cur_difat = read_u32_le(data, off + entries_per_sect * 4).unwrap_or(ENDOFCHAIN);
            }
        }

        let ints_per_sector = sector_size / 4;
        let mut fat: Vec<u32> = Vec::with_capacity(fat_sectors.len() * ints_per_sector);
        for fs in fat_sectors {
            let off = 512usize.saturating_add((fs as usize) * sector_size);
            if off + sector_size > data.len() {
                break;
            }
            for j in 0..ints_per_sector {
                fat.push(read_u32_le(data, off + j * 4).unwrap_or(FREESECT));
            }
        }

        let mut cfb = Self {
            data,
            sector_size,
            mini_sector_size,
            mini_cutoff,
            fat,
            mini_fat: Vec::new(),
            mini_stream: Vec::new(),
            entries: Vec::new(),
        };

        let dir_bytes = cfb.read_fat_chain(sect_dir_start, None);
        for chunk in dir_bytes.chunks_exact(128) {
            let obj_type = chunk[0x42];
            if obj_type == 0 {
                continue;
            }
            let name_len = (read_u16_le(chunk, 0x40).unwrap_or(0) as usize).min(64);
            let mut u16_units = Vec::with_capacity(name_len / 2);
            for pair in chunk[..name_len].chunks_exact(2) {
                let code = u16::from_le_bytes([pair[0], pair[1]]);
                if code == 0 {
                    break;
                }
                u16_units.push(code);
            }
            let name = String::from_utf16_lossy(&u16_units);
            let start_sect = read_u32_le(chunk, 0x74).unwrap_or(ENDOFCHAIN);
            let size = if sector_size >= 4096 {
                let lo = read_u32_le(chunk, 0x78).unwrap_or(0) as u64;
                let hi = read_u32_le(chunk, 0x7C).unwrap_or(0) as u64;
                ((hi << 32) | lo).min(64 * 1024 * 1024) as usize
            } else {
                read_u32_le(chunk, 0x78).unwrap_or(0) as usize
            };
            cfb.entries.push(OleDirEntry {
                name,
                obj_type,
                start_sect,
                size,
            });
        }

        if let Some(root) = cfb.entries.iter().find(|e| e.obj_type == 5) {
            let root_start = root.start_sect;
            let root_size = root.size;
            if root_start <= MAXREGSECT && root_size > 0 {
                cfb.mini_stream = cfb.read_fat_chain(root_start, Some(root_size));
            }
        }

        if csect_mini_fat > 0 && sect_mini_fat_start <= MAXREGSECT {
            let mf_bytes = cfb.read_fat_chain(sect_mini_fat_start, None);
            cfb.mini_fat = mf_bytes
                .chunks_exact(4)
                .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                .collect();
        }

        Ok(cfb)
    }

    fn read_fat_chain(&self, start_sect: u32, max_bytes: Option<usize>) -> Vec<u8> {
        let mut out = Vec::new();
        let mut cur = start_sect;
        let max_steps = self.fat.len().max(1);
        for _ in 0..max_steps {
            if cur > MAXREGSECT {
                break;
            }
            let off = 512usize.saturating_add((cur as usize) * self.sector_size);
            if off >= self.data.len() {
                break;
            }
            let end = (off + self.sector_size).min(self.data.len());
            out.extend_from_slice(&self.data[off..end]);
            if let Some(limit) = max_bytes {
                if out.len() >= limit {
                    out.truncate(limit);
                    break;
                }
            }
            cur = self.fat.get(cur as usize).copied().unwrap_or(ENDOFCHAIN);
        }
        out
    }

    fn read_mini_chain(&self, start_sect: u32, size: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(size);
        let mut cur = start_sect;
        let max_steps = self.mini_fat.len().max(1);
        for _ in 0..max_steps {
            if cur > MAXREGSECT || out.len() >= size {
                break;
            }
            let off = (cur as usize) * self.mini_sector_size;
            if off >= self.mini_stream.len() {
                break;
            }
            let end = (off + self.mini_sector_size).min(self.mini_stream.len());
            out.extend_from_slice(&self.mini_stream[off..end]);
            cur = self
                .mini_fat
                .get(cur as usize)
                .copied()
                .unwrap_or(ENDOFCHAIN);
        }
        out.truncate(size);
        out
    }

    fn has_stream(&self, name: &str) -> bool {
        self.entries
            .iter()
            .any(|e| e.obj_type == 2 && e.name.eq_ignore_ascii_case(name))
    }

    fn read_stream(&self, name: &str) -> Option<Vec<u8>> {
        let entry = self
            .entries
            .iter()
            .find(|e| e.obj_type == 2 && e.name == name)
            .or_else(|| {
                self.entries
                    .iter()
                    .find(|e| e.obj_type == 2 && e.name.eq_ignore_ascii_case(name))
            })?;
        if entry.size == 0 {
            return Some(Vec::new());
        }
        if entry.size < self.mini_cutoff && !self.mini_stream.is_empty() && !self.mini_fat.is_empty()
        {
            Some(self.read_mini_chain(entry.start_sect, entry.size))
        } else {
            Some(self.read_fat_chain(entry.start_sect, Some(entry.size)))
        }
    }
}

pub fn ole_cfb_has_stream(path: &Path, target_name: &str) -> bool {
    let Ok(mut f) = File::open(path) else {
        return false;
    };
    let Ok(meta) = f.metadata() else {
        return false;
    };
    if meta.len() > 64 * 1024 * 1024 {
        return false;
    }
    let mut bytes = Vec::new();
    if f.read_to_end(&mut bytes).is_err() {
        return false;
    }
    OleCfb::parse(&bytes)
        .map(|cfb| cfb.has_stream(target_name))
        .unwrap_or(false)
}

fn extract_ole_doc_text(bytes: &[u8], meta: &mut DocumentMetadata) -> Result<String, OpisError> {
    let cfb = OleCfb::parse(bytes)?;
    let wd = cfb
        .read_stream("WordDocument")
        .ok_or_else(|| OpisError::ParseError {
            detail: "Missing WordDocument stream in .doc file".to_string(),
        })?;
    if wd.len() < 34 {
        return Err(OpisError::ParseError {
            detail: "Truncated WordDocument FIB header".to_string(),
        });
    }

    let w_ident = read_u16_le(&wd, 0).unwrap_or(0);
    if w_ident != 0xA5EC {
        return Err(OpisError::UnsupportedFormat {
            detail: format!("Unsupported legacy Word binary signature 0x{w_ident:04X}"),
        });
    }

    let flags = read_u16_le(&wd, 0x0A).unwrap_or(0);
    if (flags & 0x0100) != 0 {
        meta.is_encrypted = true;
        return Err(OpisError::PasswordRequired);
    }
    let table_name = if (flags & 0x0200) != 0 {
        "1Table"
    } else {
        "0Table"
    };
    let table_stream = cfb
        .read_stream(table_name)
        .ok_or_else(|| OpisError::ParseError {
            detail: format!("Missing {table_name} stream in .doc file"),
        })?;

    let csw = read_u16_le(&wd, 0x20).unwrap_or(14) as usize;
    let fib_rg_lw_pos = 34 + csw * 2;
    let cslw = read_u16_le(&wd, fib_rg_lw_pos).unwrap_or(22) as usize;
    let ccp_text = read_u32_le(&wd, fib_rg_lw_pos + 2 + 12).unwrap_or(0) as usize;

    let cb_rg_fc_lcb_pos = fib_rg_lw_pos + 2 + cslw * 4;
    let cb_rg_fc_lcb = read_u16_le(&wd, cb_rg_fc_lcb_pos).unwrap_or(0) as usize;
    if cb_rg_fc_lcb <= 33 {
        return Err(OpisError::ParseError {
            detail: "FIB missing fcClx/lcbClx entry".to_string(),
        });
    }

    let clx_entry_pos = cb_rg_fc_lcb_pos + 2 + 33 * 8;
    let fc_clx = read_u32_le(&wd, clx_entry_pos).unwrap_or(0) as usize;
    let lcb_clx = read_u32_le(&wd, clx_entry_pos + 4).unwrap_or(0) as usize;

    if fc_clx.saturating_add(lcb_clx) > table_stream.len() || lcb_clx == 0 {
        return Err(OpisError::ParseError {
            detail: "Invalid CLX piece table range in .doc".to_string(),
        });
    }

    let clx = &table_stream[fc_clx..fc_clx + lcb_clx];
    let mut pos = 0usize;
    while pos < clx.len() && clx[pos] == 0x01 {
        let cb_grpprl = read_u16_le(clx, pos + 1).unwrap_or(0) as usize;
        pos = pos.saturating_add(3 + cb_grpprl);
    }
    if pos + 5 > clx.len() || clx[pos] != 0x02 {
        return Err(OpisError::ParseError {
            detail: "Missing Pcdt piece descriptor table in .doc".to_string(),
        });
    }

    let lcb_pcdt = read_u32_le(clx, pos + 1).unwrap_or(0) as usize;
    let plc_start = pos + 5;
    if plc_start + lcb_pcdt > clx.len() || lcb_pcdt < 4 {
        return Err(OpisError::ParseError {
            detail: "Truncated PlcPcd table in .doc".to_string(),
        });
    }

    let plc = &clx[plc_start..plc_start + lcb_pcdt];
    let piece_count = (lcb_pcdt - 4) / 12;
    let mut out = String::new();
    let mut chars_emitted = 0usize;

    for i in 0..piece_count {
        if ccp_text > 0 && chars_emitted >= ccp_text {
            break;
        }
        let cp_start = read_u32_le(plc, i * 4).unwrap_or(0) as usize;
        let cp_end = read_u32_le(plc, (i + 1) * 4).unwrap_or(0) as usize;
        let mut char_len = cp_end.saturating_sub(cp_start);
        if ccp_text > 0 && chars_emitted + char_len > ccp_text {
            char_len = ccp_text - chars_emitted;
        }
        if char_len == 0 {
            continue;
        }

        let pcd_off = 4 * (piece_count + 1) + i * 8;
        let fc_raw = read_u32_le(plc, pcd_off + 2).unwrap_or(0);
        let is_compressed = (fc_raw & 0x4000_0000) != 0;
        let fc_addr = (fc_raw & 0x3FFF_FFFF) as usize;

        if is_compressed {
            let byte_off = fc_addr / 2;
            let end = byte_off.saturating_add(char_len).min(wd.len());
            if byte_off < end {
                let (decoded, _, _) = WINDOWS_1252.decode(&wd[byte_off..end]);
                out.push_str(&decoded);
                chars_emitted += end - byte_off;
            }
        } else {
            let byte_off = fc_addr;
            let end = byte_off.saturating_add(char_len * 2).min(wd.len());
            if byte_off + 2 <= end {
                let units: Vec<u16> = wd[byte_off..end]
                    .chunks_exact(2)
                    .map(|b| u16::from_le_bytes([b[0], b[1]]))
                    .collect();
                out.push_str(&String::from_utf16_lossy(&units));
                chars_emitted += units.len();
            }
        }
    }

    Ok(out)
}

enum DocSegment {
    Paragraph(String),
    Table(Vec<Vec<String>>),
    PageBreak,
}

fn doc_text_to_segments(raw: &str) -> Vec<DocSegment> {
    let mut segments: Vec<DocSegment> = Vec::new();
    let mut cur_para = String::new();
    let mut cur_row: Vec<String> = Vec::new();
    let mut table_rows: Vec<Vec<String>> = Vec::new();
    let mut field_instr_stack: Vec<bool> = Vec::new();

    let flush_table = |table_rows: &mut Vec<Vec<String>>, segments: &mut Vec<DocSegment>| {
        if !table_rows.is_empty() {
            segments.push(DocSegment::Table(std::mem::take(table_rows)));
        }
    };

    for ch in raw.chars() {
        match ch {
            '\u{0013}' => {
                field_instr_stack.push(true);
            }
            '\u{0014}' => {
                if let Some(top) = field_instr_stack.last_mut() {
                    *top = false;
                }
            }
            '\u{0015}' => {
                field_instr_stack.pop();
            }
            _ if field_instr_stack.last().copied().unwrap_or(false) => {}
            '\u{0007}' => {
                if cur_para.trim().is_empty() && !cur_row.is_empty() {
                    table_rows.push(std::mem::take(&mut cur_row));
                } else {
                    cur_row.push(cur_para.trim().to_string());
                }
                cur_para.clear();
            }
            '\r' => {
                if !cur_row.is_empty() {
                    cur_para.push('\n');
                } else {
                    flush_table(&mut table_rows, &mut segments);
                    let trimmed = cur_para.trim();
                    if !trimmed.is_empty() {
                        segments.push(DocSegment::Paragraph(trimmed.to_string()));
                    }
                    cur_para.clear();
                }
            }
            '\n' => {}
            '\u{000B}' => {
                cur_para.push('\n');
            }
            '\u{000C}' => {
                if !cur_row.is_empty() {
                    table_rows.push(std::mem::take(&mut cur_row));
                }
                flush_table(&mut table_rows, &mut segments);
                let trimmed = cur_para.trim();
                if !trimmed.is_empty() {
                    segments.push(DocSegment::Paragraph(trimmed.to_string()));
                    cur_para.clear();
                }
                segments.push(DocSegment::PageBreak);
            }
            '\u{0000}' | '\u{0001}' | '\u{0008}' => {}
            other => {
                cur_para.push(other);
            }
        }
    }

    if !cur_row.is_empty() {
        if !cur_para.trim().is_empty() {
            cur_row.push(cur_para.trim().to_string());
            cur_para.clear();
        }
        table_rows.push(cur_row);
    }
    flush_table(&mut table_rows, &mut segments);
    let trimmed = cur_para.trim();
    if !trimmed.is_empty() {
        segments.push(DocSegment::Paragraph(trimmed.to_string()));
    }

    segments
}

fn strip_html_to_segments(html: &str) -> Vec<DocSegment> {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    let mut in_ignore = false;
    let mut tag_name = String::new();

    for ch in html.chars() {
        if ch == '<' {
            in_tag = true;
            tag_name.clear();
            continue;
        }
        if ch == '>' && in_tag {
            in_tag = false;
            let lower = tag_name.trim().to_ascii_lowercase();
            let clean = lower.trim_start_matches('/');
            let is_end = lower.starts_with('/');
            if clean == "script" || clean == "style" {
                in_ignore = !is_end;
            } else if matches!(clean, "p" | "div" | "br" | "tr" | "li" | "h1" | "h2" | "h3" | "h4")
            {
                out.push('\r');
            }
            continue;
        }
        if in_tag {
            if tag_name.len() < 32 {
                tag_name.push(ch);
            }
            continue;
        }
        if !in_ignore {
            out.push(ch);
        }
    }

    let unescaped = out
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'");

    unescaped
        .split(['\r', '\n'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| DocSegment::Paragraph(s.to_string()))
        .collect()
}

fn load_doc_segments(
    path: &str,
    meta: &mut DocumentMetadata,
) -> Result<Option<Vec<DocSegment>>, OpisError> {
    let bytes = std::fs::read(path)?;
    if bytes.starts_with(b"{\\rtf") {
        return Ok(None);
    }
    if bytes.starts_with(&OLE_MAGIC) {
        let raw = extract_ole_doc_text(&bytes, meta)?;
        return Ok(Some(doc_text_to_segments(&raw)));
    }

    let text = match std::str::from_utf8(&bytes) {
        Ok(s) => s.to_string(),
        Err(_) => WINDOWS_1252.decode(&bytes).0.into_owned(),
    };
    let trimmed = text.trim_start();
    let lower_prefix = trimmed
        .chars()
        .take(64)
        .collect::<String>()
        .to_ascii_lowercase();
    if lower_prefix.starts_with("<!doctype html")
        || lower_prefix.starts_with("<html")
        || lower_prefix.starts_with("<body")
        || lower_prefix.starts_with("<p>")
    {
        return Ok(Some(strip_html_to_segments(&text)));
    }

    let segs = text
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| DocSegment::Paragraph(s.to_string()))
        .collect();
    Ok(Some(segs))
}

pub(super) fn parse_doc(path: &str, meta: &mut DocumentMetadata) -> Result<WordDocument, OpisError> {
    let Some(segments) = load_doc_segments(path, meta)? else {
        return super::rtf::parse_rtf(path, meta);
    };

    let mut blocks = Vec::new();
    for seg in segments {
        match seg {
            DocSegment::Paragraph(text) => {
                blocks.push(DocBlock::Paragraph {
                    runs: vec![TextRun {
                        text,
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
            DocSegment::Table(mut rows) => {
                if !rows.is_empty() {
                    let headers = rows.remove(0);
                    let row_models = rows.into_iter().map(|cells| TableRow { cells }).collect();
                    blocks.push(DocBlock::Table {
                        headers,
                        rows: row_models,
                    });
                }
            }
            DocSegment::PageBreak => {
                blocks.push(DocBlock::Divider);
            }
        }
    }

    meta.word_or_row_count = Some(count_words(&blocks));
    Ok(WordDocument {
        metadata: meta.clone(),
        blocks,
        outline: Vec::new(),
    })
}

pub(super) fn parse_doc_print(
    path: &str,
    image_cache_dir: &str,
    meta: &mut DocumentMetadata,
) -> Result<PrintDocument, OpisError> {
    let Some(segments) = load_doc_segments(path, meta)? else {
        let rtf_doc = super::rtf::parse_rtf(path, meta)?;
        return Ok(word_doc_to_print_doc(rtf_doc, image_cache_dir));
    };

    let mut html = String::new();
    let mut word_count = 0u64;
    let outline: Vec<OutlineItem> = Vec::new();

    for seg in segments {
        match seg {
            DocSegment::Paragraph(text) => {
                word_count += text.split_whitespace().count() as u64;
                let escaped = escape_html(&text).replace('\n', "<br/>");
                html.push_str(&format!("<p style=\"margin:0 0 8pt 0;\">{escaped}</p>"));
            }
            DocSegment::Table(rows) => {
                if !rows.is_empty() {
                    html.push_str("<table class=\"doc-table default-grid\"><tbody>");
                    for row in rows {
                        html.push_str("<tr>");
                        for cell in row {
                            word_count += cell.split_whitespace().count() as u64;
                            let escaped = escape_html(&cell).replace('\n', "<br/>");
                            html.push_str(&format!("<td>{escaped}</td>"));
                        }
                        html.push_str("</tr>");
                    }
                    html.push_str("</tbody></table>");
                }
            }
            DocSegment::PageBreak => {
                html.push_str("<div class=\"page-break\"></div>");
            }
        }
    }

    if html.is_empty() {
        let dummy = WordDocument {
            metadata: meta.clone(),
            blocks: Vec::new(),
            outline: Vec::new(),
        };
        return Ok(word_doc_to_print_doc(dummy, image_cache_dir));
    }

    meta.word_or_row_count = Some(word_count);
    Ok(PrintDocument {
        metadata: meta.clone(),
        html_body: html,
        page_width_pt: 612.0,
        page_height_pt: 792.0,
        margin_top_pt: 72.0,
        margin_right_pt: 72.0,
        margin_bottom_pt: 72.0,
        margin_left_pt: 72.0,
        header_html: None,
        footer_html: None,
        outline,
        image_cache_dir: image_cache_dir.to_string(),
    })
}
