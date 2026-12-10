use std::collections::HashMap;

use super::common::{parse_xml_tree, sanitize_hex_6, XmlNode};

#[derive(Debug, Clone)]
pub(super) struct ThemeInfo {
    pub(super) colors: HashMap<String, (u8, u8, u8)>,
    pub(super) major_font: String,
    pub(super) minor_font: String,
}

impl Default for ThemeInfo {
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
        colors.insert("folHlink".into(), (149, 79, 114));
        Self {
            colors,
            major_font: "Calibri Light".to_string(),
            minor_font: "Calibri".to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct RgbaColor {
    pub(super) r: u8,
    pub(super) g: u8,
    pub(super) b: u8,
    pub(super) a: f32,
}

impl RgbaColor {
    pub(super) fn to_css(self) -> String {
        if self.a >= 0.995 {
            format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
        } else {
            format!(
                "rgba({}, {}, {}, {:.3})",
                self.r,
                self.g,
                self.b,
                self.a.clamp(0.0, 1.0)
            )
        }
    }
}

fn hex_to_rgb(hex: &str) -> Option<(u8, u8, u8)> {
    let h = sanitize_hex_6(hex)?;
    let r = u8::from_str_radix(&h[0..2], 16).ok()?;
    let g = u8::from_str_radix(&h[2..4], 16).ok()?;
    let b = u8::from_str_radix(&h[4..6], 16).ok()?;
    Some((r, g, b))
}

fn rgb_to_hsl(r: u8, g: u8, b: u8) -> (f64, f64, f64) {
    let rf = r as f64 / 255.0;
    let gf = g as f64 / 255.0;
    let bf = b as f64 / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let l = (max + min) / 2.0;
    if (max - min).abs() < 1e-9 {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let h = if (max - rf).abs() < 1e-9 {
        ((gf - bf) / d + if gf < bf { 6.0 } else { 0.0 }) / 6.0
    } else if (max - gf).abs() < 1e-9 {
        ((bf - rf) / d + 2.0) / 6.0
    } else {
        ((rf - gf) / d + 4.0) / 6.0
    };
    (h, s, l)
}

fn hsl_to_rgb(h: f64, s: f64, l: f64) -> (u8, u8, u8) {
    if s <= 1e-9 {
        let v = (l.clamp(0.0, 1.0) * 255.0).round() as u8;
        return (v, v, v);
    }
    let hue2rgb = |p: f64, q: f64, mut t: f64| -> f64 {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        if t < 1.0 / 6.0 {
            return p + (q - p) * 6.0 * t;
        }
        if t < 0.5 {
            return q;
        }
        if t < 2.0 / 3.0 {
            return p + (q - p) * (2.0 / 3.0 - t) * 6.0;
        }
        p
    };
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let r = (hue2rgb(p, q, h + 1.0 / 3.0).clamp(0.0, 1.0) * 255.0).round() as u8;
    let g = (hue2rgb(p, q, h).clamp(0.0, 1.0) * 255.0).round() as u8;
    let b = (hue2rgb(p, q, h - 1.0 / 3.0).clamp(0.0, 1.0) * 255.0).round() as u8;
    (r, g, b)
}

fn preset_color_rgb(name: &str) -> Option<(u8, u8, u8)> {
    match name.to_ascii_lowercase().as_str() {
        "black" => Some((0, 0, 0)),
        "white" => Some((255, 255, 255)),
        "red" => Some((255, 0, 0)),
        "green" => Some((0, 128, 0)),
        "lime" => Some((0, 255, 0)),
        "blue" => Some((0, 0, 255)),
        "yellow" => Some((255, 255, 0)),
        "cyan" | "aqua" => Some((0, 255, 255)),
        "magenta" | "fuchsia" => Some((255, 0, 255)),
        "gray" | "grey" => Some((128, 128, 128)),
        "dkgray" | "dkgrey" | "darkgray" => Some((169, 169, 169)),
        "ltgray" | "ltgrey" | "lightgray" => Some((211, 211, 211)),
        "navy" => Some((0, 0, 128)),
        "orange" => Some((255, 165, 0)),
        "purple" => Some((128, 0, 128)),
        "teal" => Some((0, 128, 128)),
        "maroon" => Some((128, 0, 0)),
        _ => None,
    }
}

fn resolve_scheme_name<'a>(
    raw: &'a str,
    color_map: Option<&'a HashMap<String, String>>,
) -> &'a str {
    let mapped = color_map
        .and_then(|m| m.get(raw))
        .map(|s| s.as_str())
        .unwrap_or(raw);
    match mapped {
        "tx1" => "dk1",
        "bg1" => "lt1",
        "tx2" => "dk2",
        "bg2" => "lt2",
        other => other,
    }
}

pub(super) fn parse_color_from_container(
    container: &XmlNode,
    theme: &ThemeInfo,
    color_map: Option<&HashMap<String, String>>,
    ph_clr: Option<RgbaColor>,
) -> Option<RgbaColor> {
    for child in &container.children {
        let base_rgb: Option<(u8, u8, u8)> = match child.name.as_str() {
            "srgbClr" => child.attr("val").and_then(hex_to_rgb),
            "schemeClr" => child.attr("val").and_then(|v| {
                if v == "phClr" {
                    ph_clr.map(|c| (c.r, c.g, c.b))
                } else {
                    let key = resolve_scheme_name(v, color_map);
                    theme.colors.get(key).copied()
                }
            }),
            "sysClr" => child
                .attr("lastClr")
                .and_then(hex_to_rgb)
                .or_else(|| child.attr("val").and_then(preset_color_rgb)),
            "prstClr" => child.attr("val").and_then(preset_color_rgb),
            _ => None,
        };

        if let Some((mut r, mut g, mut b)) = base_rgb {
            let mut alpha = if child.name == "schemeClr" && child.attr("val") == Some("phClr") {
                ph_clr.map(|c| c.a).unwrap_or(1.0)
            } else {
                1.0f32
            };

            for m in &child.children {
                let val_f = m
                    .attr("val")
                    .and_then(|v| v.parse::<f64>().ok())
                    .map(|v| v / 100000.0);
                let Some(f) = val_f else { continue };
                match m.name.as_str() {
                    "alpha" => alpha = f.clamp(0.0, 1.0) as f32,
                    "lumMod" => {
                        let (h, s, l) = rgb_to_hsl(r, g, b);
                        (r, g, b) = hsl_to_rgb(h, s, (l * f).clamp(0.0, 1.0));
                    }
                    "lumOff" => {
                        let (h, s, l) = rgb_to_hsl(r, g, b);
                        (r, g, b) = hsl_to_rgb(h, s, (l + f).clamp(0.0, 1.0));
                    }
                    "tint" => {
                        let rf = r as f64 * f + 255.0 * (1.0 - f);
                        let gf = g as f64 * f + 255.0 * (1.0 - f);
                        let bf = b as f64 * f + 255.0 * (1.0 - f);
                        r = rf.round().clamp(0.0, 255.0) as u8;
                        g = gf.round().clamp(0.0, 255.0) as u8;
                        b = bf.round().clamp(0.0, 255.0) as u8;
                    }
                    "shade" => {
                        r = (r as f64 * f).round().clamp(0.0, 255.0) as u8;
                        g = (g as f64 * f).round().clamp(0.0, 255.0) as u8;
                        b = (b as f64 * f).round().clamp(0.0, 255.0) as u8;
                    }
                    _ => {}
                }
            }
            return Some(RgbaColor { r, g, b, a: alpha });
        }
    }
    if let Some(sf) = container.child("solidFill") {
        return parse_color_from_container(sf, theme, color_map, ph_clr);
    }
    None
}

pub(super) fn parse_theme(xml: &str) -> ThemeInfo {
    let mut info = ThemeInfo::default();
    let Some(root) = parse_xml_tree(xml) else {
        return info;
    };

    fn walk_theme(node: &XmlNode, info: &mut ThemeInfo) {
        match node.name.as_str() {
            "clrScheme" => {
                for slot in &node.children {
                    for clr in &slot.children {
                        let rgb = match clr.name.as_str() {
                            "srgbClr" => clr.attr("val").and_then(hex_to_rgb),
                            "sysClr" => clr
                                .attr("lastClr")
                                .and_then(hex_to_rgb)
                                .or_else(|| clr.attr("val").and_then(preset_color_rgb)),
                            _ => None,
                        };
                        if let Some(c) = rgb {
                            info.colors.insert(slot.name.clone(), c);
                        }
                    }
                }
            }
            "majorFont" => {
                if let Some(latin) = node.child("latin").and_then(|n| n.attr("typeface")) {
                    if !latin.is_empty() {
                        info.major_font = latin.to_string();
                    }
                }
            }
            "minorFont" => {
                if let Some(latin) = node.child("latin").and_then(|n| n.attr("typeface")) {
                    if !latin.is_empty() {
                        info.minor_font = latin.to_string();
                    }
                }
            }
            _ => {
                for c in &node.children {
                    walk_theme(c, info);
                }
            }
        }
    }
    walk_theme(&root, &mut info);
    info
}

pub(super) fn resolve_pptx_typeface<'a>(raw: &'a str, theme: &'a ThemeInfo) -> &'a str {
    match raw {
        "+mj-lt" => &theme.major_font,
        "+mn-lt" => &theme.minor_font,
        other => other,
    }
}
