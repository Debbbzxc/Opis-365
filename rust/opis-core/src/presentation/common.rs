use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

use quick_xml::events::Event;
use quick_xml::Reader;
use zip::ZipArchive;

#[derive(Debug, Clone, Default)]
pub(super) struct XmlNode {
    pub(super) name: String,
    pub(super) attrs: Vec<(String, String)>,
    pub(super) children: Vec<XmlNode>,
    pub(super) text: String,
}

impl XmlNode {
    pub(super) fn attr(&self, local: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == local)
            .map(|(_, v)| v.as_str())
    }

    pub(super) fn child(&self, local: &str) -> Option<&XmlNode> {
        self.children.iter().find(|c| c.name == local)
    }

    pub(super) fn children_named<'a>(&'a self, local: &'a str) -> impl Iterator<Item = &'a XmlNode> {
        self.children.iter().filter(move |c| c.name == local)
    }

    pub(super) fn collect_text(&self) -> String {
        let mut out = String::new();
        self.collect_text_into(&mut out);
        out
    }

    fn collect_text_into(&self, out: &mut String) {
        if !self.text.is_empty() {
            out.push_str(&self.text);
        }
        for c in &self.children {
            c.collect_text_into(out);
            if c.name == "p" && !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
        }
    }
}

pub(super) fn local_name_str(bytes: &[u8]) -> String {
    let slice = match bytes.iter().rposition(|&b| b == b':') {
        Some(pos) => &bytes[pos + 1..],
        None => bytes,
    };
    String::from_utf8_lossy(slice).into_owned()
}

pub(super) fn parse_xml_tree(xml: &str) -> Option<XmlNode> {
    let mut reader = Reader::from_str(xml);
    let mut stack: Vec<XmlNode> = Vec::new();
    let mut root: Option<XmlNode> = None;

    let read_attrs = |e: &quick_xml::events::BytesStart<'_>| -> Vec<(String, String)> {
        let mut attrs = Vec::new();
        for attr in e.attributes().flatten() {
            if let Ok(val) = attr.unescape_value() {
                attrs.push((local_name_str(attr.key.as_ref()), val.into_owned()));
            }
        }
        attrs
    };

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => {
                stack.push(XmlNode {
                    name: local_name_str(e.name().as_ref()),
                    attrs: read_attrs(e),
                    children: Vec::new(),
                    text: String::new(),
                });
            }
            Ok(Event::Empty(ref e)) => {
                let node = XmlNode {
                    name: local_name_str(e.name().as_ref()),
                    attrs: read_attrs(e),
                    children: Vec::new(),
                    text: String::new(),
                };
                if let Some(parent) = stack.last_mut() {
                    parent.children.push(node);
                } else {
                    root = Some(node);
                }
            }
            Ok(Event::Text(e)) => {
                if let Some(top) = stack.last_mut() {
                    if let Ok(t) = e.unescape() {
                        top.text.push_str(&t);
                    }
                }
            }
            Ok(Event::CData(e)) => {
                if let Some(top) = stack.last_mut() {
                    top.text.push_str(&String::from_utf8_lossy(e.as_ref()));
                }
            }
            Ok(Event::End(_)) => {
                if let Some(node) = stack.pop() {
                    if let Some(parent) = stack.last_mut() {
                        parent.children.push(node);
                    } else {
                        root = Some(node);
                    }
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    root
}

pub(super) fn find_descendant<'a>(node: &'a XmlNode, local: &str) -> Option<&'a XmlNode> {
    if node.name == local {
        return Some(node);
    }
    for c in &node.children {
        if let Some(found) = find_descendant(c, local) {
            return Some(found);
        }
    }
    None
}

pub(super) fn read_zip_string(archive: &mut ZipArchive<BufReader<File>>, name: &str) -> Option<String> {
    let mut entry = archive.by_name(name).ok()?;
    let mut s = String::new();
    entry.read_to_string(&mut s).ok()?;
    Some(s)
}

pub(super) struct ExtractedMedia {
    pub(super) full_path: String,
    pub(super) web_file_name: String,
}

