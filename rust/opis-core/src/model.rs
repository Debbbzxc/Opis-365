use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum DocumentFormat {
    Pdf,
    Doc,
    Docx,
    Odt,
    Rtf,
    Xlsx,
    Xls,
    Ods,
    Csv,
    Tsv,
    Pptx,
    Odp,
    Txt,
    Md,
    Json,
    Xml,
    Log,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum DocumentCategory {
    Pdf,
    Word,
    Spreadsheet,
    Presentation,
    Text,
    Unknown,
}

#[derive(Debug, Error, uniffi::Error)]
pub enum OpisError {
    #[error("File not found: {detail}")]
    FileNotFound { detail: String },
    #[error("Unsupported file format: {detail}")]
    UnsupportedFormat { detail: String },
    #[error("Password required to open this document")]
    PasswordRequired,
    #[error("Incorrect password")]
    InvalidPassword,
    #[error("Failed to parse document: {detail}")]
    ParseError { detail: String },
    #[error("I/O error: {detail}")]
    IoError { detail: String },
}

impl From<std::io::Error> for OpisError {
    fn from(err: std::io::Error) -> Self {
        if err.kind() == std::io::ErrorKind::NotFound {
            OpisError::FileNotFound {
                detail: err.to_string(),
            }
        } else {
            OpisError::IoError {
                detail: err.to_string(),
            }
        }
    }
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct DocumentMetadata {
    pub format: DocumentFormat,
    pub category: DocumentCategory,
    pub file_name: String,
    pub file_size_bytes: u64,
    pub mime_type: String,
    pub title: Option<String>,
    pub author: Option<String>,
    pub page_or_sheet_count: Option<u32>,
    pub word_or_row_count: Option<u64>,
    pub is_encrypted: bool,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct TextRun {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub code: bool,
    pub link_url: Option<String>,
    pub color_hex: Option<String>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct TableRow {
    pub cells: Vec<String>,
}

#[derive(Debug, Clone, uniffi::Enum)]
pub enum DocBlock {
    Heading {
        level: u8,
        runs: Vec<TextRun>,
        anchor_id: String,
    },
    Paragraph {
        runs: Vec<TextRun>,
    },
    ListItem {
        ordered: bool,
        index: u32,
        depth: u8,
        runs: Vec<TextRun>,
    },
    Quote {
        runs: Vec<TextRun>,
    },
    CodeBlock {
        language: Option<String>,
        code: String,
    },
    Table {
        headers: Vec<String>,
        rows: Vec<TableRow>,
    },
    Image {
        file_path: String,
        caption: Option<String>,
    },
    Divider,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct OutlineItem {
    pub title: String,
    pub level: u8,
    pub target_index: u32,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct WordDocument {
    pub metadata: DocumentMetadata,
    pub blocks: Vec<DocBlock>,
    pub outline: Vec<OutlineItem>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct PrintDocument {
    pub metadata: DocumentMetadata,
    pub html_body: String,
    pub page_width_pt: f32,
    pub page_height_pt: f32,
    pub margin_top_pt: f32,
    pub margin_right_pt: f32,
    pub margin_bottom_pt: f32,
    pub margin_left_pt: f32,
    pub header_html: Option<String>,
    pub footer_html: Option<String>,
    pub outline: Vec<OutlineItem>,
    pub image_cache_dir: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct SlideModel {
    pub index: u32,
    pub title: Option<String>,
    pub blocks: Vec<DocBlock>,
    pub notes: Option<String>,
    pub html_canvas: String,
    pub background_css: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct PresentationDocument {
    pub metadata: DocumentMetadata,
    pub slides: Vec<SlideModel>,
    pub slide_width_pt: f32,
    pub slide_height_pt: f32,
    pub image_cache_dir: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct SheetMeta {
    pub index: u32,
    pub name: String,
    pub row_count: u64,
    pub column_count: u32,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct RowChunk {
    pub start_row: u64,
    pub total_rows: u64,
    pub rows: Vec<Vec<String>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, uniffi::Enum)]
pub enum CellAlign {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, uniffi::Enum)]
pub enum CellVAlign {
    Top,
    Middle,
    #[default]
    Bottom,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CellStyle {
    pub bg_hex: Option<String>,
    pub fg_hex: Option<String>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub font_size_pt: Option<f32>,
    pub h_align: CellAlign,
    pub v_align: CellVAlign,
    pub wrap_text: bool,
    pub border_top: Option<String>,
    pub border_right: Option<String>,
    pub border_bottom: Option<String>,
    pub border_left: Option<String>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct StyledCell {
    pub text: String,
    pub style_id: Option<u32>,
    pub col_span: u32,
    pub row_span: u32,
    pub merged_hidden: bool,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct StyledRow {
    pub height_pt: Option<f32>,
    pub cells: Vec<StyledCell>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct StyledRowChunk {
    pub start_row: u64,
    pub total_rows: u64,
    pub rows: Vec<StyledRow>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct SheetLayoutInfo {
    pub sheet_index: u32,
    pub column_widths_dp: Vec<f32>,
    pub default_row_height_pt: f32,
    pub frozen_rows: u32,
    pub styles: Vec<CellStyle>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct SheetSearchHit {
    pub sheet_index: u32,
    pub sheet_name: String,
    pub row: u64,
    pub column: u32,
    pub preview: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SyntaxKind {
    Normal,
    Key,
    StringLiteral,
    Number,
    Keyword,
    Punctuation,
    Tag,
    AttributeName,
    AttributeValue,
    Comment,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct SyntaxSpan {
    pub text: String,
    pub kind: SyntaxKind,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct TextLine {
    pub line_number: u64,
    pub text: String,
    pub spans: Vec<SyntaxSpan>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct TextLineChunk {
    pub start_line: u64,
    pub total_lines: u64,
    pub lines: Vec<TextLine>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct TextSearchHit {
    pub line_number: u64,
    pub column: u32,
    pub preview: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct PdfInfo {
    pub metadata: DocumentMetadata,
    pub page_count: u32,
    pub is_encrypted: bool,
    pub outline: Vec<OutlineItem>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct PdfSearchHit {
    pub page_index: u32,
    pub snippet: String,
}
