use std::collections::HashMap;

use super::common::{emu_to_pt_f64, XmlNode};
use super::theme::{parse_color_from_container, RgbaColor, ThemeInfo};

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Box2D {
    pub(super) x: f64,
    pub(super) y: f64,
    pub(super) w: f64,
    pub(super) h: f64,
    pub(super) rot_deg: f64,
    pub(super) flip_h: bool,
    pub(super) flip_v: bool,
}

pub(super) fn parse_xfrm(xfrm: &XmlNode) -> Option<Box2D> {
    let off = xfrm.child("off");
    let ext = xfrm.child("ext");
    if off.is_none() && ext.is_none() {
        return None;
    }
    let x = off
        .and_then(|o| o.attr("x"))
        .and_then(|v| v.parse::<f64>().ok())
        .map(emu_to_pt_f64)
        .unwrap_or(0.0);
    let y = off
        .and_then(|o| o.attr("y"))
        .and_then(|v| v.parse::<f64>().ok())
        .map(emu_to_pt_f64)
        .unwrap_or(0.0);
    let w = ext
        .and_then(|e| e.attr("cx"))
        .and_then(|v| v.parse::<f64>().ok())
        .map(emu_to_pt_f64)
        .unwrap_or(0.0);
    let h = ext
        .and_then(|e| e.attr("cy"))
        .and_then(|v| v.parse::<f64>().ok())
        .map(emu_to_pt_f64)
        .unwrap_or(0.0);
    let rot_deg = xfrm
        .attr("rot")
        .and_then(|v| v.parse::<f64>().ok())
        .map(|r| r / 60000.0)
        .unwrap_or(0.0);
    let flip_h = xfrm.attr("flipH") == Some("1") || xfrm.attr("flipH") == Some("true");
    let flip_v = xfrm.attr("flipV") == Some("1") || xfrm.attr("flipV") == Some("true");
    Some(Box2D {
        x,
        y,
        w,
        h,
        rot_deg,
        flip_h,
        flip_v,
    })
}

pub(super) fn transform_box_in_group(
    b: Box2D,
    parent_x: f64,
    parent_y: f64,
    scale_x: f64,
    scale_y: f64,
    ch_off_x: f64,
    ch_off_y: f64,
) -> Box2D {
    Box2D {
        x: parent_x + (b.x - ch_off_x) * scale_x,
        y: parent_y + (b.y - ch_off_y) * scale_y,
        w: b.w * scale_x,
        h: b.h * scale_y,
        rot_deg: b.rot_deg,
        flip_h: b.flip_h,
        flip_v: b.flip_v,
    }
}

pub(super) fn resolve_fill_css(
    sp_pr: &XmlNode,
    theme: &ThemeInfo,
    color_map: Option<&HashMap<String, String>>,
    ph_clr: Option<RgbaColor>,
) -> Option<String> {
    if sp_pr.child("noFill").is_some() {
        return Some("transparent".to_string());
    }
    if let Some(sf) = sp_pr.child("solidFill") {
        if let Some(c) = parse_color_from_container(sf, theme, color_map, ph_clr) {
            return Some(c.to_css());
        }
    }
    if let Some(gf) = sp_pr.child("gradFill") {
        if let Some(gs_lst) = gf.child("gsLst") {
            let mut stops: Vec<(f32, String)> = Vec::new();
            for gs in gs_lst.children_named("gs") {
                let pos = gs
                    .attr("pos")
                    .and_then(|v| v.parse::<f32>().ok())
                    .map(|p| (p / 1000.0).clamp(0.0, 100.0))
                    .unwrap_or(0.0);
                if let Some(c) = parse_color_from_container(gs, theme, color_map, ph_clr) {
                    stops.push((pos, c.to_css()));
                }
            }
            if !stops.is_empty() {
                stops.sort_by(|a, b| a.0.total_cmp(&b.0));
                let angle_deg = gf
                    .child("lin")
                    .and_then(|l| l.attr("ang"))
                    .and_then(|v| v.parse::<f32>().ok())
                    .map(|a| (a / 60000.0 + 90.0) % 360.0)
                    .unwrap_or(180.0);
                let stop_strs: Vec<String> = stops
                    .iter()
                    .map(|(p, c)| format!("{c} {p:.1}%"))
                    .collect();
                return Some(format!(
                    "linear-gradient({angle_deg:.1}deg, {})",
                    stop_strs.join(", ")
                ));
            }
        }
    }
    None
}

