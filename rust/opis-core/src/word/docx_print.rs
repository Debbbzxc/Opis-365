use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use quick_xml::events::Event;
use quick_xml::Reader;
use zip::ZipArchive;

use crate::detect::is_ole_cfb_file;
use crate::model::{DocumentMetadata, OpisError, PrintDocument};

use super::docx_render::{
    render_docx_notes_map, render_docx_xml_fragment, render_docx_xml_sections,
};
use super::docx_styles::{parse_docx_styles, parse_docx_theme};
use super::html::escape_html;
use super::{attr_value, local_name, parse_dublin_core, read_zip_entry_string};

#[derive(Clone, Default)]
pub(super) struct NumLevelDef {
    pub(super) num_fmt: String,
    pub(super) lvl_text: String,
    pub(super) indent_left_pt: Option<f32>,
    pub(super) indent_first_pt: Option<f32>,
}

#[derive(Default)]
pub(super) struct DocxNumbering {
    pub(super) num_to_abstract: HashMap<String, String>,
    pub(super) levels: HashMap<(String, u8), NumLevelDef>,
}

fn parse_docx_numbering(xml: &str) -> DocxNumbering {
    let mut out = DocxNumbering::default();
    let mut r = Reader::from_str(xml);
    let mut cur_abs: Option<String> = None;
    let mut cur_ilvl: Option<u8> = None;
    let mut cur_def = NumLevelDef::default();
    let mut cur_num_id: Option<String> = None;
    let mut in_lvl_ppr = false;

    loop {
        match r.read_event() {
            Ok(Event::Start(ref e)) => {
                let ln = local_name(e.name().as_ref()).to_vec();
                match ln.as_slice() {
                    b"abstractNum" => cur_abs = attr_value(e, b"abstractNumId"),
                    b"lvl" if cur_abs.is_some() => {
                        cur_ilvl = attr_value(e, b"ilvl").and_then(|v| v.parse::<u8>().ok());
                        cur_def = NumLevelDef::default();
                    }
                    b"pPr" if cur_abs.is_some() && cur_ilvl.is_some() => {
                        in_lvl_ppr = true;
                    }
                    b"ind" if in_lvl_ppr => {
                        if let Some(v) = attr_value(e, b"left").or_else(|| attr_value(e, b"start")) {
                            if let Ok(tw) = v.parse::<f32>() {
                                cur_def.indent_left_pt = Some(tw / 20.0);
                            }
                        }
                        if let Some(v) = attr_value(e, b"firstLine") {
                            if let Ok(tw) = v.parse::<f32>() {
                                cur_def.indent_first_pt = Some(tw / 20.0);
                            }
                        } else if let Some(v) = attr_value(e, b"hanging") {
                            if let Ok(tw) = v.parse::<f32>() {
                                cur_def.indent_first_pt = Some(-tw / 20.0);
                            }
                        }
                    }
                    b"num" => cur_num_id = attr_value(e, b"numId"),
                    _ => {}
                }
            }
            Ok(Event::Empty(ref e)) => {
                let ln = local_name(e.name().as_ref()).to_vec();
                match ln.as_slice() {
                    b"numFmt" if cur_abs.is_some() && cur_ilvl.is_some() => {
                        if let Some(v) = attr_value(e, b"val") {
                            cur_def.num_fmt = v;
                        }
                    }
                    b"lvlText" if cur_abs.is_some() && cur_ilvl.is_some() => {
                        if let Some(v) = attr_value(e, b"val") {
                            cur_def.lvl_text = v;
                        }
                    }
                    b"ind" if in_lvl_ppr => {
                        if let Some(v) = attr_value(e, b"left").or_else(|| attr_value(e, b"start")) {
                            if let Ok(tw) = v.parse::<f32>() {
                                cur_def.indent_left_pt = Some(tw / 20.0);
                            }
                        }
                        if let Some(v) = attr_value(e, b"firstLine") {
                            if let Ok(tw) = v.parse::<f32>() {
                                cur_def.indent_first_pt = Some(tw / 20.0);
                            }
                        } else if let Some(v) = attr_value(e, b"hanging") {
                            if let Ok(tw) = v.parse::<f32>() {
                                cur_def.indent_first_pt = Some(-tw / 20.0);
                            }
                        }
                    }
                    b"abstractNumId" if cur_num_id.is_some() => {
                        if let (Some(nid), Some(aid)) = (cur_num_id.as_ref(), attr_value(e, b"val")) {
                            out.num_to_abstract.insert(nid.clone(), aid);
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::End(ref e)) => {
                let ln = local_name(e.name().as_ref()).to_vec();
                match ln.as_slice() {
                    b"pPr" => in_lvl_ppr = false,
                    b"lvl" => {
                        in_lvl_ppr = false;
                        if let (Some(aid), Some(ilvl)) = (cur_abs.as_ref(), cur_ilvl.take()) {
                            out.levels
                                .insert((aid.clone(), ilvl), std::mem::take(&mut cur_def));
                        }
                    }
                    b"abstractNum" => cur_abs = None,
                    b"num" => cur_num_id = None,
                    _ => {}
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    out
}

fn to_roman(mut n: u32, upper: bool) -> String {
    let table = [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    let mut s = String::new();
    for (v, sym) in table {
        while n >= v {
            s.push_str(sym);
            n -= v;
        }
    }
    if upper {
        s
    } else {
        s.to_ascii_lowercase()
    }
}

fn to_alpha(n: u32, upper: bool) -> String {
    let idx = n.saturating_sub(1) % 26;
    let base = if upper { b'A' } else { b'a' };
    ((base + idx as u8) as char).to_string()
}

pub(super) fn format_list_marker(num_fmt: &str, lvl_text: &str, count: u32) -> String {
    if num_fmt == "bullet" || num_fmt.is_empty() {
        let trimmed = lvl_text.trim();
        if trimmed == "\u{F0A7}" || trimmed == "▪" {
            return "▪".to_string();
        } else if trimmed == "o" || trimmed == "\u{F06F}" || trimmed == "◦" {
            return "◦".to_string();
        } else if !trimmed.is_empty()
            && trimmed
                .chars()
                .all(|c| !c.is_control() && (c as u32) < 0xE000)
        {
            return trimmed.to_string();
        }
        return "•".to_string();
    }

    let formatted_num = match num_fmt {
        "lowerLetter" => to_alpha(count, false),
        "upperLetter" => to_alpha(count, true),
        "lowerRoman" => to_roman(count, false),
        "upperRoman" => to_roman(count, true),
        _ => count.to_string(),
    };

    if lvl_text.contains('%') {
        let mut out = String::new();
        let mut chars = lvl_text.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '%' && chars.peek().is_some_and(|n| n.is_ascii_digit()) {
                chars.next();
                out.push_str(&formatted_num);
            } else {
                out.push(c);
            }
        }
        out
    } else {
        format!("{formatted_num}.")
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum DocxRelKind {
    Image,
    Hyperlink,
    Header,
    Footer,
    Other,
}

fn parse_docx_rels(xml: &str) -> HashMap<String, (String, DocxRelKind)> {
    let mut map = HashMap::new();
    let mut reader = Reader::from_str(xml);
    loop {
        match reader.read_event() {
            Ok(Event::Empty(ref e)) | Ok(Event::Start(ref e)) => {
                if local_name(e.name().as_ref()) == b"Relationship" {
                    let id = attr_value(e, b"Id").unwrap_or_default();
                    let target = attr_value(e, b"Target").unwrap_or_default();
                    let rel_type = attr_value(e, b"Type").unwrap_or_default();
                    let kind = if rel_type.ends_with("/image") {
                        DocxRelKind::Image
                    } else if rel_type.ends_with("/hyperlink") {
                        DocxRelKind::Hyperlink
                    } else if rel_type.ends_with("/header") {
                        DocxRelKind::Header
                    } else if rel_type.ends_with("/footer") {
                        DocxRelKind::Footer
                    } else {
                        DocxRelKind::Other
                    };
                    if !id.is_empty() && !target.is_empty() {
                        map.insert(id, (target, kind));
                    }
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    map
}

#[derive(Clone)]
pub(super) struct DocxPageSetup {
    pub(super) width_pt: f32,
    pub(super) height_pt: f32,
    pub(super) orient_landscape: bool,
    pub(super) margin_top_pt: f32,
    pub(super) margin_right_pt: f32,
    pub(super) margin_bottom_pt: f32,
    pub(super) margin_left_pt: f32,
    pub(super) header_dist_pt: f32,
    pub(super) footer_dist_pt: f32,
    pub(super) title_pg: bool,
    pub(super) header_rid: Option<String>,
    pub(super) header_first_rid: Option<String>,
    pub(super) footer_rid: Option<String>,
    pub(super) footer_first_rid: Option<String>,
    pub(super) pg_bdr_top: Option<String>,
    pub(super) pg_bdr_right: Option<String>,
    pub(super) pg_bdr_bottom: Option<String>,
    pub(super) pg_bdr_left: Option<String>,
}

impl Default for DocxPageSetup {
    fn default() -> Self {
        Self {
            width_pt: 612.0,
            height_pt: 792.0,
            orient_landscape: false,
            margin_top_pt: 72.0,
            margin_right_pt: 72.0,
            margin_bottom_pt: 72.0,
            margin_left_pt: 72.0,
            header_dist_pt: 36.0,
            footer_dist_pt: 36.0,
            title_pg: false,
            header_rid: None,
            header_first_rid: None,
            footer_rid: None,
            footer_first_rid: None,
            pg_bdr_top: None,
            pg_bdr_right: None,
            pg_bdr_bottom: None,
            pg_bdr_left: None,
        }
    }
}

pub(super) fn parse_docx_print(
    path: &str,
    image_cache_dir: &str,
    meta: &mut DocumentMetadata,
) -> Result<PrintDocument, OpisError> {
    let p = Path::new(path);
    if is_ole_cfb_file(p) {
        meta.is_encrypted = true;
        return Err(OpisError::PasswordRequired);
    }

    let file = File::open(p)?;
    let mut archive = ZipArchive::new(BufReader::new(file)).map_err(|e| OpisError::ParseError {
        detail: format!("Invalid DOCX archive: {e}"),
    })?;

    if let Some(core_xml) = read_zip_entry_string(&mut archive, "docProps/core.xml") {
        parse_dublin_core(&core_xml, meta);
    }

    let theme = read_zip_entry_string(&mut archive, "word/theme/theme1.xml")
        .map(|x| parse_docx_theme(&x))
        .unwrap_or_default();

    let numbering = read_zip_entry_string(&mut archive, "word/numbering.xml")
        .map(|x| parse_docx_numbering(&x))
        .unwrap_or_default();

    let rels = read_zip_entry_string(&mut archive, "word/_rels/document.xml.rels")
        .map(|x| parse_docx_rels(&x))
        .unwrap_or_default();

    let styles = read_zip_entry_string(&mut archive, "word/styles.xml")
        .map(|x| parse_docx_styles(&x, &theme))
        .unwrap_or_else(|| parse_docx_styles("", &theme));

    let doc_xml =
        read_zip_entry_string(&mut archive, "word/document.xml").ok_or_else(|| {
            OpisError::ParseError {
                detail: "Missing word/document.xml".to_string(),
            }
        })?;

    let cache_path = Path::new(image_cache_dir);
    let _ = std::fs::create_dir_all(cache_path);

    let mut load_notes = |xml_path: &str, rels_path: &str, item_tag: &[u8]| -> HashMap<String, String> {
        let Some(n_xml) = read_zip_entry_string(&mut archive, xml_path) else {
            return HashMap::new();
        };
        let mut merged_rels = rels.clone();
        if let Some(nr_xml) = read_zip_entry_string(&mut archive, rels_path) {
            for (k, v) in parse_docx_rels(&nr_xml) {
                merged_rels.insert(k, v);
            }
        }
        render_docx_notes_map(
            &n_xml,
            item_tag,
            &styles,
            &theme,
            &numbering,
            &merged_rels,
            &mut archive,
            cache_path,
        )
    };

    let footnotes = load_notes(
        "word/footnotes.xml",
        "word/_rels/footnotes.xml.rels",
        b"footnote",
    );
    let endnotes = load_notes(
        "word/endnotes.xml",
        "word/_rels/endnotes.xml.rels",
        b"endnote",
    );

    let (mut sections, outline, word_count, doc_bg_hex) = render_docx_xml_sections(
        &doc_xml,
        &styles,
        &theme,
        &numbering,
        &rels,
        &footnotes,
        &endnotes,
        &mut archive,
        cache_path,
    )?;

    let mut load_part = |rid_opt: &Option<String>, expected: DocxRelKind| -> Option<String> {
        let rid = rid_opt.as_ref()?;
        let (target, kind) = rels.get(rid)?;
        if *kind != expected {
            return None;
        }
        let zip_path = if target.starts_with("word/") {
            target.clone()
        } else {
            format!("word/{}", target.trim_start_matches('/'))
        };
        let xml = read_zip_entry_string(&mut archive, &zip_path)?;
        let part_file = Path::new(&zip_path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("");
        let part_rels_path = format!("word/_rels/{part_file}.rels");
        let mut merged_rels = rels.clone();
        if let Some(pr_xml) = read_zip_entry_string(&mut archive, &part_rels_path) {
            for (k, v) in parse_docx_rels(&pr_xml) {
                merged_rels.insert(k, v);
            }
        }
        let part_html = render_docx_xml_fragment(
            &xml,
            &styles,
            &theme,
            &numbering,
            &merged_rels,
            &mut archive,
            cache_path,
        )
        .ok()?;
        let trimmed = part_html.trim().to_string();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        }
    };

    // Carry forward default headers/footers across sections when linked-to-previous (omitted)
    let mut prev_hdr: Option<String> = None;
    let mut prev_ftr: Option<String> = None;
    for sec in &mut sections {
        if sec.page_setup.header_rid.is_none() {
            sec.page_setup.header_rid = prev_hdr.clone();
        } else {
            prev_hdr = sec.page_setup.header_rid.clone();
        }
        if sec.page_setup.footer_rid.is_none() {
            sec.page_setup.footer_rid = prev_ftr.clone();
        } else {
            prev_ftr = sec.page_setup.footer_rid.clone();
        }
    }

    let first_setup = sections
        .first()
        .map(|s| s.page_setup.clone())
        .unwrap_or_default();

    let top_header_html = load_part(
        first_setup
            .header_rid
            .as_ref()
            .map_or(&first_setup.header_first_rid, |_| &first_setup.header_rid),
        DocxRelKind::Header,
    );
    let top_footer_html = load_part(
        first_setup
            .footer_rid
            .as_ref()
            .map_or(&first_setup.footer_first_rid, |_| &first_setup.footer_rid),
        DocxRelKind::Footer,
    );

    let mut html_body = String::new();
    for sec in &sections {
        let ps = &sec.page_setup;
        let mut templates = String::new();
        if let Some(h) = load_part(&ps.header_rid, DocxRelKind::Header) {
            templates.push_str(&format!("<template class=\"sec-hdr\">{h}</template>"));
        }
        if ps.title_pg {
            if let Some(hf) = load_part(&ps.header_first_rid, DocxRelKind::Header) {
                templates.push_str(&format!("<template class=\"sec-hdr-first\">{hf}</template>"));
            }
        }
        if let Some(f) = load_part(&ps.footer_rid, DocxRelKind::Footer) {
            templates.push_str(&format!("<template class=\"sec-ftr\">{f}</template>"));
        }
        if ps.title_pg {
            if let Some(ff) = load_part(&ps.footer_first_rid, DocxRelKind::Footer) {
                templates.push_str(&format!("<template class=\"sec-ftr-first\">{ff}</template>"));
            }
        }
        let title_pg_flag = if ps.title_pg { 1 } else { 0 };
        let mut extra_attrs = String::new();
        if let Some(ref bg) = doc_bg_hex {
            extra_attrs.push_str(&format!(" data-page-bg=\"{}\"", escape_html(bg)));
        }
        if let Some(ref b) = ps.pg_bdr_top {
            extra_attrs.push_str(&format!(" data-page-bdr-top=\"{}\"", escape_html(b)));
        }
        if let Some(ref b) = ps.pg_bdr_right {
            extra_attrs.push_str(&format!(" data-page-bdr-right=\"{}\"", escape_html(b)));
        }
        if let Some(ref b) = ps.pg_bdr_bottom {
            extra_attrs.push_str(&format!(" data-page-bdr-bottom=\"{}\"", escape_html(b)));
        }
        if let Some(ref b) = ps.pg_bdr_left {
            extra_attrs.push_str(&format!(" data-page-bdr-left=\"{}\"", escape_html(b)));
        }
        html_body.push_str(&format!(
            "<section class=\"doc-section\" data-w=\"{:.1}\" data-h=\"{:.1}\" data-mt=\"{:.1}\" data-mr=\"{:.1}\" data-mb=\"{:.1}\" data-ml=\"{:.1}\" data-hdr-dist=\"{:.1}\" data-ftr-dist=\"{:.1}\" data-title-pg=\"{}\"{extra_attrs}>{templates}{}</section>",
            ps.width_pt,
            ps.height_pt,
            ps.margin_top_pt,
            ps.margin_right_pt,
            ps.margin_bottom_pt,
            ps.margin_left_pt,
            ps.header_dist_pt,
            ps.footer_dist_pt,
            title_pg_flag,
            sec.body_html
        ));
    }

    meta.word_or_row_count = Some(word_count);

    Ok(PrintDocument {
        metadata: meta.clone(),
        html_body,
        page_width_pt: first_setup.width_pt,
        page_height_pt: first_setup.height_pt,
        margin_top_pt: first_setup.margin_top_pt,
        margin_right_pt: first_setup.margin_right_pt,
        margin_bottom_pt: first_setup.margin_bottom_pt,
        margin_left_pt: first_setup.margin_left_pt,
        header_html: top_header_html,
        footer_html: top_footer_html,
        outline,
        image_cache_dir: image_cache_dir.to_string(),
    })
}
