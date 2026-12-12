use std::fmt::Write;

/// Escapes special HTML characters for safe interpolation in text nodes and double-quoted attributes.
pub(crate) fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Allowlists safe hyperlink URLs (`http://`, `https://`, `mailto:`, or `#` fragment, case-insensitive).
pub(crate) fn sanitize_link_url(raw: &str) -> Option<&str> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_control()) {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("mailto:")
        || lower.starts_with('#')
    {
        Some(trimmed)
    } else {
        None
    }
}

/// Emits `<a href="...">` when `url` has an allowlisted scheme, or a styled `<span>` / plain text otherwise.
pub(crate) fn push_link_or_span(
    out: &mut String,
    url: Option<&str>,
    style: &str,
    escaped_text: &str,
) {
    if let Some(safe_url) = url.and_then(sanitize_link_url) {
        let _ = write!(
            out,
            "<a href=\"{}\" style=\"{}\">{}</a>",
            escape_html(safe_url),
            style,
            escaped_text
        );
    } else if !style.is_empty() || url.is_some() {
        let _ = write!(out, "<span style=\"{}\">{}</span>", style, escaped_text);
    } else {
        out.push_str(escaped_text);
    }
}

/// Restricts font family names to `[A-Za-z0-9 _-]` with collapsed/trimmed whitespace to block CSS injection.
pub(crate) fn sanitize_font_face(face: &str) -> String {
    face.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-' || c.is_ascii_whitespace())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Builds a CSS `font-family` fallback stack from a sanitized font face, using `default_stack` when empty.
pub(crate) fn font_fallback_css_with_default(face: &str, default_stack: &str) -> String {
    let cleaned = sanitize_font_face(face);
    if cleaned.is_empty() {
        return default_stack.to_string();
    }
    let lower = cleaned.to_ascii_lowercase();
    match lower.as_str() {
        "calibri" | "calibri light" | "aptos" | "aptos display" | "segoe ui" | "carlito" => {
            format!("'{cleaned}', 'Carlito', 'Roboto', 'Noto Sans', sans-serif")
        }
        "arial" | "arial narrow" | "helvetica" | "helvetica neue" | "liberation sans" => {
            format!("'{cleaned}', 'Liberation Sans', 'Roboto', 'Noto Sans', sans-serif")
        }
        "cambria" | "georgia" | "caladea" | "palatino" | "garamond" => {
            format!("'{cleaned}', 'Caladea', 'Georgia', 'Noto Serif', serif")
        }
        "times new roman" | "times" | "liberation serif" => {
            format!("'{cleaned}', 'Liberation Serif', 'Noto Serif', serif")
        }
        "consolas" | "courier new" | "courier" | "cascadia code" | "fira code" | "lucida console" => {
            format!("'{cleaned}', 'Roboto Mono', 'Droid Sans Mono', monospace")
        }
        _ if lower.contains("serif") && !lower.contains("sans") => {
            format!("'{cleaned}', 'Noto Serif', Georgia, serif")
        }
        _ if lower.contains("mono") || lower.contains("courier") || lower.contains("code") => {
            format!("'{cleaned}', 'Roboto Mono', monospace")
        }
        _ => format!("'{cleaned}', 'Roboto', 'Noto Sans', sans-serif"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_link_url_allows_safe_schemes_case_insensitively() {
        assert_eq!(
            sanitize_link_url("  https://example.com/a?b=1&c=2  "),
            Some("https://example.com/a?b=1&c=2")
        );
        assert_eq!(
            sanitize_link_url("HTTP://Example.COM"),
            Some("HTTP://Example.COM")
        );
        assert_eq!(
            sanitize_link_url("MailTo:user@example.com"),
            Some("MailTo:user@example.com")
        );
        assert_eq!(sanitize_link_url("#heading-2"), Some("#heading-2"));
    }

    #[test]
    fn sanitize_link_url_blocks_dangerous_schemes_and_control_chars() {
        assert_eq!(sanitize_link_url("javascript:alert(1)"), None);
        assert_eq!(sanitize_link_url("  JaVaScRiPt:alert(1)"), None);
        assert_eq!(sanitize_link_url("file:///etc/passwd"), None);
        assert_eq!(sanitize_link_url("data:text/html,<script>1</script>"), None);
        assert_eq!(sanitize_link_url("vbscript:msgbox(1)"), None);
        assert_eq!(sanitize_link_url("//evil.example"), None);
        assert_eq!(sanitize_link_url("https://example.com/\nfoo"), None);
        assert_eq!(sanitize_link_url("   "), None);
    }

    #[test]
    fn push_link_or_span_renders_span_for_disallowed_url() {
        let mut out = String::new();
        push_link_or_span(
            &mut out,
            Some("javascript:alert(1)"),
            "text-decoration:underline;color:#1a56db;",
            "Click me",
        );
        assert_eq!(
            out,
            "<span style=\"text-decoration:underline;color:#1a56db;\">Click me</span>"
        );

        let mut safe_out = String::new();
        push_link_or_span(
            &mut safe_out,
            Some("https://example.com/?a=1&b=2"),
            "color:#1a56db;",
            "Visit",
        );
        assert_eq!(
            safe_out,
            "<a href=\"https://example.com/?a=1&amp;b=2\" style=\"color:#1a56db;\">Visit</a>"
        );
    }

    #[test]
    fn sanitize_font_face_blocks_css_injection_and_collapses_whitespace() {
        assert_eq!(
            sanitize_font_face("  Times\t\tNew   Roman  "),
            "Times New Roman"
        );
        assert_eq!(sanitize_font_face("Noto_Sans-Display"), "Noto_Sans-Display");
        assert_eq!(
            sanitize_font_face("Arial'; background:url(https://evil); '"),
            "Arial backgroundurlhttpsevil"
        );
        assert_eq!(sanitize_font_face("'\";{}()"), "");
    }
}