pub(super) fn parse_pptx_stroke(
    ln: Option<&XmlNode>,
    theme: &ThemeInfo,
    color_map: Option<&HashMap<String, String>>,
    ln_ref_color: Option<RgbaColor>,
) -> (f64, Option<String>, &'static str) {
    let Some(ln) = ln else {
        return (0.0, ln_ref_color.map(|c| c.to_css()), "solid");
    };
    if ln.child("noFill").is_some() {
        return (0.0, None, "solid");
    }
    let w_pt = ln
        .attr("w")
        .and_then(|v| v.parse::<f64>().ok())
        .map(emu_to_pt_f64)
        .unwrap_or(1.0);
    let color = parse_color_from_container(ln, theme, color_map, ln_ref_color)
        .or(ln_ref_color)
        .map(|c| c.to_css());
    let dash = match ln.child("prstDash").and_then(|d| d.attr("val")) {
        Some("dot") | Some("sysDot") => "dotted",
        Some("dash") | Some("lgDash") | Some("sysDash") | Some("dashDot") | Some("lgDashDot") => {
            "dashed"
        }
        _ => "solid",
    };
    (w_pt, color, dash)
}

pub(super) fn build_transform_css(rot_deg: f64, flip_h: bool, flip_v: bool) -> String {
    let mut parts = Vec::new();
    if rot_deg.abs() > 0.05 {
        parts.push(format!("rotate({rot_deg:.2}deg)"));
    }
    if flip_h {
        parts.push("scaleX(-1)".to_string());
    }
    if flip_v {
        parts.push("scaleY(-1)".to_string());
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!("transform:{};transform-origin:center center;", parts.join(" "))
    }
}

pub(super) fn build_tx_box_layout_css(tx_body: Option<&XmlNode>) -> String {
    let body_pr = tx_body.and_then(|tb| tb.child("bodyPr"));
    let l_ins = body_pr
        .and_then(|b| b.attr("lIns"))
        .and_then(|v| v.parse::<f64>().ok())
        .map(emu_to_pt_f64)
        .unwrap_or(7.2);
    let r_ins = body_pr
        .and_then(|b| b.attr("rIns"))
        .and_then(|v| v.parse::<f64>().ok())
        .map(emu_to_pt_f64)
        .unwrap_or(7.2);
    let t_ins = body_pr
        .and_then(|b| b.attr("tIns"))
        .and_then(|v| v.parse::<f64>().ok())
        .map(emu_to_pt_f64)
        .unwrap_or(3.6);
    let b_ins = body_pr
        .and_then(|b| b.attr("bIns"))
        .and_then(|v| v.parse::<f64>().ok())
        .map(emu_to_pt_f64)
        .unwrap_or(3.6);
    let justify = match body_pr.and_then(|b| b.attr("anchor")) {
        Some("ctr") => "center",
        Some("b") => "flex-end",
        _ => "flex-start",
    };
    let wrap = if body_pr.and_then(|b| b.attr("wrap")) == Some("none") {
        "white-space:nowrap;"
    } else {
        ""
    };
    format!(
        "display:flex;flex-direction:column;justify-content:{justify};padding:{t_ins:.1}pt {r_ins:.1}pt {b_ins:.1}pt {l_ins:.1}pt;{wrap}"
    )
}

pub(super) fn is_svg_preset_shape(prst: &str) -> bool {
    matches!(
        prst,
        "triangle"
            | "rtTriangle"
            | "diamond"
            | "parallelogram"
            | "trapezoid"
            | "pentagon"
            | "hexagon"
            | "octagon"
            | "rightArrow"
            | "leftArrow"
            | "upArrow"
            | "downArrow"
            | "chevron"
            | "star5"
            | "homePlate"
    )
}

