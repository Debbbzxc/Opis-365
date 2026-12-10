use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use zip::ZipArchive;

use super::common::{
    extract_zip_media, normalize_zip_rel_path, parse_xml_tree, read_zip_string, XmlNode,
};
use super::shapes::{parse_xfrm, resolve_fill_css, Box2D};
use super::theme::{parse_color_from_container, resolve_pptx_typeface, ThemeInfo};

#[derive(Debug, Clone)]
pub(super) struct RelEntry {
    pub(super) target: String,
    pub(super) rel_type: String,
    pub(super) external: bool,
}

pub(super) fn parse_rels(xml: &str, owner_dir: &str) -> HashMap<String, RelEntry> {
    let mut map = HashMap::new();
    let Some(root) = parse_xml_tree(xml) else {
        return map;
    };
    for rel in root.children_named("Relationship") {
        let Some(id) = rel.attr("Id") else { continue };
        let Some(target) = rel.attr("Target") else {
            continue;
        };
        let rel_type = rel.attr("Type").unwrap_or("").to_string();
        let external = rel.attr("TargetMode") == Some("External");
        let resolved = if external {
            target.to_string()
        } else {
            normalize_zip_rel_path(owner_dir, target)
        };
        map.insert(
            id.to_string(),
            RelEntry {
                target: resolved,
                rel_type,
                external,
            },
        );
    }
    map
}

#[derive(Debug, Clone, Default)]
pub(super) struct PlaceholderStyle {
    pub(super) bounds: Option<Box2D>,
    pub(super) default_font_pt: Option<f32>,
    pub(super) default_bold: Option<bool>,
    pub(super) default_color: Option<String>,
    pub(super) default_align: Option<String>,
    pub(super) default_font_face: Option<String>,
}

#[derive(Debug, Default)]
pub(super) struct PlaceholderTable {
    by_type_idx: HashMap<(String, String), PlaceholderStyle>,
    by_type: HashMap<String, PlaceholderStyle>,
    by_idx: HashMap<String, PlaceholderStyle>,
}

impl PlaceholderTable {
    fn insert(&mut self, ph_type: Option<&str>, ph_idx: Option<&str>, style: PlaceholderStyle) {
        if let (Some(t), Some(i)) = (ph_type, ph_idx) {
            self.by_type_idx
                .entry((t.to_string(), i.to_string()))
                .or_insert_with(|| style.clone());
        }
        if let Some(t) = ph_type {
            self.by_type
                .entry(t.to_string())
                .or_insert_with(|| style.clone());
        }
        if let Some(i) = ph_idx {
            self.by_idx
                .entry(i.to_string())
                .or_insert_with(|| style.clone());
        }
    }

    pub(super) fn lookup(
        &self,
        ph_type: Option<&str>,
        ph_idx: Option<&str>,
    ) -> Option<&PlaceholderStyle> {
        if let (Some(t), Some(i)) = (ph_type, ph_idx) {
            if let Some(s) = self.by_type_idx.get(&(t.to_string(), i.to_string())) {
                return Some(s);
            }
        }
        if let Some(t) = ph_type {
            if let Some(s) = self.by_type.get(t) {
                return Some(s);
            }
        }
        if let Some(i) = ph_idx {
            if let Some(s) = self.by_idx.get(i) {
                return Some(s);
            }
        }
        None
    }
}