pub(super) fn extract_zip_media(
    archive: &mut ZipArchive<BufReader<File>>,
    zip_path: &str,
    out_dir: &Path,
) -> Option<ExtractedMedia> {
    let clean_zip = zip_path.trim_start_matches('/');
    let mut entry = archive.by_name(clean_zip).ok()?;
    if entry.size() > 20 * 1024 * 1024 {
        return None;
    }
    std::fs::create_dir_all(out_dir).ok()?;
    let safe_name = clean_zip.replace(['/', '\\'], "_");
    let dest = out_dir.join(&safe_name);
    if !dest.exists() {
        let mut out = File::create(&dest).ok()?;
        std::io::copy(&mut entry, &mut out).ok()?;
    }
    Some(ExtractedMedia {
        full_path: dest.to_string_lossy().into_owned(),
        web_file_name: url_encode_filename(&safe_name),
    })
}

fn url_encode_filename(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for b in name.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => out.push(b as char),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

pub(super) fn escape_html(s: &str) -> String {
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

pub(super) fn sanitize_hex_6(raw: &str) -> Option<String> {
    let t = raw.trim().trim_start_matches('#');
    if t.len() == 6 && t.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(t.to_ascii_uppercase())
    } else {
        None
    }
}

pub(super) fn font_fallback_css(face: &str) -> String {
    let cleaned = face.trim().replace(['\'', '"'], "");
    if cleaned.is_empty() {
        return "'Roboto', 'Noto Sans', sans-serif".to_string();
    }
    let lower = cleaned.to_ascii_lowercase();
    match lower.as_str() {
        "calibri" | "calibri light" | "aptos" | "aptos display" | "segoe ui" | "carlito" => {
            format!("'{cleaned}', 'Carlito', 'Roboto', 'Noto Sans', sans-serif")
        }
        "arial" | "arial narrow" | "helvetica" | "helvetica neue" | "liberation sans" => {
            format!("'{cleaned}', 'Liberation Sans', 'Roboto', 'Noto Sans', sans-serif")
        }
        "cambria" | "georgia" | "caladea" | "palatino" | "garamond" => {
            format!("'{cleaned}', 'Caladea', 'Georgia', 'Noto Serif', serif")
        }
        "times new roman" | "times" | "liberation serif" => {
            format!("'{cleaned}', 'Liberation Serif', 'Noto Serif', serif")
        }
        "consolas" | "courier new" | "courier" | "cascadia code" | "fira code" | "lucida console" => {
            format!("'{cleaned}', 'Roboto Mono', 'Droid Sans Mono', monospace")
        }
        _ if lower.contains("serif") && !lower.contains("sans") => {
            format!("'{cleaned}', 'Noto Serif', Georgia, serif")
        }
        _ if lower.contains("mono") || lower.contains("courier") || lower.contains("code") => {
            format!("'{cleaned}', 'Roboto Mono', monospace")
        }
        _ => format!("'{cleaned}', 'Roboto', 'Noto Sans', sans-serif"),
    }
}

pub(super) fn emu_to_pt_f64(emu: f64) -> f64 {
    emu / 12700.0
}

pub(super) fn odf_len_to_pt(raw: &str) -> Option<f64> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    if let Some(v) = s.strip_suffix("pt") {
        v.trim().parse::<f64>().ok()
    } else if let Some(v) = s.strip_suffix("cm") {
        v.trim().parse::<f64>().ok().map(|n| n * 72.0 / 2.54)
    } else if let Some(v) = s.strip_suffix("mm") {
        v.trim().parse::<f64>().ok().map(|n| n * 72.0 / 25.4)
    } else if let Some(v) = s.strip_suffix("in") {
        v.trim().parse::<f64>().ok().map(|n| n * 72.0)
    } else if let Some(v) = s.strip_suffix("px") {
        v.trim().parse::<f64>().ok().map(|n| n * 0.75)
    } else {
        s.parse::<f64>().ok()
    }
}

pub(super) fn normalize_zip_rel_path(base_dir: &str, target: &str) -> String {
    let clean = target.trim().replace('\\', "/");
    if let Some(stripped) = clean.strip_prefix('/') {
        return stripped.to_string();
    }
    let mut parts: Vec<&str> = base_dir
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    for seg in clean.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

pub(super) fn natural_slide_key(name: &str) -> (usize, String) {
    let digits: String = name.chars().filter(|c| c.is_ascii_digit()).collect();
    let num = digits.parse::<usize>().unwrap_or(usize::MAX);
    (num, name.to_string())
}
