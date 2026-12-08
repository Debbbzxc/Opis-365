# Opis 365 v1.0.0

Opis 365 v1.0.0 is the initial release of the offline-first Android document viewer built with Jetpack Compose and a native Rust parsing engine (`opis-core`). Open and read PDFs, Word documents, spreadsheets, presentations, Markdown, and plain or structured text files locally on your device—no internet connection or account required.

## Highlights

- **Print Layout for Word & Rich Text:** View `.docx`, `.odt`, and `.rtf` files in a paginated Print Layout with page counters, document outline navigation, and match-by-match text search.
- **Unified Zoom & Pan Controls:** Pinch-to-zoom, double-tap zoom, smooth panning, and quick zoom-reset controls across document viewers.
- **In-Document Search:** Search within PDFs, Word documents, spreadsheets, and text/code files with next and previous match navigation.
- **Customizable Reading Experience:** Switch between **System**, **Paper** (Light), **Ink** (Dark), and **Sepia** themes, enable Material You dynamic color (Android 12+), invert bright PDF pages in dark mode, and adjust reading text scale (`80%`–`180%`).
- **Home Library & Reading Continuity:** Browse recent documents, filter by category (`All`, `PDF`, `Docs`, `Sheets`, `Slides`, `Text`), search recent files, pin favorites, and resume where you left off.
- **System Integration:** Open files directly from other apps via **"Open with Opis 365"**, inspect file metadata, share documents, and print PDFs through Android's print dialog.

## Supported Formats

| Category | Extensions | Capabilities |
| --- | --- | --- |
| **PDF** | `.pdf` | Password-protected PDF unlocking, text search, dark-mode page inversion, printing |
| **Word & Rich Text** | `.docx`, `.odt`, `.rtf` | Paginated Print Layout, outline navigation, text search |
| **Spreadsheets** | `.xlsx`, `.xls`, `.ods`, `.csv`, `.tsv` | Multi-sheet navigation, cell search, zoom & pan |
| **Presentations** | `.pptx`, `.odp` | Slide deck viewer with zoom & pan |
| **Markdown** | `.md`, `.markdown` | Formatted headings, lists, quotes, code blocks, tables, and outline |
| **Text & Code** | `.txt`, `.json`, `.xml`, `.log` | Monospace viewer with line-wrap toggle, search, and zoom |

## Installation

1. Download **`app-release.apk`** from the **Assets** section below.
2. Open the APK on your Android device and allow installation from unknown sources if prompted.

**Requirements:**
- Android 10 (API 29) or higher
- Supported ABIs: `arm64-v8a`, `x86_64`

## Verification

- **File:** `app-release.apk` (`53.34 MB` / `55,932,826` bytes)
- **SHA-256:** `68C23EE15FD7AB079775ABD87D96C3C1752CFBF3C7CD588DB6790E6289D695D5`
- **Signing Certificate SHA-256:** `43502068094be35b5be4d62dcdbe5c1db60a633b061879019fa3cdd664acd5a8`
