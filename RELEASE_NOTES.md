# Opis 365 v1.2.0

**Opis 365** is an **Android document viewer supporting multiple file types for reading/previewing with no editing overhead**. Built offline-first with Jetpack Compose and a native Rust parsing engine (`opis-core`), it opens PDFs, Word documents, spreadsheets, presentations, Markdown, and plain or structured text files locally on your device—with no user account, no cloud sync, and zero declared Android permissions.

## What's New in v1.2.0

- **Tactile Folio Material 3 Expressive Redesign:** Introduced a refreshed high-contrast Light and Dark color system (`ExpressiveFolioLightScheme` / `ExpressiveFolioDarkScheme`), per-category semantic color tokens (`LocalOpisExtendedColors`), an expressive `EditorialTypography` hierarchy, `MotionScheme.expressive()` spring animations, `MaterialShapes` document badges (`Cookie7Sided`, `Slanted`, `Clover4Leaf`, `SoftBurst`, `Gem`), and segmented grouped list containers.
- **Offline Nano Banana Visual Artwork:** Bundled six cohesive tactile-papercraft illustrations locally in `res/drawable-nodpi/` across the Home hero spotlight card, empty reading room, no-matches and empty-outline states, password unlock dialog, viewer error screen, and Appearance Studio header—preserving zero Android permissions and 100% offline operation.
- **Redesigned Home Library UX:** Upgraded the library with a collapsing `MediumFlexibleTopAppBar` and live document count subtitle, inline pill search bar, Hero Sanctuary spotlight card with one-tap resume for the most recently opened file, spring-animated category filter pills with counts, a horizontal Pinned folio carousel, a segmented Recent list with saved-position pills (`Page`, `Slide`, `Sheet`), one-tap Clear Filters, and a scroll-collapsing `MediumExtendedFloatingActionButton`.
- **Redesigned Viewer Chrome, Sheets & Dialogs:** Added a tonal viewer top bar with category-colored status pill, an expressive pill find-in-document dock with match counter, `ContainedLoadingIndicator` loading states, `HorizontalFloatingToolbar` with a speaker-notes indicator dot and active code-wrap state, an Appearance Studio sheet featuring a connected `ToggleButton` theme selector and live text-scale preview, a segmented Document Info sheet, and a custom `PasswordUnlockDialog`.
- **Unified Document Viewer Polish:** Consolidated document outlines into a shared `ExpressiveOutlineSheet` across PDF, Word, and Markdown viewers; upgraded the Presentation slide filmstrip with slide number pills and speaker-notes indicators; added a pill sheet switcher and cell inspector in the Spreadsheet viewer; styled rounded callout quotes, language-badged code blocks, and tables in Markdown; and added a tonal line-number gutter in the Text & Code viewer.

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

- **File:** `app-release.apk` (`16.25 MB` / `17,043,596` bytes)
- **APK SHA-256:** `0BCF9DC0C6F95270939E8C808F4DB5AEA571F3871B82F867CB860A2EA653E700`
- **Signing Certificate SHA-256:** `43502068094be35b5be4d62dcdbe5c1db60a633b061879019fa3cdd664acd5a8`
