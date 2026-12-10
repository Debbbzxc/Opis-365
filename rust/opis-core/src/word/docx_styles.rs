use std::collections::HashMap;

use quick_xml::events::Event;
use quick_xml::Reader;

use super::html::{highlight_to_hex, sanitize_hex_color};
use super::{attr_value, local_name};

#[derive(Clone, Default)]
pub(super) struct DocxBorderSide {
    pub(super) none: bool,
    pub(super) css: Option<String>,
}

#[derive(Clone, Default)]
pub(super) struct DocxBorders {
    pub(super) top: Option<DocxBorderSide>,
    pub(super) bottom: Option<DocxBorderSide>,
    pub(super) left: Option<DocxBorderSide>,
    pub(super) right: Option<DocxBorderSide>,
    pub(super) inside_h: Option<DocxBorderSide>,
    pub(super) inside_v: Option<DocxBorderSide>,
}

impl DocxBorders {
    pub(super) fn merge_from(&mut self, child: &DocxBorders) {
        if child.top.is_some() {
            self.top = child.top.clone();
        }
        if child.bottom.is_some() {
            self.bottom = child.bottom.clone();
        }
        if child.left.is_some() {
            self.left = child.left.clone();
        }
        if child.right.is_some() {
            self.right = child.right.clone();
        }
        if child.inside_h.is_some() {
            self.inside_h = child.inside_h.clone();
        }
        if child.inside_v.is_some() {
            self.inside_v = child.inside_v.clone();
        }
    }

    pub(super) fn has_visible_border(&self) -> bool {
        [
            &self.top,
            &self.bottom,
            &self.left,
            &self.right,
            &self.inside_h,
            &self.inside_v,
        ]
        .into_iter()
        .flatten()
        .any(|s| !s.none && s.css.is_some())
    }
}

#[derive(Clone, Default)]
pub(super) struct DocxCellMargins {
    pub(super) top: Option<f32>,
    pub(super) bottom: Option<f32>,
    pub(super) left: Option<f32>,
    pub(super) right: Option<f32>,
}

impl DocxCellMargins {
    pub(super) fn merge_from(&mut self, child: &DocxCellMargins) {
        if child.top.is_some() {
            self.top = child.top;
        }
        if child.bottom.is_some() {
            self.bottom = child.bottom;
        }
        if child.left.is_some() {
            self.left = child.left;
        }
        if child.right.is_some() {
            self.right = child.right;
        }
    }
}

#[derive(Clone, Default)]
pub(super) struct DocxTableBandStyle {
    pub(super) bg_hex: Option<String>,
    pub(super) text_color_hex: Option<String>,
    pub(super) bold: Option<bool>,
    pub(super) borders: DocxBorders,
}

#[derive(Clone, Copy)]
pub(super) struct DocxTableLook {
    pub(super) first_row: bool,
    pub(super) last_row: bool,
    pub(super) first_col: bool,
    pub(super) last_col: bool,
    pub(super) no_h_band: bool,
    pub(super) no_v_band: bool,
}

impl Default for DocxTableLook {
    fn default() -> Self {
        Self {
            first_row: false,
            last_row: false,
            first_col: false,
            last_col: false,
            no_h_band: true,
            no_v_band: true,
        }
    }
}

pub(super) fn parse_tbl_look(e: &quick_xml::events::BytesStart<'_>) -> DocxTableLook {
    let mask = attr_value(e, b"val")
        .and_then(|s| u16::from_str_radix(s.trim().trim_start_matches("0x"), 16).ok())
        .unwrap_or(0);
    let flag = |attr: &[u8], bit: u16| -> bool {
        match attr_value(e, attr).as_deref() {
            Some("1") | Some("true") => true,
            Some("0") | Some("false") => false,
            _ => (mask & bit) != 0,
        }
    };
    DocxTableLook {
        first_row: flag(b"firstRow", 0x0020),
        last_row: flag(b"lastRow", 0x0040),
        first_col: flag(b"firstColumn", 0x0080),
        last_col: flag(b"lastColumn", 0x0100),
        no_h_band: flag(b"noHBand", 0x0200),
        no_v_band: flag(b"noVBand", 0x0400),
    }
}

#[derive(Clone, Default)]
pub(super) struct DocxTableProps {
    pub(super) borders: DocxBorders,
    pub(super) cell_margins: DocxCellMargins,
    pub(super) width_css: Option<String>,
    pub(super) jc: Option<String>,
    pub(super) first_row: Option<DocxTableBandStyle>,
    pub(super) last_row: Option<DocxTableBandStyle>,
    pub(super) first_col: Option<DocxTableBandStyle>,
    pub(super) last_col: Option<DocxTableBandStyle>,
    pub(super) band1_horz: Option<DocxTableBandStyle>,
    pub(super) band2_horz: Option<DocxTableBandStyle>,
    pub(super) band1_vert: Option<DocxTableBandStyle>,
    pub(super) band2_vert: Option<DocxTableBandStyle>,
}

