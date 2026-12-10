use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

use zip::ZipArchive;

use super::xml::{parse_xml_tree, read_zip_string, XmlNode};
use crate::model::{CellAlign, CellStyle, CellVAlign};

#[derive(Debug, Clone, Default)]
struct OdsRawStyle {
    col_width_dp: Option<f32>,
    row_height_pt: Option<f32>,
    bg_hex: Option<String>,
    fg_hex: Option<String>,
    bold: bool,
    italic: bool,
    underline: bool,
    font_size_pt: Option<f32>,
    h_align: CellAlign,
    v_align: CellVAlign,
    wrap_text: bool,
    border_top: Option<String>,
    border_right: Option<String>,
    border_bottom: Option<String>,
    border_left: Option<String>,
}

fn odf_len_to_pt(raw: &str) -> Option<f32> {
    let s = raw.trim();
    if let Some(v) = s.strip_suffix("pt") {
        v.trim().parse::<f32>().ok()
    } else if let Some(v) = s.strip_suffix("cm") {
        v.trim().parse::<f32>().ok().map(|n| n * 72.0 / 2.54)
    } else if let Some(v) = s.strip_suffix("mm") {
        v.trim().parse::<f32>().ok().map(|n| n * 72.0 / 25.4)
    } else if let Some(v) = s.strip_suffix("in") {
        v.trim().parse::<f32>().ok().map(|n| n * 72.0)
    } else {
        None
    }
}

fn parse_odf_border_color(raw: &str) -> Option<String> {
    let t = raw.trim();
    if t.is_empty() || t.eq_ignore_ascii_case("none") {
        return None;
    }
    for part in t.split_whitespace() {
        if part.starts_with('#') && part.len() == 7 {
            return Some(part.to_ascii_uppercase());
        }
    }
    Some("#000000".to_string())
}

fn collect_ods_styles(node: &XmlNode, out: &mut HashMap<String, OdsRawStyle>) {
    if node.name == "style" {
        if let Some(name) = node.attr("name") {
            let mut st = OdsRawStyle::default();
            for c in &node.children {
                match c.name.as_str() {
                    "table-column-properties" => {
                        if let Some(w_pt) = c.attr("column-width").and_then(odf_len_to_pt) {
                            st.col_width_dp = Some((w_pt * 1.333).clamp(36.0, 420.0));
                        }
                    }
                    "table-row-properties" => {
                        if let Some(h_pt) = c.attr("row-height").and_then(odf_len_to_pt) {
                            st.row_height_pt = Some(h_pt.clamp(12.0, 240.0));
                        }
                    }
                    "table-cell-properties" => {
                        if let Some(bg) = c.attr("background-color").filter(|v| *v != "transparent") {
                            st.bg_hex = Some(bg.to_ascii_uppercase());
                        }
                        if let Some(b) = c.attr("border").and_then(parse_odf_border_color) {
                            st.border_top = Some(b.clone());
                            st.border_right = Some(b.clone());
                            st.border_bottom = Some(b.clone());
                            st.border_left = Some(b);
                        }
                        if let Some(b) = c.attr("border-top").and_then(parse_odf_border_color) {
                            st.border_top = Some(b);
                        }
                        if let Some(b) = c.attr("border-right").and_then(parse_odf_border_color) {
                            st.border_right = Some(b);
                        }
                        if let Some(b) = c.attr("border-bottom").and_then(parse_odf_border_color) {
                            st.border_bottom = Some(b);
                        }
                        if let Some(b) = c.attr("border-left").and_then(parse_odf_border_color) {
                            st.border_left = Some(b);
                        }
                        if c.attr("wrap-option") == Some("wrap") {
                            st.wrap_text = true;
                        }
                        st.v_align = match c.attr("vertical-align") {
                            Some("top") => CellVAlign::Top,
                            Some("middle") => CellVAlign::Middle,
                            _ => CellVAlign::Bottom,
                        };
                    }
                    "paragraph-properties" => {
                        st.h_align = match c.attr("text-align") {
                            Some("center") => CellAlign::Center,
                            Some("end") | Some("right") => CellAlign::Right,
                            _ => CellAlign::Left,
                        };
                    }
                    "text-properties" => {
                        if c.attr("font-weight") == Some("bold") {
                            st.bold = true;
                        }
                        if c.attr("font-style") == Some("italic") {
                            st.italic = true;
                        }
                        if c.attr("text-underline-style").is_some_and(|v| v != "none") {
                            st.underline = true;
                        }
                        if let Some(sz) = c.attr("font-size").and_then(odf_len_to_pt) {
                            st.font_size_pt = Some(sz);
                        }
                        if let Some(col) = c.attr("color") {
                            st.fg_hex = Some(col.to_ascii_uppercase());
                        }
                    }
                    _ => {}
                }
            }
            out.insert(name.to_string(), st);
        }
    }
    for c in &node.children {
        collect_ods_styles(c, out);
    }
}

