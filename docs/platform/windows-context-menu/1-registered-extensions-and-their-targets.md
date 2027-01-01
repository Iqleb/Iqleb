# Registered extensions and their targets

This page lists the target formats that the Explorer menu offers for each file extension, and explains the cases that need it. The targets come from the same matrix as `iqleb inspect`, `iqleb convert` and the desktop app. Targets marked (beta) are beta routes.

One `.parquet`, `.db`, `.sqlite`, `.sqlite3` or `.json` file, or a compressed `.json`, also gets [Open in Excel](../windows-context-menu.md#open-in-excel) as the first item.

| Input extension(s) | Submenu targets |
|---|---|
| `.csv` | Parquet, Arrow IPC, TSV, PSV, delimited text, JSON, JSONL, MessagePack, BSON, CBOR, Excel, OpenDocument (ODS), Markdown (beta), PDF (beta) |
| `.tsv` | Parquet, Arrow IPC, CSV, PSV, delimited text, JSON, JSONL, MessagePack, BSON, CBOR, Excel, OpenDocument (ODS), Markdown (beta), PDF (beta) |
| `.psv` | Parquet, Arrow IPC, CSV, TSV, delimited text, JSON, JSONL, MessagePack, BSON, CBOR, Excel, OpenDocument (ODS), Markdown (beta) |
| `.txt` | Parquet, Arrow IPC, CSV, TSV, PSV, JSON, JSONL, MessagePack, BSON, CBOR, Excel, OpenDocument (ODS), Word (DOCX), Markdown |
| `.json` | Parquet, Arrow IPC, CSV, TSV, PSV, delimited text, JSONL, MessagePack, BSON, CBOR, Excel, OpenDocument (ODS), Markdown (beta) |
| `.jsonl`, `.ndjson` | Parquet, Arrow IPC, CSV, TSV, PSV, delimited text, JSON, MessagePack, BSON, CBOR, Excel, OpenDocument (ODS), Markdown (beta) |
| `.msgpack`, `.mpk` | Parquet, Arrow IPC, CSV, TSV, PSV, delimited text, JSON, JSONL, BSON, CBOR, Excel, OpenDocument (ODS), Markdown (beta) |
| `.bson` | Parquet, Arrow IPC, CSV, TSV, PSV, delimited text, JSON, JSONL, MessagePack, CBOR, Excel, OpenDocument (ODS), Markdown (beta) |
| `.cbor` | Parquet, Arrow IPC, CSV, TSV, PSV, delimited text, JSON, JSONL, MessagePack, BSON, Excel, OpenDocument (ODS), Markdown (beta) |
| `.xlsx`, `.xlsm`, `.xltx`, `.xltm`, `.xlam` | Parquet, Arrow IPC, CSV, TSV, PSV, delimited text, JSON, JSONL, MessagePack, BSON, CBOR, OpenDocument (ODS), Markdown (beta), PDF (beta) |
| `.xls`, `.xlsb` | Parquet, Arrow IPC, CSV, TSV, PSV, delimited text, JSON, JSONL, MessagePack, BSON, CBOR, Excel, OpenDocument (ODS), Markdown (beta), PDF (beta) |
| `.ods` | Parquet, Arrow IPC, CSV, TSV, PSV, delimited text, JSON, JSONL, MessagePack, BSON, CBOR, Excel, Markdown (beta), PDF (beta) |
| `.pdf` | Parquet (beta), Arrow IPC (beta), CSV (beta), TSV (beta), PSV (beta), JSON (beta), JSONL (beta), Excel (beta), OpenDocument (ODS) (beta), Word (DOCX), Markdown, plain text, HTML, EPUB (beta), PowerPoint (PPTX) (beta) |
| `.docx` | Markdown, plain text, HTML, EPUB, ODT |
| `.md`, `.markdown` | Word (DOCX), plain text, HTML, EPUB, ODT |
| `.rtf`, `.html`, `.htm`, `.odt`, `.fb2` | Word (DOCX), Markdown, plain text |
| `.rtfd`, `.textclipping` | Word (DOCX) (beta), Markdown (beta), plain text (beta) |
| `.adoc`, `.asciidoc`, `.rst` | Word (DOCX) (beta), Markdown (beta), plain text (beta), HTML (beta) |
| `.epub` | Word (DOCX), Markdown, plain text, HTML |
| `.ipynb` | Markdown, plain text, HTML |
| `.eml`, `.mbox` | Markdown (beta), plain text (beta), HTML (beta) |
| `.parquet`, `.avro`, `.orc`, `.db`, `.sqlite`, `.sqlite3`, `.vcf`, `.vcard`, `.ics`, `.ical`, `.icalendar`, `.dbf`, `.fwf`, `.dta`, `.xml` | Parquet, Arrow IPC, CSV, TSV, PSV, delimited text, JSON, JSONL, MessagePack, BSON, CBOR, Excel, OpenDocument (ODS), Markdown (beta) |
| `.arrow`, `.feather` | Parquet, CSV, TSV, PSV, delimited text, JSON, JSONL, MessagePack, BSON, CBOR, Excel, OpenDocument (ODS), Markdown (beta) |
| `.xpt` | Parquet (beta), Arrow IPC (beta), CSV (beta), TSV (beta), PSV (beta), delimited text (beta), JSON (beta), JSONL (beta), MessagePack (beta), BSON (beta), CBOR (beta), Excel (beta), OpenDocument (ODS) (beta), Markdown (beta) |
| `.geojson`, `.gpx`, `.kml`, `.kmz`, `.shp`, `.gpkg` | Parquet (beta), Arrow IPC (beta), CSV (beta), TSV (beta), PSV (beta), delimited text (beta), JSON (beta), JSONL (beta), MessagePack (beta), BSON (beta), CBOR (beta), Excel (beta), OpenDocument (ODS) (beta), GeoJSON (beta), GPX (beta), KML (beta), KMZ (beta), Markdown (beta) |
| `.png`, `.jpg`, `.jpeg`, `.jfif`, `.bmp`, `.tif`, `.tiff`, `.webp`, `.gif`, `.tga`, `.pbm`, `.pgm`, `.ppm`, `.pnm`, `.pam`, `.qoi`, `.ico`, `.icns` | PNG, JPEG, BMP, TIFF, WebP, GIF, TGA, PNM, QOI, ICO, ICNS, PDF |
| `.wav`, `.wave`, `.aiff`, `.aif`, `.aifc` | WAV, AIFF, FLAC (beta), M4A (beta), CAF (beta), AU (beta) |
| `.flac`, `.mp3`, `.ogg`, `.oga`, `.m4a`, `.caf`, `.au`, `.snd` | WAV (beta), AIFF (beta), FLAC (beta), M4A (beta), CAF (beta), AU (beta) |
| `.svg` | PNG (beta), PDF (beta) |
| `.psd`, `.psb`, `.dng`, `.cr2`, `.cr3`, `.nef`, `.nrw`, `.pef`, `.srw` | PNG (beta), JPEG (beta), BMP (beta), TIFF (beta), WebP (beta), GIF (beta), TGA (beta), PNM (beta), QOI (beta), ICO (beta), ICNS (beta), PDF (beta) |
| `.mp4` | WAV (beta), AIFF (beta), FLAC (beta), M4A (beta), CAF (beta), AU (beta), MOV (beta), MKV (beta), WebM (beta), 3GP (beta), 3G2 (beta), M4V (beta) |
| `.mov` | WAV (beta), AIFF (beta), FLAC (beta), M4A (beta), CAF (beta), AU (beta), MP4 (beta), MKV (beta), WebM (beta), 3GP (beta), 3G2 (beta), M4V (beta) |
| `.mkv` | WAV (beta), AIFF (beta), FLAC (beta), M4A (beta), CAF (beta), AU (beta), MP4 (beta), MOV (beta), WebM (beta), 3GP (beta), 3G2 (beta), M4V (beta) |
| `.webm`, `.mts`, `.m2ts`, `.mpg`, `.mpeg`, `.vob` | WAV (beta), AIFF (beta), FLAC (beta), M4A (beta), CAF (beta), AU (beta), MP4 (beta), MOV (beta), MKV (beta), 3GP (beta), 3G2 (beta), M4V (beta) |
| `.3gp` | WAV (beta), AIFF (beta), FLAC (beta), M4A (beta), CAF (beta), AU (beta), MP4 (beta), MOV (beta), MKV (beta), WebM (beta), 3G2 (beta), M4V (beta) |
| `.3g2` | WAV (beta), AIFF (beta), FLAC (beta), M4A (beta), CAF (beta), AU (beta), MP4 (beta), MOV (beta), MKV (beta), WebM (beta), 3GP (beta), M4V (beta) |
| `.m4v` | WAV (beta), AIFF (beta), FLAC (beta), M4A (beta), CAF (beta), AU (beta), MP4 (beta), MOV (beta), MKV (beta), WebM (beta), 3GP (beta), 3G2 (beta) |
| `.srt` | plain text, WebVTT, ASS, SSA, LRC, TTML, SBV |
| `.vtt` | plain text, SRT, ASS, SSA, LRC, TTML, SBV |
| `.ass`, `.ssa`, `.sub` | plain text, SRT, WebVTT, ASS, SSA, TTML, SBV |
| `.lrc` | plain text, SRT, WebVTT |
| `.ttml`, `.dfxp` | plain text, SRT, WebVTT, ASS, SSA, SBV |
| `.sbv` | plain text, SRT, WebVTT, ASS, SSA, TTML |
| `.zip`, `.7z` | ZIP, TAR, TAR.GZ, TAR.ZST, TAR.XZ, TAR.BZ2, GZIP, Zstandard, XZ, BZIP2, LZ4, 7Z |
| `.tar` | ZIP, TAR.GZ, TAR.ZST, TAR.XZ, TAR.BZ2, GZIP, Zstandard, XZ, BZIP2, LZ4, 7Z |
| `.tgz`, `.tzst`, `.txz`, `.tbz2` | ZIP, TAR, TAR.GZ, TAR.ZST, TAR.XZ, TAR.BZ2, 7Z |
| `.lz4` | ZIP, TAR, 7Z |
| `.cab`, `.iso` | ZIP (beta), TAR (beta), TAR.GZ (beta), 7Z (beta) |
| `.cbz`, `.cb7` | PDF |
| `.ttf`, `.otf` | WOFF (beta), WOFF2 (beta) |
| `.woff` | TrueType (beta), OpenType (beta), WOFF2 (beta) |
| `.woff2` | TrueType (beta), OpenType (beta), WOFF (beta) |
| `.eot`, `.ttc`, `.otc` | TrueType (beta), OpenType (beta), WOFF (beta), WOFF2 (beta) |
| `.stl` | OBJ (beta), PLY (beta) |
| `.obj` | STL (beta), PLY (beta) |
| `.ply` | STL (beta), OBJ (beta) |
| `.pptx`, `.ppsx`, `.potx`, `.pptm`, `.ppsm`, `.potm` | PNG (beta), JPEG (beta), PDF (beta) |
| `.odp`, `.fodp` | PNG (beta), JPEG (beta), PDF (beta), PowerPoint (PPTX) (beta) |

The macro-enabled `.pptm`, `.ppsm` and `.potm` are listed but [refused](#targets-that-are-refused-or-missing).

## Targets that equal the input

- Parquet offers itself, because writing it again with a different codec or row-group size is a real conversion. The output-naming counter keeps the result off its own input.
- Every image format that is also an output offers itself for the same reason: quality and lossless are settings to change, so JPEG to JPEG is a recompression and not a copy. SVG, PSD, PSB and camera raw are inputs only.

The menu is a one-click surface with no room for a slider, so it uses the engine's defaults. To change them, use `--quality` on the command line, or the picture settings **Adjust** and **Inspect** in the desktop app.

The menu always converts as `iqleb convert --strip-metadata` does ([what it removes](../../reference/cli.md#image-options)). To keep metadata that a target can carry, use the command line or the desktop app.

## Documents and PDF

PDF, DOCX, Markdown and HTML use the same bounded document paths as the command line and the desktop app.

- PDF is reflowed and editable, not pixel-faithful.
- Markdown preserves its declared semantic subset and warns about unsupported syntax.
- No document row has a route back to PDF. PDF output comes from images (a beta route for SVG, PSD, PSB and camera raw) and comic archives and, as beta routes, from CSV, TSV, workbook and presentation inputs.
- "to PDF" on several selected images writes one PDF per image beside it. Combining them into one PDF is a feature of the desktop app and of `iqleb convert --combine`, not a menu entry.

## Plain text

Every `.txt` gets the table formats and also Word and Markdown, because the menu does not know whether the file is a table or prose.

- To Word or Markdown, a `.txt` is read as a plain-text document, even when it holds a table.
- To a table format, prose is refused with the reason.

## Targets that are refused or missing

- ICO and ICNS: the menu opens before any file is read, so it lists them for every picture. A size that the icon cannot hold is refused when the conversion runs, with a message that names the allowed sizes, and nothing is written. Only the desktop app hides these targets for pictures that do not fit.
- Macro-enabled presentations: `.pptm`, `.ppsm` and `.potm` are listed with the PDF, PNG and JPEG targets but are refused with `active-content` when the conversion runs. The image route refuses them before any slide is laid out.
- KMZ and Markdown for map files: the registry menu of `.geojson`, `.gpx`, `.kml`, `.kmz`, `.shp` and `.gpkg` does not show them, because a registry submenu shows at most [16 items](../windows-context-menu.md#open-in-excel) and these types have 18 targets. The command line and the desktop app offer both.
- MicroDVD: writing it needs `--frame-rate`, which a menu entry cannot ask for. Only the command line offers it. This menu, the Linux actions and the target list of the desktop app leave it out.

## Transport streams (`.ts`)

`.ts` is mostly TypeScript source. It gets the targets of `.mts` only in the Windows 11 package menu, and only when the file holds a transport stream ([decision](../../architecture/decisions/ambiguous-extensions-in-menus.md)). The registry verbs cannot look inside a file and skip `.ts`. The command line, the desktop file picker and drag and drop still read it.

Registering or unregistering the registry menu removes any `.ts` verb that an earlier build left behind, so an update or an uninstall cleans it up.

## Compressed files

Compressed `.csv`, `.tsv`, `.psv`, `.txt`, `.json`, `.jsonl` and `.ndjson` files get the same targets as their inner format, with any of the suffixes `.gz`, `.zst`, `.zstd`, `.bz2`, `.xz` and `.lzma`. The compressed file itself goes to the normal bounded reader.

| | Windows 11 package menu | Registry menu |
|---|---|---|
| How a file is admitted | The package registers the six suffixes, and the shared input admission policy filters each selection | `AppliesTo` file-name conditions on each suffix verb and target |
| Several compatible files, compressed and uncompressed | One batch | One process per file |
| A `.tar` under `.gz`, `.zst`, `.zstd`, `.xz` or `.bz2` | The targets of `.tgz`, `.tzst`, `.txz` and `.tbz2` | No entry |
| Any of these five suffixes over a name with no recognized extension, such as `archive.gz`, or over a second suffix, such as `data.csv.gz.gz` | ZIP, TAR and 7Z, as an archive of one file | No entry |
| A binary or document file under a compression suffix, such as `source.parquet.gz` | No entry | No entry |
| Any other `.lzma`, such as `archive.lzma` or `archive.tar.lzma` | No entry | No entry |

Registration and unregistration cover the same suffix keys. The repair at startup adds missing suffix keys and file-name conditions, and corrects stale executable paths.

## Implementation and tests

- `xtask/tests/windows_menu_table.rs` checks the table rows against `shell_input_extensions()`, which is `INPUT_EXTENSIONS` without `.ts`, and the `offers` rule of the menu (`src-tauri/shell-ext/src/menu.rs`).
- `offers` starts from `allowed_outputs`. It leaves out the targets that `OutputFormat::offered_in_menus` excludes (MicroDVD), and adds Word and Markdown for `.txt`. These two additions are for this menu only; `allowed_outputs` does not have them.
- Every row stays within its format family: a `.png` is never offered a tabular target, a `.csv` is never offered an image target, and DOCX, Markdown and HTML are only ever offered other document targets. `allowed_outputs` refuses to cross families outside the bridges declared in `core-formats/src/family.rs`. The bridges in the table are:
  - PDF to tabular formats, workbooks and PPTX
  - tabular formats and workbooks to Markdown
  - images, CSV, TSV, workbooks, presentations and comic archives to PDF
  - presentations to PNG and JPEG
  - captions to plain text
  - video to audio
