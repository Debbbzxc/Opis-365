use std::collections::BTreeMap;
use lopdf::{Document, Object, ObjectId};

use crate::detect::base_metadata;
use crate::model::{OpisError, OutlineItem, PdfInfo, PdfSearchHit};

pub fn inspect_pdf_impl(path: &str) -> Result<PdfInfo, OpisError> {
    let mut meta = base_metadata(path, Some("application/pdf"))?;
    let mut doc = Document::load(path).map_err(|e| OpisError::ParseError {
        detail: format!("Failed to parse PDF: {e}"),
    })?;

    let mut needs_password = false;
    if doc.is_encrypted() {
        if doc.decrypt("").is_err() {
            needs_password = true;
        }
    }

    let pages = doc.get_pages();
    let page_count = pages.len() as u32;
    meta.page_or_sheet_count = Some(page_count);
    meta.is_encrypted = needs_password;

    if !needs_password {
        if let Ok(trailer_info) = doc.trailer.get(b"Info") {
            if let Ok(info_id) = trailer_info.as_reference() {
                if let Ok(info_dict) = doc.get_dictionary(info_id) {
                    if let Ok(obj) = info_dict.get(b"Title") {
                        if let Some(s) = decode_pdf_string(obj) {
                            if !s.is_empty() {
                                meta.title = Some(s);
                            }
                        }
                    }
                    if let Ok(obj) = info_dict.get(b"Author") {
                        if let Some(s) = decode_pdf_string(obj) {
                            if !s.is_empty() {
                                meta.author = Some(s);
                            }
                        }
                    }
                }
            }
        }
    }

    let outline = if needs_password {
        Vec::new()
    } else {
        extract_pdf_outline(&doc, &pages)
    };

    Ok(PdfInfo {
        metadata: meta,
        page_count,
        is_encrypted: needs_password,
        outline,
    })
}

pub fn unlock_pdf_to_path_impl(
    input_path: &str,
    password: &str,
    output_path: &str,
) -> Result<PdfInfo, OpisError> {
    let mut doc = Document::load(input_path).map_err(|e| OpisError::ParseError {
        detail: format!("Failed to load PDF: {e}"),
    })?;

    if doc.is_encrypted() {
        doc.decrypt(password)
            .map_err(|_| OpisError::InvalidPassword)?;
    }

    doc.save(output_path).map_err(|e| OpisError::IoError {
        detail: format!("Failed to write unlocked PDF: {e}"),
    })?;

    inspect_pdf_impl(output_path)
}

pub fn search_pdf_text_impl(
    path: &str,
    query: &str,
    max_hits: u32,
    password: Option<&str>,
) -> Result<Vec<PdfSearchHit>, OpisError> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() || max_hits == 0 {
        return Ok(Vec::new());
    }

    let mut doc = Document::load(path).map_err(|e| OpisError::ParseError {
        detail: format!("Failed to parse PDF for search: {e}"),
    })?;

    if doc.is_encrypted() {
        let pw = password.unwrap_or("");
        doc.decrypt(pw).map_err(|_| OpisError::PasswordRequired)?;
    }

    let pages = doc.get_pages();
    let mut hits = Vec::new();

    for (idx, (&page_num, _)) in pages.iter().enumerate() {
        if let Ok(text) = doc.extract_text(&[page_num]) {
            let lower = text.to_ascii_lowercase();
            if let Some(pos) = lower.find(&q) {
                let snippet = build_snippet(&text, pos, q.len());
                hits.push(PdfSearchHit {
                    page_index: idx as u32,
                    snippet,
                });
                if hits.len() >= max_hits as usize {
                    break;
                }
            }
        }
    }

    Ok(hits)
}

fn build_snippet(text: &str, byte_pos: usize, _match_len: usize) -> String {
    let mut start = byte_pos.saturating_sub(36);
    while start > 0 && !text.is_char_boundary(start) {
        start -= 1;
    }
    let mut end = (byte_pos + 84).min(text.len());
    while end < text.len() && !text.is_char_boundary(end) {
        end += 1;
    }
    let raw = text[start..end].replace(['\r', '\n'], " ");
    let trimmed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if start > 0 {
        format!("…{trimmed}")
    } else {
        trimmed
    }
}

fn decode_pdf_string(obj: &Object) -> Option<String> {
    match obj {
        Object::String(bytes, _) => {
            if bytes.starts_with(&[0xFE, 0xFF]) {
                let utf16: Vec<u16> = bytes[2..]
                    .chunks_exact(2)
                    .map(|c| u16::from_be_bytes([c[0], c[1]]))
                    .collect();
                Some(String::from_utf16_lossy(&utf16).trim().to_string())
            } else {
                Some(String::from_utf8_lossy(bytes).trim().to_string())
            }
        }
        _ => None,
    }
}

