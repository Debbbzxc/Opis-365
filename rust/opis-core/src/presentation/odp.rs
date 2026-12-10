use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use zip::ZipArchive;

use crate::model::{
    DocBlock, DocumentMetadata, OpisError, PresentationDocument, SlideModel, TableRow, TextRun,
};

use super::common::{
    escape_html, extract_zip_media, find_descendant, font_fallback_css, odf_len_to_pt,
    parse_xml_tree, read_zip_string, XmlNode,
};

#[derive(Debug, Clone, Default)]
struct OdfStyle {
    parent: Option<String>,
    fill: Option<String>,
    fill_color: Option<String>,
    fill_image_name: Option<String>,
    stroke: Option<String>,
    stroke_color: Option<String>,
    stroke_width_pt: Option<f64>,
    font_family: Option<String>,
    font_size_pt: Option<f32>,
    font_weight: Option<String>,
    font_style: Option<String>,
    color: Option<String>,
    text_align: Option<String>,
    vertical_align: Option<String>,
    underline: Option<bool>,
    line_through: Option<bool>,
}

impl OdfStyle {
    fn merged_with(&self, styles: &HashMap<String, OdfStyle>) -> OdfStyle {
        let mut chain = Vec::new();
        let mut cur = Some(self);
        let mut depth = 0;
        while let Some(s) = cur {
            chain.push(s);
            cur = s.parent.as_deref().and_then(|p| styles.get(p));
            depth += 1;
            if depth > 12 {
                break;
            }
        }
        let mut out = OdfStyle::default();
        for s in chain.into_iter().rev() {
            if s.fill.is_some() {
                out.fill = s.fill.clone();
            }
            if s.fill_color.is_some() {
                out.fill_color = s.fill_color.clone();
            }
            if s.fill_image_name.is_some() {
                out.fill_image_name = s.fill_image_name.clone();
            }
            if s.stroke.is_some() {
                out.stroke = s.stroke.clone();
            }
            if s.stroke_color.is_some() {
                out.stroke_color = s.stroke_color.clone();
            }
            if s.stroke_width_pt.is_some() {
                out.stroke_width_pt = s.stroke_width_pt;
            }
            if s.font_family.is_some() {
                out.font_family = s.font_family.clone();
            }
            if s.font_size_pt.is_some() {
                out.font_size_pt = s.font_size_pt;
            }
            if s.font_weight.is_some() {
                out.font_weight = s.font_weight.clone();
            }
            if s.font_style.is_some() {
                out.font_style = s.font_style.clone();
            }
            if s.color.is_some() {
                out.color = s.color.clone();
            }
            if s.text_align.is_some() {
                out.text_align = s.text_align.clone();
            }
            if s.vertical_align.is_some() {
                out.vertical_align = s.vertical_align.clone();
            }
            if s.underline.is_some() {
                out.underline = s.underline;
            }
            if s.line_through.is_some() {
                out.line_through = s.line_through;
            }
        }
        out
    }
}

