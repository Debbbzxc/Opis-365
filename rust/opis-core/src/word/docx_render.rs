use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use quick_xml::events::Event;
use quick_xml::Reader;
use zip::ZipArchive;

use crate::model::{OpisError, OutlineItem};

use super::docx_math::{render_omml_html, OmmlBuilder};
use super::docx_print::{format_list_marker, DocxNumbering, DocxPageSetup, DocxRelKind};
use super::docx_styles::{
    apply_ppr_tag, apply_rpr_tag, parse_docx_border_side, parse_tbl_look, parse_tbl_width_css,
    parse_twip_margin, resolve_docx_theme_color, DocxParaProps, DocxRunProps, DocxStyles,
    DocxTheme,
};
use super::docx_table::{render_table_html, DocxTableState, TableCellData, TableRowData};
use super::html::{escape_html, sanitize_hex_color, word_font_fallback_css};
use super::{attr_value, extract_zip_media, local_name};

pub(super) struct RenderedDocxSection {
    pub(super) page_setup: DocxPageSetup,
    pub(super) body_html: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ComplexFieldPhase {
    InInstr,
    InResult,
}

struct ComplexFieldState {
    phase: ComplexFieldPhase,
    instr: String,
    emitted_special: bool,
}

struct RenderScope {
    html: String,
    table_stack: Vec<DocxTableState>,
    in_para: bool,
    para_props: DocxParaProps,
    para_html: String,
    para_tab_segments: Vec<String>,
    para_plain: String,
    para_has_content: bool,
    para_has_page_break: bool,
    in_ppr: bool,
    in_run: bool,
    in_rpr: bool,
    in_tc_pr: bool,
    in_tr_pr: bool,
    run_props: DocxRunProps,
    run_text: String,
    in_text: bool,
    in_instr_text: bool,
    cur_link: Option<String>,
    simple_field_stack: Vec<bool>,
    complex_field_stack: Vec<ComplexFieldState>,
    in_anchor: bool,
    in_pos_h: bool,
    in_align: bool,
    anchor_align: Option<String>,
    anchor_wrap_text: Option<String>,
    anchor_has_wrap: bool,
    anchor_behind_doc: bool,
    anchor_wrap_none: bool,
    pending_img_extent_pt: Option<(f32, f32)>,
    vml_extent_pt: Option<(f32, f32)>,
    vml_width_only_pt: Option<f32>,
    vml_pos_css: String,
    pending_para_sect_pr: Option<DocxPageSetup>,
}

impl RenderScope {
    fn new() -> Self {
        Self {
            html: String::new(),
            table_stack: Vec::new(),
            in_para: false,
            para_props: DocxParaProps::default(),
            para_html: String::new(),
            para_tab_segments: Vec::new(),
            para_plain: String::new(),
            para_has_content: false,
            para_has_page_break: false,
            in_ppr: false,
            in_run: false,
            in_rpr: false,
            in_tc_pr: false,
            in_tr_pr: false,
            run_props: DocxRunProps::default(),
            run_text: String::new(),
            in_text: false,
            in_instr_text: false,
            cur_link: None,
            simple_field_stack: Vec::new(),
            complex_field_stack: Vec::new(),
            in_anchor: false,
            in_pos_h: false,
            in_align: false,
            anchor_align: None,
            anchor_wrap_text: None,
            anchor_has_wrap: false,
            anchor_behind_doc: false,
            anchor_wrap_none: false,
            pending_img_extent_pt: None,
            vml_extent_pt: None,
            vml_width_only_pt: None,
            vml_pos_css: String::from("vertical-align:middle;"),
            pending_para_sect_pr: None,
        }
    }

    fn should_skip_field_t(&self) -> bool {
        self.simple_field_stack.last().copied().unwrap_or(false)
            || self
                .complex_field_stack
                .last()
                .is_some_and(|f| f.phase == ComplexFieldPhase::InInstr || f.emitted_special)
    }
}

fn push_target(chunk: &str, table_stack: &mut [DocxTableState], html: &mut String) {
    if let Some(tbl) = table_stack.last_mut() {
        if tbl.in_cell {
            tbl.cell_buf.push_str(chunk);
            return;
        }
    }
    html.push_str(chunk);
}

fn build_run_style_css(
    run_props: &DocxRunProps,
    base_r: &DocxRunProps,
    cur_link: &Option<String>,
) -> String {
    let mut merged = base_r.clone();
    merged.merge_from(run_props);

    let mut style = String::new();
    if let Some(ref ff) = merged.font_family {
        style.push_str(&format!("font-family:{};", word_font_fallback_css(ff)));
    }
    if let Some(sz) = merged.font_size_pt {
        style.push_str(&format!("font-size:{sz:.1}pt;"));
    }
    if merged.bold == Some(true) {
        style.push_str("font-weight:700;");
    }
    if merged.italic == Some(true) {
        style.push_str("font-style:italic;");
    }
    let mut decos = Vec::new();
    if merged.underline == Some(true) || cur_link.is_some() {
        decos.push("underline");
    }
    if merged.strike == Some(true) {
        decos.push("line-through");
    }
    if !decos.is_empty() {
        style.push_str("text-decoration:");
        style.push_str(&decos.join(" "));
        style.push(';');
    }
    if merged.caps == Some(true) {
        style.push_str("text-transform:uppercase;");
    } else if merged.small_caps == Some(true) {
        style.push_str("font-variant:small-caps;");
    }
    if let Some(ls) = merged.letter_spacing_pt {
        if ls.abs() > 0.01 {
            style.push_str(&format!("letter-spacing:{ls:.2}pt;"));
        }
    }
    if let Some(ref c) = merged.color_hex {
        style.push_str(&format!("color:{c};"));
    } else if cur_link.is_some() {
        style.push_str("color:#1a56db;");
    }
    if let Some(ref bg) = merged.bg_hex {
        style.push_str(&format!("background-color:{bg};"));
    }
    if let Some(ref va) = merged.vert_align {
        if va == "superscript" {
            style.push_str("vertical-align:super;font-size:0.75em;");
        } else if va == "subscript" {
            style.push_str("vertical-align:sub;font-size:0.75em;");
        }
    }
    style
}

fn flush_run_text(scope: &mut RenderScope, styles: &DocxStyles, word_count: &mut u64) {
    if scope.run_text.is_empty() {
        return;
    }
    let txt = std::mem::take(&mut scope.run_text);
    *word_count += txt.split_whitespace().count() as u64;
    scope.para_plain.push_str(&txt);
    scope.para_has_content = true;

    let (_, base_r, _) = styles.resolve(scope.para_props.style_id.as_deref());
    let style = build_run_style_css(&scope.run_props, &base_r, &scope.cur_link);
    let escaped = escape_html(&txt);
    if let Some(ref url) = scope.cur_link {
        scope.para_html.push_str(&format!(
            "<a href=\"{}\" style=\"{}\">{}</a>",
            escape_html(url),
            style,
            escaped
        ));
    } else if !style.is_empty() {
        scope
            .para_html
            .push_str(&format!("<span style=\"{}\">{}</span>", style, escaped));
    } else {
        scope.para_html.push_str(&escaped);
    }
}

fn field_class_for_instr(instr: &str) -> Option<&'static str> {
    let kw = instr.split_whitespace().next()?;
    match kw.to_ascii_uppercase().as_str() {
        "PAGE" => Some("docx-field-page"),
        "NUMPAGES" => Some("docx-field-numpages"),
        _ => None,
    }
}

