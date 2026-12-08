use std::fs::File;
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::sync::Mutex;

use pulldown_cmark::{Event as MdEvent, HeadingLevel, Options, Parser, Tag, TagEnd};

use crate::detect::base_metadata;
use crate::model::{
    DocBlock, DocumentFormat, DocumentMetadata, OpisError, OutlineItem, SyntaxKind, SyntaxSpan,
    TableRow, TextLine, TextLineChunk, TextRun, TextSearchHit, WordDocument,
};

const LINE_CHECKPOINT_STRIDE: u64 = 200;
const PRETTY_FORMAT_LIMIT_BYTES: u64 = 4 * 1024 * 1024;

enum TextBackend {
    InMemory {
        lines: Vec<String>,
        format: DocumentFormat,
    },
    IndexedFile {
        path: String,
        total_lines: u64,
        checkpoints: Vec<(u64, u64)>, // (line_idx, byte_offset)
        format: DocumentFormat,
    },
}

#[derive(uniffi::Object)]
pub struct TextHandle {
    meta: DocumentMetadata,
    backend: Mutex<TextBackend>,
}

#[uniffi::export]
impl TextHandle {
    pub fn metadata(&self) -> DocumentMetadata {
        self.meta.clone()
    }

    pub fn total_lines(&self) -> u64 {
        match self.backend.lock() {
            Ok(guard) => match &*guard {
                TextBackend::InMemory { lines, .. } => lines.len() as u64,
                TextBackend::IndexedFile { total_lines, .. } => *total_lines,
            },
            Err(_) => 0,
        }
    }

    pub fn get_lines(&self, start_line: u64, limit: u32) -> Result<TextLineChunk, OpisError> {
        let guard = self.backend.lock().map_err(|_| OpisError::ParseError {
            detail: "Lock poisoned".to_string(),
        })?;
        match &*guard {
            TextBackend::InMemory { lines, format } => {
                let total = lines.len() as u64;
                let start = (start_line as usize).min(lines.len());
                let end = start.saturating_add(limit as usize).min(lines.len());
                let mut out = Vec::with_capacity(end - start);
                for (offset, text) in lines[start..end].iter().enumerate() {
                    let ln = (start + offset) as u64 + 1;
                    out.push(TextLine {
                        line_number: ln,
                        text: text.clone(),
                        spans: highlight_line(text, *format),
                    });
                }
                Ok(TextLineChunk {
                    start_line,
                    total_lines: total,
                    lines: out,
                })
            }
            TextBackend::IndexedFile {
                path,
                total_lines,
                checkpoints,
                format,
            } => {
                if start_line >= *total_lines || limit == 0 {
                    return Ok(TextLineChunk {
                        start_line,
                        total_lines: *total_lines,
                        lines: Vec::new(),
                    });
                }
                let cp_idx = (start_line / LINE_CHECKPOINT_STRIDE) as usize;
                let (cp_line, cp_byte) = checkpoints.get(cp_idx).copied().unwrap_or((0, 0));

                let mut file = File::open(path)?;
                file.seek(SeekFrom::Start(cp_byte))?;
                let mut reader = BufReader::new(file);

                let mut cur_line = cp_line;
                let mut out = Vec::with_capacity(limit as usize);
                let mut buf = Vec::new();

                while out.len() < limit as usize {
                    buf.clear();
                    let bytes_read = reader.read_until(b'\n', &mut buf)?;
                    if bytes_read == 0 {
                        break;
                    }
                    if cur_line >= start_line {
                        let s = decode_line_lossy(&buf);
                        out.push(TextLine {
                            line_number: cur_line + 1,
                            spans: highlight_line(&s, *format),
                            text: s,
                        });
                    }
                    cur_line += 1;
                }

                Ok(TextLineChunk {
                    start_line,
                    total_lines: *total_lines,
                    lines: out,
                })
            }
        }
    }

