# Registered extensions and their targets

This page lists the targets that the Linux file managers offer for each input extension, and where the menus differ from what Iqleb can convert.

The targets come from the same matrix that `iqleb inspect`, `iqleb convert`, the desktop app and the Windows menu use, less each file's own format (see [Same-format re-encodes](02-how-the-file-manager-integration-works.md#same-format-re-encodes)).

- Thunar uses the targets as extension filters.
- Nautilus does not filter its visible actions. It offers every script for every selection, and `iqleb convert` accepts or refuses the file, except that a script skips a file already in its format.
- Dolphin filters on the file's MIME type, so its list can differ from Thunar's.

Read the Dolphin column like this:

- "The same" means Dolphin offers the Thunar targets.
- "The `.x` targets" means it offers the targets of the `.x` row, because the two extensions share one MIME type and a MIME type has one list of targets.
- **none** means the input has no Dolphin entry of its own.

An extension that shares another one's MIME type relies on the system MIME database giving it that type.

| Input extension(s) | Thunar-filtered targets | Dolphin |
|---|---|---|
| `.csv` | Parquet, Arrow IPC, TSV, PSV, delimited text, JSON, JSONL, MessagePack, BSON, CBOR, Excel, OpenDocument (ODS), Markdown (beta), PDF (beta) | The same via `text/csv` |
| `.tsv` | Parquet, Arrow IPC, CSV, PSV, delimited text, JSON, JSONL, MessagePack, BSON, CBOR, Excel, OpenDocument (ODS), Markdown (beta), PDF (beta) | The same via `text/tab-separated-values` |
| `.psv` | Parquet, Arrow IPC, CSV, TSV, delimited text, JSON, JSONL, MessagePack, BSON, CBOR, Excel, OpenDocument (ODS), Markdown (beta) | **none** — `mime_type` lists no MIME type for it |
| `.txt` | Parquet, Arrow IPC, CSV, TSV, PSV, JSON, JSONL, MessagePack, BSON, CBOR, Excel, OpenDocument (ODS) | **none** — `mime_type` lists no MIME type for it |
| `.json` | Parquet, Arrow IPC, CSV, TSV, PSV, delimited text, JSONL, MessagePack, BSON, CBOR, Excel, OpenDocument (ODS), Markdown (beta) | The same via `application/json` |
| `.jsonl`, `.ndjson` | Parquet, Arrow IPC, CSV, TSV, PSV, delimited text, JSON, MessagePack, BSON, CBOR, Excel, OpenDocument (ODS), Markdown (beta) | **none** — `mime_type` lists no MIME type for it |
| `.msgpack`, `.mpk` | Parquet, Arrow IPC, CSV, TSV, PSV, delimited text, JSON, JSONL, BSON, CBOR, Excel, OpenDocument (ODS), Markdown (beta) | **none** — `mime_type` lists no MIME type for it |
| `.bson` | Parquet, Arrow IPC, CSV, TSV, PSV, delimited text, JSON, JSONL, MessagePack, CBOR, Excel, OpenDocument (ODS), Markdown (beta) | **none** — `mime_type` lists no MIME type for it |
| `.cbor` | Parquet, Arrow IPC, CSV, TSV, PSV, delimited text, JSON, JSONL, MessagePack, BSON, Excel, OpenDocument (ODS), Markdown (beta) | **none** — `mime_type` lists no MIME type for it |
| `.xlsx` | Parquet, Arrow IPC, CSV, TSV, PSV, delimited text, JSON, JSONL, MessagePack, BSON, CBOR, OpenDocument (ODS), Markdown (beta), PDF (beta) | The same via `application/vnd.openxmlformats-officedocument.spreadsheetml.sheet` |
| `.xlsm` | Parquet, Arrow IPC, CSV, TSV, PSV, delimited text, JSON, JSONL, MessagePack, BSON, CBOR, OpenDocument (ODS), Markdown (beta), PDF (beta) | The same via `application/vnd.ms-excel.sheet.macroenabled.12` |
| `.xltx`, `.xltm`, `.xlam` | Parquet, Arrow IPC, CSV, TSV, PSV, delimited text, JSON, JSONL, MessagePack, BSON, CBOR, OpenDocument (ODS), Markdown (beta), PDF (beta) | **none** — `mime_type` lists no MIME type for it |
| `.xls` | Parquet, Arrow IPC, CSV, TSV, PSV, delimited text, JSON, JSONL, MessagePack, BSON, CBOR, Excel, OpenDocument (ODS), Markdown (beta), PDF (beta) | The same via `application/vnd.ms-excel` |
| `.xlsb` | Parquet, Arrow IPC, CSV, TSV, PSV, delimited text, JSON, JSONL, MessagePack, BSON, CBOR, Excel, OpenDocument (ODS), Markdown (beta), PDF (beta) | The same via `application/vnd.ms-excel.sheet.binary.macroenabled.12` |
| `.ods` | Parquet, Arrow IPC, CSV, TSV, PSV, delimited text, JSON, JSONL, MessagePack, BSON, CBOR, Excel, Markdown (beta), PDF (beta) | The same via `application/vnd.oasis.opendocument.spreadsheet` |
| `.pdf` | Parquet (beta), Arrow IPC (beta), CSV (beta), TSV (beta), PSV (beta), JSON (beta), JSONL (beta), Excel (beta), OpenDocument (ODS) (beta), Word (DOCX), Markdown, plain text, HTML, EPUB (beta), PowerPoint (PPTX) (beta) | The same via `application/pdf` |
| `.docx` | Markdown, plain text, HTML, EPUB, ODT | The same via `application/vnd.openxmlformats-officedocument.wordprocessingml.document` |
| `.md`, `.markdown` | Word (DOCX), plain text, HTML, EPUB, ODT | The same via `text/markdown` |
| `.rtf`, `.odt`, `.fb2` | Word (DOCX), Markdown, plain text | **none** — `mime_type` lists no MIME type for it |
| `.rtfd`, `.textclipping` | Word (DOCX) (beta), Markdown (beta), plain text (beta) | **none** — `mime_type` lists no MIME type for it |
| `.html`, `.htm` | Word (DOCX), Markdown, plain text | The same via `text/html` |
| `.adoc`, `.asciidoc`, `.rst` | Word (DOCX) (beta), Markdown (beta), plain text (beta), HTML (beta) | **none** — `mime_type` lists no MIME type for it |
| `.epub` | Word (DOCX), Markdown, plain text, HTML | **none** — `mime_type` lists no MIME type for it |
| `.ipynb` | Markdown, plain text, HTML | **none** — `mime_type` lists no MIME type for it |
| `.eml`, `.mbox` | Markdown (beta), plain text (beta), HTML (beta) | **none** — `mime_type` lists no MIME type for it |
| `.parquet` | Arrow IPC, CSV, TSV, PSV, delimited text, JSON, JSONL, MessagePack, BSON, CBOR, Excel, OpenDocument (ODS), Markdown (beta) | **none** — `mime_type` lists no MIME type for it |
| `.avro`, `.orc`, `.db`, `.sqlite`, `.sqlite3`, `.vcf`, `.vcard`, `.ics`, `.ical`, `.icalendar`, `.dbf`, `.fwf`, `.dta`, `.xml` | Parquet, Arrow IPC, CSV, TSV, PSV, delimited text, JSON, JSONL, MessagePack, BSON, CBOR, Excel, OpenDocument (ODS), Markdown (beta) | **none** — `mime_type` lists no MIME type for it |
| `.arrow`, `.feather` | Parquet, CSV, TSV, PSV, delimited text, JSON, JSONL, MessagePack, BSON, CBOR, Excel, OpenDocument (ODS), Markdown (beta) | **none** — `mime_type` lists no MIME type for it |
| `.xpt` | Parquet (beta), Arrow IPC (beta), CSV (beta), TSV (beta), PSV (beta), delimited text (beta), JSON (beta), JSONL (beta), MessagePack (beta), BSON (beta), CBOR (beta), Excel (beta), OpenDocument (ODS) (beta), Markdown (beta) | **none** — `mime_type` lists no MIME type for it |
| `.geojson` | Parquet (beta), Arrow IPC (beta), CSV (beta), TSV (beta), PSV (beta), delimited text (beta), JSON (beta), JSONL (beta), MessagePack (beta), BSON (beta), CBOR (beta), Excel (beta), OpenDocument (ODS) (beta), GPX (beta), KML (beta), KMZ (beta), Markdown (beta) | The same via `application/geo+json` |
| `.gpx` | Parquet (beta), Arrow IPC (beta), CSV (beta), TSV (beta), PSV (beta), delimited text (beta), JSON (beta), JSONL (beta), MessagePack (beta), BSON (beta), CBOR (beta), Excel (beta), OpenDocument (ODS) (beta), GeoJSON (beta), KML (beta), KMZ (beta), Markdown (beta) | The same via `application/gpx+xml` |
| `.kml` | Parquet (beta), Arrow IPC (beta), CSV (beta), TSV (beta), PSV (beta), delimited text (beta), JSON (beta), JSONL (beta), MessagePack (beta), BSON (beta), CBOR (beta), Excel (beta), OpenDocument (ODS) (beta), GeoJSON (beta), GPX (beta), KMZ (beta), Markdown (beta) | The same via `application/vnd.google-earth.kml+xml` |
| `.kmz` | Parquet (beta), Arrow IPC (beta), CSV (beta), TSV (beta), PSV (beta), delimited text (beta), JSON (beta), JSONL (beta), MessagePack (beta), BSON (beta), CBOR (beta), Excel (beta), OpenDocument (ODS) (beta), GeoJSON (beta), GPX (beta), KML (beta), Markdown (beta) | The same via `application/vnd.google-earth.kmz` |
| `.shp` | Parquet (beta), Arrow IPC (beta), CSV (beta), TSV (beta), PSV (beta), delimited text (beta), JSON (beta), JSONL (beta), MessagePack (beta), BSON (beta), CBOR (beta), Excel (beta), OpenDocument (ODS) (beta), GeoJSON (beta), GPX (beta), KML (beta), KMZ (beta), Markdown (beta) | The same via `application/vnd.shp` |
| `.gpkg` | Parquet (beta), Arrow IPC (beta), CSV (beta), TSV (beta), PSV (beta), delimited text (beta), JSON (beta), JSONL (beta), MessagePack (beta), BSON (beta), CBOR (beta), Excel (beta), OpenDocument (ODS) (beta), GeoJSON (beta), GPX (beta), KML (beta), KMZ (beta), Markdown (beta) | The same via `application/geopackage+sqlite3` |
| `.png` | JPEG, BMP, TIFF, WebP, GIF, TGA, PNM, QOI, ICO, ICNS, PDF | The same via `image/png` |
| `.jpg`, `.jpeg`, `.jfif` | PNG, BMP, TIFF, WebP, GIF, TGA, PNM, QOI, ICO, ICNS, PDF | The same via `image/jpeg` |
| `.bmp` | PNG, JPEG, TIFF, WebP, GIF, TGA, PNM, QOI, ICO, ICNS, PDF | The same via `image/bmp` |
| `.tif`, `.tiff` | PNG, JPEG, BMP, WebP, GIF, TGA, PNM, QOI, ICO, ICNS, PDF | The same via `image/tiff` |
| `.webp` | PNG, JPEG, BMP, TIFF, GIF, TGA, PNM, QOI, ICO, ICNS, PDF | The same via `image/webp` |
| `.gif` | PNG, JPEG, BMP, TIFF, WebP, TGA, PNM, QOI, ICO, ICNS, PDF | The same via `image/gif` |
| `.tga` | PNG, JPEG, BMP, TIFF, WebP, GIF, PNM, QOI, ICO, ICNS, PDF | **none** — `mime_type` lists no MIME type for it |
| `.pbm` | PNG, JPEG, BMP, TIFF, WebP, GIF, TGA, PNM, QOI, ICO, ICNS, PDF | **none** — `mime_type` lists no MIME type for it |
| `.pgm`, `.ppm`, `.pnm`, `.pam` | PNG, JPEG, BMP, TIFF, WebP, GIF, TGA, QOI, ICO, ICNS, PDF | **none** — `mime_type` lists no MIME type for it |
| `.qoi` | PNG, JPEG, BMP, TIFF, WebP, GIF, TGA, PNM, ICO, ICNS, PDF | **none** — `mime_type` lists no MIME type for it |
| `.ico` | PNG, JPEG, BMP, TIFF, WebP, GIF, TGA, PNM, QOI, ICNS, PDF | **none** — `mime_type` lists no MIME type for it |
| `.icns` | PNG, JPEG, BMP, TIFF, WebP, GIF, TGA, PNM, QOI, ICO, PDF | **none** — `mime_type` lists no MIME type for it |
| `.wav` | AIFF, FLAC (beta), M4A (beta), CAF (beta), AU (beta) | The same via `audio/x-wav` |
| `.wave` | AIFF, FLAC (beta), M4A (beta), CAF (beta), AU (beta) | **none** — `mime_type` lists no MIME type for it |
| `.aiff`, `.aif` | WAV, FLAC (beta), M4A (beta), CAF (beta), AU (beta) | The same via `audio/x-aiff` |
| `.aifc` | WAV, AIFF, FLAC (beta), M4A (beta), CAF (beta), AU (beta) | **none** — `mime_type` lists no MIME type for it |
| `.flac` | WAV (beta), AIFF (beta), M4A (beta), CAF (beta), AU (beta) | The same via `audio/flac` |
| `.mp3` | WAV (beta), AIFF (beta), FLAC (beta), M4A (beta), CAF (beta), AU (beta) | The same via `audio/mpeg` |
| `.ogg`, `.oga` | WAV (beta), AIFF (beta), FLAC (beta), M4A (beta), CAF (beta), AU (beta) | The same via `audio/ogg` |
| `.m4a` | WAV (beta), AIFF (beta), FLAC (beta), CAF (beta), AU (beta) | The same via `audio/mp4` |
| `.caf` | WAV (beta), AIFF (beta), FLAC (beta), M4A (beta), AU (beta) | The same via `audio/x-caf` |
| `.au` | WAV (beta), AIFF (beta), FLAC (beta), M4A (beta), CAF (beta) | The same via `audio/basic` |
| `.snd` | WAV (beta), AIFF (beta), FLAC (beta), M4A (beta), CAF (beta), AU (beta) | The `.au` targets via `audio/basic` |
| `.svg` | PNG (beta), PDF (beta) | The same via `image/svg+xml` |
| `.psd`, `.psb`, `.dng`, `.cr2`, `.cr3`, `.nef`, `.nrw`, `.pef`, `.srw` | PNG (beta), JPEG (beta), BMP (beta), TIFF (beta), WebP (beta), GIF (beta), TGA (beta), PNM (beta), QOI (beta), ICO (beta), ICNS (beta), PDF (beta) | **none** — `mime_type` lists no MIME type for it |
| `.mp4` | WAV (beta), AIFF (beta), FLAC (beta), M4A (beta), CAF (beta), AU (beta), MOV (beta), MKV (beta), WebM (beta), 3GP (beta), 3G2 (beta), M4V (beta) | The same via `video/mp4` |
| `.mov` | WAV (beta), AIFF (beta), FLAC (beta), M4A (beta), CAF (beta), AU (beta), MP4 (beta), MKV (beta), WebM (beta), 3GP (beta), 3G2 (beta), M4V (beta) | The same via `video/quicktime` |
| `.mkv` | WAV (beta), AIFF (beta), FLAC (beta), M4A (beta), CAF (beta), AU (beta), MP4 (beta), MOV (beta), WebM (beta), 3GP (beta), 3G2 (beta), M4V (beta) | The same via `video/x-matroska` |
| `.webm` | WAV (beta), AIFF (beta), FLAC (beta), M4A (beta), CAF (beta), AU (beta), MP4 (beta), MOV (beta), MKV (beta), 3GP (beta), 3G2 (beta), M4V (beta) | The same via `video/webm` |
| `.3gp` | WAV (beta), AIFF (beta), FLAC (beta), M4A (beta), CAF (beta), AU (beta), MP4 (beta), MOV (beta), MKV (beta), WebM (beta), 3G2 (beta), M4V (beta) | The same via `video/3gpp` |
| `.3g2` | WAV (beta), AIFF (beta), FLAC (beta), M4A (beta), CAF (beta), AU (beta), MP4 (beta), MOV (beta), MKV (beta), WebM (beta), 3GP (beta), M4V (beta) | The same via `video/3gpp2` |
| `.m4v` | WAV (beta), AIFF (beta), FLAC (beta), M4A (beta), CAF (beta), AU (beta), MP4 (beta), MOV (beta), MKV (beta), WebM (beta), 3GP (beta), 3G2 (beta) | The same via `video/x-m4v` |
| `.mts`, `.m2ts` | WAV (beta), AIFF (beta), FLAC (beta), M4A (beta), CAF (beta), AU (beta), MP4 (beta), MOV (beta), MKV (beta), 3GP (beta), 3G2 (beta), M4V (beta) | **none** — `mime_type` lists no MIME type for it |
| `.mpg`, `.mpeg`, `.vob` | WAV (beta), AIFF (beta), FLAC (beta), M4A (beta), CAF (beta), AU (beta), MP4 (beta), MOV (beta), MKV (beta), 3GP (beta), 3G2 (beta), M4V (beta) | The same via `video/mpeg` |
| `.srt` | plain text, WebVTT, ASS, SSA, LRC, TTML, SBV | The same via `application/x-subrip` |
| `.vtt` | plain text, SRT, ASS, SSA, LRC, TTML, SBV | The same via `text/vtt` |
| `.ass` | plain text, SRT, WebVTT, SSA, TTML, SBV | The same via `text/x-ssa` |
| `.ssa` | plain text, SRT, WebVTT, ASS, TTML, SBV | The `.ass` targets via `text/x-ssa` |
| `.lrc` | plain text, SRT, WebVTT | The same via `application/x-lrc` |
| `.ttml` | plain text, SRT, WebVTT, ASS, SSA, SBV | The same via `application/ttml+xml` |
| `.dfxp` | plain text, SRT, WebVTT, ASS, SSA, SBV | **none** — `mime_type` lists no MIME type for it |
| `.sbv` | plain text, SRT, WebVTT, ASS, SSA, TTML | The same via `text/x-sbv` |
| `.sub` | plain text, SRT, WebVTT, ASS, SSA, TTML, SBV | The same via `text/x-microdvd` |
| `.zip` | TAR, TAR.GZ, TAR.ZST, TAR.XZ, TAR.BZ2, GZIP, Zstandard, XZ, BZIP2, LZ4, 7Z | The same via `application/zip` |
| `.tar` | ZIP, TAR.GZ, TAR.ZST, TAR.XZ, TAR.BZ2, GZIP, Zstandard, XZ, BZIP2, LZ4, 7Z | The same via `application/x-tar` |
| `.tgz` | ZIP, TAR, TAR.ZST, TAR.XZ, TAR.BZ2, 7Z | The same via `application/x-compressed-tar` |
| `.tzst` | ZIP, TAR, TAR.GZ, TAR.XZ, TAR.BZ2, 7Z | The same via `application/x-zstd-compressed-tar` |
| `.txz` | ZIP, TAR, TAR.GZ, TAR.ZST, TAR.BZ2, 7Z | The same via `application/x-xz-compressed-tar` |
| `.tbz2` | ZIP, TAR, TAR.GZ, TAR.ZST, TAR.XZ, 7Z | The same via `application/x-bzip2-compressed-tar` |
| `.lz4` | ZIP, TAR, 7Z | The same via `application/x-lz4` |
| `.cab`, `.iso` | ZIP (beta), TAR (beta), TAR.GZ (beta), 7Z (beta) | **none** — `mime_type` lists no MIME type for it |
| `.7z` | ZIP, TAR, TAR.GZ, TAR.ZST, TAR.XZ, TAR.BZ2, GZIP, Zstandard, XZ, BZIP2, LZ4 | The same via `application/x-7z-compressed` |
| `.cbz`, `.cb7` | PDF | **none** — `mime_type` lists no MIME type for it |
| `.ttf` | WOFF (beta), WOFF2 (beta) | The same via `font/ttf` |
| `.otf` | WOFF (beta), WOFF2 (beta) | The same via `font/otf` |
| `.woff` | TrueType (beta), OpenType (beta), WOFF2 (beta) | The same via `font/woff` |
| `.woff2` | TrueType (beta), OpenType (beta), WOFF (beta) | The same via `font/woff2` |
| `.eot`, `.ttc`, `.otc` | TrueType (beta), OpenType (beta), WOFF (beta), WOFF2 (beta) | **none** — `mime_type` lists no MIME type for it |
| `.stl` | OBJ (beta), PLY (beta) | The same via `model/stl` |
| `.obj` | STL (beta), PLY (beta) | The same via `model/obj` |
| `.ply` | STL (beta), OBJ (beta) | **none** — `mime_type` lists no MIME type for it |
| `.pptx`, `.ppsx`, `.potx`, `.pptm`, `.ppsm`, `.potm` | PNG (beta), JPEG (beta), PDF (beta) | **none** — `mime_type` lists no MIME type for it |
| `.odp`, `.fodp` | PNG (beta), JPEG (beta), PDF (beta), PowerPoint (PPTX) (beta) | **none** — `mime_type` lists no MIME type for it |

