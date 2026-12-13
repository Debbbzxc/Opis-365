<div align="center">

<img src="docs/assets/banner.svg" alt="Opis 365 — Offline-First Android Document Viewer" width="100%" />

<p>
  <strong>Android document viewer supporting multiple file types for reading/previewing with no editing overhead.</strong>
</p>

<p>
  <a href="https://github.com/Debbbzxc/Opis-365/releases/latest">
    <img src="https://img.shields.io/badge/Release-v1.2.0-2A5C82?style=for-the-badge" alt="Release v1.2.0" />
  </a>
  <img src="https://img.shields.io/badge/Android-10%2B%20(API%2029)-4A6B5D?style=for-the-badge" alt="Android 10+ (API 29)" />
  <img src="https://img.shields.io/badge/UI-Jetpack%20Compose-2A5C82?style=for-the-badge" alt="Jetpack Compose" />
  <img src="https://img.shields.io/badge/Core-Rust%20%2B%20UniFFI-B85A3A?style=for-the-badge" alt="Rust + UniFFI" />
  <img src="https://img.shields.io/badge/Permissions-Zero%20Declared-1C1B18?style=for-the-badge" alt="Zero Permissions" />
</p>

<p>
  <a href="https://github.com/Debbbzxc/Opis-365/releases/latest">
    <img src="docs/assets/badge-github.svg" alt="Get it on GitHub" height="54" />
  </a>
  &nbsp;&nbsp;
  <a href="https://apps.obtainium.imranr.dev/redirect?r=obtainium://add/https://github.com/Debbbzxc/Opis-365">
    <img src="docs/assets/badge-obtainium.svg" alt="Get it on Obtainium" height="54" />
  </a>
</p>

</div>

---

## Overview

**Opis 365** is an **Android document viewer supporting multiple file types for reading/previewing with no editing overhead**. Built to be privacy-focused and offline-first, it opens PDFs, Word documents (including legacy `.doc`), spreadsheets, presentations, Markdown files, and structured plain text or source files entirely on-device—with no user account, no cloud sync, and **zero declared Android permissions** (not even `INTERNET`).

The user interface follows a **Tactile Folio** Material 3 Expressive design system crafted in Jetpack Compose with bundled offline Nano Banana illustrations, backed by `opis-core`, a native Rust parsing library compiled for `arm64-v8a` and `x86_64` and bridged to Kotlin through UniFFI, along with bundled OFL-1.1 metric-compatible fonts (`Carlito`, `Caladea`, and `Liberation`) for consistent cross-platform document typography.

---

## Screenshots

The previews below were rendered directly from the app's Jetpack Compose UI via the Android Compose Preview renderer.

<table>
  <tr>
    <td align="center" width="25%">
      <img src="docs/screenshots/home-light.png" alt="Home Library in Light Theme" width="100%" />
      <br />
      <sub><strong>Home Library (Light)</strong><br />Category filters, pinned favorites, and recent documents</sub>
    </td>
    <td align="center" width="25%">
      <img src="docs/screenshots/home-dark.png" alt="Home Library in Dark Theme" width="100%" />
      <br />
      <sub><strong>Home Library (Dark)</strong><br />High-contrast dark surface with file type badges</sub>
    </td>
    <td align="center" width="25%">
      <img src="docs/screenshots/reader-light.png" alt="Document Reader in Light Theme" width="100%" />
      <br />
      <sub><strong>Document Reader (Light)</strong><br />Formatted headings, quotes, code blocks, and tables</sub>
    </td>
    <td align="center" width="25%">
      <img src="docs/screenshots/slides-dark.png" alt="Presentation Viewer in Dark Theme" width="100%" />
      <br />
      <sub><strong>Presentation Viewer (Dark)</strong><br />Slide deck canvas, bottom filmstrip, and speaker notes</sub>
    </td>
  </tr>
</table>

---

## Features

### Dedicated Document Viewers

