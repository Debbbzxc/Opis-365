# Opis 365 v1.1.0

**Opis 365** is an **Android document viewer supporting multiple file types for reading/previewing with no editing overhead**. Built offline-first with Jetpack Compose and a native Rust parsing engine (`opis-core`), it opens PDFs, Word documents, spreadsheets, presentations, Markdown, and plain or structured text files locally on your device—with no user account, no cloud sync, and zero declared Android permissions.

## What's New in v1.1.0

- **Legacy `.doc` (Word 97–2003) Support:** Added native OLE/CFB `.doc` parsing inside `opis-core` along with `application/msword` and `.doc` Android intent filters for **Open with Opis 365**.
- **High-Fidelity Word Print Layout & Mobile View:** Rewrote the modular `.docx`/`.odt` layout engine for improved fidelity across styles, tables, math, and embedded images, added a one-tap **Mobile View** toggle with adjustable reading text scale (`80%`–`180%`), and bundled OFL-1.1 metric-compatible fonts (`Carlito`, `Caladea`, `Liberation Sans/Serif/Mono`).
- **Richly Styled Spreadsheet Viewer:** Added styling support for `.xlsx` and `.ods` workbooks, including cell background and text colors, borders, typography, alignment, number formatting, merged cells, column widths, row heights, and frozen header rows.
- **High-Fidelity Presentation Canvas:** Rebuilt `.pptx` and `.odp` rendering into an aspect-ratio-preserving HTML slide canvas with theme colors, shapes, layouts, embedded images, filmstrip scrubbing, and speaker notes.
- **~76% Smaller Release APK:** Enabled R8 code minification and resource shrinking, reducing `app-release.apk` from `53.34 MB` (`v1.0.0`) to `12.77 MB` (`v1.1.0`).
- **Lifecycle Stability & Streamlined Appearance:** Introduced `ViewerViewModel` to preserve open documents across configuration changes and cleanly release native handles, and streamlined Appearance settings (`System`, `Light`, `Dark`) to surface relevant controls per viewer.

## Supported Formats

| Category | Extensions | Capabilities |
| --- | --- | --- |
| **PDF** | `.pdf` | Password-protected PDF unlocking, text search, outline navigation, dark-mode page inversion, printing |
| **Word & Rich Text** | `.doc`, `.docx`, `.odt`, `.rtf` | Paginated Print Layout, Mobile View toggle, bundled OFL fonts, tables/math, outline, match-by-match search |
| **Spreadsheets** | `.xlsx`, `.xls`, `.ods`, `.csv`, `.tsv` | Styled cells, number formatting, merged cells, frozen rows, multi-sheet navigation, cell copy & search |
| **Presentations** | `.pptx`, `.odp` | High-fidelity slide canvas with shapes, themes, images, filmstrip scrubber, speaker notes, zoom & search |
| **Markdown** | `.md`, `.markdown` | Formatted headings, lists, quotes, code blocks, tables, hyperlinks, and outline navigation |
| **Text & Code** | `.txt`, `.json`, `.xml`, `.log` | Chunked streaming monospace viewer with syntax tinting, line-wrap toggle, search, and zoom |

## Installation

1. Download **`app-release.apk`** from the **Assets** section below.
2. Open the APK on your Android device and allow installation from unknown sources if prompted.

**Requirements:**
- Android 10 (API 29) or higher
- Supported ABIs: `arm64-v8a`, `x86_64`

## Verification

- **File:** `app-release.apk` (`12.77 MB` / `13,389,796` bytes)
- **APK SHA-256:** `37F0C5CDF3D73302AAA8C2EB3ABB9A347B31883EE2EB64BECBBB36031E0B5AD4`
- **Signing Certificate SHA-256:** `43502068094be35b5be4d62dcdbe5c1db60a633b061879019fa3cdd664acd5a8`