Converting any of these files works from a terminal, from the desktop app, and from Nautilus and Thunar. A **none** row lacks only the Dolphin entry.

## Entries marked beta

A target that both stable and [beta routes](../../reference/beta-routes.md) reach has two entries in Thunar and Dolphin: `to PNG` for the inputs whose route is stable, and `to PNG (beta)` for the inputs whose route is beta. A JPEG shows `to PNG` and an SVG shows `to PNG (beta)`. A Dolphin entry exists only when at least one of its inputs has a MIME type in the table.

The Nautilus scripts cannot filter. The name of a script carries `(beta)` only when every input's route is beta, and its notification reads `(beta)` when any selected file's route is beta.

## PDF targets

| Entry | Offered on | Dolphin lists it for |
|---|---|---|
| "to PDF" | Images and comic archives (`.cbz`, `.cb7`) | The six image types `image/png`, `image/jpeg`, `image/bmp`, `image/tiff`, `image/webp` and `image/gif` |
| "to PDF (beta)" | CSV, TSV, Excel, ODS, SVG, Photoshop, camera RAW and presentation inputs | `text/csv`, `text/tab-separated-values`, the four Excel types, ODS and `image/svg+xml` |

Neither is offered on a `.pdf`. Each writes one PDF per selected file, beside that file. Combining several images into one PDF is a feature of the desktop app and of `iqleb convert --combine`, not a menu action. The Nautilus script, listed for every selection, converts each file it can and reports any other file as refused by the command line.