pub(super) struct OdsSheetOverlay {
    pub(super) col_widths_dp: Vec<f32>,
    pub(super) row_heights_pt: HashMap<u64, f32>,
    pub(super) cell_styles: HashMap<(u64, u32), u32>,
    pub(super) merges: Vec<(u64, u32, u64, u32)>,
    pub(super) styles: Vec<CellStyle>,
}

pub(super) fn parse_ods_overlays(
    archive: &mut ZipArchive<BufReader<File>>,
) -> HashMap<String, OdsSheetOverlay> {
    let mut result = HashMap::new();
    let mut raw_styles: HashMap<String, OdsRawStyle> = HashMap::new();
    if let Some(sxml) = read_zip_string(archive, "styles.xml") {
        if let Some(sroot) = parse_xml_tree(&sxml) {
            collect_ods_styles(&sroot, &mut raw_styles);
        }
    }
    let Some(cxml) = read_zip_string(archive, "content.xml") else {
        return result;
    };
    let Some(croot) = parse_xml_tree(&cxml) else {
        return result;
    };
    collect_ods_styles(&croot, &mut raw_styles);

    let mut palette: Vec<CellStyle> = Vec::new();
    let mut style_name_to_id: HashMap<String, u32> = HashMap::new();
    for (name, raw) in &raw_styles {
        let is_default = raw.bg_hex.is_none()
            && raw.fg_hex.is_none()
            && !raw.bold
            && !raw.italic
            && !raw.underline
            && raw.font_size_pt.is_none()
            && raw.h_align == CellAlign::Left
            && raw.v_align == CellVAlign::Bottom
            && !raw.wrap_text
            && raw.border_top.is_none()
            && raw.border_right.is_none()
            && raw.border_bottom.is_none()
            && raw.border_left.is_none();
        if is_default {
            continue;
        }
        let cs = CellStyle {
            bg_hex: raw.bg_hex.clone(),
            fg_hex: raw.fg_hex.clone(),
            bold: raw.bold,
            italic: raw.italic,
            underline: raw.underline,
            font_size_pt: raw.font_size_pt,
            h_align: raw.h_align,
            v_align: raw.v_align,
            wrap_text: raw.wrap_text,
            border_top: raw.border_top.clone(),
            border_right: raw.border_right.clone(),
            border_bottom: raw.border_bottom.clone(),
            border_left: raw.border_left.clone(),
        };
        let id = if let Some(pos) = palette.iter().position(|s| s == &cs) {
            pos as u32
        } else {
            let idx = palette.len() as u32;
            palette.push(cs);
            idx
        };
        style_name_to_id.insert(name.clone(), id);
    }

    fn find_spreadsheet<'a>(n: &'a XmlNode) -> Option<&'a XmlNode> {
        if n.name == "spreadsheet" {
            return Some(n);
        }
        for c in &n.children {
            if let Some(f) = find_spreadsheet(c) {
                return Some(f);
            }
        }
        None
    }
    let Some(ss) = find_spreadsheet(&croot) else {
        return result;
    };

    for tbl in ss.children_named("table") {
        let Some(name) = tbl.attr("name") else { continue };
        let mut col_widths_dp = Vec::new();
        let mut row_heights_pt = HashMap::new();
        let mut cell_styles = HashMap::new();
        let mut merges = Vec::new();

        for tc in tbl.children_named("table-column") {
            let rep = tc
                .attr("number-columns-repeated")
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(1)
                .min(256);
            let w_dp = tc
                .attr("style-name")
                .and_then(|sn| raw_styles.get(sn))
                .and_then(|s| s.col_width_dp)
                .unwrap_or(0.0);
            if col_widths_dp.len() + rep <= 256 {
                col_widths_dp.extend(std::iter::repeat_n(w_dp, rep));
            }
        }

        let mut r_idx = 0u64;
        for row_n in tbl.children_named("table-row") {
            let r_rep = row_n
                .attr("number-rows-repeated")
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(1);
            let has_non_empty_children = !row_n.children.is_empty();
            if r_rep > 100 && !has_non_empty_children {
                r_idx = r_idx.saturating_add(r_rep);
                continue;
            }
            let bounded_r_rep = r_rep.min(64);
            let r_ht = row_n
                .attr("style-name")
                .and_then(|sn| raw_styles.get(sn))
                .and_then(|s| s.row_height_pt);

            for dr in 0..bounded_r_rep {
                let cur_r = r_idx + dr;
                if let Some(ht) = r_ht {
                    row_heights_pt.insert(cur_r, ht);
                }
                let mut c_idx = 0u32;
                for cell_n in &row_n.children {
                    if cell_n.name != "table-cell" && cell_n.name != "covered-table-cell" {
                        continue;
                    }
                    let c_rep = cell_n
                        .attr("number-columns-repeated")
                        .and_then(|v| v.parse::<u32>().ok())
                        .unwrap_or(1);
                    let sid = cell_n
                        .attr("style-name")
                        .and_then(|sn| style_name_to_id.get(sn).copied());
                    if c_rep > 256 && sid.is_none() && cell_n.children.is_empty() {
                        break;
                    }
                    let bounded_c_rep = c_rep.min(256);
                    if cell_n.name == "table-cell" {
                        let cs = cell_n
                            .attr("number-columns-spanned")
                            .and_then(|v| v.parse::<u32>().ok())
                            .unwrap_or(1);
                        let rs = cell_n
                            .attr("number-rows-spanned")
                            .and_then(|v| v.parse::<u64>().ok())
                            .unwrap_or(1);
                        if cs > 1 || rs > 1 {
                            merges.push((cur_r, c_idx, cur_r + rs - 1, c_idx + cs - 1));
                        }
                        if let Some(s) = sid {
                            for dc in 0..bounded_c_rep {
                                cell_styles.insert((cur_r, c_idx + dc), s);
                            }
                        }
                    }
                    c_idx = c_idx.saturating_add(bounded_c_rep);
                }
            }
            r_idx = r_idx.saturating_add(r_rep);
        }

        result.insert(
            name.to_string(),
            OdsSheetOverlay {
                col_widths_dp,
                row_heights_pt,
                cell_styles,
                merges,
                styles: palette.clone(),
            },
        );
    }

    result
}

pub(super) fn check_ods_encrypted(path: &Path) -> bool {
    if let Ok(file) = File::open(path) {
        if let Ok(mut archive) = ZipArchive::new(BufReader::new(file)) {
            if let Ok(mut entry) = archive.by_name("META-INF/manifest.xml") {
                let mut s = String::new();
                if entry.read_to_string(&mut s).is_ok() {
                    return s.contains("encryption-data");
                }
            }
        }
    }
    false
}
