use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::sync::Mutex;

use calamine::{open_workbook_auto, Reader as CalamineReader, Sheets};
use zip::ZipArchive;

use super::numfmt::{format_cell, format_cell_with_numfmt};
use super::ods_styles::{check_ods_encrypted, parse_ods_overlays, OdsSheetOverlay};
use super::xlsx_styles::{
    parse_xlsx_sheet_paths, parse_xlsx_styles, parse_xlsx_theme_colors, parse_xlsx_worksheet_xml,
    XlsxStylesBundle,
};
use super::{SpreadsheetBackend, SpreadsheetHandle, WorkbookSheetData, CSV_CHECKPOINT_STRIDE};
use crate::detect::{base_metadata, is_ole_cfb_file};
use crate::model::{
    DocumentFormat, OpisError, SheetLayoutInfo, SheetMeta, StyledCell, StyledRow,
};

fn apply_merges_to_rows(rows: &mut [StyledRow], merges: &[(u64, u32, u64, u32)]) {
    let total_r = rows.len() as u64;
    for &(r1, c1, r2, c2) in merges {
        if r1 >= total_r {
            continue;
        }
        let r2_clamped = r2.min(total_r - 1);
        for r in r1..=r2_clamped {
            let row = &mut rows[r as usize];
            let needed_cols = (c2 as usize + 1).min(512);
            if row.cells.len() < needed_cols {
                row.cells.resize(
                    needed_cols,
                    StyledCell {
                        text: String::new(),
                        style_id: None,
                        col_span: 1,
                        row_span: 1,
                        merged_hidden: false,
                    },
                );
            }
            let c2_clamped = c2.min(row.cells.len().saturating_sub(1) as u32);
            for c in c1..=c2_clamped {
                if r == r1 && c == c1 {
                    row.cells[c as usize].col_span = (c2 - c1 + 1).max(1);
                    row.cells[c as usize].row_span = (r2 - r1 + 1) as u32;
                } else {
                    row.cells[c as usize].merged_hidden = true;
                }
            }
        }
    }
}

