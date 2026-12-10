use std::collections::HashMap;

use calamine::Data;

pub(super) fn format_cell(cell: &Data) -> String {
    match cell {
        Data::Empty => String::new(),
        Data::String(s) => s.clone(),
        Data::Float(f) => {
            if f.fract() == 0.0 && f.abs() < 1e15 {
                format!("{:.0}", f)
            } else {
                let s = format!("{f:.6}");
                s.trim_end_matches('0').trim_end_matches('.').to_string()
            }
        }
        Data::Int(i) => i.to_string(),
        Data::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_string(),
        Data::DateTime(dt) => dt.to_string(),
        Data::DateTimeIso(s) | Data::DurationIso(s) => s.clone(),
        Data::Error(e) => format!("#{e:?}"),
    }
}

pub(super) fn format_cell_with_numfmt(
    cell: &Data,
    num_fmt_id: Option<u32>,
    custom_fmts: &HashMap<u32, String>,
) -> String {
    let Some(fid) = num_fmt_id else {
        return format_cell(cell);
    };
    let code = custom_fmts
        .get(&fid)
        .map(|s| s.as_str())
        .or_else(|| builtin_numfmt_code(fid));
    let Some(fmt) = code else {
        return format_cell(cell);
    };

    match cell {
        Data::Float(f) => format_numeric_with_code(*f, fid, fmt),
        Data::Int(i) => format_numeric_with_code(*i as f64, fid, fmt),
        Data::DateTime(dt) => format_excel_serial(dt.as_f64(), fmt),
        _ => format_cell(cell),
    }
}

fn builtin_numfmt_code(id: u32) -> Option<&'static str> {
    match id {
        1 => Some("0"),
        2 => Some("0.00"),
        3 => Some("#,##0"),
        4 => Some("#,##0.00"),
        5 => Some("$#,##0"),
        6 => Some("$#,##0"),
        7 => Some("$#,##0.00"),
        8 => Some("$#,##0.00"),
        9 => Some("0%"),
        10 => Some("0.00%"),
        14 => Some("yyyy-mm-dd"),
        15 => Some("d-mmm-yy"),
        16 => Some("d-mmm"),
        17 => Some("mmm-yy"),
        18 => Some("h:mm AM/PM"),
        19 => Some("h:mm:ss AM/PM"),
        20 => Some("h:mm"),
        21 => Some("h:mm:ss"),
        22 => Some("yyyy-mm-dd h:mm"),
        37 => Some("#,##0"),
        38 => Some("#,##0"),
        39 => Some("#,##0.00"),
        40 => Some("#,##0.00"),
        41 | 42 | 43 | 44 => Some("$#,##0.00"),
        45 | 46 | 47 => Some("mm:ss"),
        _ => None,
    }
}

fn strip_numfmt_decorations(code: &str) -> String {
    let primary = code.split(';').next().unwrap_or(code);
    let mut out = String::with_capacity(primary.len());
    let mut in_bracket = false;
    let mut in_quote = false;
    let mut prev_backslash = false;
    for ch in primary.chars() {
        if prev_backslash {
            out.push(ch);
            prev_backslash = false;
            continue;
        }
        if ch == '\\' {
            prev_backslash = true;
            continue;
        }
        if ch == '"' {
            in_quote = !in_quote;
            continue;
        }
        if in_quote {
            out.push(ch);
            continue;
        }
        if ch == '[' {
            in_bracket = true;
            continue;
        }
        if ch == ']' {
            in_bracket = false;
            continue;
        }
        if !in_bracket && ch != '_' && ch != '*' {
            out.push(ch);
        }
    }
    out
}

fn is_date_format(fid: u32, cleaned: &str) -> bool {
    if matches!(fid, 14..=22 | 45..=47) {
        return true;
    }
    let lower = cleaned.to_ascii_lowercase();
    !lower.contains('#')
        && !lower.contains("0.0")
        && (lower.contains("yy") || (lower.contains('d') && lower.contains('m')))
}

fn format_excel_serial(serial: f64, fmt: &str) -> String {
    if !serial.is_finite() || serial < 0.0 {
        return format!("{serial}");
    }
    let mut days = serial.floor() as i64;
    // Excel 1900 leap year bug adjustment
    if days > 59 {
        days -= 1;
    }
    // Days since 1899-12-31 (with leap adjustment -> 1899-12-30 baseline + 1)
    let z = days + 693_595 + 25_569 - 25_569; // civil_from_days uses 1970-01-01 = 0; 1900-01-01 = -25567
    let _ = z;
    let days_from_unix = days - 25_568;
    let (year, month, day) = civil_from_days(days_from_unix);

    let frac = serial - serial.floor();
    let total_mins = (frac * 1440.0).round() as u32;
    let hour = (total_mins / 60) % 24;
    let min = total_mins % 60;
    let lower = fmt.to_ascii_lowercase();
    if lower.contains('h') || frac > 0.0005 {
        format!("{year:04}-{month:02}-{day:02} {hour:02}:{min:02}")
    } else {
        format!("{year:04}-{month:02}-{day:02}")
    }
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    (year, m as u32, d as u32)
}

fn format_numeric_with_code(val: f64, fid: u32, raw_code: &str) -> String {
    let cleaned = strip_numfmt_decorations(raw_code);
    if cleaned.eq_ignore_ascii_case("general") || cleaned.trim().is_empty() {
        return format_cell(&Data::Float(val));
    }
    if is_date_format(fid, &cleaned) {
        return format_excel_serial(val, &cleaned);
    }

    if cleaned.contains('%') {
        let decimals = cleaned
            .split('.')
            .nth(1)
            .map(|p| p.chars().filter(|c| *c == '0' || *c == '#').count())
            .unwrap_or(0)
            .min(4);
        return format!("{:.*}%", decimals, val * 100.0);
    }

    let currency_prefix = ["$", "€", "£", "¥", "₱"]
        .into_iter()
        .find(|sym| cleaned.contains(sym))
        .unwrap_or("");
    let has_thousands = cleaned.contains(',');
    let decimals = cleaned
        .split('.')
        .nth(1)
        .map(|p| p.chars().filter(|c| *c == '0' || *c == '#').count())
        .unwrap_or(0)
        .min(6);

    let neg = val < 0.0;
    let abs_val = val.abs();
    let formatted_abs = format!("{:.*}", decimals, abs_val);
    let with_commas = if has_thousands {
        let mut parts = formatted_abs.splitn(2, '.');
        let int_part = parts.next().unwrap_or("0");
        let frac_part = parts.next();
        let grouped = insert_thousands_commas(int_part);
        match frac_part {
            Some(fp) => format!("{grouped}.{fp}"),
            None => grouped,
        }
    } else {
        formatted_abs
    };

    if neg {
        format!("-{currency_prefix}{with_commas}")
    } else {
        format!("{currency_prefix}{with_commas}")
    }
}

fn insert_thousands_commas(int_part: &str) -> String {
    let bytes = int_part.as_bytes();
    let mut out = String::with_capacity(bytes.len() + bytes.len() / 3);
    for (i, &b) in bytes.iter().enumerate() {
        if i > 0 && (bytes.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(b as char);
    }
    out
}