impl DocxTableProps {
    pub(super) fn band_mut(&mut self, kind: &str) -> Option<&mut DocxTableBandStyle> {
        match kind {
            "firstRow" => Some(self.first_row.get_or_insert_with(Default::default)),
            "lastRow" => Some(self.last_row.get_or_insert_with(Default::default)),
            "firstCol" => Some(self.first_col.get_or_insert_with(Default::default)),
            "lastCol" => Some(self.last_col.get_or_insert_with(Default::default)),
            "band1Horz" => Some(self.band1_horz.get_or_insert_with(Default::default)),
            "band2Horz" => Some(self.band2_horz.get_or_insert_with(Default::default)),
            "band1Vert" => Some(self.band1_vert.get_or_insert_with(Default::default)),
            "band2Vert" => Some(self.band2_vert.get_or_insert_with(Default::default)),
            _ => None,
        }
    }

    pub(super) fn merge_from(&mut self, child: &DocxTableProps) {
        self.borders.merge_from(&child.borders);
        self.cell_margins.merge_from(&child.cell_margins);
        if child.width_css.is_some() {
            self.width_css = child.width_css.clone();
        }
        if child.jc.is_some() {
            self.jc = child.jc.clone();
        }
        if child.first_row.is_some() {
            self.first_row = child.first_row.clone();
        }
        if child.last_row.is_some() {
            self.last_row = child.last_row.clone();
        }
        if child.first_col.is_some() {
            self.first_col = child.first_col.clone();
        }
        if child.last_col.is_some() {
            self.last_col = child.last_col.clone();
        }
        if child.band1_horz.is_some() {
            self.band1_horz = child.band1_horz.clone();
        }
        if child.band2_horz.is_some() {
            self.band2_horz = child.band2_horz.clone();
        }
        if child.band1_vert.is_some() {
            self.band1_vert = child.band1_vert.clone();
        }
        if child.band2_vert.is_some() {
            self.band2_vert = child.band2_vert.clone();
        }
    }
}

pub(super) fn parse_docx_border_side(
    e: &quick_xml::events::BytesStart<'_>,
    theme: &DocxTheme,
) -> Option<DocxBorderSide> {
    let val = attr_value(e, b"val").unwrap_or_default();
    if val.is_empty() {
        return None;
    }
    let lower = val.to_ascii_lowercase();
    if lower == "none" || lower == "nil" {
        return Some(DocxBorderSide {
            none: true,
            css: None,
        });
    }
    let css_style = match lower.as_str() {
        "dotted" => "dotted",
        "dashed" | "dashsmallgap" | "dotdash" | "dotdotdash" => "dashed",
        "double" | "triple" => "double",
        _ => "solid",
    };
    let sz_pt = attr_value(e, b"sz")
        .and_then(|s| s.parse::<f32>().ok())
        .map(|s| (s / 8.0).clamp(0.25, 12.0))
        .unwrap_or(0.5);
    let color = attr_value(e, b"color")
        .and_then(|c| sanitize_hex_color(&c))
        .or_else(|| {
            attr_value(e, b"themeColor")
                .and_then(|tc| resolve_docx_theme_color(theme, &tc, None, None))
        })
        .unwrap_or_else(|| "#000000".to_string());
    Some(DocxBorderSide {
        none: false,
        css: Some(format!("{sz_pt:.2}pt {css_style} {color}")),
    })
}

pub(super) fn parse_tbl_width_css(e: &quick_xml::events::BytesStart<'_>) -> Option<String> {
    let w = attr_value(e, b"w").and_then(|s| s.parse::<f32>().ok())?;
    if w <= 0.0 {
        return None;
    }
    let kind = attr_value(e, b"type").unwrap_or_else(|| "dxa".to_string());
    match kind.as_str() {
        "pct" => Some(format!("{:.2}%", (w / 50.0).clamp(5.0, 100.0))),
        "dxa" => Some(format!("{:.1}pt", (w / 20.0).max(12.0))),
        _ => None,
    }
}

pub(super) fn parse_twip_margin(e: &quick_xml::events::BytesStart<'_>) -> Option<f32> {
    let kind = attr_value(e, b"type").unwrap_or_else(|| "dxa".to_string());
    if kind != "dxa" {
        return None;
    }
    attr_value(e, b"w")
        .and_then(|s| s.parse::<f32>().ok())
        .map(|v| (v / 20.0).clamp(0.0, 72.0))
}

#[derive(Clone)]
pub(super) struct DocxTheme {
    colors: HashMap<String, (u8, u8, u8)>,
    major_font: String,
    minor_font: String,
}

impl Default for DocxTheme {
    fn default() -> Self {
        let mut colors = HashMap::new();
        colors.insert("dk1".into(), (0, 0, 0));
        colors.insert("lt1".into(), (255, 255, 255));
        colors.insert("dk2".into(), (68, 84, 106));
        colors.insert("lt2".into(), (231, 230, 230));
        colors.insert("accent1".into(), (68, 114, 196));
        colors.insert("accent2".into(), (237, 125, 49));
        colors.insert("accent3".into(), (165, 165, 165));
        colors.insert("accent4".into(), (255, 192, 0));
        colors.insert("accent5".into(), (91, 155, 213));
        colors.insert("accent6".into(), (112, 173, 71));
        colors.insert("hlink".into(), (5, 99, 193));
        colors.insert("folhlink".into(), (149, 79, 114));
        Self {
            colors,
            major_font: "Calibri Light".to_string(),
            minor_font: "Calibri".to_string(),
        }
    }
}

