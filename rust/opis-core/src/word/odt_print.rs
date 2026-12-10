use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use quick_xml::events::Event;
use quick_xml::Reader;
use zip::ZipArchive;

use crate::model::{DocumentMetadata, OpisError, OutlineItem, PrintDocument};

use super::html::{escape_html, sanitize_hex_color, word_font_fallback_css};
use super::{extract_zip_media, local_name, parse_dublin_core, read_zip_entry_string};

#[derive(Default)]
struct OdtNode {
    name: String,
    attrs: Vec<(String, String)>,
    children: Vec<OdtNode>,
    text: String,
}

impl OdtNode {
    fn attr(&self, local: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == local)
            .map(|(_, v)| v.as_str())
    }

    fn collect_text(&self) -> String {
        let mut out = String::new();
        self.collect_into(&mut out);
        out
    }

    fn collect_into(&self, out: &mut String) {
        if !self.text.is_empty() {
            out.push_str(&self.text);
        }
        for c in &self.children {
            c.collect_into(out);
        }
    }
}

fn parse_odt_xml_tree(xml: &str) -> Option<OdtNode> {
    let mut reader = Reader::from_str(xml);
    let mut stack: Vec<OdtNode> = Vec::new();
    let mut root: Option<OdtNode> = None;

    let read_attrs = |e: &quick_xml::events::BytesStart<'_>| -> Vec<(String, String)> {
        let mut attrs = Vec::new();
        for attr in e.attributes().flatten() {
            if let Ok(val) = attr.unescape_value() {
                let k = String::from_utf8_lossy(local_name(attr.key.as_ref())).into_owned();
                attrs.push((k, val.into_owned()));
            }
        }
        attrs
    };

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => {
                stack.push(OdtNode {
                    name: String::from_utf8_lossy(local_name(e.name().as_ref())).into_owned(),
                    attrs: read_attrs(e),
                    children: Vec::new(),
                    text: String::new(),
                });
            }
            Ok(Event::Empty(ref e)) => {
                let node = OdtNode {
                    name: String::from_utf8_lossy(local_name(e.name().as_ref())).into_owned(),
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

fn odf_dim_to_pt(raw: &str) -> Option<f32> {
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

#[derive(Clone, Default)]
struct OdtStyleDef {
    parent: Option<String>,
    font_family: Option<String>,
    font_size_pt: Option<f32>,
    bold: Option<bool>,
    italic: Option<bool>,
    underline: Option<bool>,
    strike: Option<bool>,
    color_hex: Option<String>,
    bg_hex: Option<String>,
    text_align: Option<String>,
    margin_top_pt: Option<f32>,
    margin_bottom_pt: Option<f32>,
    margin_left_pt: Option<f32>,
    line_height: Option<String>,
    page_break_before: bool,
}

impl OdtStyleDef {
    fn resolved(&self, map: &HashMap<String, OdtStyleDef>) -> OdtStyleDef {
        let mut chain = Vec::new();
        let mut cur = Some(self);
        let mut depth = 0;
        while let Some(s) = cur {
            chain.push(s);
            cur = s.parent.as_deref().and_then(|p| map.get(p));
            depth += 1;
            if depth > 10 {
                break;
            }
        }
        let mut out = OdtStyleDef::default();
        for s in chain.into_iter().rev() {
            if s.font_family.is_some() {
                out.font_family = s.font_family.clone();
            }
            if s.font_size_pt.is_some() {
                out.font_size_pt = s.font_size_pt;
            }
            if s.bold.is_some() {
                out.bold = s.bold;
            }
            if s.italic.is_some() {
                out.italic = s.italic;
            }
            if s.underline.is_some() {
                out.underline = s.underline;
            }
            if s.strike.is_some() {
                out.strike = s.strike;
            }
            if s.color_hex.is_some() {
                out.color_hex = s.color_hex.clone();
            }
            if s.bg_hex.is_some() {
                out.bg_hex = s.bg_hex.clone();
            }
            if s.text_align.is_some() {
                out.text_align = s.text_align.clone();
            }
            if s.margin_top_pt.is_some() {
                out.margin_top_pt = s.margin_top_pt;
            }
            if s.margin_bottom_pt.is_some() {
                out.margin_bottom_pt = s.margin_bottom_pt;
            }
            if s.margin_left_pt.is_some() {
                out.margin_left_pt = s.margin_left_pt;
            }
            if s.line_height.is_some() {
                out.line_height = s.line_height.clone();
            }
            if s.page_break_before {
                out.page_break_before = true;
            }
        }
        out
    }
}

struct OdtPageGeometry {
    width_pt: f32,
    height_pt: f32,
    margin_top_pt: f32,
    margin_right_pt: f32,
    margin_bottom_pt: f32,
    margin_left_pt: f32,
}

impl Default for OdtPageGeometry {
    fn default() -> Self {
        Self {
            width_pt: 612.0,
            height_pt: 792.0,
            margin_top_pt: 72.0,
            margin_right_pt: 72.0,
            margin_bottom_pt: 72.0,
            margin_left_pt: 72.0,
        }
    }
}

fn collect_odt_styles_and_page(
    node: &OdtNode,
    styles: &mut HashMap<String, OdtStyleDef>,
    page: &mut OdtPageGeometry,
    saw_page_layout: &mut bool,
) {
    match node.name.as_str() {
        "page-layout-properties" if !*saw_page_layout => {
            *saw_page_layout = true;
            if let Some(v) = node.attr("page-width").and_then(odf_dim_to_pt) {
                page.width_pt = v.clamp(200.0, 2000.0);
            }
            if let Some(v) = node.attr("page-height").and_then(odf_dim_to_pt) {
                page.height_pt = v.clamp(200.0, 2400.0);
            }
            if let Some(v) = node.attr("margin-top").and_then(odf_dim_to_pt) {
                page.margin_top_pt = v.clamp(12.0, 200.0);
            }
            if let Some(v) = node.attr("margin-right").and_then(odf_dim_to_pt) {
                page.margin_right_pt = v.clamp(12.0, 200.0);
            }
            if let Some(v) = node.attr("margin-bottom").and_then(odf_dim_to_pt) {
                page.margin_bottom_pt = v.clamp(12.0, 200.0);
            }
            if let Some(v) = node.attr("margin-left").and_then(odf_dim_to_pt) {
                page.margin_left_pt = v.clamp(12.0, 200.0);
            }
        }
        "style" => {
            if let Some(name) = node.attr("name") {
                let mut st = OdtStyleDef {
                    parent: node.attr("parent-style-name").map(|s| s.to_string()),
                    ..Default::default()
                };
                for c in &node.children {
                    match c.name.as_str() {
                        "paragraph-properties" => {
                            if let Some(v) = c.attr("text-align") {
                                st.text_align = Some(
                                    match v {
                                        "center" => "center",
                                        "end" | "right" => "right",
                                        "justify" => "justify",
                                        _ => "left",
                                    }
                                    .to_string(),
                                );
                            }
                            if let Some(v) = c.attr("margin-top").and_then(odf_dim_to_pt) {
                                st.margin_top_pt = Some(v.max(0.0));
                            }
                            if let Some(v) = c.attr("margin-bottom").and_then(odf_dim_to_pt) {
                                st.margin_bottom_pt = Some(v.max(0.0));
                            }
                            if let Some(v) = c.attr("margin-left").and_then(odf_dim_to_pt) {
                                st.margin_left_pt = Some(v.max(0.0));
                            }
                            if let Some(v) = c.attr("line-height") {
                                if let Some(pct) = v
                                    .strip_suffix('%')
                                    .and_then(|n| n.trim().parse::<f32>().ok())
                                {
                                    st.line_height =
                                        Some(format!("{:.2}", (pct / 100.0).clamp(0.9, 3.0)));
                                } else if let Some(pt) = odf_dim_to_pt(v) {
                                    st.line_height = Some(format!("{pt:.1}pt"));
                                }
                            }
                            if let Some(v) = c.attr("background-color").and_then(sanitize_hex_color)
                            {
                                st.bg_hex = Some(v);
                            }
                            if c.attr("break-before") == Some("page") {
                                st.page_break_before = true;
                            }
                        }
                        "text-properties" => {
                            if let Some(v) = c.attr("font-family").or_else(|| c.attr("font-name")) {
                                st.font_family = Some(v.to_string());
                            }
                            if let Some(v) = c.attr("font-size").and_then(odf_dim_to_pt) {
                                st.font_size_pt = Some(v.clamp(5.0, 96.0));
                            }
                            if let Some(v) = c.attr("font-weight") {
                                st.bold = Some(v == "bold" || v == "700");
                            }
                            if let Some(v) = c.attr("font-style") {
                                st.italic = Some(v == "italic" || v == "oblique");
                            }
                            if let Some(v) = c.attr("text-underline-style") {
                                st.underline = Some(v != "none");
                            }
                            if let Some(v) = c.attr("text-line-through-style") {
                                st.strike = Some(v != "none");
                            }
                            if let Some(v) = c.attr("color").and_then(sanitize_hex_color) {
                                st.color_hex = Some(v);
                            }
                            if let Some(v) = c.attr("background-color").and_then(sanitize_hex_color)
                            {
                                st.bg_hex = Some(v);
                            }
                        }
                        "table-cell-properties" => {
                            if let Some(v) = c.attr("background-color").and_then(sanitize_hex_color)
                            {
                                st.bg_hex = Some(v);
                            }
                        }
                        _ => {}
                    }
                }
                styles.insert(name.to_string(), st);
            }
        }
        _ => {}
    }

    for c in &node.children {
        collect_odt_styles_and_page(c, styles, page, saw_page_layout);
    }
}

fn find_odt_node<'a>(node: &'a OdtNode, name: &str) -> Option<&'a OdtNode> {
    if node.name == name {
        return Some(node);
    }
    for c in &node.children {
        if let Some(f) = find_odt_node(c, name) {
            return Some(f);
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn render_odt_inline(
    node: &OdtNode,
    base_style: &OdtStyleDef,
    styles: &HashMap<String, OdtStyleDef>,
    archive: &mut ZipArchive<BufReader<File>>,
    cache_path: &Path,
    html_out: &mut String,
    plain_out: &mut String,
    word_count: &mut u64,
) {
    let emit_styled_text = |txt: &str,
                            st: &OdtStyleDef,
                            link_href: Option<&str>,
                            html_out: &mut String,
                            plain_out: &mut String,
                            word_count: &mut u64| {
        if txt.is_empty() {
            return;
        }
        *word_count += txt.split_whitespace().count() as u64;
        plain_out.push_str(txt);

        let mut css = String::new();
        if let Some(ref ff) = st.font_family {
            css.push_str(&format!("font-family:{};", word_font_fallback_css(ff)));
        }
        if let Some(sz) = st.font_size_pt {
            css.push_str(&format!("font-size:{sz:.1}pt;"));
        }
        if st.bold == Some(true) {
            css.push_str("font-weight:700;");
        }
        if st.italic == Some(true) {
            css.push_str("font-style:italic;");
        }
        let mut decos = Vec::new();
        if st.underline == Some(true) || link_href.is_some() {
            decos.push("underline");
        }
        if st.strike == Some(true) {
            decos.push("line-through");
        }
        if !decos.is_empty() {
            css.push_str("text-decoration:");
            css.push_str(&decos.join(" "));
            css.push(';');
        }
        if let Some(ref c) = st.color_hex {
            css.push_str(&format!("color:{c};"));
        } else if link_href.is_some() {
            css.push_str("color:#1a56db;");
        }
        if let Some(ref bg) = st.bg_hex {
            css.push_str(&format!("background-color:{bg};"));
        }

        let escaped = escape_html(txt);
        if let Some(url) = link_href {
            html_out.push_str(&format!(
                "<a href=\"{}\" style=\"{css}\">{escaped}</a>",
                escape_html(url)
            ));
        } else if !css.is_empty() {
            html_out.push_str(&format!("<span style=\"{css}\">{escaped}</span>"));
        } else {
            html_out.push_str(&escaped);
        }
    };

    if !node.text.is_empty() {
        emit_styled_text(
            &node.text,
            base_style,
            None,
            html_out,
            plain_out,
            word_count,
        );
    }
    for c in &node.children {
        match c.name.as_str() {
            "span" => {
                let st = c
                    .attr("style-name")
                    .and_then(|n| styles.get(n))
                    .map(|s| s.resolved(styles))
                    .unwrap_or_else(|| base_style.clone());
                render_odt_inline(
                    c,
                    &st,
                    styles,
                    archive,
                    cache_path,
                    html_out,
                    plain_out,
                    word_count,
                );
            }
            "a" => {
                let href = c.attr("href");
                let txt = c.collect_text();
                emit_styled_text(&txt, base_style, href, html_out, plain_out, word_count);
            }
            "s" => {
                let count = c
                    .attr("c")
                    .and_then(|v| v.parse::<usize>().ok())
                    .unwrap_or(1)
                    .min(32);
                let spaces = " ".repeat(count);
                emit_styled_text(&spaces, base_style, None, html_out, plain_out, word_count);
            }
            "tab" => {
                html_out.push_str("<span style=\"display:inline-block;width:24pt;\"></span>");
            }
            "line-break" => {
                html_out.push_str("<br/>");
            }
            "frame" => {
                if let Some(img) = find_odt_node(c, "image") {
                    if let Some(href) = img.attr("href") {
                        if let Some(saved) = extract_zip_media(archive, href, cache_path) {
                            let file_name = Path::new(&saved)
                                .file_name()
                                .and_then(|s| s.to_str())
                                .unwrap_or(&saved);
                            let w_css = c
                                .attr("width")
                                .and_then(odf_dim_to_pt)
                                .map(|w| format!("width:{w:.1}pt;max-width:100%;height:auto;"))
                                .unwrap_or_else(|| "max-width:100%;height:auto;".to_string());
                            html_out.push_str(&format!(
                                "<img src=\"{}\" style=\"{w_css}vertical-align:middle;\"/>",
                                escape_html(file_name)
                            ));
                        }
                    }
                } else {
                    render_odt_inline(
                        c,
                        base_style,
                        styles,
                        archive,
                        cache_path,
                        html_out,
                        plain_out,
                        word_count,
                    );
                }
            }
            _ => {
                render_odt_inline(
                    c,
                    base_style,
                    styles,
                    archive,
                    cache_path,
                    html_out,
                    plain_out,
                    word_count,
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_odt_block_children(
    children: &[OdtNode],
    styles: &HashMap<String, OdtStyleDef>,
    archive: &mut ZipArchive<BufReader<File>>,
    cache_path: &Path,
    list_depth: Option<u8>,
    html_out: &mut String,
    outline: &mut Vec<OutlineItem>,
    word_count: &mut u64,
) {
    for node in children {
        match node.name.as_str() {
            "h" | "p" => {
                let st = node
                    .attr("style-name")
                    .and_then(|n| styles.get(n))
                    .map(|s| s.resolved(styles))
                    .unwrap_or_default();
                if st.page_break_before {
                    html_out.push_str("<div class=\"page-break\"></div>");
                }
                let mut css = String::new();
                if let Some(ref ta) = st.text_align {
                    css.push_str(&format!("text-align:{ta};"));
                }
                let base_list_indent = list_depth.map(|d| ((d as f32) + 1.0) * 18.0).unwrap_or(0.0);
                let ml = st.margin_left_pt.unwrap_or(0.0) + base_list_indent;
                if ml > 0.0 {
                    css.push_str(&format!("margin-left:{ml:.1}pt;"));
                }
                if list_depth.is_some() {
                    css.push_str("text-indent:-14pt;");
                }
                let mt = st
                    .margin_top_pt
                    .unwrap_or(if node.name == "h" { 10.0 } else { 0.0 });
                let mb = st
                    .margin_bottom_pt
                    .unwrap_or(if node.name == "h" { 4.0 } else { 6.0 });
                css.push_str(&format!("margin-top:{mt:.1}pt;margin-bottom:{mb:.1}pt;"));
                if let Some(ref lh) = st.line_height {
                    css.push_str(&format!("line-height:{lh};"));
                }
                if let Some(ref bg) = st.bg_hex {
                    css.push_str(&format!("background-color:{bg};padding:3pt 5pt;"));
                }
                if let Some(ref ff) = st.font_family {
                    css.push_str(&format!("font-family:{};", word_font_fallback_css(ff)));
                }
                if let Some(sz) = st.font_size_pt {
                    css.push_str(&format!("font-size:{sz:.1}pt;"));
                }
                if let Some(ref col) = st.color_hex {
                    css.push_str(&format!("color:{col};"));
                }
                if st.bold == Some(true) {
                    css.push_str("font-weight:700;");
                }

                let mut inner = String::new();
                let mut plain = String::new();
                render_odt_inline(
                    node,
                    &st,
                    styles,
                    archive,
                    cache_path,
                    &mut inner,
                    &mut plain,
                    word_count,
                );
                if inner.is_empty() {
                    inner.push_str("&nbsp;");
                }
                let bullet_prefix = if list_depth.is_some() {
                    "<span style=\"display:inline-block;min-width:14pt;text-indent:0;\">&#8226; </span>"
                } else {
                    ""
                };

                if node.name == "h" {
                    let lvl = node
                        .attr("outline-level")
                        .and_then(|v| v.parse::<u8>().ok())
                        .unwrap_or(1)
                        .clamp(1, 6);
                    let title = plain.trim().to_string();
                    let idx = outline.len() as u32;
                    if !title.is_empty() {
                        outline.push(OutlineItem {
                            title,
                            level: lvl,
                            target_index: idx,
                        });
                    }
                    html_out.push_str(&format!(
                        "<h{lvl} id=\"h-{idx}\" style=\"{css}\">{bullet_prefix}{inner}</h{lvl}>"
                    ));
                } else {
                    html_out.push_str(&format!("<p style=\"{css}\">{bullet_prefix}{inner}</p>"));
                }
            }
            "list" => {
                let next_depth = list_depth.map(|d| d.saturating_add(1)).unwrap_or(0);
                render_odt_block_children(
                    &node.children,
                    styles,
                    archive,
                    cache_path,
                    Some(next_depth),
                    html_out,
                    outline,
                    word_count,
                );
            }
            "list-item" | "section" => {
                render_odt_block_children(
                    &node.children,
                    styles,
                    archive,
                    cache_path,
                    list_depth,
                    html_out,
                    outline,
                    word_count,
                );
            }
            "table" => {
                html_out.push_str("<table class=\"doc-table default-grid\">");
                let mut is_first_row = true;
                for row_n in &node.children {
                    if row_n.name == "table-row" {
                        html_out.push_str("<tr>");
                        for cell_n in &row_n.children {
                            if cell_n.name == "table-cell" {
                                let cell_st = cell_n
                                    .attr("style-name")
                                    .and_then(|n| styles.get(n))
                                    .map(|s| s.resolved(styles))
                                    .unwrap_or_default();
                                let mut td_css = String::new();
                                if let Some(ref bg) = cell_st.bg_hex {
                                    td_css.push_str(&format!("background-color:{bg};"));
                                } else if is_first_row {
                                    td_css.push_str("background-color:#f8fafc;");
                                }
                                let mut span_attrs = String::new();
                                if let Some(cs) = cell_n
                                    .attr("number-columns-spanned")
                                    .and_then(|v| v.parse::<u32>().ok())
                                    .filter(|&n| n > 1)
                                {
                                    span_attrs.push_str(&format!(" colspan=\"{cs}\""));
                                }
                                if let Some(rs) = cell_n
                                    .attr("number-rows-spanned")
                                    .and_then(|v| v.parse::<u32>().ok())
                                    .filter(|&n| n > 1)
                                {
                                    span_attrs.push_str(&format!(" rowspan=\"{rs}\""));
                                }
                                let mut cell_inner = String::new();
                                render_odt_block_children(
                                    &cell_n.children,
                                    styles,
                                    archive,
                                    cache_path,
                                    None,
                                    &mut cell_inner,
                                    outline,
                                    word_count,
                                );
                                html_out.push_str(&format!(
                                    "<td{span_attrs} style=\"{td_css}\">{cell_inner}</td>"
                                ));
                            }
                        }
                        html_out.push_str("</tr>");
                        is_first_row = false;
                    }
                }
                html_out.push_str("</table>");
            }
            _ => {}
        }
    }
}

pub(super) fn parse_odt_print(
    path: &str,
    image_cache_dir: &str,
    meta: &mut DocumentMetadata,
) -> Result<PrintDocument, OpisError> {
    let file = File::open(path)?;
    let mut archive = ZipArchive::new(BufReader::new(file)).map_err(|e| OpisError::ParseError {
        detail: format!("Invalid ODT archive: {e}"),
    })?;

    if let Some(manifest) = read_zip_entry_string(&mut archive, "META-INF/manifest.xml") {
        if manifest.contains("encryption-data") {
            meta.is_encrypted = true;
            return Err(OpisError::PasswordRequired);
        }
    }
    if let Some(meta_xml) = read_zip_entry_string(&mut archive, "meta.xml") {
        parse_dublin_core(&meta_xml, meta);
    }

    let content_xml =
        read_zip_entry_string(&mut archive, "content.xml").ok_or_else(|| OpisError::ParseError {
            detail: "Missing content.xml in ODT".to_string(),
        })?;

    let mut styles: HashMap<String, OdtStyleDef> = HashMap::new();
    let mut page = OdtPageGeometry::default();
    let mut saw_page_layout = false;

    if let Some(styles_xml) = read_zip_entry_string(&mut archive, "styles.xml") {
        if let Some(sroot) = parse_odt_xml_tree(&styles_xml) {
            collect_odt_styles_and_page(&sroot, &mut styles, &mut page, &mut saw_page_layout);
        }
    }

    let content_root = parse_odt_xml_tree(&content_xml).ok_or_else(|| OpisError::ParseError {
        detail: "Invalid content.xml in ODT".to_string(),
    })?;
    collect_odt_styles_and_page(&content_root, &mut styles, &mut page, &mut saw_page_layout);

    let cache_path = Path::new(image_cache_dir);
    let _ = std::fs::create_dir_all(cache_path);

    let mut html_body = String::new();
    let mut outline: Vec<OutlineItem> = Vec::new();
    let mut word_count = 0u64;

    if let Some(text_root) = find_odt_node(&content_root, "text") {
        render_odt_block_children(
            &text_root.children,
            &styles,
            &mut archive,
            cache_path,
            None,
            &mut html_body,
            &mut outline,
            &mut word_count,
        );
    }

    meta.word_or_row_count = Some(word_count);

    Ok(PrintDocument {
        metadata: meta.clone(),
        html_body,
        page_width_pt: page.width_pt,
        page_height_pt: page.height_pt,
        margin_top_pt: page.margin_top_pt,
        margin_right_pt: page.margin_right_pt,
        margin_bottom_pt: page.margin_bottom_pt,
        margin_left_pt: page.margin_left_pt,
        header_html: None,
        footer_html: None,
        outline,
        image_cache_dir: image_cache_dir.to_string(),
    })
}