- **PDF Viewer (`PdfViewer`):** Native page rendering via Android's `PdfRenderer` with LRU bitmap caching, password-protected PDF unlocking powered by `lopdf`, document outline sheet navigation, match-by-match text search, optional dark-mode page color inversion, and Android print dialog integration.
- **Word & Rich Text Print Layout & Mobile View (`PrintDocumentViewer`):** Renders `.doc` (legacy Word 97–2003), `.docx`, `.odt`, and `.rtf` files in a paginated Print Layout (`WebView`-backed desk canvas) with a one-tap **Mobile View** toggle for reflowable reading, bundled OFL-1.1 metric-compatible fonts (`Carlito`, `Caladea`, `Liberation`), tables/styles/math rendering, live page counters, outline navigation, and match-by-match find-in-page search.
- **Spreadsheet Viewer (`SpreadsheetViewer`):** Handles `.xlsx`, `.xls`, `.ods`, `.csv`, and `.tsv` files with rich cell styling (background and text colors, borders, alignment, number formatting, merged cells, column widths, row heights, and frozen header rows), lazy chunked row streaming (`120` rows per chunk), multi-sheet tab switching, cell inspection/copying, and in-sheet search across cells.
- **Presentation Viewer (`PresentationViewer`):** Displays `.pptx` and `.odp` decks on a high-fidelity HTML slide canvas preserving slide aspect ratios, theme colors, shapes, and embedded images, alongside a horizontal slide pager, bottom slide filmstrip, speaker notes sheet, per-slide zoom tracking, and slide search.
- **Markdown & Rich Text (`RichDocumentViewer`):** Renders `.md` and `.markdown` files with formatted headings, inline bold/italic/underline/strikethrough/code runs, links, blockquotes, nested lists, syntax-labeled code blocks, tables, and an interactive outline sheet.
- **Text & Code Viewer (`CodeTextViewer`):** Streams `.txt`, `.json`, `.xml`, and `.log` files in `150`-line chunks with line numbers, optional syntax highlighting, line-wrap toggle, text selection, and line search.

### Reading Experience

- **Three Built-In Themes:** Switch seamlessly between **System**, **Light**, and **Dark** reading surfaces from either the Home top bar or the Viewer contextual Appearance sheet.
- **Material You Dynamic Color:** Optional Android 12+ (`API 31+`) dynamic color palette support for app chrome alongside the curated Warm Editorial palette.
- **Dark-Mode PDF Inversion:** Optionally invert bright PDF pages when reading on a dark surface, toggleable inside the PDF Appearance sheet.
- **Adjustable Reading Scale:** Scale document typography from `80%` to `180%` for reflowable text, code, and Word Mobile View reading.
- **Unified Zoom, Pan & Immersive Mode:** Consistent pinch-to-zoom, double-tap zoom, smooth panning (`ZoomableContainer`), and single-tap immersive chrome toggling across viewers.

### In-Document Search

- Search across PDFs, Print Layout Word documents, spreadsheets, presentations, Markdown, and plain text/code files.
- Step forward and backward through matches with live match counters (`active / total`) and automatic scrolling/jumping to the active match.

### Home Library & Reading Continuity

- **Quick Filtering & Search:** Filter recent files by category (`All`, `PDF`, `Docs`, `Sheets`, `Slides`, `Text`) and search recent filenames on the Home screen.
- **Pinned Favorites & Recents:** Pin frequently referenced documents to the top of the library or remove entries from history.
- **Position Memory:** Automatically saves and restores your last page, scroll offset, or active spreadsheet tab via Jetpack DataStore.

### Android System Integration

- **"Open with Opis 365":** `ViewerActivity` registers `ACTION_VIEW` intent filters for exact document MIME types and fallback filename extensions over `content://` and `file://` URIs.
- **Inspect, Share & Print:** View document metadata (format, size, title, author, page/sheet/word counts, encryption status), share files securely via `FileProvider`, and send PDFs directly to Android's `PrintManager`.

---

## Supported Formats

Format detection uses both MIME hints and file signatures/extensions inside `opis-core`.

| Category | Extensions | Parser / Renderer | Capabilities |
| :--- | :--- | :--- | :--- |
| **PDF** | `.pdf` | `lopdf` + Android `PdfRenderer` | Password unlock, text search, outline navigation, dark-mode inversion, printing |
| **Word & Rich Text** | `.doc`, `.docx`, `.odt`, `.rtf` | `OLE/CFB` + `zip` + `quick-xml` + `PrintDocumentViewer` | Paginated Print Layout, Mobile View toggle, bundled OFL fonts, tables/math, outline, match-by-match search |
| **Spreadsheets** | `.xlsx`, `.xls`, `.ods`, `.csv`, `.tsv` | `calamine` + `csv` + `SpreadsheetViewer` | Styled cells, number formatting, merged cells, frozen rows, multi-sheet tabs, chunked streaming, cell copy & search |
| **Presentations** | `.pptx`, `.odp` | `zip` + `quick-xml` + `PresentationViewer` | High-fidelity HTML slide canvas, shapes/themes/images, filmstrip scrubber, speaker notes, slide search, zoom |
| **Markdown** | `.md`, `.markdown` | `pulldown-cmark` + `RichDocumentViewer` | Headings, lists, blockquotes, code blocks, tables, hyperlinks, outline navigation |
| **Text & Code** | `.txt`, `.json`, `.xml`, `.log` | Streaming `TextHandle` + `encoding_rs` + `CodeTextViewer` | Chunked line loading, syntax tinting, line numbers, line-wrap toggle, text search |

---

## Architecture

