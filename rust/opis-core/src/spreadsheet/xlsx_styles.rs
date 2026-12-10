use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;

use zip::ZipArchive;

use super::xml::{normalize_zip_rel_path, parse_xml_tree, read_zip_string, XmlNode};
use crate::model::{CellAlign, CellStyle, CellVAlign};

const EXCEL_INDEXED_COLORS: [&str; 64] = [
    "#000000", "#FFFFFF", "#FF0000", "#00FF00", "#0000FF", "#FFFF00", "#FF00FF", "#00FFFF",
    "#000000", "#FFFFFF", "#FF0000", "#00FF00", "#0000FF", "#FFFF00", "#FF00FF", "#00FFFF",
    "#800000", "#008000", "#000080", "#808000", "#800080", "#008080", "#C0C0C0", "#808080",
    "#9999FF", "#993366", "#FFFFCC", "#CCFFFF", "#660066", "#FF8080", "#0066CC", "#CCCCFF",
    "#000080", "#FF00FF", "#FFFF00", "#00FFFF", "#800080", "#800000", "#008080", "#0000FF",
    "#00CCFF", "#CCFFFF", "#CCFFCC", "#FFFF99", "#99CCFF", "#FF99CC", "#CC99FF", "#FFCC99",
    "#3366FF", "#33CCCC", "#99CC00", "#FFCC00", "#FF9900", "#FF6600", "#666699", "#969696",
    "#003366", "#339966", "#003300", "#333300", "#993300", "#993366", "#333399", "#333333",
];

fn default_excel_theme_colors() -> Vec<(u8, u8, u8)> {
    vec![
        (255, 255, 255), // 0: lt1
        (0, 0, 0),       // 1: dk1
        (231, 230, 230), // 2: lt2
        (68, 84, 106),   // 3: dk2
        (68, 114, 196),  // 4: accent1
        (237, 125, 49),  // 5: accent2
        (165, 165, 165), // 6: accent3
        (255, 192, 0),   // 7: accent4
        (91, 155, 213),  // 8: accent5
        (112, 173, 71),  // 9: accent6
        (5, 99, 193),    // 10: hlink
        (149, 79, 114),  // 11: folHlink
    ]
}

fn hex_to_rgb(hex: &str) -> Option<(u8, u8, u8)> {
    let h = hex.trim().trim_start_matches('#');
    if h.len() == 6 && h.chars().all(|c| c.is_ascii_hexdigit()) {
        let r = u8::from_str_radix(&h[0..2], 16).ok()?;
        let g = u8::from_str_radix(&h[2..4], 16).ok()?;
        let b = u8::from_str_radix(&h[4..6], 16).ok()?;
        Some((r, g, b))
    } else {
        None
    }
}

pub(super) fn parse_xlsx_theme_colors(archive: &mut ZipArchive<BufReader<File>>) -> Vec<(u8, u8, u8)> {
    let mut palette = default_excel_theme_colors();
    let Some(xml) = read_zip_string(archive, "xl/theme/theme1.xml") else {
        return palette;
    };
    let Some(root) = parse_xml_tree(&xml) else {
        return palette;
    };
    fn find_clr_scheme<'a>(n: &'a XmlNode) -> Option<&'a XmlNode> {
        if n.name == "clrScheme" {
            return Some(n);
        }
        for c in &n.children {
            if let Some(found) = find_clr_scheme(c) {
                return Some(found);
            }
        }
        None
    }
    let Some(cs) = find_clr_scheme(&root) else {
        return palette;
    };
    let slot_index = |name: &str| -> Option<usize> {
        match name {
            "lt1" => Some(0),
            "dk1" => Some(1),
            "lt2" => Some(2),
            "dk2" => Some(3),
            "accent1" => Some(4),
            "accent2" => Some(5),
            "accent3" => Some(6),
            "accent4" => Some(7),
            "accent5" => Some(8),
            "accent6" => Some(9),
            "hlink" => Some(10),
            "folHlink" => Some(11),
            _ => None,
        }
    };
    for slot in &cs.children {
        let Some(idx) = slot_index(&slot.name) else { continue };
        for clr in &slot.children {
            let rgb = match clr.name.as_str() {
                "srgbClr" => clr.attr("val").and_then(hex_to_rgb),
                "sysClr" => clr.attr("lastClr").and_then(hex_to_rgb),
                _ => None,
            };
            if let Some(c) = rgb {
                palette[idx] = c;
            }
        }
    }
    palette
}

fn apply_excel_tint(rgb: (u8, u8, u8), tint: f64) -> (u8, u8, u8) {
    let apply = |c: u8| -> u8 {
        let cf = c as f64;
        let out = if tint < 0.0 {
            cf * (1.0 + tint)
        } else {
            cf * (1.0 - tint) + 255.0 * tint
        };
        out.round().clamp(0.0, 255.0) as u8
    };
    (apply(rgb.0), apply(rgb.1), apply(rgb.2))
}

