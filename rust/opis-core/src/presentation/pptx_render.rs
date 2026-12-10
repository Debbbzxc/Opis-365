use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use zip::ZipArchive;

use crate::model::{DocBlock, TableRow, TextRun};

use super::common::{
    emu_to_pt_f64, escape_html, extract_zip_media, find_descendant, font_fallback_css, XmlNode,
};
use super::pptx_layout::{fallback_placeholder_style, map_pptx_align, PlaceholderTable, RelEntry};
use super::shapes::{
    build_transform_css, build_tx_box_layout_css, is_svg_preset_shape, parse_pptx_stroke,
    parse_xfrm, render_svg_line, render_svg_preset_shape, resolve_fill_css, transform_box_in_group,
    Box2D,
};
use super::theme::{parse_color_from_container, resolve_pptx_typeface, ThemeInfo};

pub(super) struct PptxRenderCtx<'a> {
    pub(super) archive: &'a mut ZipArchive<BufReader<File>>,
    pub(super) cache_path: &'a Path,
    pub(super) theme: &'a ThemeInfo,
    pub(super) color_map: Option<&'a HashMap<String, String>>,
    pub(super) placeholders: &'a PlaceholderTable,
    pub(super) slide_w: f64,
    pub(super) slide_h: f64,
    pub(super) collect_blocks: bool,
    pub(super) slide_title: &'a mut Option<String>,
    pub(super) blocks: &'a mut Vec<DocBlock>,
}

