use std::path::Path;

use crate::model::{DocBlock, OutlineItem, PrintDocument, TextRun, WordDocument};

use super::plain_text_from_runs;

pub(super) fn escape_html(s: &str) -> String {
    crate::sanitize::escape_html(s)
}

pub(super) fn sanitize_hex_color(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_start_matches('#');
    if trimmed.eq_ignore_ascii_case("auto") || trimmed.eq_ignore_ascii_case("none") {
        return None;
    }
    if trimmed.len() == 6 && trimmed.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(format!("#{trimmed}"))
    } else {
        None
    }
}

pub(super) fn highlight_to_hex(name: &str) -> Option<&'static str> {
    match name.to_ascii_lowercase().as_str() {
        "yellow" => Some("#FFFF00"),
        "green" => Some("#00FF00"),
        "cyan" => Some("#00FFFF"),
        "magenta" => Some("#FF00FF"),
        "blue" => Some("#0000FF"),
        "red" => Some("#FF0000"),
        "darkblue" => Some("#00008B"),
        "darkcyan" => Some("#008B8B"),
        "darkgreen" => Some("#006400"),
        "darkmagenta" => Some("#8B008B"),
        "darkred" => Some("#8B0000"),
        "darkyellow" => Some("#808000"),
        "darkgray" => Some("#A9A9A9"),
        "lightgray" => Some("#D3D3D3"),
        "black" => Some("#000000"),
        _ => None,
    }
}

pub(super) fn word_doc_to_print_doc(doc: WordDocument, image_cache_dir: &str) -> PrintDocument {
    let mut html = String::new();
    let mut outline_out: Vec<OutlineItem> = Vec::new();
    let mut heading_idx = 0u32;

    let render_runs = |runs: &[TextRun], out: &mut String| {
        for r in runs {
            let mut style = String::new();
            if r.bold {
                style.push_str("font-weight:700;");
            }
            if r.italic {
                style.push_str("font-style:italic;");
            }
            let mut decos = Vec::new();
            if r.underline || r.link_url.is_some() {
                decos.push("underline");
            }
            if r.strikethrough {
                decos.push("line-through");
            }
            if !decos.is_empty() {
                style.push_str("text-decoration:");
                style.push_str(&decos.join(" "));
                style.push(';');
            }
            if r.code {
                style.push_str("font-family:monospace;background:#f3f4f6;padding:1pt 3pt;border-radius:2pt;");
            }
            if let Some(ref c) = r.color_hex {
                if let Some(clean) = sanitize_hex_color(c) {
                    style.push_str(&format!("color:{clean};"));
                }
            } else if r.link_url.is_some() {
                style.push_str("color:#1a56db;");
            }

            let escaped = escape_html(&r.text).replace('\n', "<br/>");
            crate::sanitize::push_link_or_span(out, r.link_url.as_deref(), &style, &escaped);
        }
    };

    for block in &doc.blocks {
        match block {
            DocBlock::Heading { level, runs, .. } => {
                let lvl = (*level).clamp(1, 6);
                let size_pt = match lvl {
                    1 => 20.0,
                    2 => 16.0,
                    3 => 13.5,
                    4 => 12.0,
                    _ => 11.0,
                };
                let plain = plain_text_from_runs(runs);
                let anchor_idx = heading_idx;
                heading_idx += 1;
                if !plain.is_empty() {
                    outline_out.push(OutlineItem {
                        title: plain,
                        level: lvl,
                        target_index: anchor_idx,
                    });
                }
                html.push_str(&format!(
                    "<h{lvl} id=\"h-{anchor_idx}\" style=\"font-size:{size_pt}pt;margin:10pt 0 4pt 0;font-weight:700;line-height:1.25;\">"
                ));
                render_runs(runs, &mut html);
                html.push_str(&format!("</h{lvl}>"));
            }
            DocBlock::Paragraph { runs } => {
                html.push_str("<p style=\"margin:0 0 8pt 0;\">");
                render_runs(runs, &mut html);
                html.push_str("</p>");
            }
            DocBlock::ListItem {
                ordered,
                index,
                depth,
                runs,
            } => {
                let indent_pt = ((*depth as f32) + 1.0) * 18.0;
                let marker = if *ordered {
                    format!("{index}.")
                } else {
                    "&#8226;".to_string()
                };
                html.push_str(&format!(
                    "<p style=\"margin:0 0 4pt {indent_pt}pt;text-indent:-12pt;\"><span style=\"display:inline-block;width:12pt;text-indent:0;\">{marker}</span>"
                ));
                render_runs(runs, &mut html);
                html.push_str("</p>");
            }
            DocBlock::Quote { runs } => {
                html.push_str("<blockquote style=\"margin:6pt 0 8pt 12pt;padding-left:10pt;border-left:2.5pt solid #9ca3af;color:#374151;font-style:italic;\">");
                render_runs(runs, &mut html);
                html.push_str("</blockquote>");
            }
            DocBlock::CodeBlock { code, .. } => {
                html.push_str(&format!(
                    "<pre style=\"background:#f3f4f6;padding:8pt;border-radius:3pt;font-family:monospace;font-size:9.5pt;white-space:pre-wrap;margin:6pt 0;\">{}</pre>",
                    escape_html(code)
                ));
            }
            DocBlock::Table { headers, rows } => {
                html.push_str("<table class=\"doc-table default-grid\">");
                if !headers.is_empty() {
                    html.push_str("<thead><tr>");
                    for h in headers {
                        html.push_str(&format!(
                            "<th style=\"background:#f3f4f6;font-weight:700;\">{}</th>",
                            escape_html(h).replace('\n', "<br/>")
                        ));
                    }
                    html.push_str("</tr></thead>");
                }
                html.push_str("<tbody>");
                for row in rows {
                    html.push_str("<tr>");
                    for c in &row.cells {
                        html.push_str(&format!("<td>{}</td>", escape_html(c).replace('\n', "<br/>")));
                    }
                    html.push_str("</tr>");
                }
                html.push_str("</tbody></table>");
            }
            DocBlock::Image { file_path, caption } => {
                let file_name = Path::new(file_path)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or(file_path);
                html.push_str(&format!(
                    "<div style=\"text-align:center;margin:8pt 0;\"><img src=\"{}\" style=\"max-width:100%;height:auto;\"/>",
                    escape_html(file_name)
                ));
                if let Some(cap) = caption {
                    html.push_str(&format!(
                        "<div style=\"font-size:9pt;color:#4b5563;margin-top:3pt;\">{}</div>",
                        escape_html(cap)
                    ));
                }
                html.push_str("</div>");
            }
            DocBlock::Divider => {
                html.push_str("<hr style=\"border:none;border-top:0.75pt solid #d1d5db;margin:10pt 0;\"/>");
            }
        }
    }

    PrintDocument {
        metadata: doc.metadata,
        html_body: html,
        page_width_pt: 612.0,
        page_height_pt: 792.0,
        margin_top_pt: 72.0,
        margin_right_pt: 72.0,
        margin_bottom_pt: 72.0,
        margin_left_pt: 72.0,
        header_html: None,
        footer_html: None,
        outline: outline_out,
        image_cache_dir: image_cache_dir.to_string(),
    }
}

