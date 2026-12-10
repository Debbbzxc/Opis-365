mod loader;
mod numfmt;
mod ods_styles;
mod xlsx_styles;
mod xml;

use std::fs::File;
use std::io::BufReader;
use std::sync::Mutex;

use crate::model::{
    DocumentMetadata, OpisError, RowChunk, SheetLayoutInfo, SheetMeta, SheetSearchHit, StyledCell,
    StyledRow, StyledRowChunk,
};

pub use loader::open_spreadsheet_impl;

pub(super) const CSV_CHECKPOINT_STRIDE: u64 = 100;

pub(super) struct WorkbookSheetData {
    pub(super) name: String,
    pub(super) plain_rows: Vec<Vec<String>>,
    pub(super) styled_rows: Vec<StyledRow>,
    pub(super) layout: SheetLayoutInfo,
}

pub(super) enum SpreadsheetBackend {
    Workbook {
        sheets: Vec<WorkbookSheetData>,
    },
    Delimited {
        path: String,
        delimiter: u8,
        total_rows: u64,
        checkpoints: Vec<(u64, u64)>, // (row_index, byte_offset)
    },
}

#[derive(uniffi::Object)]
pub struct SpreadsheetHandle {
    pub(super) meta: DocumentMetadata,
    pub(super) sheet_metas: Vec<SheetMeta>,
    pub(super) backend: Mutex<SpreadsheetBackend>,
}

#[uniffi::export]
impl SpreadsheetHandle {
    pub fn metadata(&self) -> DocumentMetadata {
        self.meta.clone()
    }

    pub fn sheet_metas(&self) -> Vec<SheetMeta> {
        self.sheet_metas.clone()
    }

    pub fn get_sheet_layout(&self, sheet_index: u32) -> Result<SheetLayoutInfo, OpisError> {
        let guard = self.backend.lock().map_err(|_| OpisError::ParseError {
            detail: "Lock poisoned".to_string(),
        })?;
        match &*guard {
            SpreadsheetBackend::Workbook { sheets } => sheets
                .get(sheet_index as usize)
                .map(|s| s.layout.clone())
                .ok_or_else(|| OpisError::ParseError {
                    detail: format!("Sheet index {sheet_index} out of bounds"),
                }),
            SpreadsheetBackend::Delimited { .. } => {
                if sheet_index != 0 {
                    return Err(OpisError::ParseError {
                        detail: "CSV/TSV files have only one sheet".to_string(),
                    });
                }
                Ok(SheetLayoutInfo {
                    sheet_index: 0,
                    column_widths_dp: Vec::new(),
                    default_row_height_pt: 20.0,
                    frozen_rows: 0,
                    styles: Vec::new(),
                })
            }
        }
    }

    pub fn get_rows(
        &self,
        sheet_index: u32,
        start_row: u64,
        limit: u32,
    ) -> Result<RowChunk, OpisError> {
        let guard = self.backend.lock().map_err(|_| OpisError::ParseError {
            detail: "Lock poisoned".to_string(),
        })?;
        match &*guard {
            SpreadsheetBackend::Workbook { sheets } => {
                let sheet = sheets
                    .get(sheet_index as usize)
                    .ok_or_else(|| OpisError::ParseError {
                        detail: format!("Sheet index {sheet_index} out of bounds"),
                    })?;
                let total = sheet.plain_rows.len() as u64;
                let start = (start_row as usize).min(sheet.plain_rows.len());
                let end = start
                    .saturating_add(limit as usize)
                    .min(sheet.plain_rows.len());
                Ok(RowChunk {
                    start_row: start as u64,
                    total_rows: total,
                    rows: sheet.plain_rows[start..end].to_vec(),
                })
            }
            SpreadsheetBackend::Delimited {
                path,
                delimiter,
                total_rows,
                checkpoints,
            } => {
                let out_rows = read_delimited_window(
                    path,
                    *delimiter,
                    *total_rows,
                    checkpoints,
                    start_row,
                    limit,
                )?;
                Ok(RowChunk {
                    start_row,
                    total_rows: *total_rows,
                    rows: out_rows,
                })
            }
        }
    }