fn collect_odf_styles(
    node: &XmlNode,
    styles: &mut HashMap<String, OdfStyle>,
    fill_images: &mut HashMap<String, String>,
    page_size: &mut Option<(f64, f64)>,
    master_page_styles: &mut HashMap<String, String>,
) {
    match node.name.as_str() {
        "style" => {
            if let Some(name) = node.attr("name") {
                let mut st = OdfStyle {
                    parent: node.attr("parent-style-name").map(|s| s.to_string()),
                    ..Default::default()
                };
                for c in &node.children {
                    match c.name.as_str() {
                        "drawing-page-properties" | "graphic-properties" => {
                            if let Some(v) = c.attr("fill") {
                                st.fill = Some(v.to_string());
                            }
                            if let Some(v) = c.attr("fill-color") {
                                st.fill_color = Some(v.to_string());
                            }
                            if let Some(v) = c.attr("fill-image-name") {
                                st.fill_image_name = Some(v.to_string());
                            }
                            if let Some(v) = c.attr("stroke") {
                                st.stroke = Some(v.to_string());
                            }
                            if let Some(v) = c.attr("stroke-color") {
                                st.stroke_color = Some(v.to_string());
                            }
                            if let Some(v) = c.attr("stroke-width").and_then(odf_len_to_pt) {
                                st.stroke_width_pt = Some(v);
                            }
                            if let Some(v) = c.attr("textarea-vertical-align") {
                                st.vertical_align = Some(v.to_string());
                            }
                        }
                        "paragraph-properties" => {
                            if let Some(v) = c.attr("text-align") {
                                let mapped = match v {
                                    "center" => "center",
                                    "end" | "right" => "right",
                                    "justify" => "justify",
                                    _ => "left",
                                };
                                st.text_align = Some(mapped.to_string());
                            }
                        }
                        "text-properties" => {
                            if let Some(v) = c.attr("font-family").or_else(|| c.attr("font-name")) {
                                st.font_family = Some(v.to_string());
                            }
                            if let Some(v) = c.attr("font-size").and_then(odf_len_to_pt) {
                                st.font_size_pt = Some(v as f32);
                            }
                            if let Some(v) = c.attr("font-weight") {
                                st.font_weight = Some(v.to_string());
                            }
                            if let Some(v) = c.attr("font-style") {
                                st.font_style = Some(v.to_string());
                            }
                            if let Some(v) = c.attr("color") {
                                st.color = Some(v.to_string());
                            }
                            if let Some(v) = c.attr("text-underline-style") {
                                st.underline = Some(v != "none");
                            }
                            if let Some(v) = c.attr("text-line-through-style") {
                                st.line_through = Some(v != "none");
                            }
                        }
                        _ => {}
                    }
                }
                styles.insert(name.to_string(), st);
            }
        }
        "fill-image" => {
            if let (Some(name), Some(href)) = (node.attr("name"), node.attr("href")) {
                fill_images.insert(name.to_string(), href.to_string());
            }
        }
        "page-layout-properties" if page_size.is_none() => {
            if let (Some(w), Some(h)) = (
                node.attr("page-width").and_then(odf_len_to_pt),
                node.attr("page-height").and_then(odf_len_to_pt),
            ) {
                if w > 10.0 && h > 10.0 {
                    *page_size = Some((w, h));
                }
            }
        }
        "master-page" => {
            if let (Some(name), Some(st)) = (node.attr("name"), node.attr("style-name")) {
                master_page_styles.insert(name.to_string(), st.to_string());
            }
        }
        _ => {}
    }

    for c in &node.children {
        collect_odf_styles(c, styles, fill_images, page_size, master_page_styles);
    }
}