fn parse_hex_rgb(raw: &str) -> Option<(u8, u8, u8)> {
    let h = raw.trim().trim_start_matches('#');
    if h.len() == 6 && h.chars().all(|c| c.is_ascii_hexdigit()) {
        let r = u8::from_str_radix(&h[0..2], 16).ok()?;
        let g = u8::from_str_radix(&h[2..4], 16).ok()?;
        let b = u8::from_str_radix(&h[4..6], 16).ok()?;
        Some((r, g, b))
    } else {
        None
    }
}

pub(super) fn parse_docx_theme(xml: &str) -> DocxTheme {
    let mut theme = DocxTheme::default();
    let mut r = Reader::from_str(xml);
    let mut in_clr_scheme = false;
    let mut cur_slot: Option<String> = None;
    let mut in_major = false;
    let mut in_minor = false;

    loop {
        match r.read_event() {
            Ok(Event::Start(ref e)) => {
                let ln = local_name(e.name().as_ref()).to_vec();
                match ln.as_slice() {
                    b"clrScheme" => in_clr_scheme = true,
                    b"majorFont" => in_major = true,
                    b"minorFont" => in_minor = true,
                    b"srgbClr" if in_clr_scheme && cur_slot.is_some() => {
                        if let Some(rgb) = attr_value(e, b"val").and_then(|v| parse_hex_rgb(&v)) {
                            if let Some(ref s) = cur_slot {
                                theme.colors.insert(s.clone(), rgb);
                            }
                        }
                    }
                    b"sysClr" if in_clr_scheme && cur_slot.is_some() => {
                        if let Some(rgb) = attr_value(e, b"lastClr").and_then(|v| parse_hex_rgb(&v))
                        {
                            if let Some(ref s) = cur_slot {
                                theme.colors.insert(s.clone(), rgb);
                            }
                        }
                    }
                    _ if in_clr_scheme && cur_slot.is_none() => {
                        cur_slot = Some(String::from_utf8_lossy(&ln).to_ascii_lowercase());
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(ref e)) => {
                let ln = local_name(e.name().as_ref()).to_vec();
                match ln.as_slice() {
                    b"srgbClr" if in_clr_scheme && cur_slot.is_some() => {
                        if let Some(rgb) = attr_value(e, b"val").and_then(|v| parse_hex_rgb(&v)) {
                            if let Some(ref s) = cur_slot {
                                theme.colors.insert(s.clone(), rgb);
                            }
                        }
                    }
                    b"sysClr" if in_clr_scheme && cur_slot.is_some() => {
                        if let Some(rgb) = attr_value(e, b"lastClr").and_then(|v| parse_hex_rgb(&v))
                        {
                            if let Some(ref s) = cur_slot {
                                theme.colors.insert(s.clone(), rgb);
                            }
                        }
                    }
                    b"latin" if in_major => {
                        if let Some(tf) = attr_value(e, b"typeface").filter(|s| !s.is_empty()) {
                            theme.major_font = tf;
                        }
                    }
                    b"latin" if in_minor => {
                        if let Some(tf) = attr_value(e, b"typeface").filter(|s| !s.is_empty()) {
                            theme.minor_font = tf;
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::End(ref e)) => {
                let ln = local_name(e.name().as_ref()).to_vec();
                match ln.as_slice() {
                    b"clrScheme" => {
                        in_clr_scheme = false;
                        cur_slot = None;
                    }
                    b"majorFont" => in_major = false,
                    b"minorFont" => in_minor = false,
                    _ if in_clr_scheme => {
                        if cur_slot.as_deref()
                            == Some(&String::from_utf8_lossy(&ln).to_ascii_lowercase())
                        {
                            cur_slot = None;
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    theme
}

pub(super) fn resolve_docx_theme_color(
    theme: &DocxTheme,
    raw_name: &str,
    tint_hex: Option<&str>,
    shade_hex: Option<&str>,
) -> Option<String> {
    let key = match raw_name.to_ascii_lowercase().as_str() {
        "dark1" | "text1" | "tx1" => "dk1".to_string(),
        "light1" | "background1" | "bg1" => "lt1".to_string(),
        "dark2" | "text2" | "tx2" => "dk2".to_string(),
        "light2" | "background2" | "bg2" => "lt2".to_string(),
        other => other.to_string(),
    };
    let (mut r, mut g, mut b) = *theme.colors.get(&key)?;
    if let Some(tint_s) = tint_hex.and_then(|s| u8::from_str_radix(s.trim(), 16).ok()) {
        let f = tint_s as f64 / 255.0;
        r = (r as f64 * f + 255.0 * (1.0 - f)).round().clamp(0.0, 255.0) as u8;
        g = (g as f64 * f + 255.0 * (1.0 - f)).round().clamp(0.0, 255.0) as u8;
        b = (b as f64 * f + 255.0 * (1.0 - f)).round().clamp(0.0, 255.0) as u8;
    }
    if let Some(shade_s) = shade_hex.and_then(|s| u8::from_str_radix(s.trim(), 16).ok()) {
        let f = shade_s as f64 / 255.0;
        r = (r as f64 * f).round().clamp(0.0, 255.0) as u8;
        g = (g as f64 * f).round().clamp(0.0, 255.0) as u8;
        b = (b as f64 * f).round().clamp(0.0, 255.0) as u8;
    }
    Some(format!("#{r:02X}{g:02X}{b:02X}"))
}

#[derive(Clone, Default)]
pub(super) struct DocxParaProps {
    pub(super) style_id: Option<String>,
    pub(super) jc: Option<String>,
    pub(super) indent_left_pt: Option<f32>,
    pub(super) indent_right_pt: Option<f32>,
    pub(super) indent_first_pt: Option<f32>,
    pub(super) space_before_pt: Option<f32>,
    pub(super) space_after_pt: Option<f32>,
    pub(super) line_height_css: Option<String>,
    pub(super) bg_hex: Option<String>,
    pub(super) border_top_css: Option<String>,
    pub(super) border_bottom_css: Option<String>,
    pub(super) border_left_css: Option<String>,
    pub(super) border_right_css: Option<String>,
    pub(super) page_break_before: bool,
    pub(super) keep_next: bool,
    pub(super) keep_lines: bool,
    pub(super) has_right_tab: bool,
    pub(super) right_tab_leader_dot: bool,
    pub(super) is_list: bool,
    pub(super) list_depth: u8,
    pub(super) num_id: Option<String>,
}

impl DocxParaProps {
    pub(super) fn merge_from(&mut self, child: &DocxParaProps) {
        if child.style_id.is_some() {
            self.style_id = child.style_id.clone();
        }
        if child.jc.is_some() {
            self.jc = child.jc.clone();
        }
        if child.indent_left_pt.is_some() {
            self.indent_left_pt = child.indent_left_pt;
        }
        if child.indent_right_pt.is_some() {
            self.indent_right_pt = child.indent_right_pt;
        }
        if child.indent_first_pt.is_some() {
            self.indent_first_pt = child.indent_first_pt;
        }
        if child.space_before_pt.is_some() {
            self.space_before_pt = child.space_before_pt;
        }
        if child.space_after_pt.is_some() {
            self.space_after_pt = child.space_after_pt;
        }
        if child.line_height_css.is_some() {
            self.line_height_css = child.line_height_css.clone();
        }
        if child.bg_hex.is_some() {
            self.bg_hex = child.bg_hex.clone();
        }
        if child.border_top_css.is_some() {
            self.border_top_css = child.border_top_css.clone();
        }
        if child.border_bottom_css.is_some() {
            self.border_bottom_css = child.border_bottom_css.clone();
        }
        if child.border_left_css.is_some() {
            self.border_left_css = child.border_left_css.clone();
        }
        if child.border_right_css.is_some() {
            self.border_right_css = child.border_right_css.clone();
        }
        if child.page_break_before {
            self.page_break_before = true;
        }
        if child.keep_next {
            self.keep_next = true;
        }
        if child.keep_lines {
            self.keep_lines = true;
        }
        if child.has_right_tab {
            self.has_right_tab = true;
        }
        if child.right_tab_leader_dot {
            self.right_tab_leader_dot = true;
        }
        if child.is_list {
            self.is_list = true;
            self.list_depth = child.list_depth;
        }
        if child.num_id.is_some() {
            if child.num_id.as_deref() == Some("0") {
                self.is_list = false;
                self.num_id = None;
            } else {
                self.num_id = child.num_id.clone();
            }
        }
    }
}

#[derive(Clone, Default)]
pub(super) struct DocxRunProps {
    pub(super) font_family: Option<String>,
    pub(super) font_size_pt: Option<f32>,
    pub(super) bold: Option<bool>,
    pub(super) italic: Option<bool>,
    pub(super) underline: Option<bool>,
    pub(super) strike: Option<bool>,
    pub(super) caps: Option<bool>,
    pub(super) small_caps: Option<bool>,
    pub(super) letter_spacing_pt: Option<f32>,
    pub(super) color_hex: Option<String>,
    pub(super) bg_hex: Option<String>,
    pub(super) vert_align: Option<String>,
}

impl DocxRunProps {
    pub(super) fn merge_from(&mut self, child: &DocxRunProps) {
        if child.font_family.is_some() {
            self.font_family = child.font_family.clone();
        }
        if child.font_size_pt.is_some() {
            self.font_size_pt = child.font_size_pt;
        }
        if child.bold.is_some() {
            self.bold = child.bold;
        }
        if child.italic.is_some() {
            self.italic = child.italic;
        }
        if child.underline.is_some() {
            self.underline = child.underline;
        }
        if child.strike.is_some() {
            self.strike = child.strike;
        }
        if child.caps.is_some() {
            self.caps = child.caps;
        }
        if child.small_caps.is_some() {
            self.small_caps = child.small_caps;
        }
        if child.letter_spacing_pt.is_some() {
            self.letter_spacing_pt = child.letter_spacing_pt;
        }
        if child.color_hex.is_some() {
            self.color_hex = child.color_hex.clone();
        }
        if child.bg_hex.is_some() {
            self.bg_hex = child.bg_hex.clone();
        }
        if child.vert_align.is_some() {
            self.vert_align = child.vert_align.clone();
        }
    }
}

#[derive(Clone, Default)]
struct DocxStyleDef {
    name: Option<String>,
    based_on: Option<String>,
    p_props: DocxParaProps,
    r_props: DocxRunProps,
    tbl_props: DocxTableProps,
}

pub(super) struct DocxStyles {
    default_p: DocxParaProps,
    default_r: DocxRunProps,
    styles: HashMap<String, DocxStyleDef>,
}

impl DocxStyles {
    pub(super) fn resolve(&self, style_id: Option<&str>) -> (DocxParaProps, DocxRunProps, Option<u8>) {
        let mut p = self.default_p.clone();
        let mut r = self.default_r.clone();
        let mut heading_lvl: Option<u8> = None;

        if let Some(sid) = style_id {
            let mut chain: Vec<&DocxStyleDef> = Vec::new();
            let mut cur = Some(sid.to_string());
            let mut depth = 0;
            while let Some(id) = cur {
                if depth >= 8 {
                    break;
                }
                depth += 1;
                if let Some(def) = self.styles.get(&id) {
                    if heading_lvl.is_none() {
                        heading_lvl = detect_heading_level(&id, def.name.as_deref());
                    }
                    chain.push(def);
                    cur = def.based_on.clone();
                } else {
                    if heading_lvl.is_none() {
                        heading_lvl = detect_heading_level(&id, None);
                    }
                    break;
                }
            }
            for def in chain.into_iter().rev() {
                p.merge_from(&def.p_props);
                r.merge_from(&def.r_props);
            }
        }
        (p, r, heading_lvl)
    }

    pub(super) fn resolve_table(&self, style_id: Option<&str>) -> DocxTableProps {
        let mut t = DocxTableProps::default();
        if let Some(sid) = style_id {
            let mut chain: Vec<&DocxStyleDef> = Vec::new();
            let mut cur = Some(sid.to_string());
            let mut depth = 0;
            while let Some(id) = cur {
                if depth >= 8 {
                    break;
                }
                depth += 1;
                if let Some(def) = self.styles.get(&id) {
                    chain.push(def);
                    cur = def.based_on.clone();
                } else {
                    break;
                }
            }
            for def in chain.into_iter().rev() {
                t.merge_from(&def.tbl_props);
            }
        }
        t
    }
}

fn detect_heading_level(style_id: &str, style_name: Option<&str>) -> Option<u8> {
    for candidate in [Some(style_id), style_name].into_iter().flatten() {
        let lower = candidate.trim().to_ascii_lowercase();
        if lower == "title" {
            return Some(1);
        } else if lower == "subtitle" {
            return Some(2);
        } else if let Some(num) = lower
            .strip_prefix("heading")
            .or_else(|| lower.strip_prefix("heading "))
        {
            if let Ok(n) = num.trim().parse::<u8>() {
                return Some(n.clamp(1, 6));
            }
        }
    }
    None
}

pub(super) fn apply_ppr_tag(
    ln: &[u8],
    e: &quick_xml::events::BytesStart<'_>,
    p: &mut DocxParaProps,
    theme: &DocxTheme,
) {
    match ln {
        b"pStyle" => p.style_id = attr_value(e, b"val"),
        b"jc" => {
            if let Some(v) = attr_value(e, b"val") {
                p.jc = Some(match v.as_str() {
                    "center" => "center".to_string(),
                    "right" | "end" => "right".to_string(),
                    "both" | "distribute" => "justify".to_string(),
                    _ => "left".to_string(),
                });
            }
        }
        b"ind" => {
            if let Some(v) = attr_value(e, b"left").or_else(|| attr_value(e, b"start")) {
                if let Ok(tw) = v.parse::<f32>() {
                    p.indent_left_pt = Some(tw / 20.0);
                }
            }
            if let Some(v) = attr_value(e, b"right").or_else(|| attr_value(e, b"end")) {
                if let Ok(tw) = v.parse::<f32>() {
                    p.indent_right_pt = Some(tw / 20.0);
                }
            }
            if let Some(v) = attr_value(e, b"firstLine") {
                if let Ok(tw) = v.parse::<f32>() {
                    p.indent_first_pt = Some(tw / 20.0);
                }
            } else if let Some(v) = attr_value(e, b"hanging") {
                if let Ok(tw) = v.parse::<f32>() {
                    p.indent_first_pt = Some(-tw / 20.0);
                }
            }
        }
        b"spacing" => {
            if let Some(v) = attr_value(e, b"before") {
                if let Ok(tw) = v.parse::<f32>() {
                    p.space_before_pt = Some((tw / 20.0).max(0.0));
                }
            }
            if let Some(v) = attr_value(e, b"after") {
                if let Ok(tw) = v.parse::<f32>() {
                    p.space_after_pt = Some((tw / 20.0).max(0.0));
                }
            }
            if let Some(v) = attr_value(e, b"line") {
                if let Ok(val) = v.parse::<f32>() {
                    let rule = attr_value(e, b"lineRule").unwrap_or_else(|| "auto".to_string());
                    if rule == "exact" || rule == "atLeast" {
                        p.line_height_css = Some(format!("{:.1}pt", (val / 20.0).max(8.0)));
                    } else {
                        let mult = (val / 240.0).clamp(0.85, 3.0);
                        p.line_height_css = Some(format!("{mult:.2}"));
                    }
                }
            }
        }
        b"shd" => {
            if let Some(fill) = attr_value(e, b"fill")
                .and_then(|f| sanitize_hex_color(&f))
                .or_else(|| {
                    attr_value(e, b"themeFill").and_then(|tf| {
                        let tint = attr_value(e, b"themeFillTint");
                        let shade = attr_value(e, b"themeFillShade");
                        resolve_docx_theme_color(theme, &tf, tint.as_deref(), shade.as_deref())
                    })
                })
            {
                p.bg_hex = Some(fill);
            }
        }
        b"top" => {
            if let Some(side) = parse_docx_border_side(e, theme) {
                p.border_top_css = side.css;
            }
        }
        b"bottom" => {
            if let Some(side) = parse_docx_border_side(e, theme) {
                p.border_bottom_css = side.css;
            }
        }
        b"left" => {
            if let Some(side) = parse_docx_border_side(e, theme) {
                p.border_left_css = side.css;
            }
        }
        b"right" => {
            if let Some(side) = parse_docx_border_side(e, theme) {
                p.border_right_css = side.css;
            }
        }
        b"pageBreakBefore" => {
            if attr_value(e, b"val").as_deref() != Some("0") {
                p.page_break_before = true;
            }
        }
        b"keepNext" => {
            if attr_value(e, b"val").as_deref() != Some("0") {
                p.keep_next = true;
            }
        }
        b"keepLines" => {
            if attr_value(e, b"val").as_deref() != Some("0") {
                p.keep_lines = true;
            }
        }
        b"tab" => {
            if attr_value(e, b"val").as_deref() == Some("right") {
                p.has_right_tab = true;
                if attr_value(e, b"leader").as_deref() == Some("dot") {
                    p.right_tab_leader_dot = true;
                }
            }
        }
        b"numPr" => p.is_list = true,
        b"ilvl" => {
            if let Some(v) = attr_value(e, b"val").and_then(|s| s.parse::<u8>().ok()) {
                p.list_depth = v;
            }
        }
        b"numId" => {
            if let Some(v) = attr_value(e, b"val") {
                if v == "0" {
                    p.is_list = false;
                }
                p.num_id = Some(v);
            }
        }
        _ => {}
    }
}

pub(super) fn apply_rpr_tag(
    ln: &[u8],
    e: &quick_xml::events::BytesStart<'_>,
    r: &mut DocxRunProps,
    theme: &DocxTheme,
) {
    match ln {
        b"rFonts" => {
            let explicit = attr_value(e, b"ascii")
                .or_else(|| attr_value(e, b"hAnsi"))
                .or_else(|| attr_value(e, b"cs"))
                .filter(|f| !f.trim().is_empty());
            if let Some(f) = explicit {
                r.font_family = Some(f);
            } else if let Some(tf) = attr_value(e, b"asciiTheme")
                .or_else(|| attr_value(e, b"hAnsiTheme"))
                .or_else(|| attr_value(e, b"cstheme"))
            {
                let face = if tf.starts_with("major") {
                    &theme.major_font
                } else {
                    &theme.minor_font
                };
                if !face.is_empty() {
                    r.font_family = Some(face.clone());
                }
            }
        }
        b"sz" => {
            if let Some(hp) = attr_value(e, b"val").and_then(|s| s.parse::<f32>().ok()) {
                r.font_size_pt = Some((hp / 2.0).clamp(5.0, 96.0));
            }
        }
        b"b" => r.bold = Some(attr_value(e, b"val").as_deref() != Some("0")),
        b"i" => r.italic = Some(attr_value(e, b"val").as_deref() != Some("0")),
        b"u" => r.underline = Some(attr_value(e, b"val").as_deref() != Some("none")),
        b"strike" | b"dstrike" => r.strike = Some(attr_value(e, b"val").as_deref() != Some("0")),
        b"caps" => r.caps = Some(attr_value(e, b"val").as_deref() != Some("0")),
        b"smallCaps" => r.small_caps = Some(attr_value(e, b"val").as_deref() != Some("0")),
        b"spacing" => {
            if let Some(tw) = attr_value(e, b"val").and_then(|s| s.parse::<f32>().ok()) {
                r.letter_spacing_pt = Some((tw / 20.0).clamp(-5.0, 20.0));
            }
        }
        b"color" => {
            let explicit = attr_value(e, b"val").and_then(|c| sanitize_hex_color(&c));
            if let Some(v) = explicit {
                r.color_hex = Some(v);
            } else if let Some(tc) = attr_value(e, b"themeColor") {
                let tint = attr_value(e, b"themeTint");
                let shade = attr_value(e, b"themeShade");
                if let Some(v) =
                    resolve_docx_theme_color(theme, &tc, tint.as_deref(), shade.as_deref())
                {
                    r.color_hex = Some(v);
                }
            }
        }
        b"highlight" => {
            if let Some(v) = attr_value(e, b"val").and_then(|h| highlight_to_hex(&h)) {
                r.bg_hex = Some(v.to_string());
            }
        }
        b"shd" => {
            if let Some(fill) = attr_value(e, b"fill")
                .and_then(|f| sanitize_hex_color(&f))
                .or_else(|| {
                    attr_value(e, b"themeFill").and_then(|tf| {
                        let tint = attr_value(e, b"themeFillTint");
                        let shade = attr_value(e, b"themeFillShade");
                        resolve_docx_theme_color(theme, &tf, tint.as_deref(), shade.as_deref())
                    })
                })
            {
                r.bg_hex = Some(fill);
            }
        }
        b"vertAlign" => r.vert_align = attr_value(e, b"val"),
        _ => {}
    }
}

fn apply_tblpr_tag(
    ln: &[u8],
    e: &quick_xml::events::BytesStart<'_>,
    tbl: &mut DocxTableProps,
    in_tbl_borders: bool,
    in_tbl_cell_mar: bool,
    theme: &DocxTheme,
) {
    if in_tbl_borders {
        match ln {
            b"top" => tbl.borders.top = parse_docx_border_side(e, theme),
            b"bottom" => tbl.borders.bottom = parse_docx_border_side(e, theme),
            b"left" | b"start" => tbl.borders.left = parse_docx_border_side(e, theme),
            b"right" | b"end" => tbl.borders.right = parse_docx_border_side(e, theme),
            b"insideH" => tbl.borders.inside_h = parse_docx_border_side(e, theme),
            b"insideV" => tbl.borders.inside_v = parse_docx_border_side(e, theme),
            _ => {}
        }
    } else if in_tbl_cell_mar {
        match ln {
            b"top" => tbl.cell_margins.top = parse_twip_margin(e),
            b"bottom" => tbl.cell_margins.bottom = parse_twip_margin(e),
            b"left" | b"start" => tbl.cell_margins.left = parse_twip_margin(e),
            b"right" | b"end" => tbl.cell_margins.right = parse_twip_margin(e),
            _ => {}
        }
    } else {
        match ln {
            b"tblW" => tbl.width_css = parse_tbl_width_css(e),
            b"jc" => tbl.jc = attr_value(e, b"val"),
            _ => {}
        }
    }
}

fn apply_band_tag(
    ln: &[u8],
    e: &quick_xml::events::BytesStart<'_>,
    band: &mut DocxTableBandStyle,
    in_rpr: bool,
    in_tc_pr: bool,
    in_tc_borders: bool,
    theme: &DocxTheme,
) {
    if in_rpr {
        match ln {
            b"b" => band.bold = Some(attr_value(e, b"val").as_deref() != Some("0")),
            b"color" => {
                let explicit = attr_value(e, b"val").and_then(|c| sanitize_hex_color(&c));
                if let Some(v) = explicit {
                    band.text_color_hex = Some(v);
                } else if let Some(tc) = attr_value(e, b"themeColor") {
                    let tint = attr_value(e, b"themeTint");
                    let shade = attr_value(e, b"themeShade");
                    if let Some(v) =
                        resolve_docx_theme_color(theme, &tc, tint.as_deref(), shade.as_deref())
                    {
                        band.text_color_hex = Some(v);
                    }
                }
            }
            _ => {}
        }
    } else if in_tc_borders {
        match ln {
            b"top" => band.borders.top = parse_docx_border_side(e, theme),
            b"bottom" => band.borders.bottom = parse_docx_border_side(e, theme),
            b"left" | b"start" => band.borders.left = parse_docx_border_side(e, theme),
            b"right" | b"end" => band.borders.right = parse_docx_border_side(e, theme),
            b"insideH" => band.borders.inside_h = parse_docx_border_side(e, theme),
            b"insideV" => band.borders.inside_v = parse_docx_border_side(e, theme),
            _ => {}
        }
    } else if in_tc_pr && ln == b"shd" {
        band.bg_hex = attr_value(e, b"fill")
            .and_then(|f| sanitize_hex_color(&f))
            .or_else(|| {
                attr_value(e, b"themeFill").and_then(|tf| {
                    let tint = attr_value(e, b"themeFillTint");
                    let shade = attr_value(e, b"themeFillShade");
                    resolve_docx_theme_color(theme, &tf, tint.as_deref(), shade.as_deref())
                })
            });
    }
}

pub(super) fn parse_docx_styles(xml: &str, theme: &DocxTheme) -> DocxStyles {
    let mut out = DocxStyles {
        default_p: DocxParaProps {
            space_after_pt: Some(6.0),
            line_height_css: Some("1.15".to_string()),
            ..Default::default()
        },
        default_r: DocxRunProps {
            font_size_pt: Some(11.0),
            ..Default::default()
        },
        styles: HashMap::new(),
    };

    let mut reader = Reader::from_str(xml);
    let mut in_doc_defaults = false;
    let mut cur_style_id: Option<String> = None;
    let mut cur_style = DocxStyleDef::default();
    let mut in_ppr = false;
    let mut in_rpr = false;
    let mut in_tbl_pr = false;
    let mut in_tbl_borders = false;
    let mut in_tbl_cell_mar = false;
    let mut cur_tbl_band: Option<String> = None;
    let mut in_band_rpr = false;
    let mut in_band_tc_pr = false;
    let mut in_band_tc_borders = false;

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => {
                let ln = local_name(e.name().as_ref()).to_vec();
                if let Some(ref band_kind) = cur_tbl_band {
                    match ln.as_slice() {
                        b"rPr" => in_band_rpr = true,
                        b"tcPr" => in_band_tc_pr = true,
                        b"tcBorders" if in_band_tc_pr => in_band_tc_borders = true,
                        _ if cur_style_id.is_some() => {
                            if let Some(band) = cur_style.tbl_props.band_mut(band_kind) {
                                apply_band_tag(
                                    ln.as_slice(),
                                    e,
                                    band,
                                    in_band_rpr,
                                    in_band_tc_pr,
                                    in_band_tc_borders,
                                    theme,
                                );
                            }
                        }
                        _ => {}
                    }
                    continue;
                }
                match ln.as_slice() {
                    b"docDefaults" => in_doc_defaults = true,
                    b"style" => {
                        cur_style_id = attr_value(e, b"styleId");
                        cur_style = DocxStyleDef::default();
                    }
                    b"name" if cur_style_id.is_some() => {
                        cur_style.name = attr_value(e, b"val");
                    }
                    b"basedOn" if cur_style_id.is_some() => {
                        cur_style.based_on = attr_value(e, b"val");
                    }
                    b"tblStylePr" if cur_style_id.is_some() => {
                        cur_tbl_band = attr_value(e, b"type");
                        in_band_rpr = false;
                        in_band_tc_pr = false;
                        in_band_tc_borders = false;
                    }
                    b"pPr" => in_ppr = true,
                    b"rPr" => in_rpr = true,
                    b"tblPr" if cur_style_id.is_some() => in_tbl_pr = true,
                    b"tblBorders" if in_tbl_pr => in_tbl_borders = true,
                    b"tblCellMar" if in_tbl_pr => in_tbl_cell_mar = true,
                    _ if in_ppr => {
                        if in_doc_defaults {
                            apply_ppr_tag(ln.as_slice(), e, &mut out.default_p, theme);
                        } else if cur_style_id.is_some() {
                            apply_ppr_tag(ln.as_slice(), e, &mut cur_style.p_props, theme);
                        }
                    }
                    _ if in_rpr => {
                        if in_doc_defaults {
                            apply_rpr_tag(ln.as_slice(), e, &mut out.default_r, theme);
                        } else if cur_style_id.is_some() {
                            apply_rpr_tag(ln.as_slice(), e, &mut cur_style.r_props, theme);
                        }
                    }
                    _ if in_tbl_pr && cur_style_id.is_some() => {
                        apply_tblpr_tag(
                            ln.as_slice(),
                            e,
                            &mut cur_style.tbl_props,
                            in_tbl_borders,
                            in_tbl_cell_mar,
                            theme,
                        );
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(ref e)) => {
                let ln = local_name(e.name().as_ref()).to_vec();
                if let Some(ref band_kind) = cur_tbl_band {
                    if cur_style_id.is_some() {
                        if let Some(band) = cur_style.tbl_props.band_mut(band_kind) {
                            apply_band_tag(
                                ln.as_slice(),
                                e,
                                band,
                                in_band_rpr,
                                in_band_tc_pr,
                                in_band_tc_borders,
                                theme,
                            );
                        }
                    }
                    continue;
                }
                match ln.as_slice() {
                    b"name" if cur_style_id.is_some() => {
                        cur_style.name = attr_value(e, b"val");
                    }
                    b"basedOn" if cur_style_id.is_some() => {
                        cur_style.based_on = attr_value(e, b"val");
                    }
                    _ if in_ppr => {
                        if in_doc_defaults {
                            apply_ppr_tag(ln.as_slice(), e, &mut out.default_p, theme);
                        } else if cur_style_id.is_some() {
                            apply_ppr_tag(ln.as_slice(), e, &mut cur_style.p_props, theme);
                        }
                    }
                    _ if in_rpr => {
                        if in_doc_defaults {
                            apply_rpr_tag(ln.as_slice(), e, &mut out.default_r, theme);
                        } else if cur_style_id.is_some() {
                            apply_rpr_tag(ln.as_slice(), e, &mut cur_style.r_props, theme);
                        }
                    }
                    _ if in_tbl_pr && cur_style_id.is_some() => {
                        apply_tblpr_tag(
                            ln.as_slice(),
                            e,
                            &mut cur_style.tbl_props,
                            in_tbl_borders,
                            in_tbl_cell_mar,
                            theme,
                        );
                    }
                    _ => {}
                }
            }
            Ok(Event::End(ref e)) => {
                let ln = local_name(e.name().as_ref()).to_vec();
                if cur_tbl_band.is_some() {
                    match ln.as_slice() {
                        b"tblStylePr" => {
                            cur_tbl_band = None;
                            in_band_rpr = false;
                            in_band_tc_pr = false;
                            in_band_tc_borders = false;
                        }
                        b"rPr" => in_band_rpr = false,
                        b"tcBorders" => in_band_tc_borders = false,
                        b"tcPr" => in_band_tc_pr = false,
                        _ => {}
                    }
                    continue;
                }
                match ln.as_slice() {
                    b"docDefaults" => in_doc_defaults = false,
                    b"pPr" => in_ppr = false,
                    b"rPr" => in_rpr = false,
                    b"tblBorders" => in_tbl_borders = false,
                    b"tblCellMar" => in_tbl_cell_mar = false,
                    b"tblPr" => in_tbl_pr = false,
                    b"style" => {
                        if let Some(id) = cur_style_id.take() {
                            out.styles.insert(id, std::mem::take(&mut cur_style));
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    out
}