fn resolve_xlsx_color(node: &XmlNode, theme_colors: &[(u8, u8, u8)]) -> Option<String> {
    if node.attr("auto") == Some("1") || node.attr("auto") == Some("true") {
        return None;
    }
    let mut base_rgb: Option<(u8, u8, u8)> = None;
    if let Some(rgb_attr) = node.attr("rgb") {
        let s = rgb_attr.trim();
        if s.len() == 8 && s.chars().all(|c| c.is_ascii_hexdigit()) {
            if &s[0..2] != "00" {
                base_rgb = hex_to_rgb(&s[2..8]);
            }
        } else if s.len() == 6 {
            base_rgb = hex_to_rgb(s);
        }
    } else if let Some(theme_idx) = node.attr("theme").and_then(|v| v.parse::<usize>().ok()) {
        base_rgb = theme_colors.get(theme_idx).copied();
    } else if let Some(idx) = node.attr("indexed").and_then(|v| v.parse::<usize>().ok()) {
        if let Some(hex) = EXCEL_INDEXED_COLORS.get(idx) {
            base_rgb = hex_to_rgb(hex);
        }
    }

    let mut rgb = base_rgb?;
    if let Some(tint) = node.attr("tint").and_then(|v| v.parse::<f64>().ok()) {
        rgb = apply_excel_tint(rgb, tint.clamp(-1.0, 1.0));
    }
    Some(format!("#{:02X}{:02X}{:02X}", rgb.0, rgb.1, rgb.2))
}

#[derive(Debug, Clone, Default)]
struct XlsxFont {
    bold: bool,
    italic: bool,
    underline: bool,
    size_pt: Option<f32>,
    color_hex: Option<String>,
}

#[derive(Debug, Clone, Default)]
struct XlsxBorders {
    top: Option<String>,
    right: Option<String>,
    bottom: Option<String>,
    left: Option<String>,
}

pub(super) struct XlsxStylesBundle {
    pub(super) custom_numfmts: HashMap<u32, String>,
    pub(super) styles: Vec<CellStyle>,
    pub(super) xf_entries: Vec<(Option<u32>, u32)>, // (style_id, numFmtId)
}