pub(super) fn word_font_fallback_css(face: &str) -> String {
    crate::sanitize::font_fallback_css_with_default(
        face,
        "'Calibri', 'Roboto', 'Noto Sans', sans-serif",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::DocumentMetadata;

    #[test]
    fn word_doc_to_print_doc_sanitizes_links_and_keeps_safe_schemes() {
        let doc = WordDocument {
            metadata: DocumentMetadata {
                format: crate::model::DocumentFormat::Docx,
                category: crate::model::DocumentCategory::Word,
                file_name: "test.docx".into(),
                file_size_bytes: 0,
                mime_type: "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
                    .into(),
                title: None,
                author: None,
                page_or_sheet_count: None,
                word_or_row_count: None,
                is_encrypted: false,
            },
            blocks: vec![DocBlock::Paragraph {
                runs: vec![
                    TextRun {
                        text: "bad".into(),
                        bold: false,
                        italic: false,
                        underline: false,
                        strikethrough: false,
                        code: false,
                        link_url: Some("javascript:alert(1)".into()),
                        color_hex: None,
                    },
                    TextRun {
                        text: "good".into(),
                        bold: false,
                        italic: false,
                        underline: false,
                        strikethrough: false,
                        code: false,
                        link_url: Some("https://opis365.example/docs".into()),
                        color_hex: None,
                    },
                ],
            }],
            outline: vec![],
        };

        let printed = word_doc_to_print_doc(doc, "");
        assert!(!printed.html_body.contains("javascript:"));
        assert!(printed.html_body.contains("<span style=\"text-decoration:underline;color:#1a56db;\">bad</span>"));
        assert!(printed.html_body.contains("<a href=\"https://opis365.example/docs\""));
    }

    #[test]
    fn word_font_fallback_css_strips_injection_characters() {
        let css = word_font_fallback_css("Calibri'; position:fixed; content:'x");
        assert!(!css.contains(';'));
        assert!(!css.contains(':'));
        assert!(!css.contains('('));
        assert!(css.starts_with("'Calibri positionfixed contentx',"));
        assert_eq!(
            word_font_fallback_css("';{}()"),
            "'Calibri', 'Roboto', 'Noto Sans', sans-serif"
        );
    }
}