## ICO and ICNS targets

The actions cannot read a picture's size, so ICO and ICNS are listed for every picture. A size that the icon cannot hold is refused when the conversion runs, with a message that names the allowed sizes, and nothing is written. Only the desktop app hides the two targets for pictures that do not fit.

## MPEG transport streams

The command line, the desktop picker and drag and drop read `.ts`, but no file manager has an entry for it, because a `.ts` is mostly TypeScript source or a Qt Linguist file. Thunar and Dolphin offer nothing on it. The Nautilus scripts appear for it as for any selection.

Dolphin offers nothing on `.mts` and `.m2ts` either: the shared MIME database gives `video/mp2t` to `.ts`, `.mts` and `.m2ts` alike, so that type is left out. Thunar matches by extension and keeps `.mts` and `.m2ts`.

## Where Dolphin differs from the extensions

### Files without a Dolphin entry

The table marks every input without a Dolphin entry. These have a reason of their own:

- `.jsonl`, `.ndjson`, `.parquet`, `.avro`, `.orc`, `.dta`, `.xpt`, `.arrow` and `.feather` have no registered type. A `.parquet` resolves to `application/octet-stream`. A `.jsonl` has no glob at all, so its content is sniffed and it comes out as `text/plain`.
- `.db` and `.sqlite` do have a freedesktop type, `application/vnd.sqlite3`. The generator does not list it, because the entry has not been tested in a real Dolphin, so these files behave like the ones without a type.
- `.txt` has the type `text/plain`, which is excluded on purpose. `text/plain` is the supertype of `text/csv`, `text/tab-separated-values` and, through `application/json5` and `text/javascript`, `application/json`. KDE matches `MimeType=` through inheritance, so listing it would put "to CSV" on every `.csv` and "to JSON" on every `.json`. The engine refuses those conversions with `UnsupportedConversion`. Losing the `.txt` entry is the narrower cost.