fn extract_pdf_outline(doc: &Document, pages: &BTreeMap<u32, ObjectId>) -> Vec<OutlineItem> {
    let mut items = Vec::new();
    let page_id_to_index: std::collections::HashMap<ObjectId, u32> = pages
        .iter()
        .enumerate()
        .map(|(idx, (_, &id))| (id, idx as u32))
        .collect();

    let Ok(catalog) = doc.catalog() else {
        return items;
    };
    let Ok(outlines_ref) = catalog.get(b"Outlines").and_then(|o| o.as_reference()) else {
        return items;
    };
    let Ok(outlines_dict) = doc.get_dictionary(outlines_ref) else {
        return items;
    };
    let Ok(first_ref) = outlines_dict.get(b"First").and_then(|o| o.as_reference()) else {
        return items;
    };

    let mut visited = std::collections::HashSet::new();
    walk_outline(
        doc,
        first_ref,
        1,
        &page_id_to_index,
        &mut items,
        0,
        &mut visited,
    );
    items
}

fn walk_outline(
    doc: &Document,
    node_id: ObjectId,
    level: u8,
    page_map: &std::collections::HashMap<ObjectId, u32>,
    out: &mut Vec<OutlineItem>,
    depth_guard: usize,
    visited: &mut std::collections::HashSet<ObjectId>,
) {
    if depth_guard > 200 || out.len() > 300 {
        return;
    }
    let mut cur = Some(node_id);
    while let Some(id) = cur {
        if !visited.insert(id) {
            break;
        }
        let Ok(dict) = doc.get_dictionary(id) else {
            break;
        };
        let title = dict
            .get(b"Title")
            .ok()
            .and_then(decode_pdf_string)
            .unwrap_or_default();
        let target_index = resolve_dest_page(doc, dict, page_map).unwrap_or(0);
        if !title.is_empty() {
            out.push(OutlineItem {
                title,
                level: level.clamp(1, 6),
                target_index,
            });
        }
        if let Ok(child_ref) = dict.get(b"First").and_then(|o| o.as_reference()) {
            walk_outline(
                doc,
                child_ref,
                level + 1,
                page_map,
                out,
                depth_guard + 1,
                visited,
            );
        }
        cur = dict.get(b"Next").ok().and_then(|o| o.as_reference().ok());
        if out.len() > 300 {
            break;
        }
    }
}

fn resolve_dest_page(
    doc: &Document,
    dict: &lopdf::Dictionary,
    page_map: &std::collections::HashMap<ObjectId, u32>,
) -> Option<u32> {
    if let Ok(dest) = dict.get(b"Dest") {
        if let Ok(arr) = dest.as_array() {
            if let Some(first) = arr.first() {
                if let Ok(pid) = first.as_reference() {
                    return page_map.get(&pid).copied();
                }
            }
        }
    }
    if let Ok(action) = dict.get(b"A") {
        let action_dict = match action {
            Object::Reference(r) => doc.get_dictionary(*r).ok(),
            Object::Dictionary(d) => Some(d),
            _ => None,
        };
        if let Some(ad) = action_dict {
            if let Ok(Object::Array(arr)) = ad.get(b"D") {
                if let Some(first) = arr.first() {
                    if let Ok(pid) = first.as_reference() {
                        return page_map.get(&pid).copied();
                    }
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::{Dictionary, StringFormat};

    #[test]
    fn walk_outline_stops_on_cyclic_next_and_first_pointers() {
        let mut doc = Document::with_version("1.5");
        let id_a: ObjectId = (10, 0);
        let id_b: ObjectId = (11, 0);
        let id_c: ObjectId = (12, 0);

        // Node A -> Next: B, First: C
        let mut dict_a = Dictionary::new();
        dict_a.set(
            "Title",
            Object::String(b"Chapter 1".to_vec(), StringFormat::Literal),
        );
        dict_a.set("Next", Object::Reference(id_b));
        dict_a.set("First", Object::Reference(id_c));

        // Node B -> Next: A (cycle on Next)
        let mut dict_b = Dictionary::new();
        dict_b.set(
            "Title",
            Object::String(b"Chapter 2".to_vec(), StringFormat::Literal),
        );
        dict_b.set("Next", Object::Reference(id_a));

        // Node C -> First: A (cycle on First back to ancestor)
        let mut dict_c = Dictionary::new();
        dict_c.set(
            "Title",
            Object::String(b"Section 1.1".to_vec(), StringFormat::Literal),
        );
        dict_c.set("First", Object::Reference(id_a));

        doc.objects.insert(id_a, Object::Dictionary(dict_a));
        doc.objects.insert(id_b, Object::Dictionary(dict_b));
        doc.objects.insert(id_c, Object::Dictionary(dict_c));

        let page_map = std::collections::HashMap::new();
        let mut out = Vec::new();
        let mut visited = std::collections::HashSet::new();

        walk_outline(&doc, id_a, 1, &page_map, &mut out, 0, &mut visited);

        assert_eq!(out.len(), 3);
        assert_eq!(out[0].title, "Chapter 1");
        assert_eq!(out[0].level, 1);
        assert_eq!(out[1].title, "Section 1.1");
        assert_eq!(out[1].level, 2);
        assert_eq!(out[2].title, "Chapter 2");
        assert_eq!(out[2].level, 1);
    }
}
