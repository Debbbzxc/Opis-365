use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;
use std::sync::Mutex;

use calamine::{open_workbook_auto, Data, Reader as CalamineReader, Sheets};
use zip::ZipArchive;

use crate::detect::{base_metadata, is_ole_cfb_file};
use crate::model::{
    DocumentFormat, DocumentMetadata, OpisError, RowChunk, SheetMeta, SheetSearchHit,
};

const CSV_CHECKPOINT_STRIDE: u64 = 100;

enum SpreadsheetBackend {
    Workbook {
        sheets: Vec<(String, Vec<Vec<String>>, u32)>,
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
    meta: DocumentMetadata,
    sheet_metas: Vec<SheetMeta>,
    backend: Mutex<SpreadsheetBackend>,
}

#[uniffi::export]
impl SpreadsheetHandle {
    pub fn metadata(&self) -> DocumentMetadata {
        self.meta.clone()
    }

    pub fn sheet_metas(&self) -> Vec<SheetMeta> {
        self.sheet_metas.clone()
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
                let (_, rows, _) =
                    sheets
                        .get(sheet_index as usize)
                        .ok_or_else(|| OpisError::ParseError {
                            detail: format!("Sheet index {sheet_index} out of bounds"),
                        })?;
                let total = rows.len() as u64;
                let start = (start_row as usize).min(rows.len());
                let end = start.saturating_add(limit as usize).min(rows.len());
                Ok(RowChunk {
                    start_row: start as u64,
                    total_rows: total,
                    rows: rows[start..end].to_vec(),
                })
            }
            SpreadsheetBackend::Delimited {
                path,
                delimiter,
                total_rows,
                checkpoints,
                ..
            } => {
                if sheet_index != 0 {
                    return Err(OpisError::ParseError {
                        detail: "CSV/TSV files have only one sheet".to_string(),
                    });
                }
                if start_row >= *total_rows || limit == 0 {
                    return Ok(RowChunk {
                        start_row,
                        total_rows: *total_rows,
                        rows: Vec::new(),
                    });
                }
                let cp_idx = (start_row / CSV_CHECKPOINT_STRIDE) as usize;
                let (cp_row, cp_byte) = checkpoints
                    .get(cp_idx)
                    .copied()
                    .unwrap_or((0, 0));

                let file = File::open(path)?;
                let mut rdr = csv::ReaderBuilder::new()
                    .delimiter(*delimiter)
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

                Ok(RowChunk {
                    start_row,
                    total_rows: *total_rows,
                    rows: out_rows,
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
                for (s_idx, (s_name, rows, _)) in sheets.iter().enumerate() {
                    for (r_idx, row) in rows.iter().enumerate() {
                        for (c_idx, cell) in row.iter().enumerate() {
                            if cell.to_ascii_lowercase().contains(&q) {
                                hits.push(SheetSearchHit {
                                    sheet_index: s_idx as u32,
                                    sheet_name: s_name.clone(),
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

fn truncate_preview(s: &str, max_chars: usize) -> String {
    let mut out: String = s.chars().take(max_chars).collect();
    if s.chars().count() > max_chars {
        out.push('…');
    }
    out
}

fn format_cell(cell: &Data) -> String {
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

fn check_ods_encrypted(path: &Path) -> bool {
    if let Ok(file) = File::open(path) {
        if let Ok(mut archive) = ZipArchive::new(BufReader::new(file)) {
            if let Ok(mut entry) = archive.by_name("META-INF/manifest.xml") {
                let mut s = String::new();
                if entry.read_to_string(&mut s).is_ok() {
                    return s.contains("encryption-data");
                }
            }
        }
    }
    false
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

            let names = workbook.sheet_names().to_vec();
            let mut sheets_data = Vec::with_capacity(names.len());
            let mut sheet_metas = Vec::with_capacity(names.len());
            let mut total_rows_all = 0u64;

            for (idx, name) in names.iter().enumerate() {
                if let Ok(range) = workbook.worksheet_range(name) {
                    let mut rows_vec: Vec<Vec<String>> = Vec::with_capacity(range.height());
                    let mut max_cols = 0u32;
                    for r in range.rows() {
                        let row_strings: Vec<String> = r.iter().map(format_cell).collect();
                        max_cols = max_cols.max(row_strings.len() as u32);
                        rows_vec.push(row_strings);
                    }
                    let rc = rows_vec.len() as u64;
                    total_rows_all += rc;
                    sheet_metas.push(SheetMeta {
                        index: idx as u32,
                        name: name.clone(),
                        row_count: rc,
                        column_count: max_cols,
                    });
                    sheets_data.push((name.clone(), rows_vec, max_cols));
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