fn parse_css_len_pt(raw: &str) -> Option<f32> {
    let s = raw.trim().to_ascii_lowercase();
    if let Some(v) = s.strip_suffix("pt") {
        v.trim().parse::<f32>().ok()
    } else if let Some(v) = s.strip_suffix("in") {
        v.trim().parse::<f32>().ok().map(|n| n * 72.0)
    } else if let Some(v) = s.strip_suffix("cm") {
        v.trim().parse::<f32>().ok().map(|n| n * 72.0 / 2.54)
    } else if let Some(v) = s.strip_suffix("mm") {
        v.trim().parse::<f32>().ok().map(|n| n * 72.0 / 25.4)
    } else if let Some(v) = s.strip_suffix("px") {
        v.trim().parse::<f32>().ok().map(|n| n * 72.0 / 96.0)
    } else {
        s.parse::<f32>().ok()
    }
}

fn parse_vml_shape_style(raw_style: &str) -> (Option<(f32, f32)>, Option<f32>, String) {
    let mut w_pt: Option<f32> = None;
    let mut h_pt: Option<f32> = None;
    let mut pos_css = String::from("vertical-align:middle;");

    for decl in raw_style.split(';') {
        let Some((k, v)) = decl.split_once(':') else {
            continue;
        };
        let key = k.trim().to_ascii_lowercase();
        let val = v.trim();
        match key.as_str() {
            "width" => w_pt = parse_css_len_pt(val).map(|n| n.clamp(4.0, 2000.0)),
            "height" => h_pt = parse_css_len_pt(val).map(|n| n.clamp(4.0, 2000.0)),
            "mso-position-horizontal" | "float" => match val.to_ascii_lowercase().as_str() {
                "right" => pos_css = String::from("float:right;margin:0 0 6pt 10pt;"),
                "left" => pos_css = String::from("float:left;margin:0 10pt 6pt 0;"),
                "center" => pos_css = String::from("display:block;margin:6pt auto;"),
                _ => {}
            },
            _ => {}
        }
    }

    match (w_pt, h_pt) {
        (Some(w), Some(h)) => (Some((w, h)), None, pos_css),
        (Some(w), None) => (None, Some(w), pos_css),
        _ => (None, None, pos_css),
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_image_tag(
    scope: &mut RenderScope,
    rid: &str,
    extent_pt: Option<(f32, f32)>,
    width_only_pt: Option<f32>,
    pos_css: &str,
    rels: &HashMap<String, (String, DocxRelKind)>,
    archive: &mut ZipArchive<BufReader<File>>,
    cache_path: &Path,
) {
    let Some((target, DocxRelKind::Image)) = rels.get(rid) else {
        return;
    };
    let zip_path = if target.starts_with("word/") {
        target.clone()
    } else {
        format!("word/{}", target.trim_start_matches('/'))
    };
    let Some(saved) = extract_zip_media(archive, &zip_path, cache_path) else {
        return;
    };
    let file_name = Path::new(&saved)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(&saved);
    let (dim_attrs, dim_style) = if let Some((w, h)) = extent_pt {
        let w_px = ((w * 96.0 / 72.0).round() as u32).max(1);
        let h_px = ((h * 96.0 / 72.0).round() as u32).max(1);
        (
            format!(" width=\"{w_px}\" height=\"{h_px}\""),
            format!("width:{w:.1}pt;max-width:100%;height:auto;"),
        )
    } else if let Some(w) = width_only_pt {
        let w_px = ((w * 96.0 / 72.0).round() as u32).max(1);
        (
            format!(" width=\"{w_px}\""),
            format!("width:{w:.1}pt;max-width:100%;height:auto;"),
        )
    } else {
        (String::new(), String::from("max-width:100%;height:auto;"))
    };
    scope.para_html.push_str(&format!(
        "<img src=\"{}\"{dim_attrs} style=\"{dim_style}{pos_css}\"/>",
        escape_html(file_name)
    ));
    scope.para_has_content = true;
}

fn emit_vml_line(scope: &mut RenderScope, e: &quick_xml::events::BytesStart<'_>) {
    let color = attr_value(e, b"strokecolor")
        .and_then(|raw| {
            let trimmed = raw.trim();
            sanitize_hex_color(trimmed).or_else(|| {
                if !trimmed.is_empty() && trimmed.chars().all(|c| c.is_ascii_alphabetic()) {
                    Some(trimmed.to_ascii_lowercase())
                } else {
                    None
                }
            })
        })
        .unwrap_or_else(|| String::from("#000000"));
    let weight_pt = attr_value(e, b"strokeweight")
        .and_then(|w| parse_css_len_pt(&w))
        .map(|pt| pt.clamp(0.25, 12.0))
        .unwrap_or(0.75);
    let hr = format!(
        "<hr style=\"border:none;border-top:{weight_pt:.2}pt solid {color};margin:2pt 0;\"/>"
    );
    if scope.in_para {
        scope.para_html.push_str(&hr);
        scope.para_has_content = true;
    } else {
        push_target(&hr, &mut scope.table_stack, &mut scope.html);
    }
}

fn emit_special_field(scope: &mut RenderScope, styles: &DocxStyles, cls: &str) {
    let (_, base_r, _) = styles.resolve(scope.para_props.style_id.as_deref());
    let style = build_run_style_css(&scope.run_props, &base_r, &scope.cur_link);
    if style.is_empty() {
        scope.para_html.push_str(&format!("<span class=\"{cls}\">1</span>"));
    } else {
        scope
            .para_html
            .push_str(&format!("<span class=\"{cls}\" style=\"{style}\">1</span>"));
    }
    scope.para_plain.push('1');
    scope.para_has_content = true;
}

fn apply_sect_pr_tag(
    ln: &[u8],
    e: &quick_xml::events::BytesStart<'_>,
    setup: &mut DocxPageSetup,
    in_pg_borders: bool,
    theme: &DocxTheme,
) {
    if in_pg_borders {
        if let Some(side) = parse_docx_border_side(e, theme) {
            if !side.none {
                match ln {
                    b"top" => setup.pg_bdr_top = side.css,
                    b"right" => setup.pg_bdr_right = side.css,
                    b"bottom" => setup.pg_bdr_bottom = side.css,
                    b"left" => setup.pg_bdr_left = side.css,
                    _ => {}
                }
            }
        }
        return;
    }
    match ln {
        b"pgSz" => {
            if let Some(w) = attr_value(e, b"w").and_then(|s| s.parse::<f32>().ok()) {
                setup.width_pt = (w / 20.0).clamp(200.0, 2000.0);
            }
            if let Some(h) = attr_value(e, b"h").and_then(|s| s.parse::<f32>().ok()) {
                setup.height_pt = (h / 20.0).clamp(200.0, 2400.0);
            }
            if attr_value(e, b"orient").as_deref() == Some("landscape") {
                setup.orient_landscape = true;
            }
            if setup.orient_landscape && setup.width_pt < setup.height_pt {
                std::mem::swap(&mut setup.width_pt, &mut setup.height_pt);
            }
        }
        b"pgMar" => {
            if let Some(v) = attr_value(e, b"top").and_then(|s| s.parse::<f32>().ok()) {
                setup.margin_top_pt = (v / 20.0).clamp(12.0, 200.0);
            }
            if let Some(v) = attr_value(e, b"right").and_then(|s| s.parse::<f32>().ok()) {
                setup.margin_right_pt = (v / 20.0).clamp(12.0, 200.0);
            }
            if let Some(v) = attr_value(e, b"bottom").and_then(|s| s.parse::<f32>().ok()) {
                setup.margin_bottom_pt = (v / 20.0).clamp(12.0, 200.0);
            }
            if let Some(v) = attr_value(e, b"left").and_then(|s| s.parse::<f32>().ok()) {
                setup.margin_left_pt = (v / 20.0).clamp(12.0, 200.0);
            }
            if let Some(v) = attr_value(e, b"header").and_then(|s| s.parse::<f32>().ok()) {
                setup.header_dist_pt = (v / 20.0).clamp(0.0, 200.0);
            }
            if let Some(v) = attr_value(e, b"footer").and_then(|s| s.parse::<f32>().ok()) {
                setup.footer_dist_pt = (v / 20.0).clamp(0.0, 200.0);
            }
        }
        b"titlePg" => {
            if attr_value(e, b"val").as_deref() != Some("0") {
                setup.title_pg = true;
            }
        }
        b"headerReference" => {
            let rtype = attr_value(e, b"type").unwrap_or_else(|| "default".to_string());
            if rtype == "first" {
                setup.header_first_rid = attr_value(e, b"id");
            } else if rtype == "default" {
                setup.header_rid = attr_value(e, b"id");
            }
        }
        b"footerReference" => {
            let rtype = attr_value(e, b"type").unwrap_or_else(|| "default".to_string());
            if rtype == "first" {
                setup.footer_first_rid = attr_value(e, b"id");
            } else if rtype == "default" {
                setup.footer_rid = attr_value(e, b"id");
            }
        }
        _ => {}
    }
}

fn apply_tbl_pr_tag(
    ln: &[u8],
    e: &quick_xml::events::BytesStart<'_>,
    tbl: &mut DocxTableState,
    theme: &DocxTheme,
) {
    if tbl.in_tbl_borders {
        match ln {
            b"top" => tbl.tbl_borders.top = parse_docx_border_side(e, theme),
            b"bottom" => tbl.tbl_borders.bottom = parse_docx_border_side(e, theme),
            b"left" | b"start" => tbl.tbl_borders.left = parse_docx_border_side(e, theme),
            b"right" | b"end" => tbl.tbl_borders.right = parse_docx_border_side(e, theme),
            b"insideH" => tbl.tbl_borders.inside_h = parse_docx_border_side(e, theme),
            b"insideV" => tbl.tbl_borders.inside_v = parse_docx_border_side(e, theme),
            _ => {}
        }
    } else if tbl.in_tbl_cell_mar {
        match ln {
            b"top" => tbl.tbl_cell_margins.top = parse_twip_margin(e),
            b"bottom" => tbl.tbl_cell_margins.bottom = parse_twip_margin(e),
            b"left" | b"start" => tbl.tbl_cell_margins.left = parse_twip_margin(e),
            b"right" | b"end" => tbl.tbl_cell_margins.right = parse_twip_margin(e),
            _ => {}
        }
    } else {
        match ln {
            b"tblStyle" => tbl.style_id = attr_value(e, b"val"),
            b"tblW" => tbl.tbl_width_css = parse_tbl_width_css(e),
            b"jc" => tbl.tbl_jc = attr_value(e, b"val"),
            b"tblLook" => tbl.tbl_look = Some(parse_tbl_look(e)),
            _ => {}
        }
    }
}

fn apply_tc_pr_tag(
    ln: &[u8],
    e: &quick_xml::events::BytesStart<'_>,
    tbl: &mut DocxTableState,
    theme: &DocxTheme,
) {
    if tbl.in_tc_borders {
        match ln {
            b"top" => tbl.cur_cell.borders.top = parse_docx_border_side(e, theme),
            b"bottom" => tbl.cur_cell.borders.bottom = parse_docx_border_side(e, theme),
            b"left" | b"start" => tbl.cur_cell.borders.left = parse_docx_border_side(e, theme),
            b"right" | b"end" => tbl.cur_cell.borders.right = parse_docx_border_side(e, theme),
            _ => {}
        }
    } else if tbl.in_tc_mar {
        match ln {
            b"top" => tbl.cur_cell.margins.top = parse_twip_margin(e),
            b"bottom" => tbl.cur_cell.margins.bottom = parse_twip_margin(e),
            b"left" | b"start" => tbl.cur_cell.margins.left = parse_twip_margin(e),
            b"right" | b"end" => tbl.cur_cell.margins.right = parse_twip_margin(e),
            _ => {}
        }
    } else {
        match ln {
            b"gridSpan" => {
                tbl.cur_cell.colspan = attr_value(e, b"val")
                    .and_then(|s| s.parse::<u32>().ok())
                    .unwrap_or(1)
                    .max(1);
            }
            b"vMerge" => {
                if attr_value(e, b"val").as_deref() == Some("restart") {
                    tbl.cur_cell.v_merge_restart = true;
                } else {
                    tbl.cur_cell.v_merge_continue = true;
                }
            }
            b"shd" => {
                tbl.cur_cell.bg_hex = attr_value(e, b"fill")
                    .and_then(|f| sanitize_hex_color(&f))
                    .or_else(|| {
                        attr_value(e, b"themeFill").and_then(|tf| {
                            let tint = attr_value(e, b"themeFillTint");
                            let shade = attr_value(e, b"themeFillShade");
                            resolve_docx_theme_color(theme, &tf, tint.as_deref(), shade.as_deref())
                        })
                    });
            }
            b"vAlign" => tbl.cur_cell.valign = attr_value(e, b"val"),
            b"tcW" => {
                if attr_value(e, b"type").as_deref().unwrap_or("dxa") == "dxa" {
                    if let Some(w) = attr_value(e, b"w").and_then(|s| s.parse::<f32>().ok()) {
                        tbl.cur_cell.width_pt = Some((w / 20.0).max(12.0));
                    }
                }
            }
            _ => {}
        }
    }
}

pub(super) fn render_docx_xml_fragment(
    xml: &str,
    styles: &DocxStyles,
    theme: &DocxTheme,
    numbering: &DocxNumbering,
    rels: &HashMap<String, (String, DocxRelKind)>,
    archive: &mut ZipArchive<BufReader<File>>,
    cache_path: &Path,
) -> Result<String, OpisError> {
    let empty_notes = HashMap::new();
    let (sections, _, _, _) = render_docx_xml_internal(
        xml,
        styles,
        theme,
        numbering,
        rels,
        &empty_notes,
        &empty_notes,
        archive,
        cache_path,
        false,
        None,
    )?;
    Ok(sections
        .into_iter()
        .map(|s| s.body_html)
        .collect::<Vec<_>>()
        .join(""))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_docx_notes_map(
    xml: &str,
    item_tag: &[u8],
    styles: &DocxStyles,
    theme: &DocxTheme,
    numbering: &DocxNumbering,
    rels: &HashMap<String, (String, DocxRelKind)>,
    archive: &mut ZipArchive<BufReader<File>>,
    cache_path: &Path,
) -> HashMap<String, String> {
    let empty_notes = HashMap::new();
    let mut notes = HashMap::new();
    let _ = render_docx_xml_internal(
        xml,
        styles,
        theme,
        numbering,
        rels,
        &empty_notes,
        &empty_notes,
        archive,
        cache_path,
        false,
        Some((item_tag, &mut notes)),
    );
    notes
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_docx_xml_sections(
    xml: &str,
    styles: &DocxStyles,
    theme: &DocxTheme,
    numbering: &DocxNumbering,
    rels: &HashMap<String, (String, DocxRelKind)>,
    footnotes: &HashMap<String, String>,
    endnotes: &HashMap<String, String>,
    archive: &mut ZipArchive<BufReader<File>>,
    cache_path: &Path,
) -> Result<(Vec<RenderedDocxSection>, Vec<OutlineItem>, u64, Option<String>), OpisError> {
    render_docx_xml_internal(
        xml,
        styles,
        theme,
        numbering,
        rels,
        footnotes,
        endnotes,
        archive,
        cache_path,
        true,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
fn render_docx_xml_internal(
    xml: &str,
    styles: &DocxStyles,
    theme: &DocxTheme,
    numbering: &DocxNumbering,
    rels: &HashMap<String, (String, DocxRelKind)>,
    footnotes: &HashMap<String, String>,
    endnotes: &HashMap<String, String>,
    archive: &mut ZipArchive<BufReader<File>>,
    cache_path: &Path,
    is_main_body: bool,
    mut note_capture: Option<(&[u8], &mut HashMap<String, String>)>,
) -> Result<(Vec<RenderedDocxSection>, Vec<OutlineItem>, u64, Option<String>), OpisError> {
    let mut sections: Vec<RenderedDocxSection> = Vec::new();
    let mut outline: Vec<OutlineItem> = Vec::new();
    let mut word_count = 0u64;
    let mut doc_bg_hex: Option<String> = None;

    let mut list_counters: HashMap<(String, u8), u32> = HashMap::new();
    let mut del_depth: usize = 0;
    let mut fallback_depth: usize = 0;
    let mut in_sect_pr = false;
    let mut in_pg_borders = false;
    let mut cur_sect_setup = DocxPageSetup::default();

    let mut cur_note_id: Option<String> = None;
    let mut skip_note = false;
    let mut used_notes: Vec<(usize, String)> = Vec::new();
    let mut next_note_num = 1usize;

    let mut omml_builder: Option<OmmlBuilder> = None;

    let mut scope = RenderScope::new();
    let mut scope_stack: Vec<RenderScope> = Vec::new();

    let mut reader = Reader::from_str(xml);
    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => {
                let ln = local_name(e.name().as_ref()).to_vec();
                if ln.as_slice() == b"Fallback" {
                    fallback_depth += 1;
                    continue;
                }
                if fallback_depth > 0 {
                    continue;
                }
                if ln.as_slice() == b"del" {
                    del_depth += 1;
                    continue;
                }
                if del_depth > 0 {
                    continue;
                }

                if let Some((tag, _)) = note_capture.as_ref() {
                    if ln.as_slice() == *tag {
                        let ntype = attr_value(e, b"type").unwrap_or_default();
                        if ntype == "separator" || ntype == "continuationSeparator" {
                            skip_note = true;
                            cur_note_id = None;
                        } else {
                            skip_note = false;
                            cur_note_id = attr_value(e, b"id");
                            scope.html.clear();
                        }
                        continue;
                    }
                    if skip_note {
                        continue;
                    }
                }

                if let Some(ref mut builder) = omml_builder {
                    builder.push_start(&String::from_utf8_lossy(&ln));
                    continue;
                }

                if in_sect_pr {
                    if ln.as_slice() == b"pgBorders" {
                        in_pg_borders = true;
                    } else {
                        apply_sect_pr_tag(
                            ln.as_slice(),
                            e,
                            &mut cur_sect_setup,
                            in_pg_borders,
                            theme,
                        );
                    }
                    continue;
                }

                if is_main_body && scope_stack.is_empty() && !scope.in_para && ln.as_slice() == b"background" {
                    doc_bg_hex = attr_value(e, b"color")
                        .and_then(|c| sanitize_hex_color(&c))
                        .or_else(|| {
                            attr_value(e, b"themeColor").and_then(|tc| {
                                let tint = attr_value(e, b"themeTint");
                                let shade = attr_value(e, b"themeShade");
                                resolve_docx_theme_color(
                                    theme,
                                    &tc,
                                    tint.as_deref(),
                                    shade.as_deref(),
                                )
                            })
                        });
                    continue;
                }

                if is_main_body && scope_stack.is_empty() && ln.as_slice() == b"sectPr" {
                    in_sect_pr = true;
                    in_pg_borders = false;
                    cur_sect_setup = DocxPageSetup::default();
                    continue;
                }

                if ln.as_slice() == b"oMathPara" {
                    flush_run_text(&mut scope, styles, &mut word_count);
                    omml_builder = Some(OmmlBuilder::new("oMathPara", true));
                    continue;
                }
                if ln.as_slice() == b"oMath" {
                    flush_run_text(&mut scope, styles, &mut word_count);
                    omml_builder = Some(OmmlBuilder::new("oMath", false));
                    continue;
                }

                if ln.as_slice() == b"txbxContent" {
                    flush_run_text(&mut scope, styles, &mut word_count);
                    let parent = std::mem::replace(&mut scope, RenderScope::new());
                    scope_stack.push(parent);
                    continue;
                }

                match ln.as_slice() {
                    b"tbl" => {
                        scope.table_stack.push(DocxTableState::new());
                    }
                    b"tblPr"
                        if !scope.table_stack.is_empty()
                            && !scope
                                .table_stack
                                .last()
                                .map(|t| t.in_cell)
                                .unwrap_or(false) =>
                    {
                        if let Some(tbl) = scope.table_stack.last_mut() {
                            tbl.in_tbl_pr = true;
                        }
                    }
                    b"tblBorders"
                        if scope
                            .table_stack
                            .last()
                            .map(|t| t.in_tbl_pr)
                            .unwrap_or(false) =>
                    {
                        if let Some(tbl) = scope.table_stack.last_mut() {
                            tbl.in_tbl_borders = true;
                            tbl.saw_tbl_borders = true;
                        }
                    }
                    b"tblCellMar"
                        if scope
                            .table_stack
                            .last()
                            .map(|t| t.in_tbl_pr)
                            .unwrap_or(false) =>
                    {
                        if let Some(tbl) = scope.table_stack.last_mut() {
                            tbl.in_tbl_cell_mar = true;
                        }
                    }
                    b"tr" if !scope.table_stack.is_empty() => {
                        if let Some(tbl) = scope.table_stack.last_mut() {
                            tbl.cur_row_cells.clear();
                            tbl.cur_row_is_header = false;
                            tbl.cur_row_height_pt = None;
                        }
                    }
                    b"trPr" if !scope.table_stack.is_empty() => scope.in_tr_pr = true,
                    b"tblHeader" if scope.in_tr_pr => {
                        if let Some(tbl) = scope.table_stack.last_mut() {
                            tbl.cur_row_is_header = true;
                        }
                    }
                    b"trHeight" if scope.in_tr_pr => {
                        if let Some(tbl) = scope.table_stack.last_mut() {
                            if let Some(h) =
                                attr_value(e, b"val").and_then(|s| s.parse::<f32>().ok())
                            {
                                tbl.cur_row_height_pt = Some((h / 20.0).max(6.0));
                            }
                        }
                    }
                    b"tc" if !scope.table_stack.is_empty() => {
                        if let Some(tbl) = scope.table_stack.last_mut() {
                            tbl.in_cell = true;
                            tbl.in_tc_borders = false;
                            tbl.in_tc_mar = false;
                            tbl.cell_buf.clear();
                            tbl.cur_cell = TableCellData::new();
                        }
                    }
                    b"tcPr"
                        if scope
                            .table_stack
                            .last()
                            .map(|t| t.in_cell)
                            .unwrap_or(false) =>
                    {
                        scope.in_tc_pr = true;
                    }
                    b"tcBorders" if scope.in_tc_pr => {
                        if let Some(tbl) = scope.table_stack.last_mut() {
                            tbl.in_tc_borders = true;
                        }
                    }
                    b"tcMar" if scope.in_tc_pr => {
                        if let Some(tbl) = scope.table_stack.last_mut() {
                            tbl.in_tc_mar = true;
                        }
                    }
                    b"p" if !scope.in_para => {
                        scope.in_para = true;
                        scope.para_props = DocxParaProps::default();
                        scope.para_html.clear();
                        scope.para_tab_segments.clear();
                        scope.para_plain.clear();
                        scope.para_has_content = false;
                        scope.para_has_page_break = false;
                        scope.pending_para_sect_pr = None;
                    }
                    b"pPr" if scope.in_para && !scope.in_run => scope.in_ppr = true,
                    b"r" if scope.in_para => {
                        scope.in_run = true;
                        scope.run_props = DocxRunProps::default();
                        scope.run_text.clear();
                    }
                    b"rPr" if scope.in_run => scope.in_rpr = true,
                    b"drawing" if scope.in_para => {
                        scope.in_anchor = false;
                        scope.in_pos_h = false;
                        scope.in_align = false;
                        scope.anchor_align = None;
                        scope.anchor_wrap_text = None;
                        scope.anchor_has_wrap = false;
                        scope.anchor_behind_doc = false;
                        scope.anchor_wrap_none = false;
                        scope.pending_img_extent_pt = None;
                    }
                    b"anchor" if scope.in_para => {
                        scope.in_anchor = true;
                        scope.anchor_behind_doc = attr_value(e, b"behindDoc").as_deref() == Some("1");
                    }
                    b"positionH" if scope.in_anchor => scope.in_pos_h = true,
                    b"align" if scope.in_pos_h => {
                        scope.in_align = true;
                        scope.anchor_align = Some(String::new());
                    }
                    b"wrapSquare" | b"wrapTight" if scope.in_anchor => {
                        scope.anchor_has_wrap = true;
                        if let Some(wt) = attr_value(e, b"wrapText") {
                            scope.anchor_wrap_text = Some(wt);
                        }
                    }
                    b"wrapNone" if scope.in_anchor => {
                        scope.anchor_wrap_none = true;
                    }
                    b"shape" if scope.in_para => {
                        let (ext, w_only, pos_css) = attr_value(e, b"style")
                            .map(|s| parse_vml_shape_style(&s))
                            .unwrap_or((None, None, String::from("vertical-align:middle;")));
                        scope.vml_extent_pt = ext;
                        scope.vml_width_only_pt = w_only;
                        scope.vml_pos_css = pos_css;
                    }
                    b"imagedata" if scope.in_para => {
                        if let Some(rid) = attr_value(e, b"id").or_else(|| attr_value(e, b"relid")) {
                            let ext = scope.vml_extent_pt;
                            let w_only = scope.vml_width_only_pt;
                            let pos_css = scope.vml_pos_css.clone();
                            emit_image_tag(
                                &mut scope,
                                &rid,
                                ext,
                                w_only,
                                &pos_css,
                                rels,
                                archive,
                                cache_path,
                            );
                        }
                    }
                    b"line" => {
                        emit_vml_line(&mut scope, e);
                    }
                    b"fldSimple" if scope.in_para => {
                        flush_run_text(&mut scope, styles, &mut word_count);
                        let cls = attr_value(e, b"instr").and_then(|i| field_class_for_instr(&i));
                        if let Some(c) = cls {
                            emit_special_field(&mut scope, styles, c);
                            scope.simple_field_stack.push(true);
                        } else {
                            scope.simple_field_stack.push(false);
                        }
                    }
                    b"fldChar" if scope.in_run => {
                        match attr_value(e, b"fldCharType").as_deref() {
                            Some("begin") => {
                                flush_run_text(&mut scope, styles, &mut word_count);
                                scope.complex_field_stack.push(ComplexFieldState {
                                    phase: ComplexFieldPhase::InInstr,
                                    instr: String::new(),
                                    emitted_special: false,
                                });
                            }
                            Some("separate") => {
                                if let Some(top) = scope.complex_field_stack.last_mut() {
                                    let cls = field_class_for_instr(&top.instr);
                                    top.phase = ComplexFieldPhase::InResult;
                                    if let Some(c) = cls {
                                        top.emitted_special = true;
                                        emit_special_field(&mut scope, styles, c);
                                    }
                                }
                            }
                            Some("end") => {
                                if let Some(top) = scope.complex_field_stack.pop() {
                                    if top.phase == ComplexFieldPhase::InInstr {
                                        if let Some(c) = field_class_for_instr(&top.instr) {
                                            emit_special_field(&mut scope, styles, c);
                                        }
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                    b"instrText" if scope.in_run => scope.in_instr_text = true,
                    b"hyperlink" if scope.in_para => {
                        if let Some(rid) = attr_value(e, b"id") {
                            if let Some((target, DocxRelKind::Hyperlink)) = rels.get(&rid) {
                                scope.cur_link = Some(target.clone());
                            }
                        }
                    }
                    b"footnoteReference" if scope.in_run => {
                        flush_run_text(&mut scope, styles, &mut word_count);
                        if let Some(id) = attr_value(e, b"id") {
                            if let Some(note_html) = footnotes.get(&id) {
                                let n = next_note_num;
                                next_note_num += 1;
                                used_notes.push((n, note_html.clone()));
                                scope.para_html.push_str(&format!("<sup class=\"docx-fn-ref\">{n}</sup>"));
                                scope.para_has_content = true;
                            }
                        }
                    }
                    b"endnoteReference" if scope.in_run => {
                        flush_run_text(&mut scope, styles, &mut word_count);
                        if let Some(id) = attr_value(e, b"id") {
                            if let Some(note_html) = endnotes.get(&id) {
                                let n = next_note_num;
                                next_note_num += 1;
                                used_notes.push((n, note_html.clone()));
                                scope.para_html.push_str(&format!("<sup class=\"docx-fn-ref\">{n}</sup>"));
                                scope.para_has_content = true;
                            }
                        }
                    }
                    b"t" if scope.in_run => scope.in_text = true,
                    _ if scope.in_ppr => {
                        apply_ppr_tag(ln.as_slice(), e, &mut scope.para_props, theme)
                    }
                    _ if scope.in_rpr => {
                        apply_rpr_tag(ln.as_slice(), e, &mut scope.run_props, theme)
                    }
                    _ if scope.in_tc_pr => {
                        if let Some(tbl) = scope.table_stack.last_mut() {
                            apply_tc_pr_tag(ln.as_slice(), e, tbl, theme);
                        }
                    }
                    _ if scope
                        .table_stack
                        .last()
                        .map(|t| t.in_tbl_pr)
                        .unwrap_or(false) =>
                    {
                        if let Some(tbl) = scope.table_stack.last_mut() {
                            apply_tbl_pr_tag(ln.as_slice(), e, tbl, theme);
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(ref e)) => {
                if fallback_depth > 0 || del_depth > 0 || skip_note {
                    continue;
                }
                let ln = local_name(e.name().as_ref()).to_vec();
                if let Some(ref mut builder) = omml_builder {
                    builder.push_empty(&String::from_utf8_lossy(&ln));
                    continue;
                }
                if in_sect_pr {
                    apply_sect_pr_tag(
                        ln.as_slice(),
                        e,
                        &mut cur_sect_setup,
                        in_pg_borders,
                        theme,
                    );
                    continue;
                }
                if is_main_body && scope_stack.is_empty() && !scope.in_para && ln.as_slice() == b"background" {
                    doc_bg_hex = attr_value(e, b"color")
                        .and_then(|c| sanitize_hex_color(&c))
                        .or_else(|| {
                            attr_value(e, b"themeColor").and_then(|tc| {
                                let tint = attr_value(e, b"themeTint");
                                let shade = attr_value(e, b"themeShade");
                                resolve_docx_theme_color(
                                    theme,
                                    &tc,
                                    tint.as_deref(),
                                    shade.as_deref(),
                                )
                            })
                        });
                    continue;
                }

                if let Some(tbl) = scope.table_stack.last_mut() {
                    if tbl.in_tbl_pr {
                        apply_tbl_pr_tag(ln.as_slice(), e, tbl, theme);
                        continue;
                    }
                    if ln.as_slice() == b"gridCol" && !tbl.in_cell {
                        if let Some(w) = attr_value(e, b"w").and_then(|s| s.parse::<f32>().ok()) {
                            tbl.grid_cols_pt.push((w / 20.0).max(12.0));
                        }
                        continue;
                    }
                }

                match ln.as_slice() {
                    b"tblHeader" if scope.in_tr_pr => {
                        if let Some(tbl) = scope.table_stack.last_mut() {
                            tbl.cur_row_is_header = true;
                        }
                    }
                    b"trHeight" if scope.in_tr_pr => {
                        if let Some(tbl) = scope.table_stack.last_mut() {
                            if let Some(h) =
                                attr_value(e, b"val").and_then(|s| s.parse::<f32>().ok())
                            {
                                tbl.cur_row_height_pt = Some((h / 20.0).max(6.0));
                            }
                        }
                    }
                    _ if scope.in_tc_pr => {
                        if let Some(tbl) = scope.table_stack.last_mut() {
                            apply_tc_pr_tag(ln.as_slice(), e, tbl, theme);
                        }
                    }
                    _ if scope.in_ppr => {
                        apply_ppr_tag(ln.as_slice(), e, &mut scope.para_props, theme)
                    }
                    _ if scope.in_rpr => {
                        apply_rpr_tag(ln.as_slice(), e, &mut scope.run_props, theme)
                    }
                    b"fldSimple" if scope.in_para => {
                        flush_run_text(&mut scope, styles, &mut word_count);
                        if let Some(c) =
                            attr_value(e, b"instr").and_then(|i| field_class_for_instr(&i))
                        {
                            emit_special_field(&mut scope, styles, c);
                        }
                    }
                    b"fldChar" if scope.in_run => {
                        match attr_value(e, b"fldCharType").as_deref() {
                            Some("begin") => {
                                flush_run_text(&mut scope, styles, &mut word_count);
                                scope.complex_field_stack.push(ComplexFieldState {
                                    phase: ComplexFieldPhase::InInstr,
                                    instr: String::new(),
                                    emitted_special: false,
                                });
                            }
                            Some("separate") => {
                                if let Some(top) = scope.complex_field_stack.last_mut() {
                                    let cls = field_class_for_instr(&top.instr);
                                    top.phase = ComplexFieldPhase::InResult;
                                    if let Some(c) = cls {
                                        top.emitted_special = true;
                                        emit_special_field(&mut scope, styles, c);
                                    }
                                }
                            }
                            Some("end") => {
                                if let Some(top) = scope.complex_field_stack.pop() {
                                    if top.phase == ComplexFieldPhase::InInstr {
                                        if let Some(c) = field_class_for_instr(&top.instr) {
                                            emit_special_field(&mut scope, styles, c);
                                        }
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                    b"footnoteReference" if scope.in_run => {
                        flush_run_text(&mut scope, styles, &mut word_count);
                        if let Some(id) = attr_value(e, b"id") {
                            if let Some(note_html) = footnotes.get(&id) {
                                let n = next_note_num;
                                next_note_num += 1;
                                used_notes.push((n, note_html.clone()));
                                scope.para_html.push_str(&format!("<sup class=\"docx-fn-ref\">{n}</sup>"));
                                scope.para_has_content = true;
                            }
                        }
                    }
                    b"endnoteReference" if scope.in_run => {
                        flush_run_text(&mut scope, styles, &mut word_count);
                        if let Some(id) = attr_value(e, b"id") {
                            if let Some(note_html) = endnotes.get(&id) {
                                let n = next_note_num;
                                next_note_num += 1;
                                used_notes.push((n, note_html.clone()));
                                scope.para_html.push_str(&format!("<sup class=\"docx-fn-ref\">{n}</sup>"));
                                scope.para_has_content = true;
                            }
                        }
                    }
                    b"tab" if scope.in_run => {
                        flush_run_text(&mut scope, styles, &mut word_count);
                        let seg = std::mem::take(&mut scope.para_html);
                        scope.para_tab_segments.push(seg);
                        scope.para_has_content = true;
                    }
                    b"br" if scope.in_run => {
                        flush_run_text(&mut scope, styles, &mut word_count);
                        if attr_value(e, b"type").as_deref() == Some("page") {
                            if scope.table_stack.is_empty() {
                                scope.para_html.push_str("<span class=\"inline-page-break\"></span>");
                                scope.para_has_page_break = true;
                            }
                        } else {
                            scope.para_html.push_str("<br/>");
                            scope.para_has_content = true;
                        }
                    }
                    b"lastRenderedPageBreak" if scope.in_run && scope.table_stack.is_empty() => {
                        flush_run_text(&mut scope, styles, &mut word_count);
                        scope.para_html.push_str("<span class=\"inline-page-break\"></span>");
                        scope.para_has_page_break = true;
                    }
                    b"wrapSquare" | b"wrapTight" if scope.in_anchor => {
                        scope.anchor_has_wrap = true;
                        if let Some(wt) = attr_value(e, b"wrapText") {
                            scope.anchor_wrap_text = Some(wt);
                        }
                    }
                    b"wrapNone" if scope.in_anchor => {
                        scope.anchor_wrap_none = true;
                    }
                    b"extent" if scope.in_run => {
                        if let (Some(cx), Some(cy)) = (
                            attr_value(e, b"cx").and_then(|s| s.parse::<f32>().ok()),
                            attr_value(e, b"cy").and_then(|s| s.parse::<f32>().ok()),
                        ) {
                            scope.pending_img_extent_pt =
                                Some(((cx / 12700.0).max(8.0), (cy / 12700.0).max(8.0)));
                        }
                    }
                    b"imagedata" if scope.in_para => {
                        if let Some(rid) = attr_value(e, b"id").or_else(|| attr_value(e, b"relid")) {
                            let ext = scope.vml_extent_pt;
                            let w_only = scope.vml_width_only_pt;
                            let pos_css = scope.vml_pos_css.clone();
                            emit_image_tag(
                                &mut scope,
                                &rid,
                                ext,
                                w_only,
                                &pos_css,
                                rels,
                                archive,
                                cache_path,
                            );
                        }
                    }
                    b"line" => {
                        emit_vml_line(&mut scope, e);
                    }
                    b"blip" if scope.in_para => {
                        if let Some(rid) = attr_value(e, b"embed") {
                            let float_css = if scope.in_anchor {
                                if scope.anchor_behind_doc {
                                    "position:absolute;left:0;top:0;z-index:0;pointer-events:none;"
                                } else {
                                    match scope
                                        .anchor_align
                                        .as_deref()
                                        .map(|s| s.trim().to_ascii_lowercase())
                                        .as_deref()
                                    {
                                        Some("right") => "float:right;margin:0 0 6pt 10pt;",
                                        Some("left") => "float:left;margin:0 10pt 6pt 0;",
                                        Some("center") => "display:block;margin:6pt auto;",
                                        _ if scope.anchor_has_wrap => {
                                            match scope.anchor_wrap_text.as_deref() {
                                                Some("left") => "float:right;margin:0 0 6pt 10pt;",
                                                _ => "float:left;margin:0 10pt 6pt 0;",
                                            }
                                        }
                                        _ if scope.anchor_wrap_none => {
                                            "position:absolute;left:0;top:0;z-index:0;pointer-events:none;"
                                        }
                                        _ => "vertical-align:middle;",
                                    }
                                }
                            } else {
                                "vertical-align:middle;"
                            };
                            let ext = scope.pending_img_extent_pt;
                            emit_image_tag(
                                &mut scope,
                                &rid,
                                ext,
                                None,
                                float_css,
                                rels,
                                archive,
                                cache_path,
                            );
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(e)) => {
                if fallback_depth > 0 || del_depth > 0 || skip_note {
                    continue;
                }
                if let Ok(t) = e.unescape() {
                    if let Some(ref mut builder) = omml_builder {
                        builder.push_text(&t);
                    } else if scope.in_align {
                        if let Some(ref mut a) = scope.anchor_align {
                            a.push_str(&t);
                        }
                    } else if scope.in_instr_text {
                        if let Some(top) = scope.complex_field_stack.last_mut() {
                            if top.phase == ComplexFieldPhase::InInstr {
                                top.instr.push_str(&t);
                            }
                        }
                    } else if scope.in_text && scope.in_run && !scope.should_skip_field_t() {
                        scope.run_text.push_str(&t);
                    }
                }
            }
            Ok(Event::End(ref e)) => {
                let ln = local_name(e.name().as_ref()).to_vec();
                if ln.as_slice() == b"Fallback" {
                    fallback_depth = fallback_depth.saturating_sub(1);
                    continue;
                }
                if fallback_depth > 0 {
                    continue;
                }
                if ln.as_slice() == b"del" {
                    del_depth = del_depth.saturating_sub(1);
                    continue;
                }
                if del_depth > 0 {
                    continue;
                }

                if let Some((tag, ref mut map)) = note_capture {
                    if ln.as_slice() == tag {
                        if !skip_note {
                            if let Some(nid) = cur_note_id.take() {
                                let body = std::mem::take(&mut scope.html);
                                if !body.trim().is_empty() {
                                    map.insert(nid, body);
                                }
                            }
                        }
                        skip_note = false;
                        continue;
                    }
                    if skip_note {
                        continue;
                    }
                }

                if let Some(ref mut builder) = omml_builder {
                    if let Some(root) = builder.pop_end() {
                        let is_para = builder.is_para;
                        omml_builder = None;
                        let mut math_plain = String::new();
                        let math_html = render_omml_html(&root, is_para, &mut math_plain);
                        if !math_html.is_empty() {
                            word_count += math_plain.split_whitespace().count() as u64;
                            if scope.in_para {
                                scope.para_plain.push_str(&math_plain);
                                scope.para_html.push_str(&math_html);
                                scope.para_has_content = true;
                            } else {
                                push_target(&math_html, &mut scope.table_stack, &mut scope.html);
                            }
                        }
                    }
                    continue;
                }

                if ln.as_slice() == b"pgBorders" && in_sect_pr {
                    in_pg_borders = false;
                    continue;
                }

                if ln.as_slice() == b"sectPr" && in_sect_pr {
                    in_sect_pr = false;
                    in_pg_borders = false;
                    let setup = std::mem::take(&mut cur_sect_setup);
                    if scope.in_para {
                        scope.pending_para_sect_pr = Some(setup);
                    } else if !scope.html.is_empty() || sections.is_empty() {
                        sections.push(RenderedDocxSection {
                            page_setup: setup,
                            body_html: std::mem::take(&mut scope.html),
                        });
                    }
                    continue;
                }
                if in_sect_pr {
                    continue;
                }

                if ln.as_slice() == b"txbxContent" {
                    let box_html = std::mem::take(&mut scope.html);
                    if let Some(parent) = scope_stack.pop() {
                        scope = parent;
                        if !box_html.trim().is_empty() {
                            let wrapped = format!("<div class=\"docx-textbox\">{box_html}</div>");
                            if scope.in_para {
                                scope.para_html.push_str(&wrapped);
                                scope.para_has_content = true;
                            } else {
                                push_target(&wrapped, &mut scope.table_stack, &mut scope.html);
                            }
                        }
                    }
                    continue;
                }

                match ln.as_slice() {
                    b"tblBorders"
                        if scope
                            .table_stack
                            .last()
                            .map(|t| t.in_tbl_borders)
                            .unwrap_or(false) =>
                    {
                        if let Some(tbl) = scope.table_stack.last_mut() {
                            tbl.in_tbl_borders = false;
                        }
                    }
                    b"tblCellMar"
                        if scope
                            .table_stack
                            .last()
                            .map(|t| t.in_tbl_cell_mar)
                            .unwrap_or(false) =>
                    {
                        if let Some(tbl) = scope.table_stack.last_mut() {
                            tbl.in_tbl_cell_mar = false;
                        }
                    }
                    b"tblPr"
                        if scope
                            .table_stack
                            .last()
                            .map(|t| t.in_tbl_pr)
                            .unwrap_or(false) =>
                    {
                        if let Some(tbl) = scope.table_stack.last_mut() {
                            tbl.in_tbl_pr = false;
                        }
                    }
                    b"trPr" => scope.in_tr_pr = false,
                    b"tcBorders" if scope.in_tc_pr => {
                        if let Some(tbl) = scope.table_stack.last_mut() {
                            tbl.in_tc_borders = false;
                        }
                    }
                    b"tcMar" if scope.in_tc_pr => {
                        if let Some(tbl) = scope.table_stack.last_mut() {
                            tbl.in_tc_mar = false;
                        }
                    }
                    b"tcPr" => scope.in_tc_pr = false,
                    b"instrText" => scope.in_instr_text = false,
                    b"t" => {
                        if scope.in_text && scope.in_run {
                            flush_run_text(&mut scope, styles, &mut word_count);
                        }
                        scope.in_text = false;
                    }
                    b"fldSimple" => {
                        flush_run_text(&mut scope, styles, &mut word_count);
                        scope.simple_field_stack.pop();
                    }
                    b"align" => scope.in_align = false,
                    b"positionH" => scope.in_pos_h = false,
                    b"anchor" => scope.in_anchor = false,
                    b"shape" => {
                        scope.vml_extent_pt = None;
                        scope.vml_width_only_pt = None;
                        scope.vml_pos_css = String::from("vertical-align:middle;");
                    }
                    b"rPr" => scope.in_rpr = false,
                    b"pPr" => scope.in_ppr = false,
                    b"r" => {
                        flush_run_text(&mut scope, styles, &mut word_count);
                        scope.in_run = false;
                    }
                    b"hyperlink" => scope.cur_link = None,
                    b"p" if scope.in_para => {
                        scope.in_para = false;
                        let (mut resolved_p, resolved_r, heading_lvl) =
                            styles.resolve(scope.para_props.style_id.as_deref());
                        resolved_p.merge_from(&scope.para_props);

                        if resolved_p.page_break_before && scope.table_stack.is_empty() {
                            push_target(
                                "<div class=\"page-break\"></div>",
                                &mut scope.table_stack,
                                &mut scope.html,
                            );
                        }

                        if scope.para_has_page_break && !scope.para_has_content {
                            push_target(
                                "<div class=\"page-break\"></div>",
                                &mut scope.table_stack,
                                &mut scope.html,
                            );
                        } else {
                            let mut p_style = String::new();
                            if let Some(ref jc) = resolved_p.jc {
                                p_style.push_str(&format!("text-align:{jc};"));
                            }

                            // Look up numbering level indentation so we do not double-count
                            let mut num_lvl_left: Option<f32> = None;
                            let mut num_lvl_first: Option<f32> = None;
                            let mut num_def_found = None;
                            if resolved_p.is_list {
                                if let Some(ref nid) = resolved_p.num_id {
                                    if let Some(abs_id) = numbering.num_to_abstract.get(nid) {
                                        if let Some(def) =
                                            numbering.levels.get(&(abs_id.clone(), resolved_p.list_depth))
                                        {
                                            num_lvl_left = def.indent_left_pt;
                                            num_lvl_first = def.indent_first_pt;
                                            num_def_found = Some(def);
                                        }
                                    }
                                }
                            }

                            let base_indent = if resolved_p.is_list {
                                ((resolved_p.list_depth as f32) + 1.0) * 18.0
                            } else {
                                0.0
                            };
                            let left_pt = resolved_p
                                .indent_left_pt
                                .or(num_lvl_left)
                                .unwrap_or(base_indent);
                            if left_pt > 0.0 {
                                p_style.push_str(&format!("margin-left:{left_pt:.1}pt;"));
                            }
                            if let Some(right_pt) = resolved_p.indent_right_pt {
                                p_style.push_str(&format!("margin-right:{right_pt:.1}pt;"));
                            }
                            let first_pt = if resolved_p.is_list {
                                resolved_p
                                    .indent_first_pt
                                    .or(num_lvl_first)
                                    .unwrap_or(-14.0)
                            } else {
                                resolved_p.indent_first_pt.unwrap_or(0.0)
                            };
                            if first_pt.abs() > 0.1 {
                                p_style.push_str(&format!("text-indent:{first_pt:.1}pt;"));
                            }
                            let sb = resolved_p.space_before_pt.unwrap_or(0.0);
                            let sa = resolved_p.space_after_pt.unwrap_or(
                                if !scope.table_stack.is_empty() { 2.0 } else { 6.0 },
                            );
                            p_style.push_str(&format!(
                                "margin-top:{sb:.1}pt;margin-bottom:{sa:.1}pt;"
                            ));
                            if let Some(ref lh) = resolved_p.line_height_css {
                                p_style.push_str(&format!("line-height:{lh};"));
                            }
                            if resolved_p.keep_lines {
                                p_style.push_str("break-inside:avoid;");
                            }
                            if let Some(ref bg) = resolved_p.bg_hex {
                                p_style
                                    .push_str(&format!("background-color:{bg};padding:3pt 5pt;"));
                            }
                            if let Some(ref bt) = resolved_p.border_top_css {
                                p_style.push_str(&format!("border-top:{bt};padding-top:3pt;"));
                            }
                            if let Some(ref bb) = resolved_p.border_bottom_css {
                                p_style
                                    .push_str(&format!("border-bottom:{bb};padding-bottom:3pt;"));
                            }
                            if let Some(ref bl) = resolved_p.border_left_css {
                                p_style.push_str(&format!("border-left:{bl};padding-left:5pt;"));
                            }
                            if let Some(ref br) = resolved_p.border_right_css {
                                p_style
                                    .push_str(&format!("border-right:{br};padding-right:5pt;"));
                            }
                            if let Some(ref ff) = resolved_r.font_family {
                                p_style.push_str(&format!(
                                    "font-family:{};",
                                    word_font_fallback_css(ff)
                                ));
                            }
                            if let Some(sz) = resolved_r.font_size_pt {
                                p_style.push_str(&format!("font-size:{sz:.1}pt;"));
                            }
                            if let Some(ref c) = resolved_r.color_hex {
                                p_style.push_str(&format!("color:{c};"));
                            }

                            let mut body_inner = if !scope.para_tab_segments.is_empty() {
                                scope
                                    .para_tab_segments
                                    .push(std::mem::take(&mut scope.para_html));
                                if resolved_p.has_right_tab && scope.para_tab_segments.len() >= 2 {
                                    let right_html =
                                        scope.para_tab_segments.pop().unwrap_or_default();
                                    let left_html = scope.para_tab_segments.join(
                                        "<span style=\"display:inline-block;width:24pt;\"></span>",
                                    );
                                    if resolved_p.right_tab_leader_dot {
                                        format!(
                                            "<span style=\"display:flex;justify-content:space-between;align-items:baseline;width:100%;gap:4pt;\"><span>{left_html}</span><span style=\"flex:1;border-bottom:1pt dotted currentColor;margin:0 2pt;\"></span><span>{right_html}</span></span>"
                                        )
                                    } else {
                                        format!(
                                            "<span style=\"display:flex;justify-content:space-between;align-items:baseline;width:100%;\"><span>{left_html}</span><span>{right_html}</span></span>"
                                        )
                                    }
                                } else {
                                    scope.para_tab_segments.join(
                                        "<span style=\"display:inline-block;width:24pt;\"></span>",
                                    )
                                }
                            } else {
                                std::mem::take(&mut scope.para_html)
                            };

                            if !scope.para_has_content && !scope.para_has_page_break {
                                body_inner = "&nbsp;".to_string();
                            }

                            let bullet_prefix = if resolved_p.is_list {
                                let marker = if let Some(ref nid) = resolved_p.num_id {
                                    let depth = resolved_p.list_depth;
                                    list_counters
                                        .retain(|(k_id, k_d), _| k_id != nid || *k_d <= depth);
                                    let cnt =
                                        list_counters.entry((nid.clone(), depth)).or_insert(0);
                                    *cnt += 1;
                                    let c_val = *cnt;
                                    if let Some(def) = num_def_found {
                                        format_list_marker(&def.num_fmt, &def.lvl_text, c_val)
                                    } else {
                                        "•".to_string()
                                    }
                                } else {
                                    "•".to_string()
                                };
                                format!(
                                    "<span style=\"display:inline-block;min-width:14pt;text-indent:0;\">{} </span>",
                                    escape_html(&marker)
                                )
                            } else {
                                String::new()
                            };

                            let keep_next_attr =
                                if resolved_p.keep_next || heading_lvl.is_some() {
                                    " data-keep-next=\"1\""
                                } else {
                                    ""
                                };

                            let out_chunk = if let (true, true, Some(lvl)) = (
                                is_main_body,
                                scope_stack.is_empty(),
                                heading_lvl,
                            ) {
                                let title = scope.para_plain.trim().to_string();
                                let idx = outline.len() as u32;
                                if !title.is_empty() {
                                    outline.push(OutlineItem {
                                        title,
                                        level: lvl,
                                        target_index: idx,
                                    });
                                }
                                format!(
                                    "<h{lvl} id=\"h-{idx}\"{keep_next_attr} style=\"{p_style}\">{bullet_prefix}{body_inner}</h{lvl}>"
                                )
                            } else {
                                format!(
                                    "<p{keep_next_attr} style=\"{p_style}\">{bullet_prefix}{body_inner}</p>"
                                )
                            };
                            push_target(&out_chunk, &mut scope.table_stack, &mut scope.html);
                        }

                        if is_main_body && scope_stack.is_empty() {
                            if let Some(setup) = scope.pending_para_sect_pr.take() {
                                sections.push(RenderedDocxSection {
                                    page_setup: setup,
                                    body_html: std::mem::take(&mut scope.html),
                                });
                            }
                        }
                    }
                    b"tc" if !scope.table_stack.is_empty() => {
                        if let Some(tbl) = scope.table_stack.last_mut() {
                            if tbl.in_cell {
                                tbl.in_cell = false;
                                let mut cell = std::mem::replace(
                                    &mut tbl.cur_cell,
                                    TableCellData::new(),
                                );
                                cell.html = std::mem::take(&mut tbl.cell_buf);
                                tbl.cur_row_cells.push(cell);
                            }
                        }
                    }
                    b"tr" if !scope.table_stack.is_empty() => {
                        if let Some(tbl) = scope.table_stack.last_mut() {
                            let cells = std::mem::take(&mut tbl.cur_row_cells);
                            if !cells.is_empty() {
                                tbl.rows.push(TableRowData {
                                    cells,
                                    is_header: tbl.cur_row_is_header,
                                    height_pt: tbl.cur_row_height_pt,
                                });
                            }
                        }
                    }
                    b"tbl" if !scope.table_stack.is_empty() => {
                        if let Some(tbl) = scope.table_stack.pop() {
                            let table_html = render_table_html(tbl, styles);
                            if !table_html.is_empty() {
                                push_target(&table_html, &mut scope.table_stack, &mut scope.html);
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => {
                return Err(OpisError::ParseError {
                    detail: format!("DOCX XML parse error: {e}"),
                })
            }
            _ => {}
        }
    }

    if !scope.html.is_empty() || sections.is_empty() {
        sections.push(RenderedDocxSection {
            page_setup: DocxPageSetup::default(),
            body_html: std::mem::take(&mut scope.html),
        });
    }

    if is_main_body && !used_notes.is_empty() {
        let mut fn_html = String::from("<div class=\"docx-footnotes\">");
        for (n, note_body) in used_notes {
            fn_html.push_str(&format!(
                "<div class=\"docx-fn-item\"><span class=\"docx-fn-num\">{n}.</span> {note_body}</div>"
            ));
        }
        fn_html.push_str("</div>");
        if let Some(last_sec) = sections.last_mut() {
            last_sec.body_html.push_str(&fn_html);
        }
    }

    Ok((sections, outline, word_count, doc_bg_hex))
}