    pub fn search(&self, query: String, max_hits: u32) -> Result<Vec<TextSearchHit>, OpisError> {
        let q = query.trim().to_ascii_lowercase();
        if q.is_empty() || max_hits == 0 {
            return Ok(Vec::new());
        }
        let guard = self.backend.lock().map_err(|_| OpisError::ParseError {
            detail: "Lock poisoned".to_string(),
        })?;
        let mut hits = Vec::new();
        match &*guard {
            TextBackend::InMemory { lines, .. } => {
                for (idx, line) in lines.iter().enumerate() {
                    if let Some(col) = line.to_ascii_lowercase().find(&q) {
                        hits.push(TextSearchHit {
                            line_number: idx as u64 + 1,
                            column: col as u32,
                            preview: line.chars().take(100).collect(),
                        });
                        if hits.len() >= max_hits as usize {
                            break;
                        }
                    }
                }
            }
            TextBackend::IndexedFile { path, .. } => {
                let file = File::open(path)?;
                let mut reader = BufReader::new(file);
                let mut buf = Vec::new();
                let mut line_idx = 0u64;
                loop {
                    buf.clear();
                    let n = reader.read_until(b'\n', &mut buf)?;
                    if n == 0 {
                        break;
                    }
                    let line = decode_line_lossy(&buf);
                    if let Some(col) = line.to_ascii_lowercase().find(&q) {
                        hits.push(TextSearchHit {
                            line_number: line_idx + 1,
                            column: col as u32,
                            preview: line.chars().take(100).collect(),
                        });
                        if hits.len() >= max_hits as usize {
                            break;
                        }
                    }
                    line_idx += 1;
                }
            }
        }
        Ok(hits)
    }
}

fn decode_line_lossy(raw: &[u8]) -> String {
    let trimmed = raw
        .strip_suffix(b"\n")
        .unwrap_or(raw);
    let trimmed = trimmed.strip_suffix(b"\r").unwrap_or(trimmed);
    let trimmed = trimmed.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(trimmed);
    String::from_utf8_lossy(trimmed).into_owned()
}

pub fn open_text_document_impl(path: &str) -> Result<TextHandle, OpisError> {
    let mut meta = base_metadata(path, None)?;

    if matches!(meta.format, DocumentFormat::Json | DocumentFormat::Xml)
        && meta.file_size_bytes <= PRETTY_FORMAT_LIMIT_BYTES
    {
        let raw_bytes = std::fs::read(path)?;
        let raw_text = String::from_utf8_lossy(&raw_bytes);
        let formatted = match meta.format {
            DocumentFormat::Json => {
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(raw_text.trim_start_matches('\u{feff}')) {
                    serde_json::to_string_pretty(&val).unwrap_or_else(|_| raw_text.into_owned())
                } else {
                    raw_text.into_owned()
                }
            }
            DocumentFormat::Xml => pretty_xml_or_raw(&raw_text),
            _ => raw_text.into_owned(),
        };
        let lines: Vec<String> = formatted.lines().map(|l| l.to_string()).collect();
        let total = lines.len() as u64;
        meta.word_or_row_count = Some(total);
        return Ok(TextHandle {
            meta: meta.clone(),
            backend: Mutex::new(TextBackend::InMemory {
                lines,
                format: meta.format,
            }),
        });
    }

    // Streaming line-indexed mode for TXT, LOG, and large JSON/XML
    let file = File::open(path)?;
    let mut reader = BufReader::new(file);
    let mut checkpoints = Vec::new();
    let mut buf = Vec::new();
    let mut line_idx = 0u64;
    let mut byte_offset = 0u64;

    loop {
        buf.clear();
        let n = reader.read_until(b'\n', &mut buf)?;
        if n == 0 {
            break;
        }
        if line_idx % LINE_CHECKPOINT_STRIDE == 0 {
            checkpoints.push((line_idx, byte_offset));
        }
        byte_offset += n as u64;
        line_idx += 1;
    }

    meta.word_or_row_count = Some(line_idx);
    Ok(TextHandle {
        meta: meta.clone(),
        backend: Mutex::new(TextBackend::IndexedFile {
            path: path.to_string(),
            total_lines: line_idx,
            checkpoints,
            format: meta.format,
        }),
    })
}