pub(super) fn parse_xlsx_styles(
    archive: &mut ZipArchive<BufReader<File>>,
    theme_colors: &[(u8, u8, u8)],
) -> XlsxStylesBundle {
    let mut custom_numfmts = HashMap::new();
    let mut styles: Vec<CellStyle> = Vec::new();
    let mut xf_entries: Vec<(Option<u32>, u32)> = Vec::new();

    let Some(xml) = read_zip_string(archive, "xl/styles.xml") else {
        return XlsxStylesBundle {
            custom_numfmts,
            styles,
            xf_entries,
        };
    };
    let Some(root) = parse_xml_tree(&xml) else {
        return XlsxStylesBundle {
            custom_numfmts,
            styles,
            xf_entries,
        };
    };

    if let Some(nfs) = root.child("numFmts") {
        for nf in nfs.children_named("numFmt") {
            if let (Some(id), Some(code)) = (
                nf.attr("numFmtId").and_then(|v| v.parse::<u32>().ok()),
                nf.attr("formatCode"),
            ) {
                custom_numfmts.insert(id, code.to_string());
            }
        }
    }

    let mut fonts: Vec<XlsxFont> = Vec::new();
    if let Some(f_node) = root.child("fonts") {
        for f in f_node.children_named("font") {
            let bold = f.child("b").map(|b| b.attr("val") != Some("0")).unwrap_or(false);
            let italic = f.child("i").map(|i| i.attr("val") != Some("0")).unwrap_or(false);
            let underline = f.child("u").map(|u| u.attr("val") != Some("none")).unwrap_or(false);
            let size_pt = f
                .child("sz")
                .and_then(|s| s.attr("val"))
                .and_then(|v| v.parse::<f32>().ok());
            let color_hex = f
                .child("color")
                .and_then(|c| resolve_xlsx_color(c, theme_colors));
            fonts.push(XlsxFont {
                bold,
                italic,
                underline,
                size_pt,
                color_hex,
            });
        }
    }

    let mut fills: Vec<Option<String>> = Vec::new();
    if let Some(fl_node) = root.child("fills") {
        for fl in fl_node.children_named("fill") {
            let bg = fl.child("patternFill").and_then(|pf| {
                if pf.attr("patternType") == Some("solid") {
                    pf.child("fgColor")
                        .and_then(|c| resolve_xlsx_color(c, theme_colors))
                } else {
                    None
                }
            });
            fills.push(bg);
        }
    }

    let mut borders: Vec<XlsxBorders> = Vec::new();
    if let Some(b_node) = root.child("borders") {
        for br in b_node.children_named("border") {
            let parse_side = |side_name: &str| -> Option<String> {
                let side = br.child(side_name)?;
                let st = side.attr("style")?;
                if st == "none" {
                    return None;
                }
                side.child("color")
                    .and_then(|c| resolve_xlsx_color(c, theme_colors))
                    .or_else(|| Some("#000000".to_string()))
            };
            borders.push(XlsxBorders {
                top: parse_side("top"),
                right: parse_side("right"),
                bottom: parse_side("bottom"),
                left: parse_side("left"),
            });
        }
    }

    if let Some(xfs) = root.child("cellXfs") {
        for xf in xfs.children_named("xf") {
            let num_fmt_id = xf
                .attr("numFmtId")
                .and_then(|v| v.parse::<u32>().ok())
                .unwrap_or(0);
            let font = xf
                .attr("fontId")
                .and_then(|v| v.parse::<usize>().ok())
                .and_then(|id| fonts.get(id))
                .cloned()
                .unwrap_or_default();
            let bg_hex = xf
                .attr("fillId")
                .and_then(|v| v.parse::<usize>().ok())
                .and_then(|id| fills.get(id))
                .and_then(|c| c.clone());
            let br = xf
                .attr("borderId")
                .and_then(|v| v.parse::<usize>().ok())
                .and_then(|id| borders.get(id))
                .cloned()
                .unwrap_or_default();

            let align_node = xf.child("alignment");
            let h_align = match align_node.and_then(|a| a.attr("horizontal")) {
                Some("center") | Some("centerContinuous") => CellAlign::Center,
                Some("right") => CellAlign::Right,
                _ => CellAlign::Left,
            };
            let v_align = match align_node.and_then(|a| a.attr("vertical")) {
                Some("top") => CellVAlign::Top,
                Some("center") => CellVAlign::Middle,
                _ => CellVAlign::Bottom,
            };
            let wrap_text = align_node
                .and_then(|a| a.attr("wrapText"))
                .map(|v| v == "1" || v == "true")
                .unwrap_or(false);

            let is_default = bg_hex.is_none()
                && font.color_hex.is_none()
                && !font.bold
                && !font.italic
                && !font.underline
                && font.size_pt.is_none()
                && h_align == CellAlign::Left
                && v_align == CellVAlign::Bottom
                && !wrap_text
                && br.top.is_none()
                && br.right.is_none()
                && br.bottom.is_none()
                && br.left.is_none();

            let style_id = if is_default {
                None
            } else {
                let candidate = CellStyle {
                    bg_hex,
                    fg_hex: font.color_hex,
                    bold: font.bold,
                    italic: font.italic,
                    underline: font.underline,
                    font_size_pt: font.size_pt,
                    h_align,
                    v_align,
                    wrap_text,
                    border_top: br.top,
                    border_right: br.right,
                    border_bottom: br.bottom,
                    border_left: br.left,
                };
                if let Some(pos) = styles.iter().position(|s| s == &candidate) {
                    Some(pos as u32)
                } else {
                    let idx = styles.len() as u32;
                    styles.push(candidate);
                    Some(idx)
                }
            };

            xf_entries.push((style_id, num_fmt_id));
        }
    }

    XlsxStylesBundle {
        custom_numfmts,
        styles,
        xf_entries,
    }
}

fn parse_cell_ref(cell_ref: &str) -> Option<(u64, u32)> {
    let mut col: u32 = 0;
    let mut split_idx = 0;
    for (idx, b) in cell_ref.bytes().enumerate() {
        if b.is_ascii_alphabetic() {
            let up = b.to_ascii_uppercase();
            col = col.saturating_mul(26).saturating_add((up - b'A') as u32 + 1);
            split_idx = idx + 1;
        } else {
            break;
        }
    }
    if col == 0 || split_idx == 0 || split_idx >= cell_ref.len() {
        return None;
    }
    let row = cell_ref[split_idx..].parse::<u64>().ok()?;
    if row == 0 {
        return None;
    }
    Some((row - 1, col - 1))
}

fn parse_merge_range(range_ref: &str) -> Option<(u64, u32, u64, u32)> {
    let mut parts = range_ref.split(':');
    let a = parse_cell_ref(parts.next()?.trim())?;
    let b = parse_cell_ref(parts.next()?.trim())?;
    let r1 = a.0.min(b.0);
    let c1 = a.1.min(b.1);
    let r2 = a.0.max(b.0);
    let c2 = a.1.max(b.1);
    Some((r1, c1, r2, c2))
}

pub(super) struct XlsxWorksheetMeta {
    pub(super) col_widths_dp: Vec<f32>,
    pub(super) default_row_height_pt: f32,
    pub(super) frozen_rows: u32,
    pub(super) row_heights_pt: HashMap<u64, f32>,
    pub(super) cell_xfs: HashMap<(u64, u32), u32>,
    pub(super) merges: Vec<(u64, u32, u64, u32)>,
}

