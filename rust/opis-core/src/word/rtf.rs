use encoding_rs::WINDOWS_1252;

use crate::model::{DocBlock, DocumentMetadata, OpisError, TextRun, WordDocument};

use super::{count_words, merge_adjacent_runs, plain_text_from_runs};

pub(super) fn parse_rtf(path: &str, meta: &mut DocumentMetadata) -> Result<WordDocument, OpisError> {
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