fn extract_placeholder_from_sp(
    sp: &XmlNode,
    theme: &ThemeInfo,
    color_map: Option<&HashMap<String, String>>,
) -> Option<(Option<String>, Option<String>, PlaceholderStyle)> {
    let ph = sp
        .child("nvSpPr")
        .and_then(|n| n.child("nvPr"))
        .and_then(|n| n.child("ph"))?;
    let ph_type = ph.attr("type").map(|s| s.to_string());
    let ph_idx = ph.attr("idx").map(|s| s.to_string());

    let bounds = sp
        .child("spPr")
        .and_then(|s| s.child("xfrm"))
        .and_then(parse_xfrm);

    let mut default_font_pt = None;
    let mut default_bold = None;
    let mut default_color = None;
    let mut default_align = None;
    let mut default_font_face = None;

    if let Some(lst_style) = sp.child("txBody").and_then(|tb| tb.child("lstStyle")) {
        if let Some(lvl1) = lst_style.child("lvl1pPr") {
            default_align = lvl1.attr("algn").map(map_pptx_align);
            if let Some(def_rpr) = lvl1.child("defRPr") {
                default_font_pt = def_rpr
                    .attr("sz")
                    .and_then(|v| v.parse::<f32>().ok())
                    .map(|s| s / 100.0);
                default_bold = def_rpr.attr("b").map(|v| v == "1" || v == "true");
                if let Some(c) = parse_color_from_container(def_rpr, theme, color_map, None) {
                    default_color = Some(c.to_css());
                }
                if let Some(tf) = def_rpr.child("latin").and_then(|l| l.attr("typeface")) {
                    default_font_face = Some(resolve_pptx_typeface(tf, theme).to_string());
                }
            }
        }
    }

    Some((
        ph_type,
        ph_idx,
        PlaceholderStyle {
            bounds,
            default_font_pt,
            default_bold,
            default_color,
            default_align,
            default_font_face,
        },
    ))
}

pub(super) fn collect_placeholders(
    root: &XmlNode,
    theme: &ThemeInfo,
    color_map: Option<&HashMap<String, String>>,
    out: &mut PlaceholderTable,
) {
    if let Some(sp_tree) = root.child("cSld").and_then(|c| c.child("spTree")) {
        for sp in sp_tree.children_named("sp") {
            if let Some((pt, pi, st)) = extract_placeholder_from_sp(sp, theme, color_map) {
                out.insert(pt.as_deref(), pi.as_deref(), st);
            }
        }
    }
    if let Some(tx_styles) = root.child("txStyles") {
        let map_style = |node_name: &str, ph_t: &str, out: &mut PlaceholderTable| {
            if let Some(st_node) = tx_styles.child(node_name) {
                if let Some(lvl1) = st_node.child("lvl1pPr") {
                    let mut st = PlaceholderStyle {
                        default_align: lvl1.attr("algn").map(map_pptx_align),
                        ..Default::default()
                    };
                    if let Some(def_rpr) = lvl1.child("defRPr") {
                        st.default_font_pt = def_rpr
                            .attr("sz")
                            .and_then(|v| v.parse::<f32>().ok())
                            .map(|s| s / 100.0);
                        st.default_bold = def_rpr.attr("b").map(|v| v == "1" || v == "true");
                        if let Some(c) = parse_color_from_container(def_rpr, theme, color_map, None)
                        {
                            st.default_color = Some(c.to_css());
                        }
                        if let Some(tf) = def_rpr.child("latin").and_then(|l| l.attr("typeface")) {
                            st.default_font_face =
                                Some(resolve_pptx_typeface(tf, theme).to_string());
                        }
                    }
                    out.insert(Some(ph_t), None, st);
                }
            }
        };
        map_style("titleStyle", "title", out);
        map_style("titleStyle", "ctrTitle", out);
        map_style("bodyStyle", "body", out);
        map_style("bodyStyle", "subTitle", out);
        map_style("otherStyle", "obj", out);
    }
}

pub(super) fn parse_clr_map(root: &XmlNode) -> Option<HashMap<String, String>> {
    let clr_map = root.child("clrMap")?;
    let mut map = HashMap::new();
    for (k, v) in &clr_map.attrs {
        map.insert(k.clone(), v.clone());
    }
    if map.is_empty() {
        None
    } else {
        Some(map)
    }
}

pub(super) fn map_pptx_align(algn: &str) -> String {
    match algn {
        "ctr" => "center".to_string(),
        "r" => "right".to_string(),
        "just" | "justLow" | "dist" => "justify".to_string(),
        _ => "left".to_string(),
    }
}

pub(super) fn resolve_slide_background(
    csld: &XmlNode,
    rels: &HashMap<String, RelEntry>,
    archive: &mut ZipArchive<BufReader<File>>,
    cache_path: &Path,
    theme: &ThemeInfo,
    color_map: Option<&HashMap<String, String>>,
) -> Option<String> {
    let bg = csld.child("bg")?;
    if let Some(bg_pr) = bg.child("bgPr") {
        if let Some(blip_fill) = bg_pr.child("blipFill") {
            if let Some(rid) = blip_fill.child("blip").and_then(|b| b.attr("embed")) {
                if let Some(rel) = rels.get(rid) {
                    if let Some(media) = extract_zip_media(archive, &rel.target, cache_path) {
                        return Some(format!(
                            "url('{}') center/cover no-repeat #FFFFFF",
                            media.web_file_name
                        ));
                    }
                }
            }
        }
        if let Some(fill) = resolve_fill_css(bg_pr, theme, color_map, None) {
            if fill != "transparent" {
                return Some(fill);
            }
        }
    }
    if let Some(bg_ref) = bg.child("bgRef") {
        if let Some(c) = parse_color_from_container(bg_ref, theme, color_map, None) {
            return Some(c.to_css());
        }
    }
    None
}

