mod detect;
mod model;
mod pdf;
mod presentation;
mod sanitize;
mod spreadsheet;
mod text;
mod word;
mod zip_safe;

use std::sync::Arc;

pub use model::*;
pub use spreadsheet::SpreadsheetHandle;
pub use text::TextHandle;

uniffi::setup_scaffolding!();

#[uniffi::export]
pub fn detect_format(path: String, mime_hint: Option<String>) -> DocumentFormat {
    detect::detect_format_impl(&path, mime_hint.as_deref())
}

#[uniffi::export]
pub fn inspect_metadata(
    path: String,
    mime_hint: Option<String>,
) -> Result<DocumentMetadata, OpisError> {
    detect::base_metadata(&path, mime_hint.as_deref())
}

#[uniffi::export]
pub fn parse_word_document(
    path: String,
    image_cache_dir: String,
) -> Result<WordDocument, OpisError> {
    word::parse_word_document_impl(&path, &image_cache_dir)
}

#[uniffi::export]
pub fn parse_word_print_document(
    path: String,
    image_cache_dir: String,
) -> Result<PrintDocument, OpisError> {
    word::parse_word_print_document_impl(&path, &image_cache_dir)
}

#[uniffi::export]
pub fn parse_markdown_document(path: String) -> Result<WordDocument, OpisError> {
    text::parse_markdown_document_impl(&path)
}

#[uniffi::export]
pub fn parse_presentation(
    path: String,
    image_cache_dir: String,
) -> Result<PresentationDocument, OpisError> {
    presentation::parse_presentation_impl(&path, &image_cache_dir)
}

#[uniffi::export]
pub fn open_spreadsheet(path: String) -> Result<Arc<SpreadsheetHandle>, OpisError> {
    Ok(Arc::new(spreadsheet::open_spreadsheet_impl(&path)?))
}

#[uniffi::export]
pub fn open_text_document(path: String) -> Result<Arc<TextHandle>, OpisError> {
    Ok(Arc::new(text::open_text_document_impl(&path)?))
}

#[uniffi::export]
pub fn inspect_pdf(path: String) -> Result<PdfInfo, OpisError> {
    pdf::inspect_pdf_impl(&path)
}

#[uniffi::export]
pub fn unlock_pdf_to_path(
    input_path: String,
    password: String,
    output_path: String,
) -> Result<PdfInfo, OpisError> {
    pdf::unlock_pdf_to_path_impl(&input_path, &password, &output_path)
}

#[uniffi::export]
pub fn search_pdf_text(
    path: String,
    query: String,
    max_hits: u32,
    password: Option<String>,
) -> Result<Vec<PdfSearchHit>, OpisError> {
    pdf::search_pdf_text_impl(&path, &query, max_hits, password.as_deref())
}
