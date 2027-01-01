# Microsoft Store listing draft (Partner Center)

Draft Partner Center submission content for Iqleb. Iqleb is not in the
Microsoft Store. Before you paste a claim, check it against
[`README.md`](../../README.md), [`SECURITY.md`](../../SECURITY.md),
[`docs/architecture/product-boundaries.md`](../architecture/product-boundaries.md)
and the output of `iqleb formats`.
Do not promise add-ons, cloud storage, editing features, or video transcoding.

See [`microsoft-store.md`](microsoft-store.md) for package build, local
testing, and certification runbooks.

---

## Metadata

| Field | Value |
|---|---|
| Product name | `Iqleb` |
| Publisher display name | `Iqleb` |
| Category | `Utilities & tools` |
| Pricing | `Free` |
| Network / internet required | No — Iqleb's own code works offline without accounts, uploads, or telemetry |
| Hardware requirements | Windows 11 x64 with the system WebView2 runtime included in Windows 11 |
| Supported languages (12 UI locales) | English (`en`), العربية / Arabic RTL (`ar`), Deutsch (`de`), Español (`es`), Français (`fr`), Italiano (`it`), 日本語 (`ja`), 한국어 (`ko`), Nederlands (`nl`), Polski (`pl`), Português (Brasil) (`pt-BR`), 简体中文 (`zh-CN`) |

---

## Short description

Offline file converter for Parquet, Excel, CSV, images, documents, audio,
video containers, captions, archives, fonts, 3D models, and decks — no uploads,
no accounts, and no data editing.

---

## Full description

Iqleb turns data files Excel cannot open — such as Parquet — into Excel files
on your own computer, without uploading them.

Everything runs offline in one native program. There is no account, no cloud
service, no telemetry, and no Python, Java, Office, or LibreOffice required.
Iqleb converts files and never edits their contents, runs SQL queries, or
modifies your originals. Converted files are written next to the source files
by default.

SUPPORTED FORMAT FAMILIES
- Tabular: Parquet, Arrow/Feather, CSV, TSV, PSV, JSON, JSONL, MessagePack,
  BSON, CBOR, Excel (.xlsx; .xls/.xlsb/.xlsm/.xltm/.xltx/.xlam read-only),
  ODS, SQLite (.db/.sqlite/.sqlite3 read-only). Read-only inputs: Avro, ORC,
  DBF, FWF, Stata (.dta), XML, iCalendar, vCard, and SAS XPT (beta).
- Geodata (beta): GeoJSON, GPX, KML/KMZ, and read-only Shapefile and
  GeoPackage. They convert to tables and to GeoJSON, GPX, and KML/KMZ.
- Images: PNG, JPEG, BMP, TIFF, WebP, GIF, TGA, PNM, QOI, ICO, ICNS, PSD/PSB
  (read-only, beta), static SVG (read-only, beta), and camera RAW embedded
  previews (DNG, CR2, CR3, NEF, NRW, PEF, SRW — read-only, beta). Multiple
  images can be combined into one PDF.
- Documents: DOCX, Markdown, plain text, HTML, EPUB, ODT, PDF (input), plus
  read-only inputs including RTF, Jupyter notebooks, FictionBook, email
  (EML/MBOX, beta), AsciiDoc (beta), and reStructuredText (beta).
- Audio: WAV, AIFF, FLAC (beta), M4A (beta), CAF (beta), AU (beta), plus
  read-only MP3 and Ogg Vorbis (beta).
- Video (container copy only, beta): MP4, MOV, MKV, WebM, 3GP, 3G2, M4V, plus
  read-only MPEG/MPG/VOB/TS/M2TS/MTS. Video streams are copied into a new
  container and are never encoded or decoded. Video-to-audio extraction is
  supported as beta.
- Captions: SRT, WebVTT, ASS, SSA, LRC, TTML/DFXP, SBV, MicroDVD (writing it
  needs the command line), and plain text.
- Archives: ZIP, TAR, 7z, compressed TAR streams, single-file compression
  (GZ, ZST, XZ, BZ2, LZ4), and read-only CAB (beta), ISO (beta), CB7, and CBZ (comic
  archives can convert to PDF).
- Fonts (beta): TTF, OTF, WOFF, WOFF2, plus read-only TTC, OTC, and EOT
  (container conversion only; no subsetting or glyph edits).