pub(super) fn parse_xlsx_sheet_paths(
    archive: &mut ZipArchive<BufReader<File>>,
) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Some(wb_xml) = read_zip_string(archive, "xl/workbook.xml") else {
        return map;
    };
    let Some(wb_root) = parse_xml_tree(&wb_xml) else {
        return map;
    };
    let mut rels: HashMap<String, String> = HashMap::new();
    if let Some(rels_xml) = read_zip_string(archive, "xl/_rels/workbook.xml.rels") {
        if let Some(r_root) = parse_xml_tree(&rels_xml) {
            for rel in r_root.children_named("Relationship") {
                if let (Some(id), Some(target)) = (rel.attr("Id"), rel.attr("Target")) {
                    rels.insert(id.to_string(), normalize_zip_rel_path("xl", target));
                }
            }
        }
    }
    if let Some(sheets_node) = wb_root.child("sheets") {
        for sh in sheets_node.children_named("sheet") {
            let Some(name) = sh.attr("name") else { continue };
            if let Some(target) = sh
                .attrs
                .iter()
                .filter(|(k, _)| k == "id")
                .find_map(|(_, v)| rels.get(v))
            {
                map.insert(name.to_string(), target.clone());
            }
        }
    }
    map
}

pub(super) fn parse_xlsx_worksheet_xml(
    archive: &mut ZipArchive<BufReader<File>>,
    zip_path: &str,
) -> Option<XlsxWorksheetMeta> {
    let xml = read_zip_string(archive, zip_path)?;
    let root = parse_xml_tree(&xml)?;

    let default_row_height_pt = root
        .child("sheetFormatPr")
        .and_then(|s| s.attr("defaultRowHeight"))
        .and_then(|v| v.parse::<f32>().ok())
        .filter(|&h| h > 6.0)
        .unwrap_or(18.0);

    let mut frozen_rows = 0u32;
    if let Some(views) = root.child("sheetViews") {
        for sv in views.children_named("sheetView") {
            if let Some(pane) = sv.child("pane") {
                if matches!(pane.attr("state"), Some("frozen") | Some("frozenSplit")) {
                    if let Some(y) = pane.attr("ySplit").and_then(|v| v.parse::<f32>().ok()) {
                        frozen_rows = y.round().max(0.0) as u32;
                    }
                }
            }
        }
    }

    let mut col_widths_dp: Vec<f32> = Vec::new();
    if let Some(cols_node) = root.child("cols") {
        for col in cols_node.children_named("col") {
            let Some(min_c) = col.attr("min").and_then(|v| v.parse::<usize>().ok()) else {
                continue;
            };
            let max_c = col
                .attr("max")
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(min_c)
                .min(512);
            let Some(width_chars) = col.attr("width").and_then(|v| v.parse::<f32>().ok()) else {
                continue;
            };
            let dp = (width_chars * 7.2 + 12.0).clamp(36.0, 420.0);
            if max_c >= min_c && min_c >= 1 {
                if col_widths_dp.len() < max_c {
                    col_widths_dp.resize(max_c, 0.0);
                }
                for item in &mut col_widths_dp[(min_c - 1)..max_c] {
                    *item = dp;
                }
            }
        }
    }

    let mut row_heights_pt = HashMap::new();
    let mut cell_xfs = HashMap::new();
    if let Some(sd) = root.child("sheetData") {
        for row_n in sd.children_named("row") {
            let row_zero = row_n
                .attr("r")
                .and_then(|v| v.parse::<u64>().ok())
                .and_then(|r| r.checked_sub(1));
            if let (Some(r0), Some(ht)) = (
                row_zero,
                row_n.attr("ht").and_then(|v| v.parse::<f32>().ok()),
            ) {
                if ht > 4.0 {
                    row_heights_pt.insert(r0, ht);
                }
            }
            for c_n in row_n.children_named("c") {
                let Some(xf_idx) = c_n.attr("s").and_then(|v| v.parse::<u32>().ok()) else {
                    continue;
                };
                if let Some((r0, c0)) = c_n.attr("r").and_then(parse_cell_ref) {
                    cell_xfs.insert((r0, c0), xf_idx);
                }
            }
        }
    }

    let mut merges = Vec::new();
    if let Some(mc) = root.child("mergeCells") {
        for m in mc.children_named("mergeCell") {
            if let Some(rf) = m.attr("ref").and_then(parse_merge_range) {
                merges.push(rf);
            }
        }
    }

    Some(XlsxWorksheetMeta {
        col_widths_dp,
        default_row_height_pt,
        frozen_rows,
        row_heights_pt,
        cell_xfs,
        merges,
    })
}