pub(super) fn render_pptx_sp_tree(
    sp_tree: &XmlNode,
    rels: &HashMap<String, RelEntry>,
    ctx: &mut PptxRenderCtx<'_>,
    skip_placeholders: bool,
    grp_transform: Option<(f64, f64, f64, f64, f64, f64)>, // (px, py, sx, sy, cx, cy)
    html_out: &mut String,
) {
    let apply_grp = |b: Box2D| -> Box2D {
        if let Some((px, py, sx, sy, cx, cy)) = grp_transform {
            transform_box_in_group(b, px, py, sx, sy, cx, cy)
        } else {
            b
        }
    };

    for child in &sp_tree.children {
        match child.name.as_str() {
            "sp" => {
                let ph = child
                    .child("nvSpPr")
                    .and_then(|n| n.child("nvPr"))
                    .and_then(|n| n.child("ph"));
                if skip_placeholders && ph.is_some() {
                    continue;
                }
                let ph_type = ph.and_then(|p| p.attr("type"));
                let ph_idx = ph.and_then(|p| p.attr("idx"));
                let inherited = ctx.placeholders.lookup(ph_type, ph_idx);
                let fb = fallback_placeholder_style(ph_type, ctx.slide_w, ctx.slide_h);

                let sp_pr = child.child("spPr");
                let raw_box = sp_pr
                    .and_then(|s| s.child("xfrm"))
                    .and_then(parse_xfrm)
                    .or_else(|| inherited.and_then(|s| s.bounds))
                    .or(fb.bounds)
                    .unwrap_or_default();
                let rect = apply_grp(raw_box);
                if rect.w <= 0.5 && rect.h <= 0.5 {
                    continue;
                }

                // Style overrides from <p:style> (fillRef / lnRef / fontRef)
                let style_node = child.child("style");
                let fill_ref_color = style_node
                    .and_then(|s| s.child("fillRef"))
                    .filter(|fr| fr.attr("idx") != Some("0"))
                    .and_then(|fr| parse_color_from_container(fr, ctx.theme, ctx.color_map, None));
                let ln_ref_color = style_node
                    .and_then(|s| s.child("lnRef"))
                    .filter(|lr| lr.attr("idx") != Some("0"))
                    .and_then(|lr| parse_color_from_container(lr, ctx.theme, ctx.color_map, None));
                let font_ref_color = style_node
                    .and_then(|s| s.child("fontRef"))
                    .and_then(|fr| parse_color_from_container(fr, ctx.theme, ctx.color_map, None));

                let fill_css = sp_pr
                    .and_then(|s| resolve_fill_css(s, ctx.theme, ctx.color_map, fill_ref_color))
                    .or_else(|| fill_ref_color.map(|c| c.to_css()));

                // Stroke (<a:ln>)
                let (stroke_w_pt, stroke_color, stroke_dash) = parse_pptx_stroke(
                    sp_pr.and_then(|s| s.child("ln")),
                    ctx.theme,
                    ctx.color_map,
                    ln_ref_color,
                );

                let prst = sp_pr
                    .and_then(|s| s.child("prstGeom"))
                    .and_then(|g| g.attr("prst"))
                    .unwrap_or("rect");

                let tx_body = child.child("txBody");
                let is_title = matches!(ph_type, Some("title") | Some("ctrTitle"));
                let def_pt = inherited
                    .and_then(|s| s.default_font_pt)
                    .or(fb.default_font_pt)
                    .unwrap_or(16.0);
                let def_bold = inherited
                    .and_then(|s| s.default_bold)
                    .or(fb.default_bold)
                    .unwrap_or(false);
                let def_color = inherited
                    .and_then(|s| s.default_color.clone())
                    .or_else(|| font_ref_color.map(|c| c.to_css()))
                    .unwrap_or_else(|| "#111111".to_string());
                let def_align = inherited
                    .and_then(|s| s.default_align.clone())
                    .unwrap_or_else(|| "left".to_string());
                let def_face = inherited
                    .and_then(|s| s.default_font_face.clone())
                    .unwrap_or_else(|| ctx.theme.minor_font.clone());

                let mut text_html = String::new();
                if let Some(tb) = tx_body {
                    render_pptx_tx_body(
                        tb,
                        rels,
                        ctx,
                        is_title,
                        def_pt,
                        def_bold,
                        &def_color,
                        &def_align,
                        &def_face,
                        &mut text_html,
                    );
                }

                // Skip empty unstyled placeholders on slide
                if fill_css.is_none() && stroke_color.is_none() && text_html.is_empty() {
                    continue;
                }

                let transform_css = build_transform_css(rect.rot_deg, rect.flip_h, rect.flip_v);
                if prst == "line" || prst == "straightConnector1" {
                    render_svg_line(
                        rect,
                        stroke_w_pt.max(1.0),
                        stroke_color.as_deref().unwrap_or("#333333"),
                        stroke_dash,
                        html_out,
                    );
                } else if is_svg_preset_shape(prst) {
                    render_svg_preset_shape(
                        prst,
                        rect,
                        fill_css.as_deref().unwrap_or("transparent"),
                        stroke_w_pt,
                        stroke_color.as_deref(),
                        stroke_dash,
                        &transform_css,
                        &text_html,
                        tx_body,
                        html_out,
                    );
                } else {
                    let radius_css = match prst {
                        "ellipse" => "border-radius:50%;".to_string(),
                        "roundRect" => {
                            let r = (rect.w.min(rect.h) * 0.12).clamp(3.0, 18.0);
                            format!("border-radius:{r:.1}pt;")
                        }
                        _ => String::new(),
                    };
                    let bg_css = fill_css
                        .as_deref()
                        .map(|f| format!("background:{f};"))
                        .unwrap_or_default();
                    let border_css = if let Some(sc) = stroke_color.as_deref() {
                        format!(
                            "border:{:.2}pt {} {};",
                            stroke_w_pt.max(0.75),
                            stroke_dash,
                            sc
                        )
                    } else {
                        String::new()
                    };
                    let box_align_css = build_tx_box_layout_css(tx_body);
                    html_out.push_str(&format!(
                        "<div class=\"s-el\" style=\"left:{:.2}pt;top:{:.2}pt;width:{:.2}pt;height:{:.2}pt;{}{}{}{}{}\">{}</div>",
                        rect.x, rect.y, rect.w.max(1.0), rect.h.max(1.0),
                        bg_css, border_css, radius_css, transform_css, box_align_css,
                        text_html
                    ));
                }
            }
            "pic" => {
                let sp_pr = child.child("spPr");
                let raw_box = sp_pr
                    .and_then(|s| s.child("xfrm"))
                    .and_then(parse_xfrm)
                    .unwrap_or_default();
                let rect = apply_grp(raw_box);
                if rect.w <= 0.5 || rect.h <= 0.5 {
                    continue;
                }
                let rid = child
                    .child("blipFill")
                    .and_then(|bf| bf.child("blip"))
                    .and_then(|b| b.attr("embed"));
                if let Some(rid) = rid {
                    if let Some(rel) = rels.get(rid) {
                        if let Some(media) = extract_zip_media(ctx.archive, &rel.target, ctx.cache_path) {
                            if ctx.collect_blocks {
                                ctx.blocks.push(DocBlock::Image {
                                    file_path: media.full_path,
                                    caption: None,
                                });
                            }
                            let transform_css =
                                build_transform_css(rect.rot_deg, rect.flip_h, rect.flip_v);
                            let (stroke_w_pt, stroke_color, stroke_dash) = parse_pptx_stroke(
                                sp_pr.and_then(|s| s.child("ln")),
                                ctx.theme,
                                ctx.color_map,
                                None,
                            );
                            let border_css = stroke_color
                                .as_deref()
                                .map(|sc| {
                                    format!(
                                        "border:{:.2}pt {} {};",
                                        stroke_w_pt.max(0.75),
                                        stroke_dash,
                                        sc
                                    )
                                })
                                .unwrap_or_default();
                            html_out.push_str(&format!(
                                "<div class=\"s-el\" style=\"left:{:.2}pt;top:{:.2}pt;width:{:.2}pt;height:{:.2}pt;overflow:hidden;{}{}\"><img src=\"{}\" style=\"width:100%;height:100%;object-fit:fill;display:block;\" alt=\"\"/></div>",
                                rect.x, rect.y, rect.w, rect.h, border_css, transform_css, media.web_file_name
                            ));
                        }
                    }
                }
            }
            "cxnSp" => {
                let sp_pr = child.child("spPr");
                let raw_box = sp_pr
                    .and_then(|s| s.child("xfrm"))
                    .and_then(parse_xfrm)
                    .unwrap_or_default();
                let rect = apply_grp(raw_box);
                let ln_ref_color = child
                    .child("style")
                    .and_then(|s| s.child("lnRef"))
                    .and_then(|lr| parse_color_from_container(lr, ctx.theme, ctx.color_map, None));
                let (stroke_w_pt, stroke_color, stroke_dash) = parse_pptx_stroke(
                    sp_pr.and_then(|s| s.child("ln")),
                    ctx.theme,
                    ctx.color_map,
                    ln_ref_color,
                );
                if let Some(sc) = stroke_color {
                    render_svg_line(rect, stroke_w_pt.max(0.75), &sc, stroke_dash, html_out);
                }
            }
            "graphicFrame" => {
                let raw_box = child
                    .child("xfrm")
                    .and_then(parse_xfrm)
                    .unwrap_or(Box2D {
                        x: ctx.slide_w * 0.06,
                        y: ctx.slide_h * 0.25,
                        w: ctx.slide_w * 0.88,
                        h: ctx.slide_h * 0.60,
                        ..Default::default()
                    });
                let rect = apply_grp(raw_box);
                if let Some(tbl) = find_descendant(child, "tbl") {
                    render_pptx_table(tbl, rect, rels, ctx, html_out);
                }
            }
            "grpSp" => {
                let xfrm = child.child("grpSpPr").and_then(|g| g.child("xfrm"));
                if let Some(xf) = xfrm {
                    let grp_box = parse_xfrm(xf).unwrap_or_default();
                    let ch_off = xf.child("chOff");
                    let ch_ext = xf.child("chExt");
                    let cx = ch_off
                        .and_then(|o| o.attr("x"))
                        .and_then(|v| v.parse::<f64>().ok())
                        .map(emu_to_pt_f64)
                        .unwrap_or(grp_box.x);
                    let cy = ch_off
                        .and_then(|o| o.attr("y"))
                        .and_then(|v| v.parse::<f64>().ok())
                        .map(emu_to_pt_f64)
                        .unwrap_or(grp_box.y);
                    let cw = ch_ext
                        .and_then(|e| e.attr("cx"))
                        .and_then(|v| v.parse::<f64>().ok())
                        .map(emu_to_pt_f64)
                        .filter(|v| *v > 0.0)
                        .unwrap_or(grp_box.w.max(1.0));
                    let ch = ch_ext
                        .and_then(|e| e.attr("cy"))
                        .and_then(|v| v.parse::<f64>().ok())
                        .map(emu_to_pt_f64)
                        .filter(|v| *v > 0.0)
                        .unwrap_or(grp_box.h.max(1.0));

                    let mapped_parent = apply_grp(grp_box);
                    let sx = if cw > 0.0 { mapped_parent.w / cw } else { 1.0 };
                    let sy = if ch > 0.0 { mapped_parent.h / ch } else { 1.0 };
                    render_pptx_sp_tree(
                        child,
                        rels,
                        ctx,
                        skip_placeholders,
                        Some((mapped_parent.x, mapped_parent.y, sx, sy, cx, cy)),
                        html_out,
                    );
                } else {
                    render_pptx_sp_tree(
                        child,
                        rels,
                        ctx,
                        skip_placeholders,
                        grp_transform,
                        html_out,
                    );
                }
            }
            _ => {}
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_pptx_tx_body(
    tx_body: &XmlNode,
    rels: &HashMap<String, RelEntry>,
    ctx: &mut PptxRenderCtx<'_>,
    is_title: bool,
    def_pt: f32,
    def_bold: bool,
    def_color: &str,
    def_align: &str,
    def_face: &str,
    html_out: &mut String,
) {
    let lst_style = tx_body.child("lstStyle");
    let mut auto_num_counter = 0u32;

    for p in tx_body.children_named("p") {
        let p_pr = p.child("pPr");
        let lvl = p_pr
            .and_then(|pr| pr.attr("lvl"))
            .and_then(|v| v.parse::<u8>().ok())
            .unwrap_or(0);
        let lvl_style_name = format!("lvl{}pPr", lvl.min(8) + 1);
        let lvl_style = lst_style.and_then(|ls| ls.child(&lvl_style_name));

        let algn = p_pr
            .and_then(|pr| pr.attr("algn"))
            .or_else(|| lvl_style.and_then(|ls| ls.attr("algn")))
            .map(map_pptx_align)
            .unwrap_or_else(|| def_align.to_string());

        let mar_l_pt = p_pr
            .and_then(|pr| pr.attr("marL"))
            .or_else(|| lvl_style.and_then(|ls| ls.attr("marL")))
            .and_then(|v| v.parse::<f64>().ok())
            .map(emu_to_pt_f64)
            .unwrap_or_else(|| if lvl > 0 { (lvl as f64) * 18.0 } else { 0.0 });
        let indent_pt = p_pr
            .and_then(|pr| pr.attr("indent"))
            .or_else(|| lvl_style.and_then(|ls| ls.attr("indent")))
            .and_then(|v| v.parse::<f64>().ok())
            .map(emu_to_pt_f64)
            .unwrap_or(0.0);

        let spc_bef_pt = p_pr
            .and_then(|pr| pr.child("spcBef"))
            .and_then(|s| s.child("spcPts"))
            .and_then(|s| s.attr("val"))
            .and_then(|v| v.parse::<f32>().ok())
            .map(|v| v / 100.0)
            .unwrap_or(0.0);
        let spc_aft_pt = p_pr
            .and_then(|pr| pr.child("spcAft"))
            .and_then(|s| s.child("spcPts"))
            .and_then(|s| s.attr("val"))
            .and_then(|v| v.parse::<f32>().ok())
            .map(|v| v / 100.0)
            .unwrap_or(2.5);
        let line_height = p_pr
            .and_then(|pr| pr.child("lnSpc"))
            .and_then(|s| s.child("spcPct"))
            .and_then(|s| s.attr("val"))
            .and_then(|v| v.parse::<f32>().ok())
            .map(|v| (v / 100000.0).clamp(0.9, 2.5))
            .unwrap_or(1.18);

        let def_rpr = p_pr
            .and_then(|pr| pr.child("defRPr"))
            .or_else(|| lvl_style.and_then(|ls| ls.child("defRPr")));
        let p_def_pt = def_rpr
            .and_then(|r| r.attr("sz"))
            .and_then(|v| v.parse::<f32>().ok())
            .map(|v| v / 100.0)
            .unwrap_or(def_pt);
        let p_def_bold = def_rpr
            .and_then(|r| r.attr("b"))
            .map(|v| v == "1" || v == "true")
            .unwrap_or(def_bold);
        let p_def_color = def_rpr
            .and_then(|r| parse_color_from_container(r, ctx.theme, ctx.color_map, None))
            .map(|c| c.to_css())
            .unwrap_or_else(|| def_color.to_string());
        let p_def_face = def_rpr
            .and_then(|r| r.child("latin"))
            .and_then(|l| l.attr("typeface"))
            .map(|tf| resolve_pptx_typeface(tf, ctx.theme).to_string())
            .unwrap_or_else(|| def_face.to_string());

        let has_bu_none = p_pr.and_then(|pr| pr.child("buNone")).is_some();
        let bullet_char = if has_bu_none {
            None
        } else if let Some(bc) = p_pr
            .and_then(|pr| pr.child("buChar"))
            .and_then(|b| b.attr("char"))
            .or_else(|| {
                lvl_style
                    .and_then(|ls| ls.child("buChar"))
                    .and_then(|b| b.attr("char"))
            })
        {
            Some(bc.to_string())
        } else if p_pr.and_then(|pr| pr.child("buAutoNum")).is_some()
            || lvl_style.and_then(|ls| ls.child("buAutoNum")).is_some()
        {
            auto_num_counter += 1;
            Some(format!("{auto_num_counter}."))
        } else {
            None
        };

        let mut runs_html = String::new();
        let mut block_runs: Vec<TextRun> = Vec::new();
        let mut plain_buf = String::new();

        for item in &p.children {
            match item.name.as_str() {
                "r" | "fld" => {
                    let r_pr = item.child("rPr");
                    let t = item.child("t").map(|n| n.text.as_str()).unwrap_or("");
                    if t.is_empty() {
                        continue;
                    }
                    let sz = r_pr
                        .and_then(|r| r.attr("sz"))
                        .and_then(|v| v.parse::<f32>().ok())
                        .map(|v| v / 100.0)
                        .unwrap_or(p_def_pt);
                    let bold = r_pr
                        .and_then(|r| r.attr("b"))
                        .map(|v| v == "1" || v == "true")
                        .unwrap_or(p_def_bold);
                    let italic = r_pr
                        .and_then(|r| r.attr("i"))
                        .map(|v| v == "1" || v == "true")
                        .unwrap_or(false);
                    let underline = r_pr
                        .and_then(|r| r.attr("u"))
                        .map(|v| v != "none")
                        .unwrap_or(false);
                    let strike = r_pr
                        .and_then(|r| r.attr("strike"))
                        .map(|v| v != "noStrike")
                        .unwrap_or(false);
                    let color = r_pr
                        .and_then(|r| parse_color_from_container(r, ctx.theme, ctx.color_map, None))
                        .map(|c| c.to_css())
                        .unwrap_or_else(|| p_def_color.clone());
                    let face = r_pr
                        .and_then(|r| r.child("latin"))
                        .and_then(|l| l.attr("typeface"))
                        .map(|tf| resolve_pptx_typeface(tf, ctx.theme).to_string())
                        .unwrap_or_else(|| p_def_face.clone());
                    let link_url = r_pr
                        .and_then(|r| r.child("hlinkClick"))
                        .and_then(|h| h.attr("id"))
                        .and_then(|id| rels.get(id))
                        .filter(|rel| rel.external)
                        .map(|rel| rel.target.clone());

                    let mut style = format!(
                        "font-size:{sz:.1}pt;color:{color};font-family:{};",
                        font_fallback_css(&face)
                    );
                    if bold {
                        style.push_str("font-weight:700;");
                    }
                    if italic {
                        style.push_str("font-style:italic;");
                    }
                    if underline && strike {
                        style.push_str("text-decoration:underline line-through;");
                    } else if underline {
                        style.push_str("text-decoration:underline;");
                    } else if strike {
                        style.push_str("text-decoration:line-through;");
                    }

                    let escaped = escape_html(t);
                    if let Some(ref url) = link_url {
                        runs_html.push_str(&format!(
                            "<a href=\"{}\" style=\"{style}\">{escaped}</a>",
                            escape_html(url)
                        ));
                    } else {
                        runs_html.push_str(&format!("<span style=\"{style}\">{escaped}</span>"));
                    }

                    plain_buf.push_str(t);
                    if ctx.collect_blocks {
                        block_runs.push(TextRun {
                            text: t.to_string(),
                            bold,
                            italic,
                            underline,
                            strikethrough: strike,
                            code: false,
                            link_url,
                            color_hex: Some(color),
                        });
                    }
                }
                "br" => {
                    runs_html.push_str("<br/>");
                    plain_buf.push('\n');
                }
                _ => {}
            }
        }

        if runs_html.is_empty() {
            runs_html.push_str("&nbsp;");
        } else if let Some(b) = bullet_char {
            let bullet_span = format!(
                "<span style=\"display:inline-block;min-width:12pt;color:{p_def_color};font-size:{p_def_pt:.1}pt;\">{} </span>",
                escape_html(&b)
            );
            runs_html = format!("{bullet_span}{runs_html}");
        }

        html_out.push_str(&format!(
            "<p style=\"margin:{spc_bef_pt:.1}pt 0 {spc_aft_pt:.1}pt 0;padding-left:{mar_l_pt:.1}pt;text-indent:{indent_pt:.1}pt;text-align:{algn};line-height:{line_height:.2};\">{runs_html}</p>"
        ));

        if ctx.collect_blocks {
            let trimmed = plain_buf.trim();
            if !trimmed.is_empty() {
                if is_title && ctx.slide_title.is_none() {
                    *ctx.slide_title = Some(trimmed.to_string());
                } else {
                    ctx.blocks.push(DocBlock::Paragraph { runs: block_runs });
                }
            }
        }
    }
}

fn render_pptx_table(
    tbl: &XmlNode,
    rect: Box2D,
    rels: &HashMap<String, RelEntry>,
    ctx: &mut PptxRenderCtx<'_>,
    html_out: &mut String,
) {
    let col_widths_pt: Vec<f64> = tbl
        .child("tblGrid")
        .map(|g| {
            g.children_named("gridCol")
                .filter_map(|c| c.attr("w").and_then(|v| v.parse::<f64>().ok()))
                .map(emu_to_pt_f64)
                .collect()
        })
        .unwrap_or_default();
    let total_grid_w: f64 = col_widths_pt.iter().sum();

    let mut tbl_html = format!(
        "<div class=\"s-el\" style=\"left:{:.2}pt;top:{:.2}pt;width:{:.2}pt;height:{:.2}pt;\"><table style=\"width:100%;border-collapse:collapse;table-layout:fixed;\">",
        rect.x, rect.y, rect.w.max(10.0), rect.h.max(10.0)
    );
    if !col_widths_pt.is_empty() && total_grid_w > 0.0 {
        tbl_html.push_str("<colgroup>");
        for cw in &col_widths_pt {
            let pct = (cw / total_grid_w) * 100.0;
            tbl_html.push_str(&format!("<col style=\"width:{pct:.2}%;\"/>"));
        }
        tbl_html.push_str("</colgroup>");
    }

    let mut block_rows: Vec<Vec<String>> = Vec::new();
    for tr in tbl.children_named("tr") {
        let row_h_pt = tr
            .attr("h")
            .and_then(|v| v.parse::<f64>().ok())
            .map(emu_to_pt_f64)
            .unwrap_or(20.0);
        tbl_html.push_str(&format!("<tr style=\"height:{row_h_pt:.1}pt;\">"));
        let mut row_cells_text = Vec::new();

        for tc in tr.children_named("tc") {
            let plain_cell = tc
                .child("txBody")
                .map(|tb| tb.collect_text().trim().to_string())
                .unwrap_or_default();
            row_cells_text.push(plain_cell);

            if tc.attr("hMerge") == Some("1") || tc.attr("vMerge") == Some("1") {
                continue;
            }
            let colspan = tc
                .attr("gridSpan")
                .and_then(|v| v.parse::<u32>().ok())
                .filter(|&n| n > 1);
            let rowspan = tc
                .attr("rowSpan")
                .and_then(|v| v.parse::<u32>().ok())
                .filter(|&n| n > 1);

            let tc_pr = tc.child("tcPr");
            let fill = tc_pr
                .and_then(|p| resolve_fill_css(p, ctx.theme, ctx.color_map, None))
                .map(|f| format!("background:{f};"))
                .unwrap_or_default();
            let valign = match tc_pr.and_then(|p| p.attr("anchor")) {
                Some("ctr") => "middle",
                Some("b") => "bottom",
                _ => "top",
            };

            let border_side = |ln_name: &str, css_prop: &str| -> String {
                if let Some(ln) = tc_pr.and_then(|p| p.child(ln_name)) {
                    let (sw, sc, sd) =
                        parse_pptx_stroke(Some(ln), ctx.theme, ctx.color_map, None);
                    if let Some(c) = sc {
                        return format!("{css_prop}:{:.2}pt {sd} {c};", sw.max(0.5));
                    }
                    if ln.child("noFill").is_some() {
                        return format!("{css_prop}:none;");
                    }
                }
                format!("{css_prop}:0.5pt solid #D1D5DB;")
            };
            let borders = format!(
                "{}{}{}{}",
                border_side("lnT", "border-top"),
                border_side("lnR", "border-right"),
                border_side("lnB", "border-bottom"),
                border_side("lnL", "border-left"),
            );

            let mut cell_inner = String::new();
            if let Some(tb) = tc.child("txBody") {
                render_pptx_tx_body(
                    tb,
                    rels,
                    ctx,
                    false,
                    12.0,
                    false,
                    "#111111",
                    "left",
                    &ctx.theme.minor_font.clone(),
                    &mut cell_inner,
                );
            }

            let mut span_attrs = String::new();
            if let Some(cs) = colspan {
                span_attrs.push_str(&format!(" colspan=\"{cs}\""));
            }
            if let Some(rs) = rowspan {
                span_attrs.push_str(&format!(" rowspan=\"{rs}\""));
            }
            tbl_html.push_str(&format!(
                "<td{span_attrs} style=\"padding:3pt 5pt;vertical-align:{valign};overflow-wrap:break-word;{fill}{borders}\">{cell_inner}</td>"
            ));
        }

        tbl_html.push_str("</tr>");
        if !row_cells_text.is_empty() {
            block_rows.push(row_cells_text);
        }
    }
    tbl_html.push_str("</table></div>");
    html_out.push_str(&tbl_html);

    if ctx.collect_blocks && !block_rows.is_empty() {
        let headers = block_rows.remove(0);
        let rows = block_rows
            .into_iter()
            .map(|cells| TableRow { cells })
            .collect();
        ctx.blocks.push(DocBlock::Table { headers, rows });
    }
}