### Image actions on files that Iqleb does not read

The image types also reach files outside the table:

- `image/jpeg` covers `.jpe`, and `image/bmp` covers `.dib`.
- Through inheritance, camera raw types such as `image/x-adobe-dng`, `image/x-canon-cr2`, `image/x-nikon-nef` and `image/x-sony-arw` are subtypes of `image/tiff`, `image/apng` is one of `image/png`, and `video/x-mjpeg` is one of `image/jpeg`.

Dolphin offers the image actions on those files. `iqleb convert` refuses most of them as unrecognized extensions. Two groups differ:

- The camera RAW extensions in the table, `.dng`, `.cr2` and `.nef` among them, convert as beta routes, which Dolphin cannot label for them.
- A Sony `.arw` is refused as a camera RAW container that Iqleb does not read.

## Implementation and tests

- `cargo xtask gen-linux-actions` (`xtask/src/linux_actions.rs`) generates the actions from `allowed_outputs` into untracked directories under `scripts/linux/` and rewrites the table with them. Do not edit its rows by hand.
- `the_targets_table_is_up_to_date` in `cargo test -p xtask` fails when the rows are stale. Another test there compares every row with the generated Thunar `<patterns>` and Dolphin `MimeType=` lists.
- `mime_type` holds the MIME type of each extension. `mime_type_listed_for` names the extensions that share another one's type.
- The Dolphin files are `iqleb-convert-<target>.desktop` and `iqleb-convert-<target>-beta.desktop`. The Thunar action ids end in `.<target>` and `.<target>-beta`.
- `no_service_menu_filters_on_the_text_plain_supertype` and `kde_mimetype_lists_are_exactly_the_filterable_offering_extensions` hold the exclusion of `text/plain`.