fn pretty_xml_or_raw(src: &str) -> String {
    use quick_xml::events::Event;
    use quick_xml::{Reader, Writer};

    let mut reader = Reader::from_str(src);
    reader.config_mut().trim_text(true);
    let mut writer = Writer::new_with_indent(Vec::new(), b' ', 2);

    loop {
        match reader.read_event() {
            Ok(Event::Eof) => break,
            Ok(ev) => {
                if writer.write_event(ev).is_err() {
                    return src.to_string();
                }
            }
            Err(_) => return src.to_string(),
        }
    }

    String::from_utf8(writer.into_inner()).unwrap_or_else(|_| src.to_string())
}

fn highlight_line(line: &str, format: DocumentFormat) -> Vec<SyntaxSpan> {
    match format {
        DocumentFormat::Json => highlight_json_line(line),
        DocumentFormat::Xml => highlight_xml_line(line),
        _ => vec![SyntaxSpan {
            text: line.to_string(),
            kind: SyntaxKind::Normal,
        }],
    }
}

fn highlight_json_line(line: &str) -> Vec<SyntaxSpan> {
    let mut spans = Vec::new();
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        let ch = chars[i];
        if ch == '"' {
            let start = i;
            i += 1;
            while i < chars.len() {
                if chars[i] == '\\' && i + 1 < chars.len() {
                    i += 2;
                } else if chars[i] == '"' {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
            let token: String = chars[start..i].iter().collect();
            let mut j = i;
            while j < chars.len() && chars[j].is_whitespace() {
                j += 1;
            }
            let is_key = j < chars.len() && chars[j] == ':';
            spans.push(SyntaxSpan {
                text: token,
                kind: if is_key {
                    SyntaxKind::Key
                } else {
                    SyntaxKind::StringLiteral
                },
            });
        } else if ch.is_ascii_digit() || (ch == '-' && i + 1 < chars.len() && chars[i + 1].is_ascii_digit()) {
            let start = i;
            i += 1;
            while i < chars.len()
                && (chars[i].is_ascii_digit()
                    || matches!(chars[i], '.' | 'e' | 'E' | '+' | '-'))
            {
                i += 1;
            }
            spans.push(SyntaxSpan {
                text: chars[start..i].iter().collect(),
                kind: SyntaxKind::Number,
            });
        } else if ch.is_ascii_alphabetic() {
            let start = i;
            while i < chars.len() && chars[i].is_ascii_alphabetic() {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            let kind = if matches!(word.as_str(), "true" | "false" | "null") {
                SyntaxKind::Keyword
            } else {
                SyntaxKind::Normal
            };
            spans.push(SyntaxSpan { text: word, kind });
        } else if matches!(ch, '{' | '}' | '[' | ']' | ':' | ',') {
            spans.push(SyntaxSpan {
                text: ch.to_string(),
                kind: SyntaxKind::Punctuation,
            });
            i += 1;
        } else {
            let start = i;
            while i < chars.len()
                && chars[i] != '"'
                && !chars[i].is_ascii_digit()
                && !chars[i].is_ascii_alphabetic()
                && !matches!(chars[i], '{' | '}' | '[' | ']' | ':' | ',' | '-')
            {
                i += 1;
            }
            spans.push(SyntaxSpan {
                text: chars[start..i].iter().collect(),
                kind: SyntaxKind::Normal,
            });
        }
    }
    spans
}

fn highlight_xml_line(line: &str) -> Vec<SyntaxSpan> {
    let trimmed = line.trim_start();
    if trimmed.starts_with("<!--") {
        return vec![SyntaxSpan {
            text: line.to_string(),
            kind: SyntaxKind::Comment,
        }];
    }
    let mut spans = Vec::new();
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '<' {
            let start = i;
            while i < chars.len() && chars[i] != '>' {
                i += 1;
            }
            if i < chars.len() {
                i += 1;
            }
            spans.push(SyntaxSpan {
                text: chars[start..i].iter().collect(),
                kind: SyntaxKind::Tag,
            });
        } else {
            let start = i;
            while i < chars.len() && chars[i] != '<' {
                i += 1;
            }
            spans.push(SyntaxSpan {
                text: chars[start..i].iter().collect(),
                kind: SyntaxKind::Normal,
            });
        }
    }
    spans
}

pub fn parse_markdown_document_impl(path: &str) -> Result<WordDocument, OpisError> {
    let mut meta = base_metadata(path, None)?;
    let bytes = std::fs::read(path)?;
    let text = String::from_utf8_lossy(&bytes);

    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_TASKLISTS);

    let parser = Parser::new_ext(&text, options);

    let mut blocks: Vec<DocBlock> = Vec::new();
    let mut outline: Vec<OutlineItem> = Vec::new();

    let mut bold = false;
    let mut italic = false;
    let mut strike = false;
    let mut cur_link: Option<String> = None;

    let mut in_heading: Option<u8> = None;
    let mut in_quote = false;
    let mut in_code_block = false;
    let mut code_lang: Option<String> = None;
    let mut code_buf = String::new();
    let mut list_stack: Vec<Option<u64>> = Vec::new();
    let mut in_list_item = false;
    let mut list_item_index = 1u32;
    let mut list_item_ordered = false;
    let mut cur_runs: Vec<TextRun> = Vec::new();

    let mut in_table = false;
    let mut in_table_head = false;
    let mut table_headers: Vec<String> = Vec::new();
    let mut table_rows: Vec<TableRow> = Vec::new();
    let mut cur_row_cells: Vec<String> = Vec::new();
    let mut cur_cell = String::new();
    let mut in_cell = false;

    for ev in parser {
        match ev {
            MdEvent::Start(tag) => match tag {
                Tag::Heading { level, .. } => {
                    let lvl = match level {
                        HeadingLevel::H1 => 1,
                        HeadingLevel::H2 => 2,
                        HeadingLevel::H3 => 3,
                        HeadingLevel::H4 => 4,
                        HeadingLevel::H5 => 5,
                        HeadingLevel::H6 => 6,
                    };
                    in_heading = Some(lvl);
                    cur_runs.clear();
                }
                Tag::Paragraph => {
                    if !in_list_item && !in_quote {
                        cur_runs.clear();
                    }
                }
                Tag::BlockQuote(_) => {
                    in_quote = true;
                    cur_runs.clear();
                }
                Tag::CodeBlock(kind) => {
                    in_code_block = true;
                    code_lang = match kind {
                        pulldown_cmark::CodeBlockKind::Fenced(l) => {
                            let s = l.trim().to_string();
                            if s.is_empty() { None } else { Some(s) }
                        }
                        pulldown_cmark::CodeBlockKind::Indented => None,
                    };
                    code_buf.clear();
                }
                Tag::List(start_num) => {
                    list_stack.push(start_num);
                }
                Tag::Item => {
                    in_list_item = true;
                    cur_runs.clear();
                    if let Some(top) = list_stack.last_mut() {
                        match top {
                            Some(n) => {
                                list_item_ordered = true;
                                list_item_index = *n as u32;
                                *n += 1;
                            }
                            None => {
                                list_item_ordered = false;
                                list_item_index = 1;
                            }
                        }
                    }
                }
                Tag::Emphasis => italic = true,
                Tag::Strong => bold = true,
                Tag::Strikethrough => strike = true,
                Tag::Link { dest_url, .. } => cur_link = Some(dest_url.into_string()),
                Tag::Table(_) => {
                    in_table = true;
                    table_headers.clear();
                    table_rows.clear();
                }
                Tag::TableHead => {
                    in_table_head = true;
                    cur_row_cells.clear();
                }
                Tag::TableRow => {
                    cur_row_cells.clear();
                }
                Tag::TableCell => {
                    in_cell = true;
                    cur_cell.clear();
                }
                _ => {}
            },
            MdEvent::End(tag_end) => match tag_end {
                TagEnd::Heading(_) => {
                    if let Some(lvl) = in_heading.take() {
                        let runs = std::mem::take(&mut cur_runs);
                        let title: String = runs.iter().map(|r| r.text.as_str()).collect();
                        let idx = blocks.len() as u32;
                        if !title.trim().is_empty() {
                            outline.push(OutlineItem {
                                title: title.trim().to_string(),
                                level: lvl,
                                target_index: idx,
                            });
                        }
                        if lvl == 1 && meta.title.is_none() && !title.trim().is_empty() {
                            meta.title = Some(title.trim().to_string());
                        }
                        blocks.push(DocBlock::Heading {
                            level: lvl,
                            runs,
                            anchor_id: format!("md_{idx}"),
                        });
                    }
                }
                TagEnd::Paragraph => {
                    if !in_list_item && !in_quote {
                        let runs = std::mem::take(&mut cur_runs);
                        if !runs.is_empty() {
                            blocks.push(DocBlock::Paragraph { runs });
                        }
                    }
                }
                TagEnd::BlockQuote(_) => {
                    in_quote = false;
                    let runs = std::mem::take(&mut cur_runs);
                    if !runs.is_empty() {
                        blocks.push(DocBlock::Quote { runs });
                    }
                }
                TagEnd::CodeBlock => {
                    in_code_block = false;
                    blocks.push(DocBlock::CodeBlock {
                        language: code_lang.take(),
                        code: std::mem::take(&mut code_buf).trim_end_matches('\n').to_string(),
                    });
                }
                TagEnd::List(_) => {
                    list_stack.pop();
                }
                TagEnd::Item => {
                    in_list_item = false;
                    let runs = std::mem::take(&mut cur_runs);
                    if !runs.is_empty() {
                        let depth = list_stack.len().saturating_sub(1) as u8;
                        blocks.push(DocBlock::ListItem {
                            ordered: list_item_ordered,
                            index: list_item_index,
                            depth,
                            runs,
                        });
                    }
                }
                TagEnd::Emphasis => italic = false,
                TagEnd::Strong => bold = false,
                TagEnd::Strikethrough => strike = false,
                TagEnd::Link => cur_link = None,
                TagEnd::TableCell => {
                    in_cell = false;
                    cur_row_cells.push(cur_cell.trim().to_string());
                }
                TagEnd::TableHead => {
                    in_table_head = false;
                    table_headers = std::mem::take(&mut cur_row_cells);
                }
                TagEnd::TableRow => {
                    if !in_table_head {
                        table_rows.push(TableRow {
                            cells: std::mem::take(&mut cur_row_cells),
                        });
                    }
                }
                TagEnd::Table => {
                    in_table = false;
                    blocks.push(DocBlock::Table {
                        headers: std::mem::take(&mut table_headers),
                        rows: std::mem::take(&mut table_rows),
                    });
                }
                _ => {}
            },
            MdEvent::Text(t) => {
                if in_code_block {
                    code_buf.push_str(&t);
                } else if in_table && in_cell {
                    cur_cell.push_str(&t);
                } else {
                    cur_runs.push(TextRun {
                        text: t.into_string(),
                        bold,
                        italic,
                        underline: false,
                        strikethrough: strike,
                        code: false,
                        link_url: cur_link.clone(),
                        color_hex: None,
                    });
                }
            }
            MdEvent::Code(c) => {
                if in_table && in_cell {
                    cur_cell.push_str(&c);
                } else {
                    cur_runs.push(TextRun {
                        text: c.into_string(),
                        bold,
                        italic,
                        underline: false,
                        strikethrough: strike,
                        code: true,
                        link_url: cur_link.clone(),
                        color_hex: None,
                    });
                }
            }
            MdEvent::SoftBreak => {
                if !in_code_block && !in_table {
                    cur_runs.push(TextRun {
                        text: " ".to_string(),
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
            MdEvent::HardBreak => {
                if !in_code_block && !in_table {
                    cur_runs.push(TextRun {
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
            MdEvent::Rule => {
                blocks.push(DocBlock::Divider);
            }
            MdEvent::TaskListMarker(checked) => {
                cur_runs.push(TextRun {
                    text: if checked { "[x] " } else { "[ ] " }.to_string(),
                    bold: true,
                    italic: false,
                    underline: false,
                    strikethrough: false,
                    code: true,
                    link_url: None,
                    color_hex: None,
                });
            }
            _ => {}
        }
    }

    let word_count = text.split_whitespace().count() as u64;
    meta.word_or_row_count = Some(word_count);

    Ok(WordDocument {
        metadata: meta,
        blocks,
        outline,
    })
}