pub(super) fn render_svg_line(
    rect: Box2D,
    stroke_w_pt: f64,
    stroke_color: &str,
    stroke_dash: &str,
    html_out: &mut String,
) {
    let w = rect.w.max(1.0);
    let h = rect.h.max(1.0);
    let pad = stroke_w_pt.max(1.0);
    let (x1, y1, x2, y2) = match (rect.flip_h, rect.flip_v) {
        (false, false) => (0.0, 0.0, w, h),
        (true, false) => (w, 0.0, 0.0, h),
        (false, true) => (0.0, h, w, 0.0),
        (true, true) => (w, h, 0.0, 0.0),
    };
    let dash_attr = match stroke_dash {
        "dashed" => format!(
            " stroke-dasharray=\"{:.1},{:.1}\"",
            stroke_w_pt * 4.0,
            stroke_w_pt * 2.5
        ),
        "dotted" => format!(
            " stroke-dasharray=\"{:.1},{:.1}\"",
            stroke_w_pt,
            stroke_w_pt * 2.0
        ),
        _ => String::new(),
    };
    let rot_css = if rect.rot_deg.abs() > 0.05 {
        format!(
            "transform:rotate({:.2}deg);transform-origin:center center;",
            rect.rot_deg
        )
    } else {
        String::new()
    };
    html_out.push_str(&format!(
        "<svg class=\"s-el\" style=\"left:{:.2}pt;top:{:.2}pt;width:{:.2}pt;height:{:.2}pt;overflow:visible;{}\" viewBox=\"{:.2} {:.2} {:.2} {:.2}\"><line x1=\"{x1:.2}\" y1=\"{y1:.2}\" x2=\"{x2:.2}\" y2=\"{y2:.2}\" stroke=\"{stroke_color}\" stroke-width=\"{stroke_w_pt:.2}\" stroke-linecap=\"round\"{dash_attr}/></svg>",
        rect.x, rect.y, w.max(pad * 2.0), h.max(pad * 2.0), rot_css, 0.0, 0.0, w, h
    ));
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_svg_preset_shape(
    prst: &str,
    rect: Box2D,
    fill: &str,
    stroke_w_pt: f64,
    stroke_color: Option<&str>,
    stroke_dash: &str,
    transform_css: &str,
    text_html: &str,
    tx_body: Option<&XmlNode>,
    html_out: &mut String,
) {
    let points = match prst {
        "triangle" => "50,2 98,98 2,98",
        "rtTriangle" => "2,2 98,98 2,98",
        "diamond" => "50,2 98,50 50,98 2,50",
        "parallelogram" => "20,2 98,2 80,98 2,98",
        "trapezoid" => "20,2 80,2 98,98 2,98",
        "pentagon" => "50,2 98,38 80,98 20,98 2,38",
        "hexagon" => "25,2 75,2 98,50 75,98 25,98 2,50",
        "octagon" => "30,2 70,2 98,30 98,70 70,98 30,98 2,70 2,30",
        "rightArrow" => "2,28 64,28 64,6 98,50 64,94 64,72 2,72",
        "leftArrow" => "98,28 36,28 36,6 2,50 36,94 36,72 98,72",
        "upArrow" => "50,2 94,38 72,38 72,98 28,98 28,38 6,38",
        "downArrow" => "28,2 72,2 72,62 94,62 50,98 6,62 28,62",
        "chevron" => "2,2 72,2 98,50 72,98 2,98 28,50",
        "homePlate" => "2,2 76,2 98,50 76,98 2,98",
        "star5" => "50,2 62,36 98,36 69,58 80,94 50,72 20,94 31,58 2,36 38,36",
        _ => "2,2 98,2 98,98 2,98",
    };
    let sc = stroke_color.unwrap_or("none");
    let sw = if stroke_color.is_some() {
        stroke_w_pt.max(0.75)
    } else {
        0.0
    };
    let dash_attr = match stroke_dash {
        "dashed" => " stroke-dasharray=\"5,3\"",
        "dotted" => " stroke-dasharray=\"1.5,2\"",
        _ => "",
    };
    let box_align_css = build_tx_box_layout_css(tx_body);
    html_out.push_str(&format!(
        "<div class=\"s-el\" style=\"left:{:.2}pt;top:{:.2}pt;width:{:.2}pt;height:{:.2}pt;{}\"><svg style=\"position:absolute;inset:0;width:100%;height:100%;\" viewBox=\"0 0 100 100\" preserveAspectRatio=\"none\"><polygon points=\"{points}\" fill=\"{fill}\" stroke=\"{sc}\" stroke-width=\"{sw:.2}\" vector-effect=\"non-scaling-stroke\"{dash_attr}/></svg><div style=\"position:relative;width:100%;height:100%;{}\">{}</div></div>",
        rect.x, rect.y, rect.w.max(1.0), rect.h.max(1.0), transform_css, box_align_css, text_html
    ));
}