fn collect_odf_paragraphs<'a>(
    node: &'a XmlNode,
    in_list: bool,
    out: &mut Vec<(&'a XmlNode, bool)>,
) {
    for c in &node.children {
        match c.name.as_str() {
            "p" | "h" => out.push((c, in_list)),
            "list" | "list-item" => collect_odf_paragraphs(c, true, out),
            _ => collect_odf_paragraphs(c, in_list, out),
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_odf_page_children(
    children: &[XmlNode],
    styles: &HashMap<String, OdfStyle>,
    archive: &mut ZipArchive<BufReader<File>>,
    cache_path: &Path,
    slide_w: f64,
    title: &mut Option<String>,
    blocks: &mut Vec<DocBlock>,
    notes_buf: &mut String,
    html_canvas: &mut String,
    fallback_y: &mut f64,
) {
    for child in children {
        match child.name.as_str() {
            "notes" => {
                let t = child.collect_text();
                let trimmed = t.trim();
                if !trimmed.is_empty() {
                    if !notes_buf.is_empty() {
                        notes_buf.push('\n');
                    }
                    notes_buf.push_str(trimmed);
                }
            }
            "g" => {
                render_odf_page_children(
                    &child.children,
                    styles,
                    archive,
                    cache_path,
                    slide_w,
                    title,
                    blocks,
                    notes_buf,
                    html_canvas,
                    fallback_y,
                );
            }
            "frame" | "custom-shape" | "rect" | "ellipse" => {
                let x = child.attr("x").and_then(odf_len_to_pt).unwrap_or(40.0);
                let y = child.attr("y").and_then(odf_len_to_pt).unwrap_or_else(|| {
                    let y_val = *fallback_y;
                    *fallback_y += 64.0;
                    y_val
                });
                let w = child
                    .attr("width")
                    .and_then(odf_len_to_pt)
                    .unwrap_or(slide_w - 80.0);
                let h = child.attr("height").and_then(odf_len_to_pt).unwrap_or(80.0);

                let st = child
                    .attr("style-name")
                    .and_then(|n| styles.get(n))
                    .map(|s| s.merged_with(styles))
                    .unwrap_or_default();

                let bg_css = if st.fill.as_deref() == Some("solid") {
                    st.fill_color
                        .as_deref()
                        .map(|c| format!("background:{c};"))
                        .unwrap_or_default()
                } else {
                    String::new()
                };
                let border_css = if st.stroke.as_deref() == Some("solid") {
                    let sc = st.stroke_color.as_deref().unwrap_or("#333333");
                    let sw = st.stroke_width_pt.unwrap_or(0.75).max(0.5);
                    format!("border:{sw:.2}pt solid {sc};")
                } else {
                    String::new()
                };
                let radius_css = if child.name == "ellipse" {
                    "border-radius:50%;"
                } else {
                    ""
                };
                let valign = match st.vertical_align.as_deref() {
                    Some("middle") => "center",
                    Some("bottom") => "flex-end",
                    _ => "flex-start",
                };

                if let Some(img_node) = child.child("image") {
                    if let Some(href) = img_node.attr("href") {
                        if let Some(media) = extract_zip_media(archive, href, cache_path) {
                            blocks.push(DocBlock::Image {
                                file_path: media.full_path,
                                caption: None,
                            });
                            html_canvas.push_str(&format!(
                                "<div class=\"s-el\" style=\"left:{x:.2}pt;top:{y:.2}pt;width:{w:.2}pt;height:{h:.2}pt;overflow:hidden;\"><img src=\"{}\" style=\"width:100%;height:100%;object-fit:contain;display:block;\" alt=\"\"/></div>",
                                media.web_file_name
                            ));
                        }
                    }
                } else if let Some(tbl_node) = child.child("table") {
                    let mut tbl_html = format!(
                        "<div class=\"s-el\" style=\"left:{x:.2}pt;top:{y:.2}pt;width:{w:.2}pt;height:{h:.2}pt;\"><table style=\"width:100%;border-collapse:collapse;\">"
                    );
                    let mut block_rows = Vec::new();
                    for row_n in tbl_node.children_named("table-row") {
                        tbl_html.push_str("<tr>");
                        let mut row_cells = Vec::new();
                        for cell_n in row_n.children_named("table-cell") {
                            let txt = cell_n.collect_text().trim().to_string();
                            row_cells.push(txt.clone());
                            tbl_html.push_str(&format!(
                                "<td style=\"border:0.5pt solid #9CA3AF;padding:4pt 6pt;font-size:12pt;font-family:{};\">{}</td>",
                                font_fallback_css("Liberation Sans"),
                                escape_html(&txt)
                            ));
                        }
                        tbl_html.push_str("</tr>");
                        if !row_cells.is_empty() {
                            block_rows.push(row_cells);
                        }
                    }
                    tbl_html.push_str("</table></div>");
                    html_canvas.push_str(&tbl_html);
                    if !block_rows.is_empty() {
                        let headers = block_rows.remove(0);
                        let rows = block_rows
                            .into_iter()
                            .map(|cells| TableRow { cells })
                            .collect();
                        blocks.push(DocBlock::Table { headers, rows });
                    }
                } else {
                    let tx_container = child.child("text-box").unwrap_or(child);
                    let is_title_class = child.attr("class") == Some("title");
                    let mut text_html = String::new();
                    let mut paras = Vec::new();
                    collect_odf_paragraphs(tx_container, false, &mut paras);

                    for (p_node, is_bullet) in paras {
                        let p_st = p_node
                            .attr("style-name")
                            .and_then(|n| styles.get(n))
                            .map(|s| s.merged_with(styles))
                            .unwrap_or_else(|| st.clone());
                        let algn = p_st
                            .text_align
                            .as_deref()
                            .or(st.text_align.as_deref())
                            .unwrap_or("left");
                        let def_sz = p_st.font_size_pt.or(st.font_size_pt).unwrap_or(
                            if is_title_class || title.is_none() {
                                28.0
                            } else {
                                18.0
                            },
                        );
                        let def_color = p_st
                            .color
                            .as_deref()
                            .or(st.color.as_deref())
                            .unwrap_or("#111111");
                        let def_face = p_st
                            .font_family
                            .as_deref()
                            .or(st.font_family.as_deref())
                            .unwrap_or("Liberation Sans");
                        let def_bold =
                            p_st.font_weight.as_deref().or(st.font_weight.as_deref())
                                == Some("bold");

                        let mut runs_html = String::new();
                        let mut block_runs = Vec::new();
                        let mut plain_line = String::new();

                        let push_odf_run = |txt: &str,
                                            r_st: &OdfStyle,
                                            runs_html: &mut String,
                                            block_runs: &mut Vec<TextRun>,
                                            plain_line: &mut String| {
                            if txt.is_empty() {
                                return;
                            }
                            let sz = r_st.font_size_pt.unwrap_or(def_sz);
                            let col = r_st.color.as_deref().unwrap_or(def_color);
                            let face = r_st.font_family.as_deref().unwrap_or(def_face);
                            let bold = r_st
                                .font_weight
                                .as_deref()
                                .map(|w| w == "bold")
                                .unwrap_or(def_bold);
                            let italic = r_st.font_style.as_deref() == Some("italic");
                            let underline = r_st.underline.unwrap_or(false);
                            let strike = r_st.line_through.unwrap_or(false);
                            let mut css = format!(
                                "font-size:{sz:.1}pt;color:{col};font-family:{};",
                                font_fallback_css(face)
                            );
                            if bold {
                                css.push_str("font-weight:700;");
                            }
                            if italic {
                                css.push_str("font-style:italic;");
                            }
                            if underline {
                                css.push_str("text-decoration:underline;");
                            }
                            if strike {
                                css.push_str("text-decoration:line-through;");
                            }
                            runs_html.push_str(&format!(
                                "<span style=\"{css}\">{}</span>",
                                escape_html(txt)
                            ));
                            plain_line.push_str(txt);
                            block_runs.push(TextRun {
                                text: txt.to_string(),
                                bold,
                                italic,
                                underline,
                                strikethrough: strike,
                                code: false,
                                link_url: None,
                                color_hex: Some(col.to_string()),
                            });
                        };

                        if !p_node.text.is_empty() {
                            push_odf_run(
                                &p_node.text,
                                &p_st,
                                &mut runs_html,
                                &mut block_runs,
                                &mut plain_line,
                            );
                        }
                        for span in &p_node.children {
                            if span.name == "span" {
                                let s_st = span
                                    .attr("style-name")
                                    .and_then(|n| styles.get(n))
                                    .map(|s| s.merged_with(styles))
                                    .unwrap_or_else(|| p_st.clone());
                                let txt = span.collect_text();
                                push_odf_run(
                                    &txt,
                                    &s_st,
                                    &mut runs_html,
                                    &mut block_runs,
                                    &mut plain_line,
                                );
                            } else {
                                let txt = span.collect_text();
                                push_odf_run(
                                    &txt,
                                    &p_st,
                                    &mut runs_html,
                                    &mut block_runs,
                                    &mut plain_line,
                                );
                            }
                        }

                        if !runs_html.is_empty() {
                            let bullet_prefix = if is_bullet {
                                format!(
                                    "<span style=\"display:inline-block;min-width:12pt;color:{def_color};font-size:{def_sz:.1}pt;\">&#8226; </span>"
                                )
                            } else {
                                String::new()
                            };
                            let pad_l = if is_bullet { "10pt" } else { "0" };
                            text_html.push_str(&format!(
                                "<p style=\"margin:0 0 3pt 0;padding-left:{pad_l};text-align:{algn};line-height:1.2;\">{bullet_prefix}{runs_html}</p>"
                            ));
                        }
                        let trimmed = plain_line.trim();
                        if !trimmed.is_empty() {
                            if title.is_none() {
                                *title = Some(trimmed.to_string());
                            } else {
                                blocks.push(DocBlock::Paragraph { runs: block_runs });
                            }
                        }
                    }

                    if !text_html.is_empty() || !bg_css.is_empty() || !border_css.is_empty() {
                        html_canvas.push_str(&format!(
                            "<div class=\"s-el\" style=\"left:{x:.2}pt;top:{y:.2}pt;width:{w:.2}pt;height:{h:.2}pt;display:flex;flex-direction:column;justify-content:{valign};padding:4pt 6pt;{bg_css}{border_css}{radius_css}\">{text_html}</div>"
                        ));
                    }
                }
            }
            _ => {}
        }
    }
}

pub(super) fn parse_odp(
    path: &str,
    image_cache_dir: &str,
    meta: &mut DocumentMetadata,
) -> Result<PresentationDocument, OpisError> {
    let file = File::open(path)?;
    let mut archive = ZipArchive::new(BufReader::new(file)).map_err(|e| OpisError::ParseError {
        detail: format!("Invalid ODP archive: {e}"),
    })?;

    if let Some(manifest) = read_zip_string(&mut archive, "META-INF/manifest.xml") {
        if manifest.contains("encryption-data") {
            meta.is_encrypted = true;
            return Err(OpisError::PasswordRequired);
        }
    }

    let content_xml =
        read_zip_string(&mut archive, "content.xml").ok_or_else(|| OpisError::ParseError {
            detail: "Missing content.xml in ODP".to_string(),
        })?;

    let mut styles: HashMap<String, OdfStyle> = HashMap::new();
    let mut fill_images: HashMap<String, String> = HashMap::new();
    let mut page_size: Option<(f64, f64)> = None;
    let mut master_page_styles: HashMap<String, String> = HashMap::new();

    if let Some(styles_xml) = read_zip_string(&mut archive, "styles.xml") {
        if let Some(sroot) = parse_xml_tree(&styles_xml) {
            collect_odf_styles(
                &sroot,
                &mut styles,
                &mut fill_images,
                &mut page_size,
                &mut master_page_styles,
            );
        }
    }

    let content_root = parse_xml_tree(&content_xml).ok_or_else(|| OpisError::ParseError {
        detail: "Invalid content.xml in ODP".to_string(),
    })?;
    collect_odf_styles(
        &content_root,
        &mut styles,
        &mut fill_images,
        &mut page_size,
        &mut master_page_styles,
    );

    let (slide_w, slide_h) = page_size.unwrap_or((793.7, 595.3));
    let cache_path = Path::new(image_cache_dir);
    let mut slides: Vec<SlideModel> = Vec::new();

    let Some(pres_node) = find_descendant(&content_root, "presentation") else {
        meta.page_or_sheet_count = Some(0);
        return Ok(PresentationDocument {
            metadata: meta.clone(),
            slides,
            slide_width_pt: slide_w as f32,
            slide_height_pt: slide_h as f32,
            image_cache_dir: image_cache_dir.to_string(),
        });
    };

    for page in pres_node.children_named("page") {
        let page_style_name = page.attr("style-name").or_else(|| {
            page.attr("master-page-name")
                .and_then(|mp| master_page_styles.get(mp).map(|s| s.as_str()))
        });
        let resolved_page_style = page_style_name
            .and_then(|n| styles.get(n))
            .map(|s| s.merged_with(&styles));

        let mut background_css = "#FFFFFF".to_string();
        if let Some(ref ps) = resolved_page_style {
            if ps.fill.as_deref() == Some("bitmap") {
                if let Some(img_href) = ps
                    .fill_image_name
                    .as_deref()
                    .and_then(|n| fill_images.get(n))
                {
                    if let Some(media) = extract_zip_media(&mut archive, img_href, cache_path) {
                        background_css =
                            format!("url('{}') center/cover no-repeat #FFFFFF", media.web_file_name);
                    }
                }
            } else if ps.fill.as_deref() == Some("solid") {
                if let Some(ref c) = ps.fill_color {
                    background_css = c.clone();
                }
            }
        }

        let mut title: Option<String> = None;
        let mut blocks: Vec<DocBlock> = Vec::new();
        let mut notes_buf = String::new();
        let mut html_canvas = String::new();
        let mut fallback_y = 36.0;

        render_odf_page_children(
            &page.children,
            &styles,
            &mut archive,
            cache_path,
            slide_w,
            &mut title,
            &mut blocks,
            &mut notes_buf,
            &mut html_canvas,
            &mut fallback_y,
        );

        let idx = slides.len() as u32;
        slides.push(SlideModel {
            index: idx,
            title,
            blocks,
            notes: if notes_buf.is_empty() {
                None
            } else {
                Some(notes_buf)
            },
            html_canvas,
            background_css,
        });
    }

    meta.page_or_sheet_count = Some(slides.len() as u32);
    Ok(PresentationDocument {
        metadata: meta.clone(),
        slides,
        slide_width_pt: slide_w as f32,
        slide_height_pt: slide_h as f32,
        image_cache_dir: image_cache_dir.to_string(),
    })
}