pub fn open_spreadsheet_impl(path: &str) -> Result<SpreadsheetHandle, OpisError> {
    let mut meta = base_metadata(path, None)?;
    let p = Path::new(path);

    match meta.format {
        DocumentFormat::Csv | DocumentFormat::Tsv => {
            let delimiter = if meta.format == DocumentFormat::Tsv {
                b'\t'
            } else {
                b','
            };
            let file = File::open(p)?;
            let mut rdr = csv::ReaderBuilder::new()
                .delimiter(delimiter)
                .has_headers(false)
                .flexible(true)
                .from_reader(BufReader::new(file));

            let mut checkpoints: Vec<(u64, u64)> = Vec::new();
            let mut row_idx = 0u64;
            let mut max_cols = 0u32;
            let mut rec = csv::StringRecord::new();

            loop {
                let pos_before = rdr.position().byte();
                match rdr.read_record(&mut rec) {
                    Ok(true) => {
                        if row_idx % CSV_CHECKPOINT_STRIDE == 0 {
                            checkpoints.push((row_idx, pos_before));
                        }
                        max_cols = max_cols.max(rec.len() as u32);
                        row_idx += 1;
                    }
                    Ok(false) => break,
                    Err(e) => {
                        return Err(OpisError::ParseError {
                            detail: format!("CSV parse error at row {row_idx}: {e}"),
                        });
                    }
                }
            }

            let sheet_name = meta.file_name.clone();
            meta.page_or_sheet_count = Some(1);
            meta.word_or_row_count = Some(row_idx);

            let sheet_metas = vec![SheetMeta {
                index: 0,
                name: sheet_name,
                row_count: row_idx,
                column_count: max_cols,
            }];

            Ok(SpreadsheetHandle {
                meta,
                sheet_metas,
                backend: Mutex::new(SpreadsheetBackend::Delimited {
                    path: path.to_string(),
                    delimiter,
                    total_rows: row_idx,
                    checkpoints,
                }),
            })
        }
        DocumentFormat::Xlsx | DocumentFormat::Xls | DocumentFormat::Ods => {
            if meta.format == DocumentFormat::Xlsx && is_ole_cfb_file(p) {
                meta.is_encrypted = true;
                return Err(OpisError::PasswordRequired);
            }
            if meta.format == DocumentFormat::Ods && check_ods_encrypted(p) {
                meta.is_encrypted = true;
                return Err(OpisError::PasswordRequired);
            }

            let mut workbook: Sheets<BufReader<File>> =
                open_workbook_auto(p).map_err(|e| {
                    let msg = e.to_string();
                    let lower = msg.to_ascii_lowercase();
                    if lower.contains("password") || lower.contains("encrypt") {
                        OpisError::PasswordRequired
                    } else {
                        OpisError::ParseError {
                            detail: format!("Failed to open workbook: {msg}"),
                        }
                    }
                })?;

            let mut xlsx_styles: Option<XlsxStylesBundle> = None;
            let mut xlsx_sheet_paths: HashMap<String, String> = HashMap::new();
            let mut xlsx_archive: Option<ZipArchive<BufReader<File>>> = None;
            let mut ods_overlays: HashMap<String, OdsSheetOverlay> = HashMap::new();

            if meta.format == DocumentFormat::Xlsx {
                if let Ok(f) = File::open(p) {
                    if let Ok(mut arch) = ZipArchive::new(BufReader::new(f)) {
                        let theme = parse_xlsx_theme_colors(&mut arch);
                        xlsx_styles = Some(parse_xlsx_styles(&mut arch, &theme));
                        xlsx_sheet_paths = parse_xlsx_sheet_paths(&mut arch);
                        xlsx_archive = Some(arch);
                    }
                }
            } else if meta.format == DocumentFormat::Ods {
                if let Ok(f) = File::open(p) {
                    if let Ok(mut arch) = ZipArchive::new(BufReader::new(f)) {
                        ods_overlays = parse_ods_overlays(&mut arch);
                    }
                }
            }

            let names = workbook.sheet_names().to_vec();
            let mut sheets_data = Vec::with_capacity(names.len());
            let mut sheet_metas = Vec::with_capacity(names.len());
            let mut total_rows_all = 0u64;

            for (idx, name) in names.iter().enumerate() {
                if let Ok(range) = workbook.worksheet_range(name) {
                    let (start_r, start_c) = range.start().unwrap_or((0, 0));
                    let pad_origin = start_r <= 1000 && start_c <= 100;
                    let pad_r = if pad_origin { start_r as usize } else { 0 };
                    let pad_c = if pad_origin { start_c as usize } else { 0 };
                    let xml_r_offset = if pad_origin { 0u64 } else { start_r as u64 };
                    let xml_c_offset = if pad_origin { 0u32 } else { start_c };

                    let ws_meta = xlsx_archive.as_mut().and_then(|arch| {
                        xlsx_sheet_paths
                            .get(name)
                            .and_then(|zp| parse_xlsx_worksheet_xml(arch, zp))
                    });
                    let ods_ov = ods_overlays.get(name);

                    let mut plain_rows: Vec<Vec<String>> =
                        Vec::with_capacity(pad_r + range.height());
                    let mut styled_rows: Vec<StyledRow> =
                        Vec::with_capacity(pad_r + range.height());
                    let mut max_cols = 0u32;

                    for r in 0..pad_r {
                        let ht = ws_meta
                            .as_ref()
                            .and_then(|w| w.row_heights_pt.get(&(r as u64)).copied())
                            .or_else(|| {
                                ods_ov.and_then(|o| o.row_heights_pt.get(&(r as u64)).copied())
                            });
                        plain_rows.push(Vec::new());
                        styled_rows.push(StyledRow {
                            height_pt: ht,
                            cells: Vec::new(),
                        });
                    }

                    for (rel_r, r_cells) in range.rows().enumerate() {
                        let abs_r = (pad_r + rel_r) as u64 + xml_r_offset;
                        let ht = ws_meta
                            .as_ref()
                            .and_then(|w| w.row_heights_pt.get(&abs_r).copied())
                            .or_else(|| ods_ov.and_then(|o| o.row_heights_pt.get(&abs_r).copied()));

                        let mut row_strings = Vec::with_capacity(pad_c + r_cells.len());
                        let mut row_styled = Vec::with_capacity(pad_c + r_cells.len());

                        for c in 0..pad_c {
                            let abs_c = c as u32 + xml_c_offset;
                            let style_id = if let (Some(w), Some(xb)) = (&ws_meta, &xlsx_styles) {
                                w.cell_xfs
                                    .get(&(abs_r, abs_c))
                                    .and_then(|&xf| xb.xf_entries.get(xf as usize))
                                    .and_then(|(sid, _)| *sid)
                            } else if let Some(ov) = ods_ov {
                                ov.cell_styles.get(&(abs_r, abs_c)).copied()
                            } else {
                                None
                            };
                            row_strings.push(String::new());
                            row_styled.push(StyledCell {
                                text: String::new(),
                                style_id,
                                col_span: 1,
                                row_span: 1,
                                merged_hidden: false,
                            });
                        }

                        for (rel_c, cell) in r_cells.iter().enumerate() {
                            let abs_c = (pad_c + rel_c) as u32 + xml_c_offset;
                            let (style_id, num_fmt_id) =
                                if let (Some(w), Some(xb)) = (&ws_meta, &xlsx_styles) {
                                    w.cell_xfs
                                        .get(&(abs_r, abs_c))
                                        .and_then(|&xf| xb.xf_entries.get(xf as usize))
                                        .map(|&(sid, nid)| (sid, Some(nid)))
                                        .unwrap_or((None, None))
                                } else if let Some(ov) = ods_ov {
                                    (ov.cell_styles.get(&(abs_r, abs_c)).copied(), None)
                                } else {
                                    (None, None)
                                };

                            let formatted = if let Some(xb) = &xlsx_styles {
                                format_cell_with_numfmt(cell, num_fmt_id, &xb.custom_numfmts)
                            } else {
                                format_cell(cell)
                            };

                            row_strings.push(formatted.clone());
                            row_styled.push(StyledCell {
                                text: formatted,
                                style_id,
                                col_span: 1,
                                row_span: 1,
                                merged_hidden: false,
                            });
                        }

                        max_cols = max_cols.max(row_strings.len() as u32);
                        plain_rows.push(row_strings);
                        styled_rows.push(StyledRow {
                            height_pt: ht,
                            cells: row_styled,
                        });
                    }

                    if let Some(ref w) = ws_meta {
                        let shifted_merges: Vec<(u64, u32, u64, u32)> = w
                            .merges
                            .iter()
                            .filter_map(|&(r1, c1, r2, c2)| {
                                if r2 < xml_r_offset || c2 < xml_c_offset {
                                    None
                                } else {
                                    Some((
                                        r1.saturating_sub(xml_r_offset),
                                        c1.saturating_sub(xml_c_offset),
                                        r2.saturating_sub(xml_r_offset),
                                        c2.saturating_sub(xml_c_offset),
                                    ))
                                }
                            })
                            .collect();
                        apply_merges_to_rows(&mut styled_rows, &shifted_merges);
                    } else if let Some(ov) = ods_ov {
                        apply_merges_to_rows(&mut styled_rows, &ov.merges);
                    }

                    for sr in &styled_rows {
                        max_cols = max_cols.max(sr.cells.len() as u32);
                    }

                    let layout = if let (Some(w), Some(xb)) = (&ws_meta, &xlsx_styles) {
                        SheetLayoutInfo {
                            sheet_index: idx as u32,
                            column_widths_dp: w.col_widths_dp.clone(),
                            default_row_height_pt: w.default_row_height_pt,
                            frozen_rows: w.frozen_rows,
                            styles: xb.styles.clone(),
                        }
                    } else if let Some(ov) = ods_ov {
                        SheetLayoutInfo {
                            sheet_index: idx as u32,
                            column_widths_dp: ov.col_widths_dp.clone(),
                            default_row_height_pt: 20.0,
                            frozen_rows: 0,
                            styles: ov.styles.clone(),
                        }
                    } else {
                        SheetLayoutInfo {
                            sheet_index: idx as u32,
                            column_widths_dp: Vec::new(),
                            default_row_height_pt: 20.0,
                            frozen_rows: 0,
                            styles: Vec::new(),
                        }
                    };

                    let rc = plain_rows.len() as u64;
                    total_rows_all += rc;
                    sheet_metas.push(SheetMeta {
                        index: idx as u32,
                        name: name.clone(),
                        row_count: rc,
                        column_count: max_cols,
                    });
                    sheets_data.push(WorkbookSheetData {
                        name: name.clone(),
                        plain_rows,
                        styled_rows,
                        layout,
                    });
                }
            }

            meta.page_or_sheet_count = Some(sheet_metas.len() as u32);
            meta.word_or_row_count = Some(total_rows_all);

            Ok(SpreadsheetHandle {
                meta,
                sheet_metas,
                backend: Mutex::new(SpreadsheetBackend::Workbook {
                    sheets: sheets_data,
                }),
            })
        }
        other => Err(OpisError::UnsupportedFormat {
            detail: format!("Expected spreadsheet format, got {other:?}"),
        }),
    }
}