pub(super) fn fallback_placeholder_style(
    ph_type: Option<&str>,
    slide_w: f64,
    slide_h: f64,
) -> PlaceholderStyle {
    match ph_type {
        Some("title") | Some("ctrTitle") => PlaceholderStyle {
            bounds: Some(Box2D {
                x: slide_w * 0.06,
                y: slide_h * 0.05,
                w: slide_w * 0.88,
                h: slide_h * 0.16,
                ..Default::default()
            }),
            default_font_pt: Some(34.0),
            default_bold: Some(true),
            default_color: None,
            default_align: None,
            default_font_face: None,
        },
        Some("subTitle") => PlaceholderStyle {
            bounds: Some(Box2D {
                x: slide_w * 0.10,
                y: slide_h * 0.45,
                w: slide_w * 0.80,
                h: slide_h * 0.25,
                ..Default::default()
            }),
            default_font_pt: Some(20.0),
            default_bold: Some(false),
            default_color: None,
            default_align: None,
            default_font_face: None,
        },
        Some("body") | Some("obj") => PlaceholderStyle {
            bounds: Some(Box2D {
                x: slide_w * 0.06,
                y: slide_h * 0.24,
                w: slide_w * 0.88,
                h: slide_h * 0.66,
                ..Default::default()
            }),
            default_font_pt: Some(18.0),
            default_bold: Some(false),
            default_color: None,
            default_align: None,
            default_font_face: None,
        },
        _ => PlaceholderStyle {
            bounds: Some(Box2D {
                x: slide_w * 0.06,
                y: slide_h * 0.20,
                w: slide_w * 0.88,
                h: slide_h * 0.65,
                ..Default::default()
            }),
            default_font_pt: Some(16.0),
            default_bold: Some(false),
            default_color: None,
            default_align: None,
            default_font_face: None,
        },
    }
}

pub(super) fn load_layout_and_master(
    archive: &mut ZipArchive<BufReader<File>>,
    layout_path: Option<&str>,
) -> (
    Option<XmlNode>,
    HashMap<String, RelEntry>,
    Option<XmlNode>,
    HashMap<String, RelEntry>,
) {
    let Some(lp) = layout_path else {
        return (None, HashMap::new(), None, HashMap::new());
    };
    let l_dir = Path::new(lp)
        .parent()
        .and_then(|d| d.to_str())
        .unwrap_or("ppt/slideLayouts");
    let l_name = Path::new(lp)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("");
    let l_rels_path = format!("{l_dir}/_rels/{l_name}.rels");
    let l_rels = read_zip_string(archive, &l_rels_path)
        .map(|x| parse_rels(&x, l_dir))
        .unwrap_or_default();
    let l_root = read_zip_string(archive, lp).and_then(|x| parse_xml_tree(&x));

    let master_path = l_rels
        .values()
        .find(|r| r.rel_type.ends_with("/slideMaster"))
        .map(|r| r.target.clone());

    let (m_root, m_rels) = if let Some(mp) = master_path {
        let m_dir = Path::new(&mp)
            .parent()
            .and_then(|d| d.to_str())
            .unwrap_or("ppt/slideMasters");
        let m_name = Path::new(&mp)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("");
        let m_rels_path = format!("{m_dir}/_rels/{m_name}.rels");
        let mr_map = read_zip_string(archive, &m_rels_path)
            .map(|x| parse_rels(&x, m_dir))
            .unwrap_or_default();
        let mr = read_zip_string(archive, &mp).and_then(|x| parse_xml_tree(&x));
        (mr, mr_map)
    } else {
        (None, HashMap::new())
    };

    (l_root, l_rels, m_root, m_rels)
}