Opis 365 separates presentation and Android platform integration (Kotlin + Jetpack Compose) from document parsing and search (Rust `opis-core`).

```mermaid
flowchart TD
    UI["Android App (Jetpack Compose & Material 3 Expressive)"] -->|"State & Intents"| Viewers["Document Viewers (PDF, Print Layout, Sheets, Slides, Markdown, Code)"]
    UI -->|"Preferences & Recents"| DataStore["Jetpack DataStore (AppPreferences & RecentDocument History)"]
    Viewers -->|"Bitmap Rendering"| PdfRenderer["Android PdfRenderer & PrintManager"]
    Viewers -->|"Paginated HTML"| WebView["Android WebView (Print Layout)"]
    Viewers -->|"Suspend Calls (Dispatchers.IO)"| Engine["RustDocumentEngine"]
    Engine -->|"UniFFI JNA Bindings (opis_core.kt)"| NativeLib["libopis_core.so (arm64-v8a / x86_64)"]
    NativeLib --> Core["Rust crate: opis-core"]
    Core --> PDF["lopdf (PDF inspect, unlock, search)"]
    Core --> XML["OLE/CFB + zip + quick-xml (DOC, DOCX, ODT, PPTX, ODP)"]
    Core --> Sheets["calamine + csv (XLSX, XLS, ODS, CSV, TSV)"]
    Core --> Text["pulldown-cmark + encoding_rs (MD, TXT, JSON, XML, LOG)"]
```

### Project Layout

```text
Opis 365/
├── android/
│   ├── app/
│   │   ├── build.gradle.kts              # Android app config (compileSdk 36, minSdk 29, R8 enabled)
│   │   ├── proguard-rules.pro            # R8 keep rules for UniFFI, JNA, and Kotlin serialization
│   │   └── src/
│   │       ├── main/
│   │       │   ├── AndroidManifest.xml   # MainActivity, ViewerActivity intent filters, FileProvider
│   │       │   ├── assets/fonts/         # Bundled OFL-1.1 fonts (Carlito, Caladea, Liberation)
│   │       │   ├── java/com/opis365/viewer/
│   │       │   │   ├── data/             # Models, DocumentRepository, RustDocumentEngine
│   │       │   │   └── ui/               # HomeScreen, ViewerScreen, ViewerViewModel, viewers, theme
│   │       │   ├── java/uniffi/opis_core/# Generated UniFFI Kotlin bindings
│   │       │   └── jniLibs/              # Prebuilt native shared libraries (arm64-v8a, x86_64)
│   │       └── debug/                    # Debug sample seeder & Compose previews
│   └── gradle/libs.versions.toml         # Dependency version catalog
├── rust/
│   ├── Cargo.toml                        # Workspace: opis-core + uniffi-bindgen
│   ├── .cargo/config.toml                # Android NDK clang linkers & 16 KB page-size flags
│   ├── opis-core/
│   │   ├── Cargo.toml
│   │   ├── src/
│   │   │   ├── detect.rs, lib.rs, model.rs, pdf.rs, text.rs
│   │   │   ├── word/                     # doc_legacy, docx*, odt*, rtf, html
│   │   │   ├── spreadsheet/              # loader, numfmt, ods_styles, xlsx_styles, xml
│   │   │   └── presentation/             # common, odp, pptx*, shapes, theme
│   │   └── tests/formats_test.rs         # Format & parser integration tests
│   └── uniffi-bindgen/                   # Local UniFFI CLI binary for regenerating Kotlin bindings
├── scripts/
│   └── build-rust-android.ps1            # Windows helper to build both ABIs & UniFFI bindings
├── docs/
│   ├── assets/                           # README banner and store badges (SVG)
│   └── screenshots/                      # Compose Preview screenshots
├── RELEASE_NOTES.md                      # v1.2.0 release summary and verification hashes
└── README.md
```

### Tech Stack

| Layer | Technology | Version / Details |
| :--- | :--- | :--- |
| **Android Build** | Android Gradle Plugin / Kotlin | AGP `9.0.1`, Kotlin `2.3.20`, Java `17` |
| **SDK Targets** | Android SDK | `minSdk 29` (Android 10), `compileSdk 36`, `targetSdk 36` |
| **UI Toolkit** | Jetpack Compose + Material 3 | Compose BOM `2026.03.01`, Material 3 `1.5.0-alpha15` |
| **Persistence & Media** | Jetpack DataStore / Coil / Serialization | DataStore `1.1.4`, Coil `2.7.0`, `kotlinx-serialization-json` `1.8.0` |
| **FFI Bridge** | UniFFI + JNA | `uniffi` `0.28`, `net.java.dev.jna:jna:5.16.0@aar` |
| **Rust Core** | `opis-core` (Edition 2021) | `lopdf 0.34`, `calamine 0.26`, `quick-xml 0.37`, `zip ~2.2.0`, `pulldown-cmark 0.12`, `csv 1`, `encoding_rs 0.8` |