    pub fn get_styled_rows(
        &self,
        sheet_index: u32,
        start_row: u64,
        limit: u32,
    ) -> Result<StyledRowChunk, OpisError> {
        let guard = self.backend.lock().map_err(|_| OpisError::ParseError {
            detail: "Lock poisoned".to_string(),
        })?;
        match &*guard {
            SpreadsheetBackend::Workbook { sheets } => {
                let sheet = sheets
                    .get(sheet_index as usize)
                    .ok_or_else(|| OpisError::ParseError {
                        detail: format!("Sheet index {sheet_index} out of bounds"),
                    })?;
                let total = sheet.styled_rows.len() as u64;
                let start = (start_row as usize).min(sheet.styled_rows.len());
                let end = start
                    .saturating_add(limit as usize)
                    .min(sheet.styled_rows.len());
                Ok(StyledRowChunk {
                    start_row: start as u64,
                    total_rows: total,
                    rows: sheet.styled_rows[start..end].to_vec(),
                })
            }
            SpreadsheetBackend::Delimited {
                path,
                delimiter,
                total_rows,
                checkpoints,
            } => {
                if sheet_index != 0 {
                    return Err(OpisError::ParseError {
                        detail: "CSV/TSV files have only one sheet".to_string(),
                    });
                }
                let raw_rows = read_delimited_window(
                    path,
                    *delimiter,
                    *total_rows,
                    checkpoints,
                    start_row,
                    limit,
                )?;
                let styled_rows = raw_rows
                    .into_iter()
                    .map(|row| StyledRow {
                        height_pt: None,
                        cells: row
                            .into_iter()
                            .map(|text| StyledCell {
                                text,
                                style_id: None,
                                col_span: 1,
                                row_span: 1,
                                merged_hidden: false,
                            })
                            .collect(),
                    })
                    .collect();
                Ok(StyledRowChunk {
                    start_row,
                    total_rows: *total_rows,
                    rows: styled_rows,
                })
            }
        }
    }

    pub fn search(&self, query: String, max_hits: u32) -> Result<Vec<SheetSearchHit>, OpisError> {
        let q = query.trim().to_ascii_lowercase();
        if q.is_empty() || max_hits == 0 {
            return Ok(Vec::new());
        }
        let guard = self.backend.lock().map_err(|_| OpisError::ParseError {
            detail: "Lock poisoned".to_string(),
        })?;
        let mut hits = Vec::new();
        match &*guard {
            SpreadsheetBackend::Workbook { sheets } => {
                for (s_idx, sheet) in sheets.iter().enumerate() {
                    for (r_idx, row) in sheet.plain_rows.iter().enumerate() {
                        for (c_idx, cell) in row.iter().enumerate() {
                            if cell.to_ascii_lowercase().contains(&q) {
                                hits.push(SheetSearchHit {
                                    sheet_index: s_idx as u32,
                                    sheet_name: sheet.name.clone(),
                                    row: r_idx as u64,
                                    column: c_idx as u32,
                                    preview: truncate_preview(cell, 80),
                                });
                                if hits.len() >= max_hits as usize {
                                    return Ok(hits);
                                }
                            }
                        }
                    }
                }
            }
            SpreadsheetBackend::Delimited {
                path, delimiter, ..
            } => {
                let file = File::open(path)?;
                let mut rdr = csv::ReaderBuilder::new()
                    .delimiter(*delimiter)
                    .has_headers(false)
                    .flexible(true)
                    .from_reader(BufReader::new(file));
                for (r_idx, result) in rdr.records().enumerate() {
                    let rec = match result {
                        Ok(r) => r,
                        Err(_) => continue,
                    };
                    for (c_idx, cell) in rec.iter().enumerate() {
                        if cell.to_ascii_lowercase().contains(&q) {
                            hits.push(SheetSearchHit {
                                sheet_index: 0,
                                sheet_name: self
                                    .sheet_metas
                                    .first()
                                    .map(|m| m.name.clone())
                                    .unwrap_or_else(|| "Sheet 1".to_string()),
                                row: r_idx as u64,
                                column: c_idx as u32,
                                preview: truncate_preview(cell, 80),
                            });
                            if hits.len() >= max_hits as usize {
                                return Ok(hits);
                            }
                        }
                    }
                }
            }
        }
        Ok(hits)
    }
}

fn read_delimited_window(
    path: &str,
    delimiter: u8,
    total_rows: u64,
    checkpoints: &[(u64, u64)],
    start_row: u64,
    limit: u32,
) -> Result<Vec<Vec<String>>, OpisError> {
    if start_row >= total_rows || limit == 0 {
        return Ok(Vec::new());
    }
    let cp_idx = (start_row / CSV_CHECKPOINT_STRIDE) as usize;
    let (cp_row, cp_byte) = checkpoints.get(cp_idx).copied().unwrap_or((0, 0));

    let file = File::open(path)?;
    let mut rdr = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .has_headers(false)
        .flexible(true)
        .from_reader(BufReader::new(file));

    let mut pos = csv::Position::new();
    pos.set_byte(cp_byte);
    pos.set_record(cp_row);
    rdr.seek(pos).map_err(|e| OpisError::ParseError {
        detail: format!("CSV seek error: {e}"),
    })?;

    let mut out_rows = Vec::with_capacity(limit as usize);
    let mut current_row = cp_row;
    for result in rdr.records() {
        let rec = result.map_err(|e| OpisError::ParseError {
            detail: format!("CSV read error: {e}"),
        })?;
        if current_row >= start_row {
            out_rows.push(
                rec.iter()
                    .map(|c| c.trim_start_matches('\u{feff}').to_string())
                    .collect(),
            );
            if out_rows.len() >= limit as usize {
                break;
            }
        }
        current_row += 1;
    }
    Ok(out_rows)
}

fn truncate_preview(s: &str, max_chars: usize) -> String {
    let mut out: String = s.chars().take(max_chars).collect();
    if s.chars().count() > max_chars {
        out.push('…');
    }
    out
}