- 3D Models (beta): STL, OBJ, and PLY.
- Presentations / Decks (beta): PPTX, PPSX, POTX, and read-only ODP/FODP
  to PDF, PNG, or JPEG. ODP/FODP also convert to PPTX.

Some conversion routes are marked beta; the app and CLI show each route's
status clearly. An Excel sheet holds 1,048,575 rows below its header, and Iqleb
refuses a longer table with a clear message instead of truncating it.

THREE WAYS TO USE IQLEB
- Desktop app: Drag and drop files or folders to inspect schemas, preview
  contents, pick options, and convert batches with cooperative cancellation.
- Windows 11 File Explorer right-click menu: Right-click supported files and
  choose "Convert with Iqleb" to convert directly next to the original with a
  summary toast notification.
- Command line (`iqleb.exe`): Inspect schemas (`iqleb inspect`), convert
  batches in parallel (`iqleb convert`), list formats (`iqleb formats`), and
  use standard I/O pipes from your terminal.

WHAT IQLEB DOES NOT DO
- Does not edit, filter, or reorder data, or crop, resize, or filter images or
  video. An SVG can be drawn at another size, and audio options can change the
  sample rate and the number of channels.
- Does not act as a spreadsheet, image, or document editor.
- Does not run SQL transforms or custom query scripts.
- Contains no networking code of its own: no cloud storage or external OCR APIs.
- Does not transmit telemetry, analytics, or update checks.

Updates for the Microsoft Store edition are delivered through Microsoft Store.
The desktop window uses the system WebView2 runtime included in Windows 11.
Files located on network shares or cloud-sync folders are read and written by
the operating system when you select them.

---

## Features list (7 bullets)

1. Convert Parquet, Arrow, CSV, JSON, Excel, ODS, SQLite, and more completely offline.
2. Convert images, documents, captions, archives, audio, fonts, 3D models, and decks in one native app.
3. Remux video containers (stream copy only, never re-encoded) and extract audio tracks (beta).
4. Inspect schemas, sample rows, and previews before converting, with clear fidelity notices.
5. Convert right from the Windows 11 File Explorer context menu ("Convert with Iqleb").
6. Includes the `iqleb` command-line tool for batch conversions, scripting, and pipes.
7. Available in 12 languages, including full right-to-left Arabic layout.

---

## Search keywords (7 terms)

1. `parquet`
2. `excel`
3. `csv`
4. `converter`
5. `offline`
6. `json`
7. `file converter`

---

## Offline privacy statement and questionnaire answers

### Privacy policy summary (for Store listing / privacy URL)

Iqleb is an offline file converter. Iqleb's own code contains no networking:
it does not collect, store on remote servers, transmit, sell, or share personal
information, file contents, conversion history, or telemetry. There are no user
accounts, ads, analytics SDKs, or background update checks.

Conversion history and settings stay locally on your computer inside the
package's local app data. You can clear conversion history at any time from
Settings ("Clear the conversions list").

The desktop window is rendered by the Windows 11 system WebView2 runtime, which
Microsoft supplies and Iqleb does not control. If you open or save a file on a
network share (`\\server\share\...`), mapped drive, or cloud-sync placeholder
folder (such as OneDrive), the operating system or sync client performs that
network access on your behalf.

### Partner Center privacy questionnaire answers

| Question | Answer |
|---|---|
| Does this app access, collect, or transmit personal information? | **No** |
| Does this app require an account or sign-in? | **No** |
| Does this app use telemetry, crash reporting, or analytics? | **No** |
| Does this app contain advertising? | **No** |
| Does this app make outbound network connections in its own code? | **No** (note: UI uses the system WebView2 runtime; OS handles user-chosen network shares) |
| Does the app store data locally? | **Yes** — settings, conversion history and WebView2 user data, inside virtualized app data. Settings can clear the conversion history |

---

## `runFullTrust` restricted capability justification

Paste the block below verbatim into Partner Center **Notes for certification**:

> Iqleb is an offline, native desktop file converter (Win32 Rust/Tauri app)
> packaged as a full non-sparse MSIX. It requests only the `runFullTrust`
> restricted capability (it intentionally omits `unvirtualizedResources` and
> `uap10:AllowExternalContent`) for three core user-facing capabilities:
>
> 1. **Writing converted files next to user-selected source files.** Users drop
>    files or folders onto the window, pick them with the open dialog, invoke
>    the File Explorer context menu, or run the bundled CLI (`iqleb.exe`).
>    Converted outputs are written directly beside the input file (or to an
>    explicit folder chosen by the user), while Iqleb's settings and WebView2
>    user data remain virtualized under the package's `LocalCache`.
> 2. **Windows 11 File Explorer context menu (`IExplorerCommand`).** The
>    package registers `iqleb_shell_ext.dll` as a `com:SurrogateServer`
>    handler under `windows.fileExplorerContextMenus` so users can right-click
>    a supported file in Explorer and choose "Convert with Iqleb" without
>    opening the main window.
> 3. **Command-line App Execution Alias (`iqleb.exe`).** The package exposes
>    `iqleb.exe` via `uap5:AppExecutionAlias` on the single `<Application>`
>    entry so users can run `iqleb inspect` and `iqleb convert` from Windows
>    Terminal, PowerShell, or Command Prompt.
>
> Iqleb's own code contains no networking, telemetry, accounts, or auto-updater.
> Updates are delivered through Microsoft Store.
>
> **Reviewer verification steps:**
> 1. Launch **Iqleb** from Start. Confirm it opens directly to the offline
>    Start screen ("Drop files or a folder") with no login prompt or network
>    request.
> 2. Click **Open files** (or drag and drop any local `.csv`, `.json`, or
>    `.png`), review the preview/target format, and click **Convert**. Confirm
>    the converted output appears next to the source file and the original is
>    unchanged.
> 3. Open **Settings → About Iqleb**. Confirm it states that Iqleb never checks
>    for updates and that updates for this copy come through Microsoft Store,
>    with no Check for updates button or external releases link.
> 4. In Windows 11 File Explorer, right-click the same `.csv` file and verify
>    **Convert with Iqleb** appears in the menu and converts a file next to the
>    source with a toast notification.
> 5. Open a terminal and run `iqleb --help` or `iqleb formats`. Confirm the
>    `iqleb.exe` App Execution Alias resolves and executes locally.

---

## Visual asset checklist

Optional listing art rendered by passing `--listing-assets-dir` during Store
package staging:

- [ ] `store-logo-300x300.png` (300×300)
- [ ] `box-art-1080x1080.png` (1080×1080)
- [ ] `poster-art-720x1080.png` (720×1080)

Screenshots to capture from the real Store-packaged app on Windows 11 (PNG,
1366×768 or 1920×1080 recommended, up to 10 desktop screenshots):

- [ ] Start screen (idle, light or dark theme)
- [ ] Tabular file open (e.g., Parquet or CSV preview with schema and target selector)
- [ ] Conversion done state with proof/verification summary
- [ ] Folder batch conversion plan
- [ ] Windows 11 File Explorer context menu showing "Convert with Iqleb"
- [ ] About page showing Microsoft Store update wording (optional)
- [ ] Arabic RTL view (optional, highlights multilingual support)

---

## Manual submission checklist

- [ ] Confirm Partner Center developer account is active and verified.
- [ ] Reserve product name `Iqleb` in Partner Center.
- [ ] Copy the assigned `Identity/@Name` and `Identity/@Publisher` from Partner Center.
- [ ] Rebuild the Store MSIX via `scripts/windows/build-store-msix.ps1 -PackageName <name> -Publisher <publisher> -SignedPublisher "Iqleb"` matching Partner Center exactly.
- [ ] Run `cargo xtask check-release-layout --layout windows-store --dir <dir>`.
- [ ] Run elevated `scripts/windows/test-store-msix.ps1 -Mode Wack -MsixPath <path>` and resolve any certification failures.
- [ ] Decide the manifest's minimum Windows version (now 10.0.19041.0, Windows 10) and languages (now only en-us), so that they match the Windows 11 and 12-language statements above.
- [ ] Upload the rebuilt `.msix` package in Partner Center.
- [ ] Paste metadata, short/full description, 7 features, and 7 keywords from this document.
- [ ] Provide the hosted, publicly reachable privacy policy URL (e.g. GitHub Pages) matching the offline privacy statement above and complete the privacy questionnaire.
- [ ] Paste the `runFullTrust` justification and reviewer verification steps into **Notes for certification**.
- [ ] Upload `store-logo-300x300.png`, `box-art-1080x1080.png`, `poster-art-720x1080.png`, and real desktop screenshots.
- [ ] Confirm pricing is **Free**, markets are selected, and age rating questionnaire is completed.
- [ ] Submit for Microsoft Store certification.
