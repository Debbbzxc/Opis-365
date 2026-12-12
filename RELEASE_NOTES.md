# Opis 365 v1.1.1

**Opis 365** is an **Android document viewer supporting multiple file types for reading/previewing with no editing overhead**. Built offline-first with Jetpack Compose and a native Rust parsing engine (`opis-core`), it opens PDFs, Word documents, spreadsheets, presentations, Markdown, and plain or structured text files locally on your device—with no user account, no cloud sync, and zero declared Android permissions.

## What's New in v1.1.1

- **Hardened WebView Virtual Origin:** Migrated Word Print Layout and Presentation viewers to a sandboxed virtual origin (`https://appassets.androidplatform.net/`), disabling `file://` and arbitrary network access, serving bundled fonts and extracted media through path-validated handlers, and blocking unsafe link schemes (`javascript:`, `file:`, `content:`, `intent:`).
- **Rust Core (`opis-core`) Security & Reliability:** Added HTML, URL, and font-face sanitization, streaming ZIP decompression caps (32 MB XML/text, 20 MB media), cycle detection for PDF outline traversal, UniFFI Android cleaner support (`android_cleaner = true`) for reliable native resource cleanup, and portable Android NDK build script discovery.
- **URI, File & Cache Hardening:** Blocked `file://` access to private app directories, disabled Android backup (`allowBackup="false"`), switched opened/fallback document caching to atomic temp-file writes with filename sanitization and truncation, added periodic cache pruning and unlocked-PDF cleanup, fixed `OpenDocument` persistable URI permissions and internal viewer intent extras, and added clear error states for expired URI permissions.
- **Viewer Stability, Accessibility & Lint Fixes:** Improved state and zoom tracking (`WebViewScaleState`) across native and WebView viewers, fixed presentation deck/theme updates, moved file sharing off the main thread, added cancellation-aware PDF printing, centralized strings and accessibility content descriptions in `strings.xml`, and resolved Android Lint warnings (`LocalResources`, KTX `toUri`, `PluralsCandidate`).
- **Expanded Test Coverage:** Added Android unit tests (`DocumentRepositoryHelpersTest`, `ModelsAndFormatsTest`) and Rust tests covering ZIP limits, sanitization, and cyclic PDF outlines.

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

- **File:** `app-release.apk` (`12.82 MB` / `13,439,560` bytes)
- **APK SHA-256:** `6233FFF8B40175E12046BFDE530CE2E328088D04C9440F9909351B42D4C33717`
- **Signing Certificate SHA-256:** `43502068094be35b5be4d62dcdbe5c1db60a633b061879019fa3cdd664acd5a8`