---

## Installation & Verification

### Requirements

- **OS:** Android 10 (API 29) or higher
- **Supported ABIs:** `arm64-v8a`, `x86_64`

### Option 1: GitHub Releases (Direct APK)

1. Open the [Latest Release](https://github.com/Debbbzxc/Opis-365/releases/latest) page and download **`app-release.apk`**.
2. Open the downloaded APK on your Android device and allow installation from your browser or file manager if prompted.

### Option 2: Obtainium (Automatic Release Tracking)

Click the **Get it on Obtainium** badge at the top of this page to add the repository directly, or configure Obtainium manually:

1. Open Obtainium and tap **Add App**.
2. Enter the repository URL:
   ```text
   https://github.com/Debbbzxc/Opis-365
   ```
3. Obtainium tracks GitHub Releases automatically and notifies you when updates are published.

### Release Verification (`v1.2.0`)

Verify the integrity and signing identity of `app-release.apk` before installing:

| Property | Value |
| :--- | :--- |
| **File** | `app-release.apk` (`16.25 MB` / `17,043,596` bytes) |
| **APK SHA-256** | `0BCF9DC0C6F95270939E8C808F4DB5AEA571F3871B82F867CB860A2EA653E700` |
| **Signing Certificate SHA-256** | `43502068094be35b5be4d62dcdbe5c1db60a633b061879019fa3cdd664acd5a8` |

---

## Building from Source

### Prerequisites

- **JDK 17**
- **Android SDK** (`compileSdk 36`, `minSdk 29`) and **Android NDK** (`28.2.13676358` is configured in `rust/.cargo/config.toml`; adjust paths if your NDK version differs)
- **Rust toolchain** with Android cross-compilation targets:
  ```bash
  rustup target add aarch64-linux-android x86_64-linux-android
  ```

### 1. Test and Build the Rust Core (`opis-core`)

Run the Rust unit/format tests and build the Android shared libraries from `rust/`:

```bash
cd rust
cargo test
cargo build --release --target aarch64-linux-android -p opis-core
cargo build --release --target x86_64-linux-android -p opis-core
```

Copy the compiled libraries into Android's `jniLibs` directory (note the `16 KB` page-size linker flag is already enabled in `rust/.cargo/config.toml`):

- `rust/target/aarch64-linux-android/release/libopis_core.so` -> `android/app/src/main/jniLibs/arm64-v8a/libopis_core.so`
- `rust/target/x86_64-linux-android/release/libopis_core.so` -> `android/app/src/main/jniLibs/x86_64/libopis_core.so`

If you modify exported `#[uniffi::export]` functions or models in `rust/opis-core`, regenerate the Kotlin bindings using the workspace `uniffi-bindgen` crate:

```bash
cargo run -p uniffi-bindgen -- generate --library target/aarch64-linux-android/release/libopis_core.so --language kotlin --out-dir ../android/app/src/main/java
```

On Windows, you can run `.\scripts\build-rust-android.ps1` from the repository root to build both Android ABIs, copy the `.so` files into `jniLibs/`, and regenerate the UniFFI Kotlin bindings in one step.

### 2. Build the Android App

From the `android/` directory:

```bash
# Debug APK (Windows: .\gradlew.bat assembleDebug)
./gradlew assembleDebug

# Release APK (Windows: .\gradlew.bat assembleRelease)
./gradlew assembleRelease
```

To produce a signed release APK, either create `android/keystore.properties` (git-ignored) with `storeFile`, `storePassword`, `keyAlias`, and `keyPassword`, or set the environment variables `OPIS_KEYSTORE_PATH`, `OPIS_KEYSTORE_PASSWORD`, `OPIS_KEY_ALIAS`, and `OPIS_KEY_PASSWORD`.

---

## Privacy & Permissions

Opis 365 declares **zero `<uses-permission>` entries** in `android/app/src/main/AndroidManifest.xml`:

- **No network access:** No `INTERNET` or `ACCESS_NETWORK_STATE` permission is requested; documents are never uploaded or fetched remotely.
- **No broad storage scan:** Files are opened strictly through Android's Storage Access Framework (`OpenDocument`) or explicit `ACTION_VIEW` intents from other apps, using scoped URI permissions.
- **Local persistence only:** Recent file metadata, reading positions, and appearance preferences are stored privately in app DataStore preferences; cached fallback copies and decoded media stay inside the app's private storage and cache directories.

---

## Release Notes

See [RELEASE_NOTES.md](RELEASE_NOTES.md) for detailed `v1.2.0` highlights and verification metadata.
