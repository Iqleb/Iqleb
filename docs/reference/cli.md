# CLI reference manual

The `iqleb` command converts and inspects data files offline. This page covers its subcommands, options, pipes and batches.

## Synopsis

```
iqleb convert <INPUT>... [-o <OUTPUT> | --output-dir <DIR> [--source-root <DIR>]]
              [--to <FORMAT>] [--from <FORMAT>]
              [--output-compression none|gzip|zstd|bzip2|xz|lzma]
              [--codec snappy|zstd[:LEVEL]|gzip|lz4|none] [--row-group-size <N>]
              [--quality <1-100>] [--lossless] [--strip-metadata]
              [--png-preset default|fast|best] [--max-size <SIZE>] [--svg-size <SIZE>] [--dpi <DPI>] [--flac-level <0-8>] [--archive-level <0-19>]
              [--sample-rate <HZ>] [--channels <N>] [--audio-quality small|balanced|high | --bitrate <KBPS>]
              [--au-encoding pcm|mulaw|alaw]
              [--video-stream <N>] [--audio-stream <N>] [--frame-rate <FPS>] [--keep-partial]
              [--page-size original|a4|letter] [--margin <MM>] [--orientation auto|portrait|landscape]
              [--svg-pdf vector|image]
              [--no-repeat-header] [--split-sheets] [--split-rows[=N]] [--split-by COLUMN] [--combine]
              [--sheet|--table|--record|--page|--message <NAME|INDEX|all>] [-j|--jobs <N>] [--verify[=counts|values]]
              [--fail-on-loss]
              [--overwrite | --skip-existing] [--dry-run] [--json]
              [--delimiter <CHAR>] [--quote <CHAR>] [--escape <CHAR>] [--comment <CHAR>]
              [--no-header] [--all-strings]
              [--column-type <NAME=TYPE>]... [--schema-file <PATH>]
              [--input-encoding utf-8|utf-16le|utf-16be|windows-1252|<CODE-PAGE>]
              [--fixed-widths <LAYOUT>]
              [--output-delimiter <CHAR>] [--output-no-header] [--line-ending lf|crlf]

iqleb inspect <INPUT> [--sheet|--table|--record|--message <NAME|INDEX>] [--json]
              [--split-rows[=N]|--split-by COLUMN]
              [--delimiter <CHAR>] [--quote <CHAR>] [--escape <CHAR>] [--comment <CHAR>]
              [--no-header] [--all-strings]
              [--column-type <NAME=TYPE>]... [--schema-file <PATH>]
              [--input-encoding utf-8|utf-16le|utf-16be|windows-1252|<CODE-PAGE>]
              [--fixed-widths <LAYOUT>]
iqleb inspect <INPUT> --list-sheets|--list-tables [--json]
iqleb inspect --structure <INPUT>

iqleb formats [--json]

iqleb addons <COMMAND>
```

---

## Subcommands

### `convert`

Converts one or more input files into a selected format. It takes a single file, several files or glob patterns. Most conversions stay within one format family; [product boundaries](../architecture/product-boundaries.md#cross-family-routes) lists the exceptions.

#### Default output name

- By default, the output is written beside the input, with the extension of the target format.
- A compression wrapper and the input's own extension are both replaced: `report.csv.gz` converts to `report.parquet`, and `--sheet all` writes `report-Sheet1.parquet`.
- The output is compressed only with `--output-compression` or an explicit `-o` name. The compression adds one canonical suffix after that stem (`report.jsonl.gz`).

#### File sizes in messages

File sizes in human-readable lines are binary. They use `B`, `KiB`, `MiB`, `GiB` and `TiB` with one decimal, the same names and rounding as the sizes in refusals. For example:

- The `→ Parquet` success line reads `2.5 MiB → 2.3 MiB (1.1× smaller)` for a 2,633,339-byte file.
- The refusal for standard input that is too large to stage names the limit in effect: `standard input is larger than the 1.0 MiB (1048576 bytes) staging limit` under `IQLEB_STDIN_STAGE_MAX_BYTES=1048576`.

`--max-size` reads `KB`, `MB` and `GB` as powers of 1,000 and `KiB`, `MiB` and `GiB` as powers of 1,024.

#### File text in messages

Every human-readable line that contains text from a file escapes control characters as `\t`, `\n`, `\r` or `\u{XX}`. A file name therefore never carries a terminal escape sequence or forges a second line. The rule covers:

- the success, `(skipped: already exists)`, sheet-skip and `--verify` lines, for a single file, a batch, `--output-dir` and a pipe
- the `note:` and `warning:` lines with their path prefixes
- the `inspect` warnings
- error messages

The same escaping covers the Unicode bidirectional controls U+202A to U+202E, U+2066 to U+2069, U+200E, U+200F and U+061C. A sheet, table or file name that contains U+202E prints as `\u{202E}` in the not-found error, in `inspect --list-sheets`, in the sheet-skip lines and in every other line above, and is never displayed reversed. Letters of right-to-left scripts, ZWJ (U+200D) and ZWNJ (U+200C) print as they are.

The output names that `--sheet all`, `--table all` and `--page all` derive from a sheet, table or frame name replace those controls with `_`, so the `input -> output` line shows a name that displays as written.

`--json` keeps the exact strings, because JSON string escaping already neutralizes control bytes.

### `inspect`

Inspects an input file without converting it. It never changes the file or writes an output file, and it uses samples or file metadata to avoid full scans where possible.

| Input | Report |
|---|---|
| Tabular data | Column count, column names, null counts, min/max values, distinct counts and row coverage |
| Documents | Bounded semantic summaries: pages, headings, tables, embedded images and diagnostics |
| Images | `format`, `size` (width×height) and `color` type, plus `frames` when the image has more than one |

[`inspect --json`](cli/json-schemas.md#inspect---json) lists every JSON field, for these and for the other format families.

#### Column types in `--json`

Each entry of `columns` gives the column's `name`, its display `type` (such as `integer` or `string`), its `arrowType` and its `stats`.

`arrowType` is the Arrow data type that Iqleb reads the column as, which is the type a conversion writes. It is spelled the way Arrow displays it: `Int64`, `UInt64`, `Float64`, `Boolean`, `Utf8`, `Binary`, `Date32`, `Timestamp(µs)`, `List(Utf8)` or `Struct("k": Int64)`. A Parquet list column also reports the name of its item field, for example `List(Int64, field: 'element')`, where an Arrow IPC list reports `List(Int64)`.

It is the type after Iqleb's reader has normalized the column, so it can differ from the type that the file declares. In an Arrow file, for example, a decimal or dictionary column reads as `Utf8` and a millisecond UTC timestamp as `Timestamp(µs)`.

#### Sample values and extremes

Sample cells and the string `min` and `max` of `stats` are previews capped at 256 characters with a trailing `…`, so a column of very large values keeps `--json` output small. A capped extreme is a prefix, not the exact value.

A date or timestamp extreme outside the supported range is reported as `<raw value> (out of range)` in `min` or `max`, as the sample shows it. This applies to scans and to the Parquet footer.

A float is spelled the way a CSV or TSV conversion writes it, in the text table, in the sample and in the string `min` and `max` of `--json`:

- It is the shortest form that reads back as the same double, with no sign on a positive exponent (`1e22`, `1.7976931348623157e308`, `5e-324`). The numbers of a JSON or JSONL conversion keep the sign (`1e+22`).
- The sign of a zero is not significant to `min` and `max`, as it is not to `distinct`. A zero extreme prints as `0.0` whichever zero the column holds and whatever the row order, while a sample cell keeps its own sign (`-0.0`).

#### The text table

The text table prints each column and each sample row on one line. None of these rules changes `--json` output.

- Control characters from the file print as `\t`, `\n`, `\r` or `\u{XX}`. Conversion notes and error messages escape file text the same way.
- A value with leading or trailing white space is shown in double quotes, so a lone space differs from an empty cell.
- A value that is exactly `∅` or `—` is shown in double quotes, because an unquoted `∅` is a null cell in the sample and an unquoted `—` is a statistic that `inspect` does not have. A value that only contains them, such as `—x`, is printed as it is.
- Columns are padded and truncated by display width, not by code points. East Asian Wide and Fullwidth characters and emoji count as two terminal columns. Combining marks, zero-width characters, variation selectors and the parts of a zero-width-joiner sequence after its first character count as zero, so a ZWJ emoji or a base letter with its accents measures as one unit.
- Truncating to the 24-column `min`/`max` limit never splits a zero-width-joiner sequence or a base letter from its accents. ASCII-only output is not affected by the width rules.
- Widths come from a small built-in table in `cli/src/inspect/width.rs`, so terminals that draw a character differently can still misalign it.

#### Sheet and table lists

`--list-sheets` (alias `--list-tables`) lists every sheet of a workbook, or every table of a SQLite database, with its zero-based index, without reading any rows.

For a workbook it also gives each sheet's `kind`:

| `kind` | Sheet | Cells read |
|---|---|---|
| `worksheet` | Any sheet that is not one of the kinds below | Yes |
| `chart` | A chart sheet | No |
| `dialog` | A dialog sheet | No |
| `macro` | A macro sheet of an `.xlsx` or `.xls` file | No |

The list names every sheet, hidden ones included. A hidden or very hidden sheet is marked ` (hidden)` after its kind in text output and has `"hidden": true` in `--json`, which leaves the field out for a visible sheet.

#### Sharing a problem report

Run `iqleb inspect --structure <INPUT>` without other options. Only this mode limits output to decimal numbers and [listed words](../../cli/src/structure.txt).

The first lines give the Iqleb version (major, minor, patch), system, input format and writer for one file. The remaining counts depend on the format. For example, compare `pictures` in two document reports to check for a loss. These counts describe what the reader recognized. They do not measure what a conversion kept.

For tables, columns and available row counts describe the default sheet or table. `sheets` counts listed sheets or tables. `unknown` counts their names and column names together. Archive entry names and presentation font names also appear only as counts. No file names, paths, authors, companies, cell values, preview text or warnings appear.

The writer comes from the file's metadata:

- For XLSX, XLSB, DOCX and PPTX, Iqleb checks the Application field in `docProps/app.xml`. For ODS, ODT and ODP it checks the generator in `meta.xml`.
- Only exact matches for Iqleb, Microsoft Excel, Microsoft Word, Microsoft PowerPoint and LibreOffice are shown.
- Other formats, missing or unrecognized names and metadata over 64 KiB give `writer unknown 1`.
- Writer names are self-reported.

Read the counts before copying the report. Iqleb sends nothing.

Invalid combinations and unreadable files return a nonzero status with only `inspection failed` on standard error.

### `formats`

Lists every supported input format with its accepted file extensions, format family and permitted conversion targets.

The listing marks a [beta route](beta-routes.md) as `<output> (beta)` in the allowed-outputs column and adds one line that says what the mark means. With no beta route registered it prints neither. Conversions that need an [add-on](add-ons/README.md) come last: a section per enabled add-on with `(add-on)` after each target, then the rest under "Needs an add-on that you install yourself".

The formats come from the program itself. On a computer that can run add-ons, Iqleb also looks at `addons.lock.json` to see whether add-ons are on and, while they are, reads the installed add-ons and checks their hashes. No other file is read for the listing.

#### `formats` in JSON

`--json` prints one object with five top-level fields: `schemaVersion`, `formats`, `compressionExtensions`, `familyAvailability` and `addonRoutes`. [`formats --json`](cli/json-schemas.md#formats---json) describes each field. These points need more explanation:

- `acceptedExtensions` is empty for `html-tables`, which only `convert --from html-tables` reads, and for `gzip`, `zstd`, `xz` and `bzip2`, whose suffixes are in `compressionExtensions`.
- The `.txt` extension appears in two entries because a `.txt` file is classified by its content. `txt` (family `tabular`) is delimited text, and `plain-text` (family `document`, outputs `docx`, `markdown`, `html`, `epub` and `odt`) is a prose document. See [plain text document ingestion](formats/documents/word-markdown-and-markup.md#plain-text-document-ingestion-txt).
- `compressionExtensions` holds suffixes such as `gz` and `zst`.
- Each family in `familyAvailability` has an `available` flag, which says whether Iqleb reads or writes any format in it.
- An entry of `addonRoutes` has `providers` where add-ons can run and are on and an enabled add-on can do the conversion. More than one provider means that you still have to choose with `iqleb addons prefer`.
- Each `formats` entry's `supportsCompression` says whether that format may carry an outer compression suffix. The streaming text formats do, and so do the `gzip`, `zstd`, `xz` and `bzip2` entries, whose own file is the compressed stream. `source.parquet.gz` and other wrapped non-text inputs are refused before any file is read or written. See [Transparent compression](formats/tabular/compression.md#which-inputs-accept-a-wrapper).
- Each `formats` entry's `inputOnly` is `true` for formats Iqleb reads but never produces as output (`sqlite`, `avro`, `orc`, `xls`, `xlsb`, `dbf`, `fwf`, `stata`, `xpt`, `xml`, `html-tables`, `vcard`, `icalendar`, `svg`, `asciidoc`, `rst`, `fb2`, `ipynb`, `eml`, `mbox`, `psd`, `raw`, `rtf`, `rtfd`, `text-clipping`, `cab`, `iso`, `oggvorbis`, `cbz`, `cb7`, `mp3`, `shapefile`, `geopackage`, `mpegts`, `mpegps`, `eot`, `ttc`, `otc`, `odp`). It is distinct from `inspectionOnly`, which means that the format has no allowed outputs.

Iqleb reads these formats and some inputs also convert to them, so they are not input-only:

| Format | Inputs that convert to it |
|---|---|
| `pdf` | Images, CSV, TSV, XLSX, XLS, XLSB, ODS, presentations and comic archives (CBZ, CB7) |
| `html` | PDF, DOCX, Markdown, plain text, AsciiDoc, reStructuredText, EPUB, Jupyter notebooks, EML and MBOX |
| `epub` | PDF, DOCX, Markdown and plain text |

---

### `addons`

Lists, enables and removes add-ons. An [add-on](add-ons/README.md) is a separate program that you install yourself. [Install and manage add-ons](add-ons/manage.md) describes each command and its JSON.

Add-ons are off until `iqleb addons on`. While they are off, Iqleb reads no add-on file.

## Target selection (`--to`)

`--to` selects the target format and always wins. Without it, Iqleb uses the [extension of the `-o` path](#target-from-the--o-path) and then the default target of the input. A conversion across format families that Iqleb does not offer is refused with a human-readable message. `iqleb formats` lists the targets of every input format.

### Default targets

| Family | Input | Default target |
|---|---|---|
| Tabular | `.parquet` | `csv` |
| Tabular | Every other tabular format | `parquet` |
| Image | Every image format | `png` |
| Document | `.pdf`, `.md`, `.markdown`, `.html`, `.htm`, `.adoc`, `.asciidoc`, `.rst`, `.epub`, `.fb2`, `.fb2.zip`, `.odt`, `.rtf`, `.rtfd`, `.textClipping`, a plain-text `.txt` | `docx` |
| Document | `.docx`, `.ipynb`, `.eml`, `.mbox` | `markdown` |
| Audio | `.wav`, `.aiff`, `.aif`, `.aifc`, `.caf`, `.au`, `.snd`, `.m4a` | `flac` |
| Audio | `.flac`, `.mp3`, `.ogg`, `.oga` | `wav` |
| Video | `.mp4`, `.mov`, `.webm`, `.m4v` | `mkv` |
| Video | `.mkv`, `.3gp`, `.3g2`, `.ts`, `.mts`, `.m2ts`, `.mpg`, `.mpeg`, `.vob` | `mp4` |
| Captions | `.srt` | `vtt` |
| Captions | `.vtt`, `.ass`, `.ssa`, `.lrc`, `.ttml`, `.dfxp`, `.sbv`, `.sub` (MicroDVD) | `srt` |
| 3D model | `.stl`, `.ply` | `obj` |
| 3D model | `.obj` | `ply` |
| Font | `.ttf`, `.otf` | `woff2` |
| Font | `.woff`, `.woff2`, `.eot`, `.ttc` | `ttf` |
| Font | `.otc` | `otf` |
| Archive | ZIP | `tar.gz` |
| Archive | Every other archive format except comic archives | `zip` |
| Archive | Comic archives (`.cbz`, `.cb7`) | `pdf` |
| Presentation | Every presentation format | None: give `--to` or a fitting `-o` name |

Plain text is never a default. To export a document to plain text, use `--to plain-text` or name the output `.txt` (`-o notes.txt`). The value is `plain-text`, not `txt`, because a `.txt` name alone does not say whether it holds delimited text or a prose document.

### An input already in the target format

Some formats, such as Parquet and most image formats, can be written again in the same format. That needs an explicit destination. A `.png` input with no `--to`, `-o` or `--output-dir` is already in its default target format, so it is refused rather than re-encoded over itself. The same applies to `b.parquet --to parquet`.

- With a single input, give `-o`, or `--output-dir` with another folder.
- In a batch, the refusal tells you to choose another format with `--to`, or to give `--output-dir` to write the result into another folder. It names `--output-dir` as the cause only when one was given.
- The message is the same in text and in `--json`.
- `--page all` on an image needs no destination, because it writes numbered files such as `image-1.png`.

[Audio](#audio-targets), [video](#video-targets), [captions](#caption-targets), [3D models](#3d-model-targets) and [fonts](#font-targets) have their own rules for a file that is already in the target format.

### Tabular targets

A `.txt` file with no `--to` can be read as a document. A plain-text document, such as prose or a one-column list, defaults to `docx`, even though `inspect`, which has no target, reports a one-column list as a table. To read the list as a table, pass `--to parquet` (or another tabular target, or `-o out.parquet`). See [plain text document ingestion](formats/documents/word-markdown-and-markup.md#plain-text-document-ingestion-txt).

`--to ods` (or a `.ods` destination) writes a data-only OpenDocument spreadsheet from any tabular input except `.ods`, one table per file. It needs a seekable file, so it cannot write to a pipe. See [ODS workbooks](formats/tabular/spreadsheet-output.md#ods-workbooks) for the types, null handling and limits.

### Image targets

`--to pdf` puts the image on a PDF page; see [Images to PDF](#images-to-pdf).

### Document targets

| Input | Stable targets | Beta targets |
|---|---|---|
| Word (`.docx`) | `markdown`, `plain-text`, `html`, `epub`, `odt` | None |
| Markdown | `docx`, `plain-text`, `html`, `epub`, `odt` | None |
| Plain text | `docx`, `markdown`, `html`, `epub`, `odt` | None |
| HTML, ODT, RTF | `docx`, `markdown`, `plain-text` | None |
| EPUB | `docx`, `markdown`, `plain-text`, `html` | None |
| Jupyter notebook (`.ipynb`) | `markdown`, `plain-text`, `html` | None |
| FictionBook (`.fb2`, or zipped `.fb2.zip`) | `docx`, `markdown`, `plain-text` | None |
| AsciiDoc, reStructuredText | None | `docx`, `markdown`, `plain-text`, `html` |
| `.eml`, `.mbox` | None | `markdown`, `plain-text`, `html` |
| `.rtfd`, `.textClipping` | None | `docx`, `markdown`, `plain-text` |

- A mailbox is one output with a numbered section per message.
- An `.rtfd` bundle (a directory that contains `TXT.rtf` and attachments) is treated as a single input. Globs and folder walks do not expand it.
- The RTFD and text clipping routes are macOS-first. Resource-fork `.textClipping` files require macOS.

A PDF converts to `docx` by default. It also converts to these targets, among others:

- `html` with `--to html`; see [PDF to HTML](formats/documents/pdf-conversion.md#pdf-to-html---to-html)
- `markdown` with `--to markdown`; see [PDF to Markdown](formats/documents/pdf-conversion.md#pdf-to-markdown)
- `epub` with `--to epub`, as a beta route; see [PDF to EPUB](formats/documents/pdf-conversion.md#pdf-to-epub---to-epub-beta)

### Audio targets

Every route among WAV, AIFF, FLAC, M4A, CAF and AU is registered. A route is beta unless both sides are WAV or AIFF. [audio formats](formats/audio.md) describes each format.

- M4A is Apple Lossless only, as input and as output. M4A output therefore keeps the samples bit for bit, and it carries tags and cover art.
- MP3 (`.mp3`) is an input only. It converts to WAV, AIFF, FLAC, M4A, CAF and AU (beta), with its encoder delay and padding trimmed and its ID3 tags read.
- Ogg Vorbis (`.ogg`, `.oga`) is an input only. It converts to WAV, AIFF, FLAC, M4A, CAF and AU (beta).
- The sample rate, channel count and bit depth are kept unless the target cannot hold them. In that case a note says what changed.
- `--au-encoding mulaw` or `alaw` writes an AU file as 16-bit G.711 (lossy).
- CAF output is linear PCM only. CAF input can hold linear PCM, FLAC, ALAC or MP3; AAC and every other payload is refused by name.
- Iqleb itself does not read raw AAC (`.aac`) or write AAC or MP3. An [add-on](add-ons/README.md) can.

Converting a WAV to WAV, an AIFF to AIFF, a FLAC to FLAC or an M4A to M4A is refused, because the file is already in that format, unless an encoding option is given: `--sample-rate` or `--channels` for any of the four, `--flac-level` for FLAC.

- The refusal names those options rather than `-o` or `--output-dir`. A FLAC to FLAC refusal prints no beta-route line.
- It comes before any destination is planned in a single conversion, a batch and `--dry-run`. Standard input is refused after `-o` is resolved, so an existing output with `--skip-existing` is reported as skipped first.
- A CAF to CAF or AU to AU conversion is not refused, because the codec inside can differ.
- An `.aifc` file can be rewritten as `.aiff` without an encoding option.

### Video targets

Every route among MP4, MOV, MKV, WebM, 3GP, 3G2 and M4V is registered and beta. A conversion to the same container is not offered. [video formats](formats/video.md) describes each container.

An MPEG transport stream (`.ts`, `.mts`, `.m2ts`) or program stream (`.mpg`, `.mpeg`, `.vob`) is an input only. Its routes into those containers are beta too, except WebM, which carries none of their codecs and is not a route.

- Packets are copied without decoding, so frames, timestamps, rotation, color, chapters and global tags are kept.
- A file is read by the brand in its `ftyp` box, not by its extension. A note names the container found when the two disagree.
- A codec that the target cannot carry (H.264 into WebM, for example) is refused as `video-refused` before anything is written.
- One video and one audio stream are copied: the first of each, or those that `--video-stream` and `--audio-stream` name. Other streams are left out and listed in a note, which `--fail-on-loss` turns into a refusal.
- A transport or program stream also reports damage that it skipped (lost packets, timestamp resets) as a note. A scrambled or CSS-encrypted file is refused as `video-refused` (`video-protected`).

### Caption targets

Every route among SRT, WebVTT, ASS, SSA, TTML, SBV and MicroDVD is registered. LRC lyrics convert to and from SRT and WebVTT only. [Captions](formats/captions.md) describes each format.

- A file is not converted to its own format, except that ASS to ASS and SSA to SSA are accepted when `--input-encoding` is given. The file is then read again in that encoding and written as UTF-8.
- `--to plain-text` writes only the cue text of any caption format, LRC included, and counts each removed construct.
- `--input-encoding` names a legacy input encoding such as `windows-1256`, `gbk` or `big5`. Output is UTF-8.
- ASS and SSA hold times to the centisecond only, so finer SRT and WebVTT times are rounded and reported.
- MicroDVD holds frame numbers. Output needs `--frame-rate` and writes each time as the nearest frame.
- An LRC cue ends where the next one starts, and the last one lasts 5 seconds. LRC output keeps one line per cue at its start and counts the end times that it drops.
- Apart from the rounding to centiseconds and frames, timing and cue text are kept exactly. Every construct that the target cannot express is reported as a note with its count. The summary line counts cues (`a.srt → a.vtt (3 cues)`).

### 3D model targets

Every route among STL, OBJ and PLY is registered as beta. A model to its own format is not a route. Nothing is rescaled, re-oriented, welded or repaired, and every difference is a note. A `.mtl` beside an OBJ input is read; a missing one is reported. See [3D Model Formats](formats/models.md).

### Font targets

Every route between an sfnt font (`.ttf`, `.otf`) and a web wrapper (`.woff`, `.woff2`), and between the two wrappers, is registered as beta. TTF to OTF and a font to its own format are not routes. See [font formats](formats/fonts.md).

- Table contents are carried byte for byte. A WOFF or WOFF2 with metadata or private data loses them, with a note, when it is written as TTF or OTF.
- A font whose outlines do not match the target (CFF to `ttf`, TrueType to `otf`) is refused.
- A collection (`.ttc`, `.otc`) writes its first member, or one file per member with `--page all`.

### Target from the `-o` path

For a single-file conversion, standard input included, Iqleb inspects the extension of `-o <PATH>` when `--to` is omitted, before it falls back to the default target. Explicit `--to` always overrides this.

| Extension of `<PATH>` | Result | Example |
|---|---|---|
| Names an allowed target of the input | That target is used | `iqleb convert data.csv -o out.json` writes JSON, not Parquet. `iqleb convert data.parquet -o out.parquet` re-encodes Parquet instead of writing CSV. `iqleb convert scan.png -o scan.pdf` writes a PDF |
| Names a real format that Iqleb cannot produce from this input | Refused, with a working `--to` target and destination extension in the message | `iqleb convert note.md -o note.pdf` |
| Unrecognized or missing | The default target is used, except for [video](#video-output-names) | `iqleb convert data.csv -o out` writes Parquet |

The refusal in the second row also covers the input's own extension where a conversion to the same format is not offered, formats that Iqleb only reads, such as `.xls`, and `.pdf` for an input with no PDF route. It prevents mismatched bytes in the named file.

For a destination without an outer compression suffix, Windows ignores trailing dots and spaces when the format is inferred, so `-o out.json.` and `-o "out.json "` still select JSON.

#### Compressed output names

When `<PATH>` ends in a compression suffix (`.gz`, `.zst`, `.zstd`, `.bz2`, `.xz` or `.lzma`), the extension inside it is the one inspected:

- `iqleb convert data.parquet -o out.json.gz` writes gzip-compressed JSON.
- `-o out.docx.gz` is refused like `-o out.docx`.
- `-o out.parquet.gz` is refused because Parquet cannot take an outer compression suffix.

A name that ends in `.tar.gz`, `.tar.zst`, `.tar.zstd`, `.tar.xz` or `.tar.bz2` names the compressed TAR format instead, like `.tgz`, `.tzst`, `.txz` and `.tbz2`. This holds with nothing in front (`-o .tar.gz`, `-o tar.gz`) and, on Windows, with trailing dots and spaces.

#### Video output names

Every video container has its own extension, and players go by it. `iqleb convert film.mp4 -o film.xyz` is therefore refused with a `--to` target to use instead. `-o film`, with no extension, still writes the default. Everything after the last dot counts as the extension, so `-o "Film 1.5"` needs `--to`.

#### Macro, template and add-in names

XLSX output is never written to a destination named `.xlsm`, `.xltx`, `.xltm` or `.xlam`, in any letter case, whether `-o out.xlsm` implies it or `--to xlsx` requests it. Excel opens these names only as a macro-enabled workbook, a template or an add-in, and Iqleb writes ordinary workbooks without macros.

- The conversion is refused, nothing is written, and the error names the matching `.xlsx` path.
- For these names the refusal replaces the unrecognized-destination suggestion when `--to` is omitted.
- The refusal also covers `-o "out.xlsm."` and `-o "out.xlsm "` (and the same for the other three names), with or without `--to xlsx`. Windows drops trailing dots and spaces and would save all of them under that extension.

### Temporary folder

Some conversions stage a file in the system temporary folder, so that folder must exist and be writable.

| Conversion | When it stages a file |
|---|---|
| Standard input | Always |
| Any input to `.xlsx` | Always |
| Any input to DOCX, and PDF or OpenDocument presentations to PPTX | Always; the package is staged in a private directory there |
| A table to Markdown or PDF | Always; the values are written there first, in a private directory |
| A table with lines or track points to `.gpx` | Always; the routes and tracks are held there until the waypoints are written |
| From `.xlsx` | The workbook has a shared-strings part, or is UTF-16 |
| From `.xlsb` | The workbook has an integer cell |
| From `.xls` | Iqleb repairs the file before reading it, such as one with a short formula record or a remapped code page |
| From `.ods` | The file is UTF-16, or has non-standard namespace prefixes, whitespace between its elements, or text in a cell with no value type. This applies to `inspect` too |
| From `.xlsx` or SQLite | The system cannot start a worker thread, so the rows are staged there |
| With `--from html-tables` | Always; each page gets an alias there |
| From a compressed TAR | The archive has hard links whose content must be read again |

DOCX input stages nothing there. Neither does any input that is not in the table when it is converted to CSV, TSV, PSV, JSON, JSONL, Parquet, Arrow IPC, plain text or an image, nor a document converted to Markdown, nor an image converted to PDF.

When the folder is missing, is not a folder, is read-only or is full, or a write there hits a size limit, the conversion fails as `write-failed`. One wording covers all of these causes:

- It names what could not be staged and the reason that the operating system gives.
- It advises freeing space there, making it writable, or pointing `TMPDIR` (`TMP` on Windows) at another folder. Windows reads `TMP` before `TEMP`.
- The file named after `Failed while writing` is the temporary folder, and under `--json` the entry's `errorFields.path` is that folder, never the input or the output.

Three rows of the table do not use this wording when their own staging fails. A table to Markdown or PDF fails as `write-failed` with the output's path and the text of the operating system. `--from html-tables` and a compressed TAR with hard links also report the text of the operating system without the advice.

---

## Piping with standard input and output

Iqleb can take part in standard Unix pipelines:

```sh
curl -s https://example.com/data.csv | iqleb convert - --from csv --to jsonl > out.jsonl
```

### Reading standard input

Use `-` as the input path to read from standard input, and name the input format with `--from <FORMAT>`, because standard input has no file extension.

- `-` must be the only input.
- `inspect` has no standard-input mode. `iqleb inspect -` is refused with a message that says `inspect` reads a file path and points at `iqleb convert - --from <FORMAT>`.
- Standard input holds one file, so a format that needs another file beside it is refused with advice to pass the file as a path: a Shapefile (`.shx` and `.dbf`) and a dBase table with a memo field (`.dbt` or `.fpt`).

`--from <extension>` with a file is refused. The exception is `--from html-tables`, which also applies to file inputs: it reads the tables of an HTML page whatever the file's extension and needs `-o` or `--output-dir`. `--table NAME`, a zero-based index or `all` picks the tables. See [HTML tables](formats/tabular/xml.md#html-tables-html-tables).

### Writing standard output

Use `-o -` (or omit `-o` when reading from `-`) to write converted data to standard output. `-o /dev/stdout` is refused like any other destination that isn't a regular file.

Only text formats can be written to standard output:

| Output | Inputs |
|---|---|
| CSV, TSV, PSV, delimited text, JSON, JSONL | Every input that converts to the format, except PDF. Its tables are refused here with a message to write them to a file with `-o` |
| `plain-text` | Every document input that has that route, including PDF and EPUB |
| `markdown` | Every tabular input except `.txt`, and DOCX, plain text, HTML, AsciiDoc, reStructuredText, EPUB, FictionBook, ODT, RTF, RTFD, text clipping, notebooks, EML and MBOX |
| `html` | DOCX, Markdown, plain text, AsciiDoc, reStructuredText, notebooks, EML and MBOX |

Binary formats (such as Parquet, Arrow IPC, Excel, Word, and EPUB) require seekable file handles and must target a physical file path with `-o`.

Standard output carries only the converted data. The `note:` and `warning:` lines a file conversion prints, such as a document's fidelity warnings, go to standard error, followed by the summary line, for example `note.md → stdout (Markdown content; flattened plain text)`. A document summary names its input as `DOCX content`, `RTF content`, `RTFD content`, `textClipping content`, `Markdown content`, `HTML content`, `FictionBook content` or, for a `.txt` read as prose, `plain-text content`, the spelling `--to plain-text` uses.

### Options refused with a pipe

These refusals exit `1`, and nothing is converted:

| Option | Refused when | Message |
|---|---|---|
| `--json` | The input is `-` or the output is `-o -`, including standard input written to a file (`iqleb convert - --from csv -o out.parquet --json`). No summary is printed. | `--json can't be combined with stdin/stdout piping.` |
| `--output-dir` | The input is `-` | `--output-dir can't be combined with stdin/stdout piping.` |
| `--overwrite`, `--skip-existing` | The output is standard output (`-o -`, or `-` input without `-o`). With `-` input and a file output they apply as usual. | `--overwrite/--skip-existing can't be combined with writing to stdout.` |
| `--fail-on-loss` | The output is standard output | `--fail-on-loss can't be combined with writing to stdout.` |
| `--verify` | The output is standard output. A conversion that has a file output verifies it. | `--verify can't be used when writing to stdout — there's no file to re-read.` |
| `--output-compression` with a compression | The output is standard output | `--output-compression can't be used when writing compressed data to stdout.` |

`--sheet all` and its aliases are refused too; see [`all` from standard input](#all-from-standard-input).

### Windows PowerShell 5.1

In Windows PowerShell 5.1, `curl` aliases `Invoke-WebRequest`, `>` writes UTF-16LE with a BOM, and the default `$OutputEncoding` is US-ASCII, which corrupts non-ASCII UTF-8 bytes in a pipeline. Use `curl.exe`, set a UTF-8 `$OutputEncoding`, and use `-o` to keep the output UTF-8 without a BOM:

```powershell
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
$OutputEncoding = [System.Text.UTF8Encoding]::new($false)
curl.exe -s https://example.com/data.csv | iqleb convert - --from csv --to jsonl -o out.jsonl
```

### Which input paths are accepted

An input path must name a regular file once symbolic links are followed. The one exception is an `.rtfd` directory bundle, which is accepted as a single input.

These inputs are refused before anything is opened or read, with exit `1` and a message that names the path and says what it is:

- A FIFO, including a named pipe and the `/dev/fd/N` path that a shell's `<(...)` produces.
- A socket.
- A device such as `/dev/zero` or `/dev/stdin`.
- Any other directory.

For a FIFO, a socket or a device the message also points at `-`: `cat data.csv | iqleb convert - --from csv ...` reads a pipe.

In a batch only the refused input fails and the others convert. `iqleb convert ok.csv dir.csv` converts `ok.csv` and reports `dir.csv` as failed, exit `1`; under `--json` it is a `failed` entry.

Files that report a size of 0 but are regular, such as those under `/proc`, are unaffected. On Windows the same check covers paths such as `\\.\pipe\name` and `NUL`; that behavior has not been exercised.

#### A directory as the only input

A directory that is the only input is refused before anything starts, with a message that suggests a glob such as `dir/*.csv`. The extension is the one that most of the folder's readable files share:

- `table.parquet/*.parquet` for a Spark or Hive output folder, `dir/*.xlsx` for a folder of workbooks, `dir/*.csv.gz` for compressed files. The alphabetically first extension wins a tie.
- Only regular files and `.rtfd` bundles directly in the folder are counted, among at most the first 10,000 entries. Hidden files, symbolic links and names that are not valid UTF-8 are not counted.
- The extension is spelled as the files spell it, so `PART-1.PARQUET` suggests `*.PARQUET`, because a glob is case-sensitive everywhere except Windows.
- A folder that is empty, holds no readable file or cannot be listed keeps `csv`.

`inspect` refuses a lone directory the same way, but its message (`'dir' is a directory; pass one of its files.`) does not suggest a glob.

#### Image inputs

An image is read by its extension (or by `--from` on standard input), not by its content. One whose content is another image format is refused with a message that names the real format and the extension to rename it to, or the `--from` value to pass from standard input.

An image wider or taller than 32,768 px is refused from its header with a message that names the file and the size (`'strip.png' is 40,000 px wide; Iqleb reads images at most 32,768 px wide and tall`), for `convert` and `inspect` alike. See [Image formats](formats/images.md).

## Batch processing & destination safety

### Multi-file and glob execution

Several input paths or shell globs can be passed at once. On Windows and Unix, Iqleb itself expands a quoted glob pattern such as `'*.csv'`.

A pattern that matches no file stops the whole run with `No files match '<pattern>'.` and exit `1`. Nothing is converted, not even the other inputs.

Up to `--jobs <N>` conversions run in parallel (default: one job per logical CPU core).

#### What a quoted glob matches

| Case | Rule |
|---|---|
| Names that start with a dot | As in the shell, a wildcard (`*`, `?`, `[...]` or `**`) doesn't match them. `'*.csv'` skips hidden files such as the `._data.csv` companions macOS creates on USB drives and network shares, and `'sub/**/*.csv'` doesn't look inside `sub/.git`. A pattern that spells the dot, such as `'.*.csv'` or `'sub/.git/*.csv'`, still matches them. |
| `.` and `..` | A wildcard never matches them. `'.*/*.csv'` skips the parent folder's `../*.csv`; a pattern that means the parent folder spells `..`, as in `'../*.csv'`. |
| A leading folder that exists as typed | It is taken literally, brackets included: `'sales[1]/*.csv'` reads the folder `sales[1]` when there is one, and otherwise matches `sales1`. The same holds for a whole path that exists. |
| The prefix of a `\\?\` path on Windows | It is never a wildcard, so `'\\?\C:\data\sales[1]\*.csv'` works the same way as the row above. |
| Letter case | It is matched as the platform's shell matches it. On Windows, the letters A to Z match either case, so `'photos/*.jpg'` also matches `IMG_0001.JPG`, as `dir` and `Get-ChildItem` do. On Linux and macOS, `'photos/*.jpg'` skips `IMG_0001.JPG`, as `ls photos/*.jpg` does. |
| Names that aren't valid UTF-8, on Linux and other Unix systems | A quoted `*`, `?` or `[...]` skips such file and folder names, so `'*.csv'` can report `No files match` beside a file that `ls` lists, while `'**'` still enters such folders. Name the file directly (for example `$'bad\xff.csv'`) or leave the pattern unquoted so the shell expands it. |
| Directories | A quoted glob never reports a directory it matches; it skips it. An `.rtfd` bundle is an input and is matched like a file. |

The desktop app applies the same dot rule to a dropped folder's files. It also skips names that start with `~$` (the owner files Excel and Word keep beside an open document) and `Thumbs.db` (any letter case, Explorer's thumbnail cache). A file dropped by its own name still converts, and the skipped names are filtered before the folder's 2,000-file ceiling is counted.

#### Links and limits of `**`

A `**` in a quoted glob walks real folders only. It does not enter a symbolic link to a folder:

- A link back to a parent folder (common in build outputs and package caches) can't make the walk loop.
- A link to a folder outside the base folder is skipped too, as is a Windows junction, which is reported as a link; the junction case has not been exercised.
- A folder link you name in the pattern is followed, so `'base/out/**/*.csv'` and a single wildcard such as `'base/*/*.csv'` reach the files behind `out -> ../elsewhere`. Only the descent of `**` stops at a link.
- Symbolic links to files keep working in `**`, and a broken link fails as an unreadable input.

A pattern that reaches more than 1,000,000 folders and files, or matches more than 250,000 files, is refused before anything converts, with a sentence that names the pattern and the limit. A pattern at exactly the limit still runs. Narrow the folder or split the pattern.

#### The same file named twice

A path named more than once is converted once: `./a.csv`, `a.csv` and an absolute path to it are one input, as are two spellings that reach the same file through a linked folder.

- A symbolic link to a file is its own input and is never merged into its target or into another link to it. `iqleb convert data-2026.csv latest.csv` (with `latest.csv -> data-2026.csv`) writes both `data-2026.json` and `latest.json`, in either argument order, and `--json` `total` counts both.
- Hard links are separate files and are never merged.
- A link that cannot be read fails alone, like any unreadable input, whether it is named directly or matched by a quoted glob such as `'*.csv'`.

#### Order of the log

The log does not depend on `--jobs` or on timing. Each job's result line, with its `note:`, `warning:` and failure messages next to it, is printed in input order (for `--sheet`, `--table` and `--page all`, in the order the outputs are listed). Standard output and standard error are therefore identical on every run and between `--jobs 1` and `--jobs N`.

- A job's lines appear as soon as every earlier job has finished, not at the end of the run. A slow early input holds back the lines of later jobs that already finished, and only those lines, about 0.3 KB per job (roughly 3 MB at 10,000 inputs), are kept in memory meanwhile.
- The summary line is last.
- An interrupt prints the lines of the jobs that completed, in input order and skipping the rest, before the cancellation message.
- `--json` output and the written files do not depend on `--jobs` either.

In a `--sheet`, `--table` or `--page all` run, a part that fails prints `<input> → <output>: <reason>` on standard error, with the input and the output spelled and escaped exactly as in the part's success line, so it can be matched to its neighbors. The reason is the message a single conversion would print, minus a leading `<input>: ` or `Failed while reading '<input>': `, which the line already names; any other mention of the input inside a reason stays. Single-file conversions, plain batches, failures before the parts are known (listing the sheets, tables or frames) and `--json` keep their wording, and `--json` already carries each part's `output`.

#### Outputs whose bytes depend on the machine

`--jobs` never changes a written file. Two outputs depend on the machine. In both, the rows and values are identical, and only the layout differs, and with it the bytes and the hash:

| Output | What it depends on |
|---|---|
| An Arrow IPC file written from a delimited or JSONL input of 8 MiB or more | The record-batch layout follows the CPU count and the memory budget. See [Parallel scanning and Arrow IPC output](formats/tabular/delimited.md#parallel-scanning-and-arrow-ipc-output). |
| A Parquet file written under a memory budget below 640 MiB, from every input format measured | The row groups and pages are smaller than at 640 MiB or more, and the row-group counts differ a little by format. A 300,000-row, eight-column `.xlsx` is 9, 7, 4 and 3 row groups under 256, 300, 400 and 600 MiB. See [Conversion memory](formats/tabular/parquet-arrow.md#conversion-memory). |

The default budget is a quarter of the memory available when the run starts, so Parquet from the same input and flags can differ between machines, or between runs under memory pressure. Do not use the hash of a `.parquet` file (from any input, a Parquet input included) as a cache key unless `IQLEB_MEMORY_BUDGET_MB` is set to 640 or more on every machine. For the Arrow case the budget does not decide the layout alone, because the CPU count does too.

CSV, TSV, JSON, JSONL and XLSX outputs, and Arrow output from any other input, were byte-identical at 256, 300, 600 and 8000 MiB, with one exception: where the memory budget makes the reader split a batch of dictionary-encoded string columns (see [Columnar decoded size](formats/tabular/parquet-arrow.md#columnar-decoded-size)), the record-batch layout of the Arrow output differs and the values are equal.

### Output path allocation

| Option | Where outputs go |
|---|---|
| Neither `-o` nor `--output-dir` | Next to their respective inputs |
| `-o <PATH>` | The one file named. Valid only with a single input file, or with `--combine`. |
| `--output-dir <DIR>` | The specified directory, each output keeping its input's base stem |
| `--output-dir <DIR> --source-root <DIR>` | Under `--output-dir`, at each input's path relative to the source root |

#### `-o`

`-o` must name a file. A path ending in `/` or, on Windows, `\` is refused before Iqleb reads the input, with a message that names the `-o` value, says it names a folder and gives the matching `--output-dir` value. Under `--json` the same text is the entry's `error`, while `errorKind` and `errorFields` keep the core `write-failed` / `output-not-regular-file` values. Use `--output-dir <DIR>` to choose a folder.

#### `--output-dir`

- A path that exists but is not a folder (a file, or a symbolic link that is not a folder), with or without a trailing separator, or that lies below such a path, is refused before anything is converted. The message says so and, for a path below one, names the component that is not a folder.
- A missing directory is created, with its parents. If the run converts no file (a refusal, a name collision, or every input failing), the directories it created are removed again and nothing is left behind.
- Another Iqleb run that converts into the same folder at that moment is not affected. A folder the run was asked to create (`--output-dir` and the folders mirrored under it) that disappears just before a staging file is placed in it is created again, up to three attempts, and the original error is reported if that fails.

#### Missing inputs

A conversion checks its input before its destination. An input that does not exist is reported as `Could not read '<input>': No such file or directory (os error 2)` (`errorKind` `io`; the operating system's text varies by platform), whether or not its folder or the destination folder exists. `'~/data.csv'` in quotes, which the shell does not expand, is reported the same way.

The check runs before the extension check, so a missing `data` or `data.cvs` is reported the same way, while an existing file with an unrecognized extension still gets the extension message. The destination folder is reported only for an input that can be read.

#### Keeping the folder structure (`--source-root`)

`--source-root <DIR>` requires `--output-dir` and keeps the folder structure. Each output is written under `--output-dir` at its input's path relative to `<DIR>`:

| Input, with `--source-root source --output-dir output` | Output |
|---|---|
| `source/2025/receipt.csv` | `output/2025/receipt.parquet` |
| `source/2026/receipt.csv` | `output/2026/receipt.parquet` |

The root is always declared, never guessed from a common ancestor. It applies to single files, globs and `--sheet`/`--table`/`--page all` fan-out, whose files land in the mirrored folder. Naming, `--overwrite`, `--skip-existing`, collision checks, cancellation and per-file reporting follow the same rules as without it.

- There is one root per run. Inputs are compared after symbolic links and Windows junctions are resolved, and an input that resolves outside the root fails alone with `outside --source-root`, naming the root as typed (`--source-root 'src'`, never its resolved path). Convert each root in its own run. That refusal is an option refusal: its `--json` entry has no `errorKind`, `errorFields` or `output`. Linked files are never read from outside the root.
- A mirrored folder is checked before it is created: the deepest folder that already exists is resolved. If it lies outside `--output-dir`, or the mirrored path contains `..`, or a link in it is dangling, that file fails alone (`resolves outside --output-dir` for the first two) and nothing is created. Links that stay inside `--output-dir` keep working.
- The check and the creation are separate steps, so a link swapped in between by another process is not caught. Parallel jobs of one run only create folders and never swap them.
- Destination folders are created per file just before it converts, and the run removes again every folder it created that is still empty when it ends. A file that did not convert therefore leaves none behind, even under an existing `--output-dir`. Folders that existed before the run, and folders that hold any entry, are never removed. A destination folder that resolves outside `--output-dir` through a link fails that file without writing.

#### Files already inside `--output-dir`

Sources are never renamed, moved or modified. Files already inside `--output-dir` are handled as follows:

| Run | Files inside `--output-dir` |
|---|---|
| With `--source-root` | Left out of the inputs, explicitly named files included, so an output folder inside the source tree is never converted again. |
| Without `--source-root`, a file a glob selected, when `--output-dir` is a sub-folder of the glob's base folder | Left out. `'data/**/*' --output-dir data/out` run twice gives the same result both times, and standard error says `Left out <N> file(s) already inside --output-dir '<DIR>'.` |
| Without `--source-root`, a file a glob selected, when `--output-dir` is the base folder itself, a parent of it or unrelated (`'data/*.csv' --output-dir data`, `'*.csv' --output-dir .`) | Every selected file is a real input and converts. |
| Without `--source-root`, a file named explicitly on the command line | Never left out. It is converted, and still refused when a planned output would overwrite it. |

The base folder is the folder before the glob's first wildcard, `.` when the glob starts with one. If every file is left out, because all inputs of a `--source-root` run or all files that a glob selected are inside `--output-dir`, the run stops with `Every selected file is inside --output-dir '<DIR>'; nothing to convert.`

### Destination overwrite protection

Before any conversion begins in a batch:

1. Every planned output destination is validated against all selected inputs.
2. A destination that would overwrite its own input or another selected input aborts the entire batch run, even when `--skip-existing` is passed.
3. Path comparisons resolve parent directories and respect filesystem case-sensitivity (preventing collisions on case-insensitive filesystems like NTFS and APFS). On macOS, two names that differ only in how an accented letter is stored (`é` as one character, or as `e` plus a combining accent) count as one name, because macOS gives them one file; Windows and Linux keep them apart.

A single conversion and `--combine` also refuse a destination that is one of their own inputs. On Windows this includes an input reached through a network path, such as `\\localhost\C$\data\a.csv` for `C:\data\a.csv`.

### Collision handling

`convert` never replaces an existing file unless `--overwrite` is given. It doesn't ask, and it doesn't add a number to the name. The rule is the same for a derived name, `-o`, `--output-dir`, piped input written to a file, `--combine` and every output of a fan-out.

| Option | An output that is an existing regular file | An output that is a link, a device, a FIFO, a socket or a directory |
|---|---|---|
| None | Refused with `output-exists`; the file is kept | Refused; left as it was |
| `--overwrite` | Replaced | Refused; left as it was |
| `--skip-existing` | Reported as skipped; the file is kept | Reported as skipped; left as it was |

`--dry-run` prints the conversion plan and writes nothing; see [Dry-run plan](cli/execution-and-planning.md#dry-run-plan).

`--overwrite` and `--skip-existing` conflict. Both are refused when writing to standard output; see [Options refused with a pipe](#options-refused-with-a-pipe).

#### Without an option

- A single conversion is refused before anything is converted, with exit `1`. The message names the file, `--overwrite`, `--skip-existing` and `-o`. With `--json` the entry has `errorKind` `output-exists` and the existing file in `errorFields.path`. A missing input, an output that is the input, and a destination that is a link, a folder or a device are reported first, as they are with `--overwrite`.
- In a batch or a fan-out only the files that collide fail; the rest convert and the run exits `1`. Two outputs with one name, or an output over a selected input, still stop the run at the start.
- The slide images of a deck (`--page all`) are checked as a set: when one of them exists, none of that deck's slides is written. `--keep-partial` writes the slides whose names are free.
- The name is checked again when the finished result is published, with the [no-replace step](#--skip-existing) of `--skip-existing`. A file that appears during the conversion is kept and the conversion fails with `output-exists`.

#### `--overwrite`

`--overwrite` replaces an existing output file. The result line then ends with `, replaced the existing file`, and the `--json` entry has `"replaced": true`, also for a file that appeared during the conversion.

It replaces only a regular file. A destination that is a symbolic link (even one to a regular file), a device such as `/dev/null`, a FIFO, a socket or a directory is refused before anything is converted and is left as it was. Use `--output-dir` to choose a folder for converted files. To send text output to a device or pipe, use `-o -` and redirect standard output, for example `--to jsonl -o - > /dev/null`.

An existing regular file that the operating system refuses to replace fails with `errorKind` `write-failed` and a message saying the existing file can't be replaced and advising another `-o` name, `--output-dir`, or removing the file. The causes are:

- Permission denied because another user owns the file in a sticky folder such as `/tmp`, even when the file is world-writable, because Iqleb replaces by rename.
- A read-only file.
- The immutable attribute.
- On Windows, a file that another program holds open; there the message also says to close it.

The old file is left intact and no staging file remains. `--skip-existing` still reports such a file as skipped.

#### `--skip-existing`

`--skip-existing` skips converting files whose outputs already exist on disk and reports them as skipped. This includes an output that isn't a regular file, such as `/dev/null` or a [reserved Windows device name](#reserved-names-on-windows).

An output that appears after that check but before the result is published is preserved too: the result is published with a hard link that fails when the name is taken, and the job is reported as skipped.

On a file system that refuses hard links, such as FAT, exFAT or some network shares, Iqleb falls back to a move that fails when the name is taken:

- On Windows that is a move without replacement.
- On Linux and macOS it first creates the destination name exclusively, so a file that already exists is never replaced and the job is reported as skipped. It then renames the finished result over that empty name.

A file that existed before the claim is therefore preserved on every platform. The one trade-off of the Linux and macOS fallback is that the output name is briefly an empty file, and an empty file stays if the process is killed in that moment.

#### Reserved names on Windows

Reserved device destinations are handled like `/dev/null`: refused, or skipped with `--skip-existing`. They are `NUL`, `CON`, `CONIN$`, `CONOUT$`, `PRN`, `AUX`, `COM1`–`COM9`, `LPT1`–`LPT9`, `COM¹`–`COM³` and `LPT¹`–`LPT³`, including names followed by an extension.

A colon in a Windows output file name is refused before conversion; a drive-letter colon is not part of the file name.

#### Permissions of the output file

On Unix:

- Replacing an existing regular file keeps that file's permission bits, so a `0600` output stays `0600` after `--overwrite`. Its owner and group are not copied, and neither are its extended attributes (`user.*`) or POSIX ACLs, because the output is a new file, so they are gone after `--overwrite`.
- A new output gets the default `0666` minus the umask. The default mode is learned once per output folder per process.
- The hidden staging file that holds the data while a conversion runs is created owner-only (`0600`) and receives the final mode only when it is published. Another user can therefore never read an in-progress output that the finished file would hide from them.
- The umask does not stop a conversion: under `umask 0222` the output is published read-only (`0444`).

None of this applies on Windows.

## Multi-part fan-out (`--sheet`, `--table`, `--page`)

A single input that contains several sheets, tables, frames, slides, messages or fonts can fan out into separate output files with the value `all`. A name or a zero-based index converts only that part.

In `convert`, `--sheet`, `--table`, `--record`, `--page` and `--message` are one option with five spellings.

| Selector | Input | Output names |
|---|---|---|
| [`--sheet all`](#workbook-sheets) | A workbook (`.xlsx`, `.xlsm`, `.xltx`, `.xltm`, `.xlam`, `.ods`, `.xls`, `.xlsb`) | `workbook-Sheet1.parquet`, `workbook-Sheet2.parquet` |
| `--table all` | An SQLite database and, with `--from html-tables`, an HTML page | `db-users.parquet`, `db-orders.parquet` |
| [`--table all`](#pdf-tables) | A PDF written to a table format | `report-p1-t1.csv`, `report-p2-t1.csv` |
| [`--page all`](#frames-and-pages-of-images) | An animated GIF, WebP or PNG, a multi-page TIFF, or an ICO or ICNS icon with several pictures | `anim-1.png`, `anim-2.png` |
| [`--page all`](#slides-of-a-deck) | A PowerPoint or OpenDocument deck written to PNG or JPG | `deck-001.png`, `deck-002.png` |
| [`--page all`](#fonts-of-a-collection) | A font collection (`.ttc`, `.otc`) | `msgothic-001.ttf`, `msgothic-002.ttf` |
| [`--message all`](#messages-of-a-mailbox) | An `.mbox` mailbox | `inbox-0001.md`, `inbox-0002.md` |

iCalendar, SAS transport, XML, GPX and GeoPackage files take a selector as well, with `--table all`.

`--sheet all` and `--table all` name each output file after the sheet or table. Characters that a file name cannot hold become `_`; see [File names](formats/tabular/spreadsheets.md#file-names).

`-o` is refused with `all`, because the run writes several files. Use `--output-dir` to choose their folder. Two kinds of run write one file, so they take `-o`: a PDF target without `--split-sheets`, and `--combine`.

One input fans out into at most 10,000 files. For images and decks, the planned output of one input is also limited to 32 GiB; see [Multi-page and animated images](formats/images/decoders-and-beta-formats.md#multi-page-and-animated-images---page). An input above either ceiling is refused before any of its files is written.

### Workbook sheets

`--sheet all` converts every worksheet, hidden ones included.

- Chart, dialog and macro sheets hold no cells Iqleb reads, so they're left out. A workbook whose sheets are all of those kinds is refused with `empty-input`, in the words of the default conversion, naming the kinds and the sheet names (`'book.xlsx' contains no data to convert — it has no sheet that holds cells: 1 chart sheet (Chart1).`), counted as a failed conversion with exit `1`. Each kind lists its first three names and then `and N more`, and a name longer than 64 characters is cut with `…`.
- A workbook that lists no sheets at all says `has no sheets`. The exception is an `.xlsx` package without `xl/workbook.xml`, which every sheet selection, `--sheet all` and `--list-sheets` refuse as `Failed while reading '<file>': Xlsx error: File not found 'xl/workbook.xml'`.
- Blank sheets are reported as skipped and write no file. When every sheet of the run is blank, the run ends with one line, `No sheet in '<workbook>' has data: <N> sheets skipped.` (`No sheet in any of the <M> inputs has data: <N> sheets skipped.` for several workbooks), exit `1`, and the counts in `--json` stay `skipped` = `total` and `failed` 0. No line says that a conversion failed.

With a PDF target (`--to pdf`, or `-o` with a `.pdf` name) `--sheet all` prints every sheet that holds cells into one PDF, in workbook order, each sheet starting on a new page under a line with its name. A sheet that holds no values is left out and a note names it, and a workbook of such sheets alone is refused. Add `--split-sheets` for one PDF per sheet, named and protected like any other fan-out (`workbook-Sheet1.pdf`). See [Printing a table to PDF](formats/tabular/pdf-print.md#printing-a-table-to-pdf-beta).

#### Without a selector

Without `--sheet`, a workbook's first visible worksheet is read, even when a chart, dialog, or macro sheet or a hidden or very hidden sheet comes before it. A workbook whose worksheets are all hidden reads its first worksheet.

When other sheets, or other tables of a SQLite database, a GeoPackage, a GPX file, a calendar, an HTML page or a SAS transport file, were not converted, the [`sheetChosen`](notes.md) note says how many and how to get them, and `--fail-on-loss` refuses the conversion.

#### Sheet names and indices

- A hidden sheet selected by name or index converts like any other.
- A chart, dialog, or macro sheet selected by name or index is refused with `empty-input`, and the message names its kind.
- Sheet indices count every readable sheet, chart and hidden sheets included, as `inspect --list-sheets` shows them. An `.xlsx` entry with no part to read is skipped and not counted.
- XLSX sheet listings and name selectors use the names shown in the workbook. XML-sensitive characters such as `&` appear as ordinary characters in inspection, errors, and fan-out file names (subject to output-name sanitization).

### PDF tables

`--table all` on a PDF written to `csv`, `tsv`, `psv`, `json`, `jsonl`, `parquet`, `arrow` or `ods` converts every table the PDF import detects. With any other target a PDF has nothing to select. See [PDF tables](formats/documents/pdf-conversion.md#pdf-tables-to-csv-tsv-psv-json-jsonl-parquet-arrow-and-ods-beta).

### Frames and pages of images

`--page all` converts every frame of an animated GIF, WebP or PNG, every page of a multi-page TIFF, or every picture of an ICO or ICNS icon into individual image files. With a PDF target it writes one PDF with a page per frame instead of separate files.

The file names count frames from 1, but `--page` takes a zero-based index, so `--page 0` selects the frame that `--page all` writes as `anim-1.png`.

### Slides of a deck

`--page all` on a deck (`.pptx`, `.ppsx`, `.potx`, `.odp`, `.fodp`) with `--to png` or `--to jpg` writes one image per slide, numbered from 1 and zero padded to at least three digits.

- `--page N` takes a zero-based index like image frames, so `--page 0` selects the slide `--page all` writes as `deck-001.png`.
- Without `--page` the first slide is written and a note names the slide count.
- A macro-enabled deck (`.pptm`, `.ppsm`, `.potm`) is refused with `active-content`.
- A deck above the pixel ceilings or the fan-out ceilings is refused before any of its files is written.

See [Converting slides to images](formats/presentations.md#converting-slides-to-images-beta).

### Fonts of a collection

`--page all` on a font collection writes one font per member, numbered from 1 and zero padded to at least three digits.

- `--page N` takes a zero-based index like image frames, so `--page 0` selects the member `--page all` writes as `msgothic-001.ttf`.
- Without `--page` the first member is written and a note names the member count.
- A member whose tables are damaged or too large, or whose outlines do not match the target, fails its own output and the others still convert. A fault in the [collection header](formats/fonts.md#checks-on-the-collection-header) refuses the whole file.

See [Font formats](formats/fonts.md#collections).

### Messages of a mailbox

`--message all` converts every message of an `.mbox` mailbox to its own file. `--message 0003` or `--message 2` converts only the third message. A message that cannot be read fails its own output and the others still convert. See [One output per message](formats/documents/html-ebooks-and-mail.md#one-output-per-message).

### How a selector value is matched

#### The keyword `all`

`all` is the reserved fan-out keyword and is matched in any letter case, so `All`, `ALL` and `aLL` fan out too. One exception keeps a sheet or table named `All` reachable: when the value is not exactly the lowercase `all` and a sheet or table with exactly that name exists, the name wins and only that sheet or table is converted (`--sheet All`, `--table ALL`; `inspect` does the same).

- Lowercase `all` is always the keyword, so a sheet literally named `all` is reached by its zero-based index.
- The exact-name check looks at the input paths as typed, before globs are expanded, so an input reached through a quoted glob keeps the fan-out meaning of `All`.
- With several inputs typed, the name is used for every input as soon as one of them has a sheet or table with exactly that name. An input without it is refused like any missing sheet name (`Sheet 'All' not found ...`, counted in `1 of 2 conversions failed.`) while the others still convert.

#### `all` from standard input

From standard input (`-`) the same rule runs against the staged copy once it has been read: `--sheet All` and `--table ALL` select the sheet or table with exactly that name:

```sh
cat book.xlsx | iqleb convert - --from xlsx --to csv -o - --sheet All
```

Fan-out needs file names for its outputs. The exact lowercase `all` from standard input, and any other letter case when no sheet or table has exactly that name, is therefore refused with `'<typed>' for --sheet, --table or --page can't be combined with stdin/stdout piping. Fanning out needs a file name for the outputs: save the workbook to a file, or select the sheet by index.`

For a spelling other than lowercase `all` the message also says `No sheet or table is named '<typed>'; the names are: ...`, which lists the names as a `Sheet 'x' not found` message does: up to three, then `and N more`, each cut at 64 characters. An input with [nothing to select](#inputs-with-nothing-to-select) gets that refusal instead, for `all` as for any other value.

In Windows PowerShell 5.1 `cat` aliases `Get-Content`, and PowerShell pipelines rewrite output as text, which corrupts binary files. Pass the file path directly or pipe inside `cmd /c "type book.xlsx | iqleb convert - --from xlsx --to csv -o - --sheet All"`.

#### Numbers

A `--sheet` or `--table` value of digits is matched against the names first:

- A sheet or table whose name is exactly that number is selected by name (`--table 2024` converts the table named `2024`). Only when no name matches is the number a zero-based index.
- When a number is both the name of one table and the index of another, the name wins, so the table at that index is selected by its own name. `inspect --list-sheets` shows every name with its index.
- A name written with leading zeros or a sign, such as `007` or `+1`, is selected by that exact name too; with no such name, `01` is index 1.
- Batch mode applies the rule to each file separately.

#### Names that match nothing

A `--sheet` or `--table` name that matches nothing is refused with `sheet-not-found` or `table-not-found`. With `--from html-tables` the refusal is `read-failed` with the detail tag `html-tables-refused` and no `available` field.

The message lists the sheets or tables: up to three names, then `and N more` and a pointer to `iqleb inspect <file> --list-sheets` (`--list-tables` for a database), and a name longer than 64 characters is cut with `…`. A workbook or database with at most three sheets or tables lists them all.

The `available` field of the structured error carries that same bounded text, so a 4,000-sheet workbook answers a typo with a few hundred bytes in text and `--json`.

### Inputs with nothing to select

Some inputs refuse any `--sheet`, `--table` or `--page` value, a name or number as well as `all`:

- CSV, TSV, JSON, JSONL, Parquet, Avro, ORC, Arrow, DOCX, Markdown, HTML (without `--from html-tables`), AsciiDoc and reStructuredText.
- Audio, video, captions, 3D models, archives and fonts other than collections.
- A PDF, unless it is written to one of the [table formats](#pdf-tables). Its message says that PDF conversion always converts every page and has no page selection. For an XLSX target the message says instead that the workbook holds every detected table as a sheet of its own, and names the targets that take one table.
- A deck written to PDF or PPTX.

The refusal exits `1` before anything is converted, also when reading from standard input (`-`) or writing to standard output (`-o -`): standard input isn't read and no output is written.

- The message names the selectors as `a --sheet, --table or --page selector` for every spelling, `all` included, because `--table` and `--page` are aliases of `--sheet`.
- Except for a PDF, the message lists the extensions that take a selector: workbooks, SQLite, iCalendar, SAS transport, XML, GPX and GeoPackage files, mailboxes, PDF tables, images (an animated `.png` included), presentations and font collections.
- A lone input prints only that message, with no `1 of 1 conversions failed.` line, while several inputs still end with the count line.
- In a batch only that input fails and the others convert, so `iqleb convert book.xlsx a.csv --sheet Summary` converts the workbook's `Summary` sheet and reports the CSV as failed.

### Selectors with `inspect`

`inspect` takes `--sheet` (aliases `--table`, `--record` and `--message`), not `--page`. An input with nothing to select is refused as `convert` refuses it: a selector on a CSV, Parquet, PDF, DOCX, Markdown, HTML, AsciiDoc or reStructuredText input. `inspect` also refuses a selector on a deck or a font collection, which `convert` accepts. These refusals name `--sheet` and `--table` only.

`inspect` refuses `all` after checking that the input has anything to select:

| Input | Answer to `all` |
|---|---|
| A workbook, a database or another file with tables to select | Told to run `--list-sheets` and pass a name or index |
| An image | Told to pass a frame number such as `--sheet 0` |
| A mailbox | Any selector is refused: `inspect` reports the whole mailbox, and the message points at `--list-sheets` and `--message N` |
| Any other input | The refusal that any other selector value gets |

On an image `--sheet` or `--table` takes a frame number:

- The report gives the size and color of that frame, as `convert --page` would write it, and names it on a `frame:` line (text) or in `inspectedSheet` (JSON). Without a selector it describes the first frame and names none.
- An out-of-range number is refused as `convert` does.
- A value that is not a frame number is refused naming the flag that was typed (`--sheet 'abc' is not a valid frame number (a whole number from 0).`) and without offering `all`. `convert` keeps its text, which names `--page`, the spelling it documents for frames (`'abc' is not a valid frame number (whole number from 0) — frames/pages are numbered from 0 (--page 0 for the first ...`), whichever spelling was typed.

## Splitting a table for Excel (`--split-rows` and `--split-by`)

An Excel sheet holds 1,048,576 rows, the header row included. A longer table is refused with `excel-row-limit` unless `--split-rows` or `--split-by` is given.

| Option | Effect |
|---|---|
| `--split-rows` | Fills a sheet with 1,048,575 data rows and continues on the next sheet of the same workbook |
| `--split-rows=<N>` | Starts a new sheet after every `N` data rows, from 1 to 1,048,575 |
| `--split-by <COLUMN>` | Writes one sheet for each value of a column, for example one per branch or month |

The full rules are in [Splitting a table for Excel](formats/tabular/table-splitting.md).

### Splitting by row count

With `--split-rows` the sheets are `Sheet1`, `Sheet2` and so on, and each repeats the header row. Every source row is written once, unchanged and in source order. A table that fits one sheet gives the same file as without the option.

### Splitting by a column

With `--split-by` the rows keep their source order on each sheet, every column is written, and the sheets are in order of the first appearance of their value. The value need not be sorted in the source.

- `COLUMN` is a column name, matched exactly, or a zero-based index when no column has that name. A column that does not exist is refused with `read-failed` and the detail tag `split-column-not-found`; the message lists column names and suggests a close one.
- Values are compared exactly, so `Paris` and `paris` get a sheet each. Empty cells share the sheet `(blank)`.
- A sheet is named after its value, changed only as far as Excel requires: at most 31 characters, `_` for a character Excel forbids, and ` (2)`, ` (3)` for a name already taken. The cell keeps the full value.
- A value with more rows than a sheet holds continues on a further sheet, directly after its first.

### Limits and other options

- One workbook holds at most 200 sheets. A split that needs more is refused with `write-failed` and the detail tag `split-too-many-sheets`, before an existing output is replaced.
- The two options cannot be used together.
- They apply to `.xlsx` output only and need `--to xlsx` or an `-o` name that ends in `.xlsx`. Any other target, `.ods` included, a PDF input, and `--sheet all` or `--table all` are refused with exit `1`; one sheet or table picked by name or index is split.
- With several inputs each is split by itself, one split at a time whatever `--jobs` says.
- `--verify` checks every sheet of a split; see [what each level proves](#output-verification---verify).
- With `--json`, a converted result carries `sheets`, an array of `name` and `rows` in sheet order.

### Previewing a split

`iqleb inspect <INPUT> --split-by <COLUMN>` or `--split-rows[=<N>]` shows the split first and writes nothing: the name and row count of every sheet, in sheet order.

- It reads the whole table, so it takes about as long as reading does in a conversion. For the same input, sheet and reading options the conversion then writes these sheets.
- Above 200 sheets it stops reading, says so and lists none.
- With `--json` the same plan is in `split`: `rows`, `values`, `sheetLimit`, `tooManySheets` and `sheets`, each with `name`, `rows` and `followOn`; see [`inspect --json`](cli/json-schemas.md#inspect---json).
- It does not check the cells, so a conversion can still be refused for another reason, such as a text longer than an Excel cell holds.

## Text & delimited overrides

`convert` and `inspect` read CSV, TSV, PSV and TXT inputs with default rules. The options in this section override them.

### Default delimiter

Without options, fields are split on this delimiter. Quote characters are never detected.

| Input | Delimiter |
|---|---|
| `.csv` | Comma |
| `.tsv` | Tab |
| `.psv` | Pipe |
| `.txt`, for a tabular target and for `inspect` | Sniffed from the first lines |

When no delimiter recurs in the first lines of a `.txt` that is read as a table, the file is read as comma-delimited, and a file with no comma becomes a single column. A `warning:` line then says that the file `doesn't look like tabular data`.

A `.txt` converted to DOCX or Markdown is always read as a plain-text document.

When another delimiter recurs in the first lines of a `.csv`, `.tsv` or `.psv` input and the extension's own does not, both commands read the file with that delimiter. They print a note that names it and the `--delimiter` value that restores the extension's split. Standard input named with `--from` keeps the format's delimiter and warns instead. See [Delimiter of `.csv`, `.tsv` and `.psv` files](formats/tabular/delimited.md#delimiter-of-csv-tsv-and-psv-files).

### Options for reading delimited text

| Option | Effect |
|---|---|
| `--delimiter <CHAR>` | Field delimiter, such as `';'` or `'\t'` |
| `--quote <CHAR>` | Quote character, such as `'"'` or `"'"` |
| `--escape <CHAR>` | Escape character inside quoted fields, such as `'\'`; see [Escape character](#escape-character) |
| `--comment <CHAR>` | Character that marks a comment line to skip, such as `'#'` |
| `--no-header` | Reads the first row as data and names the columns `column_1`, `column_2` and so on |
| `--all-strings` | Turns type inference off and reads every column losslessly as text |
| `--column-type <NAME=TYPE>`, `--schema-file <PATH>` | Declare column types; see [Declared column types](#declared-column-types---column-type-and---schema-file) |
| `--fixed-widths <LAYOUT>` | Reads the input as fixed-width text; see [Fixed-width layout](#fixed-width-layout) |
| `--input-encoding <ENCODING>` | Names the text encoding of the input; see [Input text encoding](#input-text-encoding) |

#### Inputs that are not delimited text

These options apply only to delimited text. Any other input (Parquet, Arrow, Avro, ORC, JSON, JSONL, workbooks, SQLite, documents, images, or a `.txt` read as a plain-text document) is refused with `--all-strings`, `--delimiter`, `--quote`, `--escape`, `--comment`, `--no-header` or `--input-encoding`, as it is with `--column-type`. The exit code is `1` and nothing is written:

`'<file>' is Parquet — --all-strings only applies to delimited text (CSV, TSV, PSV and TXT) inputs.`

In a batch only that input is refused. Two options differ:

- `--input-encoding` is also accepted for the [other inputs that have a text encoding](#input-text-encoding). It is never refused for a `.txt`, because it also decodes a `.txt` read as a plain-text document, including one converted to DOCX or Markdown.
- `--delimiter` on a prose `.txt` reads it as delimited text, so a document target still fails with the unsupported-conversion error.

#### Escape character

Inside a quoted field the escape character is removed and the character after it is kept as is, whatever that character is. With `--escape '\'`:

- `\"` is a quote mark, `\\` is one backslash and `\,` is a comma.
- `\n` is the letter n, not a line break. The quoted cell `"C:\temp\new"` reads as `C:tempnew`.

Outside quotes the character has no special meaning. It is an ordinary byte that protects neither a delimiter nor a line break, so `x\,y` is split at the comma. Without `--escape` a backslash is always ordinary text.

#### Dialect conflicts

The delimiter, quote, escape and comment characters must all differ, whether typed or default. Two that are the same are refused, and so is a marker that is a newline, carriage return or control character other than a tab. The message names the options involved and the shared value:

`The delimiter and quote characters (--delimiter and --quote on the command line) must differ (both ',').`

The delimiter may come from the file extension, so the message names `--delimiter` even when only `--quote` was typed.

`--dry-run` refuses the same conflicts with the same message and exit code, in text and under `--json`. With these options typed it reads the start of the input, as the real run does, to learn a delimiter that a `sep=` line sets or that is sniffed from a `.txt`.

#### Fixed-width layout

`--fixed-widths <LAYOUT>` reads a `.txt`, `.dat` or `.fwf` input as [fixed-width text](formats/tabular/dbf-fixed-width.md#fixed-width-text) with the given columns. `LAYOUT` is a list of widths (`10,5,8`) or of 1-based inclusive start-end pairs (`1-10,11-15,16-23`).

- Nothing is guessed: a `.fwf` or `.dat` without the option is refused.
- A bad layout is refused before the file is read.
- The option cannot be combined with `--delimiter`, `--quote`, `--escape` or `--comment`.
- `--no-header` treats the first line as data, and `--column-type` declares cell types.
- Any other input is refused like `--delimiter`.

#### Input text encoding

`--input-encoding` takes one of these values:

| Kind | Values |
|---|---|
| Unicode | `utf-8`, `utf-16le`, `utf-16be` |
| Single-byte code page | `windows-1252`, `cp437`, `cp720`, `cp737`, `cp850`, `cp852`, `cp857`, `cp860`, `cp861`, `cp862`, `cp863`, `cp864`, `cp865`, `cp866`, `windows-874`, `windows-1250`, `windows-1251`, `windows-1253`, `windows-1254`, `windows-1255`, `windows-1256`, `windows-1257`, `iso-8859-6` |
| Double-byte code page | `gbk`, `big5` |

The input is decoded before sniffing, previews and typing. Output stays UTF-8. The option applies to these inputs:

- Delimited and fixed-width text, and a `.txt` read as a plain-text document.
- [Captions](formats/captions.md#encodings): SRT, WebVTT, LRC, ASS, SSA, SBV, MicroDVD and TTML.
- A [DBF](formats/tabular/dbf-fixed-width.md#dbase-tables-dbf) table, a Shapefile and a SAS transport file. All three refuse `gbk`, `big5` and UTF-16. A DBF table needs the option when Iqleb does not know its language driver byte, and the option replaces a byte that it knows.

It does not apply to JSON, JSONL or any other binary format.

Without the option, UTF-8 is read and a UTF-16 byte order mark selects UTF-16. Some files that are not UTF-8 are read with a detected code page. This needs a `.csv`, `.tsv`, `.psv` or `.txt` file, a plain-text document, or an SRT, WebVTT, LRC, SBV, MicroDVD, ASS or SSA caption file that meets all of these conditions:

- It is on disk, not standard input, and is not compressed.
- It has no byte order mark.
- Its first 64 KiB are not valid UTF-8.

Such a file is read as Windows-1252 or Windows-1256 when its bytes show which, with a note that names the encoding. Otherwise it is refused with the `--input-encoding` values to try. See [Detected code page](formats/tabular/delimited.md#detected-code-page) for delimited text and [Encodings](formats/captions.md#encodings) for captions.

A declared encoding is refused, and no byte is ever replaced, in these cases:

- A byte order mark contradicts the setting.
- The input holds a sequence that is invalid in the encoding, or a byte that the code page does not define.
- UTF-16 is declared on ASCII-like text with no NUL bytes and no constant byte lane (one byte value at 90% or more of the even offsets, or of the odd offsets). Genuine UTF-16 of one script block always has a constant lane; see [Declared encodings](formats/tabular/delimited.md#declared-encodings) for the exact test.
- `utf-8` or `windows-1252` is declared on UTF-16 text with interleaved NUL bytes.

### Options for writing delimited text

| Option | Effect | Outputs |
|---|---|---|
| `--output-delimiter <CHAR>` | Sets the output delimiter | Delimited text (`--to delimited-text`) only |
| `--output-no-header` | Leaves out the column header row | CSV, TSV, PSV and delimited text |
| `--line-ending <lf\|crlf>`, alias `--output-line-ending` | Selects LF or CRLF. JSON, JSONL, plain-text and Markdown outputs always use LF | CSV, TSV, PSV and delimited text |
| `--output-compression <none\|gzip\|zstd\|bzip2\|xz\|lzma>` | Compresses the output file with the named algorithm. Other outputs, including Markdown and plain text, are refused | CSV, TSV, PSV, delimited text, JSON and JSONL |

`--output-delimiter` is accepted only for the target `delimited-text`. Every other target, such as CSV, TSV, PSV or DOCX, refuses it with exit `1` before anything is converted:

`The output delimiter (--output-delimiter on the command line) cannot be configured for DOCX; use 'delimited-text' for custom delimiters.`

A `--sheet all` run prints that refusal once and writes nothing. A value that is not one ASCII character (or `\t`), or that is a quote, newline or control character, is refused with a message that names `--output-delimiter`.

Cells that start with `=`, `+`, `-` or `@` are written to CSV, TSV, PSV and delimited text unchanged, and `.xlsx` output stores them as text. See [Cells that start like formulas](formats/tabular/delimited.md#cells-that-start-like-formulas).

### Declared column types (`--column-type` and `--schema-file`)

`convert` and `inspect` read named columns of CSV, TSV, PSV and TXT inputs as a declared type instead of inferring it. The engine rules, including the whole-column text fallback, are in [Declared column types](formats/tabular/delimited.md#declared-column-types).

```
iqleb convert orders.csv --column-type id=text --column-type qty=int64
iqleb convert orders.csv --schema-file schema.json --column-type qty=float64
iqleb inspect orders.csv --json --column-type id=text
cat orders.csv | iqleb convert - --from csv --to jsonl --column-type id=text
```

#### `--column-type NAME=TYPE`

The option is repeatable.

- `TYPE` is `text`, `int64`, `float64`, `boolean`, `date32` or `timestamp`, in any letter case.
- `NAME` is matched exactly, letter case included, against the header. With `--no-header` it is `column_1`, `column_2` and so on.
- The value is split at its last `=`, so a header that contains `=` is written as it is: `--column-type a=b=text` declares the column `a=b`.
- An empty name, a value with no `=`, an unknown type, or the same name twice is a usage error: exit `2` before any file is touched.

#### `--schema-file PATH`

The option reads the declarations from a local file of at most 1 MiB (1,048,576 bytes) that holds UTF-8 JSON, with or without a byte order mark. The path is never a URL, and the file is never executed.

```json
{"version": 1, "columns": {"id": "text", "qty": "int64"}}
```

`version` must be the number `1`. `columns` maps each column name to a type name as above. A header that contains `=` is written in the file under its own name.

Each of these is a usage error, exit `2` before any file is touched:

- any other key, a duplicate column name, a value that is not a string, an empty name, or an unknown type or version;
- a file that is not valid UTF-8 or JSON, or that is over the limit;
- a path that is missing or is not a regular file, such as a directory, a pipe or a device.

An output that would replace the schema file (`orders.csv --schema-file orders.json --to json`) is refused, exit `1`, before anything is written, with `it is the file given to --schema-file`. In a batch it stops the whole run, as an output that would overwrite a selected input does.

#### Which declaration applies

- `--column-type` overrides `--schema-file` for the same column.
- A declared column overrides `--all-strings` and inference.
- Every other column follows `--all-strings` or inference.

The declarations apply to every delimited-text input of the run and to every route: one file, a batch, `--output-dir`, standard input (`--from csv` and the other delimited formats), standard output, `--verify` and `inspect`. `inspect --list-sheets` refuses the options.

`--dry-run` validates the declarations and reports the plan without checking the data rows. It does not check:

- a column name against a header;
- a `--sheet` or `--table` name in an `.xls`, `.xlsb` or `.ods` workbook. A name in an `.xlsx`, `.xlsm`, `.xltx`, `.xltm` or `.xlam` workbook or in SQLite is checked, as the [dry-run plan](cli/execution-and-planning.md#dry-run-plan) describes;
- an `--input-encoding` against more than the first bytes of the file.

#### Columns and inputs that do not fit

- A column name that is not in an input's header refuses that input only, with exit `1` and `Failed while reading '<file>': a declared column type names '<name>', which is not a column of this file`. The other inputs of a batch convert.
- An input that is not delimited text (Parquet, Arrow, Avro, ORC, JSON, JSONL, workbooks, SQLite, documents, images, plain text) is refused, with exit `1` and nothing written: `'<file>' is JSON — --column-type and --schema-file only apply to delimited text (CSV, TSV, PSV and TXT) inputs.` The declarations are never silently ignored.
- A value that does not fit its declared type keeps the whole column as the original text and adds a `note:` on standard error. No row is dropped. Input that is streamed to standard output is read twice when declarations are present, once to find such columns before the first byte is written, so the fallback is complete there too.

#### Declared types in `--json`

When a declaration was given, `convert` adds `columnTypes` to each converted result and `inspect` adds it to its object. Without a declaration the field is absent.

```json
{"requested": [{"column": "qty", "type": "int64"}], "fallbacks": [{"kind": "declaredTypeFallback", "key": "Int64", "columns": ["qty"], "count": 2}]}
```

- `requested` lists the effective declarations: file entries first, then new ones from the command line. A command-line entry for a column of the file replaces the file's entry in place.
- `fallbacks` has one entry per column that fell back to text. `key` is the label of the requested type, `columns` holds the column, and `count` is the first mismatching line of the file. The note text is also in `notes`.

#### Standard input in Windows PowerShell 5.1

Pass the local file directly: `iqleb convert orders.csv --to jsonl --column-type id=text -o orders.jsonl`. To pipe the file instead, set UTF-8 on both sides and use `-o` instead of `>`:

```powershell
$OutputEncoding = [System.Text.UTF8Encoding]::new($false)
Get-Content -Raw -Encoding UTF8 orders.csv | iqleb convert - --from csv --to jsonl --column-type id=text -o orders.jsonl
```

The default `$OutputEncoding` is US-ASCII, and `Get-Content` without `-Encoding UTF8` reads as Windows-1252. Both corrupt UTF-8 text outside ASCII.

## Parquet & image tuning flags

### Parquet options

- `--codec <snappy|zstd[:LEVEL]|gzip|lz4|none>` selects the Parquet compression algorithm. It applies to Parquet output only, and Iqleb does not compress Arrow output. zstd takes an optional level from 1 to 22, such as `--codec zstd:7`. Bare `--codec zstd` is level 3, the zstd library's own default. `--codec zstd:22` writes the smallest files and takes many times as long.
- `--row-group-size <N>` sets the maximum row count of a Parquet row group, from 1,024 to 10,000,000 (default: 122880). A value outside the range is refused. It applies to Parquet output only.

A Parquet file holds at most 32,767 row groups, so Iqleb uses a larger group than `--row-group-size` when the file would otherwise need more. When the input's row count is known, the size comes from it (`ceil(rows / 32767)`). Otherwise the size doubles as the file approaches the limit. A 34-million-row CSV at `--row-group-size 1024` converts, with about 24,000 row groups.

#### Options that do not fit the target

| Option | Targets |
|---|---|
| `--codec`, `--row-group-size` | Parquet |
| `--output-no-header`, `--line-ending` | CSV, TSV, PSV and delimited text |
| `--output-delimiter` | Delimited text |

- With an explicit `--to`, each option is refused for any other target. For example, `--to arrow --codec zstd` exits `1` with `--codec only applies to Parquet output, not ARROW.`
- A target inferred from the `-o` extension counts as explicit, so `-o out.json --line-ending crlf` is refused too.
- Without `--to` and `-o`, each job takes its default target. `--codec`, `--row-group-size`, `--output-no-header` and `--line-ending` apply to the jobs they fit and are ignored for the rest, so a mixed batch still converts. `--output-delimiter` is not ignored: it fails every job whose target is not delimited text.

#### Memory for a conversion

| Conversion | Memory cap needed |
|---|---|
| To Parquet | At least 256 MiB; 640 MiB is used when the cap allows |
| To any other output | 128 MiB |
| An uncompressed delimited file of at most 64 KiB to Parquet | 112 MiB |
| An uncompressed delimited file of at most 64 KiB to another table format, Markdown or PDF | 32 MiB |

The cap is a quarter of available memory unless the `IQLEB_MEMORY_BUDGET_MB` environment variable replaces it with a limit in MiB, a whole number greater than zero. See [Conversion memory](formats/tabular/parquet-arrow.md#conversion-memory).

### Image options

| Option | Effect |
|---|---|
| `--quality <1-100>` | Compression quality of JPEG output (default: 90) |
| `--lossless` | Requires exact sample preservation; see [Lossless output](#lossless-output) |
| `--png-preset <default\|fast\|best>` | PNG encoding effort; see [PNG preset](#png-preset) |
| `--max-size <SIZE>` | Writes a JPEG of at most `SIZE` bytes at the highest quality that fits; see [Largest JPEG size](#largest-jpeg-size) |
| `--svg-size <SIZE>` | Draws an SVG input at another size; see [SVG size](#svg-size) |
| `--strip-metadata` | Keeps EXIF, location and camera data out of the output; see [Metadata](#metadata) |

#### Lossless output

`--lossless` is refused by the lossy encoders (JPEG, GIF), and when the destination format or the decoder cannot preserve the sample depth or the channels. A 16-bit animated PNG is read at 8 bits, so it is refused for every target, PDF included, with its own message that names the 8-bit read.

#### PNG preset

Omitting `--png-preset` behaves as `fast`, byte for byte, not as `default`. `default` is a different, usually smaller encoding, and `best` is the smallest and slowest. Pass `--png-preset default` to get the smaller file. Other image formats and tabular targets ignore the option. See [PNG encoding presets](formats/images/encoding-and-color.md#png-encoding-presets---png-preset).

#### Largest JPEG size

The `SIZE` of `--max-size` is a whole number of bytes with an optional suffix: `KB`, `MB` or `GB` (powers of 1,000), or `KiB`, `MiB` or `GiB` (powers of 1,024). The option conflicts with `--quality` and `--lossless`. It never resizes or crops the image: when even quality 1 is larger than `SIZE`, the conversion fails and writes nothing.

The option is refused, before anything is converted, for any target other than JPEG and for any document or tabular input, which cannot produce a JPEG:

- an image input: `--max-size only applies to JPEG output from an image, not <TARGET>.`
- a document or tabular input: the same sentence, ending in `not from <FORMAT> input.`

This is an option refusal like the `--codec` one, not a write failure. It names no output file, and under `--json` the entry carries the message without an `errorKind`. A conversion that Iqleb does not support is refused as unsupported first. See [Target file size](formats/images/encoding-and-color.md#target-file-size-for-jpeg---max-size).

#### SVG size

`--svg-size` applies to the SVG to PNG and SVG to PDF routes. `SIZE` is one of:

- a scale, such as `2x` or `1.5x`, from `0.125x` to `64x` with at most three decimals;
- a target width or height in pixels, such as `800w` or `600h`, from 1 to 32,768. The other side is scaled to keep the aspect ratio.

The renderer draws at the new scale, so nothing is resampled, and the recorded resolution follows it. `iqleb convert logo.svg --to png --svg-size 2x` writes a PNG twice as wide and as tall as the SVG, at 192 dpi.

A PDF page keeps the SVG's own size, on `--page-size original`, `a4` and `letter` alike, with the larger picture inside it. On the default `--svg-pdf vector` route the drawing stays vector, and the option only raises the resolution of the parts that are drawn as pictures in place.

| Case | Exit code |
|---|---|
| A value that is wrong by itself (`0x`, `65x`, `2`, `0w`, `40000w`) | `2`, a usage error |
| A target width or height that comes to a scale outside `0.125x` to `64x` | `1` |
| A scaled picture over the pixel, memory or work limits, with the `needs more memory` wording of every image | `1` |
| An input that is not an SVG: `a raster size applies only to SVG input`, or `--svg-size only applies to SVG input, not <FORMAT> input.` in a batch or a `--dry-run` plan | `1` |

The conversion refuses the cases with exit `1` before anything is written. See [Static SVG](formats/images/decoders-and-beta-formats.md#static-svg-beta).

#### Metadata

What `--strip-metadata` does depends on the input:

| Input | Effect |
|---|---|
| A picture, also when it becomes a PDF | Guarantees that no EXIF, location or camera metadata is written. The output never carries this data without the option either, and a [note](formats/images/encoding-and-color.md#metadata-stripping---strip-metadata) says so when the picture holds some |
| A document, a presentation or an email | Takes the EXIF, XMP and comment data out of the JPEG, PNG and WebP pictures that are copied into the output; see [Pictures in documents](formats/images/encoding-and-color.md#pictures-in-documents) |
| A video, to a video or audio target | Leaves out the file's location, camera and device tags, and a caption track that holds recording positions. Keeps descriptive tags such as the title, and does not look inside the copied picture and sound; see [Private tags](formats/video.md#private-tags---strip-metadata) |
| An audio file | No effect |

EXIF orientation tags are applied to the pixel layout before writing. The embedded ICC color profile is kept in PNG, JPEG, WebP and TIFF output; see [Color profiles](formats/images/encoding-and-color.md#color-profiles).

### Audio options

| Option | Effect | Default |
|---|---|---|
| `--flac-level <0-8>` | FLAC compression level, 0 (fastest, largest file) to 8 (slowest, smallest). The decoded audio is identical at every level. Every target but FLAC ignores it | 5 |
| `--sample-rate <HZ>` | Sample rate to write, 1,000 to 768,000 Hz | The source rate |
| `--channels <N>` | Channel count to write, 1 to 32 | The source layout |
| `--audio-quality <small\|balanced\|high>` | Quality preset, for an encoder that declares presets | None |
| `--bitrate <KBPS>` | Bitrate, for an encoder that declares a bitrate range | None |
| `--au-encoding <pcm\|mulaw\|alaw>` | Sample encoding of AU output. `pcm` keeps the source bit depth. `mulaw` and `alaw` write 16-bit G.711 telephony audio, which is lossy. Every target but AU ignores it | `pcm` |

Every non-audio target ignores these six options. A value outside the ranges above, or `--audio-quality` with `--bitrate`, is a usage error (exit `2`).

- FLAC to FLAC is converted only when `--flac-level`, `--sample-rate` or `--channels` is given.
- Without `--sample-rate`, a source rate that the target cannot hold (FLAC above 655,350 Hz) is resampled to the nearest rate it holds. A changed rate is reported as a note. A requested rate that the target cannot hold is refused before decoding (`audio-target-sample-rate`).
- With `--channels`, mono and stereo convert into each other: mono is duplicated, and stereo is mixed at half each. The change is reported as a note. Any other change, or a count the target cannot hold (FLAC holds 8), is refused before decoding (`audio-target-channels`).
- WAV, AIFF, FLAC, M4A, CAF and AU, which are all the audio targets, declare neither presets nor a bitrate range. They refuse `--audio-quality` and `--bitrate` (`audio-quality-unsupported`). A bitrate outside the range that an encoder declares has the refusal kind `audio-bitrate-range`.

See [Audio options](formats/audio.md#options-model).

### Archive options

`--archive-level <0-19>` sets the compression level of archive and compressed-file output. Entry contents are identical at every level.

| Output | Levels | Default |
|---|---|---|
| ZIP, TAR.GZ, TAR.XZ, GZIP, XZ | 0 (stored or fastest, largest) to 9 (slowest, smallest) | 6 |
| 7z | 0 (stored or fastest, largest) to 9 (slowest, smallest) | 5 |
| TAR.ZST, ZSTD | 1 to 19 | 3 |
| TAR.BZ2, BZIP2 | 1 to 9 | 9 |
| TAR, LZ4 | None | |

- Repacking an archive in its own format, such as ZIP to ZIP, TAR.GZ to TAR.GZ or 7z to 7z, is accepted only with this option.
- `--to tar` or `--to lz4` with the option is refused (`archive-level-unsupported`).
- A level outside the format's range is refused (`archive-level-range`).
- A value outside 0 to 19 is a usage error (exit `2`).
- Every target that is not an archive or compressed file ignores the option.

### Video streams

`--video-stream <N>` and `--audio-stream <N>` select which stream of a video input is copied as the video track and as the audio track. `N` counts every stream of the container from 0; it is the `index` that `inspect --json` prints under `video.streams`. The default is the first stream of each kind.

With an audio target (`--to flac`, `wav`, `aiff`, `m4a`, `caf` or `au`), `--audio-stream` names the stream whose audio is extracted, and `--video-stream` has no effect. See [Video to audio](formats/video.md#video-to-audio).

The options select and do not edit. The packets are copied unchanged, and every stream left out is listed in the `videoStreamsDropped` note, for example `Left out 1 audio stream, 1 subtitle stream (stream 1 audio AAC, stream 3 subtitle): ...`. A list longer than eight streams ends with `and N more`.

These cases are refused before anything is written:

| Case | Refusal |
|---|---|
| An index past the last stream | `video-stream-not-found`: `'IN' has no stream 9: it holds 4 streams, numbered from 0. Run inspect to list them.` |
| A stream of another kind, such as `--audio-stream` naming a video stream | `video-stream-kind-mismatch` |
| An input that is not a video | `--video-stream only applies to video input, not <FORMAT> input.` `--dry-run` refuses the same inputs with the same words |

#### Progress and disk space of a video conversion

Before it starts, a video conversion prints a `warning:` line on standard error in these cases:

- The input is 4 GiB or larger: `This file is 4.0 GiB; copying it takes a while.`
- The folder of the output has less than twice the planned output free. A folder with less than the planned output free is refused as `video-disk-space`.

While it runs, the spinner shows the share of the playing time that is copied. Once it is two seconds in and 2% through, it adds an estimate: `copying streams · 25% · about 1m 30s left`. Ctrl-C stops the copy and removes the staging file, and nothing is written to the output path.

### Images to PDF

Layout, color, transparency, orientation and limits are described in [Images to PDF](formats/images/decoders-and-beta-formats.md#images-to-pdf). PDF output has no verification level, so `--verify` with `--to pdf` is refused before anything is converted; see [Output verification](#output-verification---verify).

#### PDF page options

| Option | Effect | Default |
|---|---|---|
| `--page-size <original\|a4\|letter>` | The page each image or table is placed on | `original` |
| `--margin <MM>` | White space around each image, or around a printed table, 0 to 50 millimeters | 0 |
| `--orientation <auto\|portrait\|landscape>` | For a table printed to PDF (beta), the page orientation. Images ignore it | `auto`, landscape when the columns are wider than a portrait page |
| `--no-repeat-header` | For a table printed to PDF, prints the header row on the first page of each column band only. Images ignore it | The header repeats on every page |
| `--split-sheets` | With `--sheet all`, writes one PDF per sheet, table or frame through the [fan-out](#multi-part-fan-out---sheet---table---page) | One PDF with every sheet in order, each under its name |
| `--svg-pdf <vector\|image>` | How an SVG input is written. Other inputs ignore it | `vector` |

For `--page-size`:

- `original` is the image's own size from its resolution, or from 96 dpi when it has none. For a table it means A4, and the page turns landscape when the columns are wider than a portrait page.
- `a4` and `letter` turn landscape for a wide image and center the image, scaled down to fit and never up.

For `--svg-pdf`:

- `vector` draws the paths, gradients and clips as PDF drawing that stays sharp when enlarged. It places what PDF cannot draw exactly, such as filters and masks, as pictures in place, with an `svgRasterisedInPlace` note.
- `image` puts the rendered pixels on the page, as for any picture.

See [Printing a table to PDF](formats/tabular/pdf-print.md#printing-a-table-to-pdf-beta) and [Static SVG](formats/images/decoders-and-beta-formats.md#static-svg-beta).

These options apply to PDF output only: `--to pdf`, `-o <name>.pdf`, or `--combine` that writes a PDF. Anywhere else they are refused before anything is converted:

| Option | Message |
|---|---|
| `--page-size`, `--margin` | `--page-size and --margin only apply to PDF output; pass --to pdf, or -o with a .pdf name.` |
| `--orientation`, `--no-repeat-header`, `--split-sheets` | `--orientation, --no-repeat-header and --split-sheets only apply to PDF output; pass --to pdf, or -o with a .pdf name.` |
| `--svg-pdf` | `--svg-pdf only applies to PDF output; pass --to pdf, or -o with a .pdf name.` |
| `--split-sheets` without `--sheet all` | `--split-sheets only applies with --sheet all.` |

#### Slide image resolution (`--dpi`)

`--dpi <DPI>` sets the resolution of the images that a PowerPoint or OpenDocument deck converts to, in pixels per inch of slide size, from 36 to 600 (default: 96). A slide of 13.33 by 7.5 inches is 1280 by 720 pixels at 96.

- A value that is not a whole number from 36 to 600 is a usage error and exits `2`.
- Any other input or target is refused with `a slide resolution applies only to a presentation converted to images`.
- A slide whose image would pass 16,384 pixels on a side or 100 million pixels is refused before anything is written, and the message names the ceiling.

See [Converting slides to images](formats/presentations.md#converting-slides-to-images-beta).

#### Several images in one file (`--combine`)

`--combine` puts every input image into the one file that `-o` names.

| Output | Content | Example |
|---|---|---|
| PDF | One page per image, in the order of the inputs. Each TIFF page, and with `--page all` each animation frame, gets its own page | `iqleb convert cover.jpg page-*.png --combine -o album.pdf` |
| ICO or ICNS, when `-o` ends in `.ico` or `.icns`, or `--to ico` or `--to icns` says so | One icon that holds every image, smallest first. Each image must already have a size that the icon allows; see [ICO and ICNS](formats/images/encoding-and-color.md#ico-and-icns) | `iqleb convert 16.png 32.png 256.png --combine -o app.ico` |

- It requires `-o` with the extension of the combined kind, which is `.pdf` unless `--to` or the name itself says otherwise.
- It refuses `--to` other than `pdf`, `ico` or `icns`, standard input and standard output, `--output-compression`, `--output-dir`, `--source-root`, `--split-rows`, `--split-by`, `--verify` and `--max-size`.
- It refuses `--dpi`, `--video-stream` and `--audio-stream`. It refuses `--svg-size` with an input that is not an SVG, or, for an icon, when no input is an SVG.
- An input that is not an image is refused: `--combine takes only image files, and 'a.csv' is not one (CSV).`
- As for a single conversion, an existing output is refused unless `--overwrite` replaces it or `--skip-existing` keeps it; see [Destination overwrite protection](#destination-overwrite-protection).
- A single unreadable input fails the whole combination, and nothing is written.

## Fidelity policy (`--fail-on-loss`)

By default, a conversion with a known loss finishes with a `note:` line; [not every loss has one](notes.md). Examples are a decimal of more than 15 digits written to XLSX and transparency flattened for JPEG. `--fail-on-loss` refuses a conversion that would give a note classed as a loss, with the error kind `fidelity-loss`, before anything is published: an existing destination stays as it was and no staging file remains. A staging file is the hidden file that holds the data while a conversion runs. To publish it is to give it the name of the output.

The run exits `3` when nothing but such refusals failed, and `1` when any other failure is among them; see [Exit code 3](cli/execution-and-planning.md#exit-code-3).

Which notes count as loss, and the `--json` fields of a refusal, are in [Conversion notes and the fidelity policy](notes.md).

A document input is judged by its output format:

| Output | With `--fail-on-loss` |
|---|---|
| Markdown, DOCX | Judged on the document report before anything is written. A `document.diagnostics` entry with the code `fidelity-loss` or `unsupported-content` refuses the conversion with `fidelity-loss`, and `errorFields.kinds` lists those codes. A PDF to DOCX or Markdown always carries `fidelity-loss`, so the flag always refuses it. |
| PPTX (from a PDF) | Judged by its conversion notes before anything is written. |
| Any other output, such as HTML, EPUB, ODT or plain text, or a table or spreadsheet from a PDF | Refused before anything is converted. |

The message of the last row is `--fail-on-loss doesn't apply to document conversions to <format> yet: '<input>' is a <format>.`, for example ending in `'in/d.md' is a Markdown document.`

The flag is refused with output to standard output: `--fail-on-loss can't be combined with writing to stdout.`

### Beta routes

A [beta route](beta-routes.md) runs like any other. Before the conversion starts, `convert` prints one line on standard error that names the route and its anchor in `docs/reference/beta-routes.md`. For a video-to-video route without a section there, the line names only the output format and the page.

- The line is printed once per route per run. A batch over several beta routes prints one line for each, however many files use them.
- `--json` adds `maturity` to each converted result.
- The line is not a loss note and does not count under `--fail-on-loss`, which judges a beta route by the same rules as a stable one.
- Neither the line nor the maturity changes an exit code.

## Output verification (`--verify`)

`--verify` reads each output back and checks it against the conversion. What it checks depends on the route:

| Route | Flag | Level in `--json` | End of the line | Checked |
|---|---|---|---|---|
| Table to table | `--verify` or `--verify=counts` | `counts` | `✓ verified` | After the output is written |
| Table to Parquet or Arrow IPC, or to an `.xlsx` split over sheets | `--verify=values` | `values` | `✓ verified (values)` | Before the output is published |
| Image to image | `--verify` | `sample-exact` or `structural` | `✓ verified (sample-exact)` or `✓ verified (structural only)` | Before the output is published |
| Document to DOCX or Markdown, on the routes listed below | `--verify` | `structural` | `✓ verified (structural only)` | Before the output is published |

With `--json`, the level is in the `verification` field of the result. The field is absent without `--verify`.

`--verify` compares the output with what Iqleb read from the input, not with the input file itself, so it cannot show content that Iqleb did not read: a cell read as empty passes at every level, `--verify=values` included. The conversion notes and `--fail-on-loss` report the losses Iqleb knows of.

### Row and column counts

For a tabular output, `--verify` confirms that the row and column counts match the conversion. It compares counts, not values; see [What `verify_output` checks](../engineering/json-schema-discovery.md#what-verify_output-checks).

A mismatch (`verify-mismatch`), or a re-read that fails (`verify-read-failed`), fails that conversion with a message that names the output and says it was left in place for inspection.

Outputs with no rows:

- A headerless delimited output with no rows is an empty file with no columns to count, so only its row count is checked.
- A JSON or JSONL output with no rows is `[]` or an empty file, which Iqleb itself refuses to read. `--verify` therefore fails it with `verify-read-failed` and leaves the output in place. The conversion without `--verify` reports a note that its column names are not stored.

### Split workbooks

For a table split with `--split-rows` or `--split-by`, `--verify` re-reads every sheet of the workbook.

`--verify` (or `--verify=counts`) confirms that the data rows of all sheets add up to the rows of the source and that every sheet has all its columns. It runs after the workbook is written, like any count check.

`--verify=values` confirms that each sheet holds exactly the source rows that belong on it, in source order and with the same cells, so a dropped, repeated or misplaced row is found. It works out the sheet of each row again from the source and does not use the sheet the writer chose.

Cells are compared as an `.xlsx` file can hold them:

| Source value | Compared as |
|---|---|
| An integer, or a decimal without a fraction, of more than 15 digits | Text with all its digits. From a workbook input, the nearest number a cell stores |
| Any other number, floating-point numbers of any size included | The nearest number a cell stores |
| A date or time | Its serial number. An instant after the last one Excel can show is compared as that last one |
| An empty text, a NaN or an infinity | An empty cell |

The check does not cover sheet names, column widths or number formats.

It runs before the workbook is published. A difference fails with `verify-image-mismatch`, names the sheet and the row or rows, and leaves an existing output as it was. An `.xlsx` conversion without a split refuses this level.

### Image levels

For an image output, the staged file is decoded within the same decode-bomb limits as an input, before it is published. It is compared with the frame that was converted: after EXIF orientation, and for the frame chosen by `--page`.

| Level | Used for | What is checked |
|---|---|---|
| `sample-exact` | PNG, BMP, TIFF, WebP, TGA, QOI, PNM, ICO and ICNS output whose sample depth and channels the format keeps | Dimensions, every sample including alpha, and a color profile the format keeps. On failure the message names the first differing pixel. |
| `structural` | JPEG and GIF output, which are lossy or palette-quantized; any route where the format cannot hold the source's depth or channels; and any route where the decoder already reduced them (a 16-bit animated PNG) | Only that the output decodes at the converted image's dimensions. This does not prove that the pixels are unchanged; the conversion notes give the declared changes, such as flattened transparency or a dropped profile. |

`sample-exact` needs 8-bit samples for BMP, WebP, TGA and QOI. PNG, TIFF, PNM, ICO and ICNS also keep 16-bit samples, and TIFF keeps 32-bit float. [Verification levels](formats/images/encoding-and-color.md#verification-levels---verify) lists the channels each format keeps.

A mismatch fails with `verify-image-mismatch` and writes nothing: an existing destination stays as it was.

### Where `--verify` is refused

These combinations are refused before anything is converted:

- A document input on any route other than those under [DOCX structural verification](#docx-structural-verification-markdown-and-pdf-to-docx) and [Markdown structural verification](#markdown-structural-verification-document-routes-to-markdown), and any other input that is neither a table nor an image.
- PDF output from a table or an image, for one input or a batch: `--verify can't check PDF output, so nothing was converted. Convert without --verify.` The exit code is 1 and there is no `errorKind`.
- A table written as Markdown: `--verify can't check a table written as Markdown, so nothing was converted. Convert without --verify.`
- Writing to standard output, because there is no file to re-read.
- `--combine`: the command line refuses the pair with `error: the argument '--combine' cannot be used with '--verify[=<LEVEL>]'` and exit `2`.

One input that cannot be verified refuses the whole run when there are several inputs or a `--sheet all`, `--table all` or `--page all` fan-out, like a destination collision. Under `--json` that refusal prints no summary.

### DOCX structural verification (Markdown and PDF to DOCX)

`--verify` is accepted for Markdown to DOCX and PDF to DOCX conversions. Its level is named `structural`. It makes no claim about how Word or any other application lays the document out: it is not a pixel, pagination or font check.

The check runs after the DOCX writer has staged its file and before the file is published. A failure publishes nothing, so an existing destination stays as it was. The conversion is refused as `document-refused` with `code` `verification-failed` and a `stage` that names the check that failed:

| `stage` | What is checked |
|---|---|
| `package` | The staged file opens again as a ZIP within the existing package limits. |
| `content-types` | Every part has a content type, and every content type override names a part that is in the package. |
| `relationships` | The root relationships reach `word/document.xml`, and every internal relationship target exists. Every relationship id that `word/document.xml` uses is defined in `word/_rels/document.xml.rels`. |
| `images` | Every image part decodes within the same decode limits as an image input. |
| `text` | The paragraph texts match one for one, in order, and the numbers of tables, table cells, images and hyperlinks match. A dropped, reordered or altered paragraph fails. |

The `text` check uses a small scan of the `w:t` elements in `word/document.xml`, independent of the DOCX reader. Tabs and line breaks are included; empty paragraphs and page breaks are skipped. The expected text comes from the document model that was handed to the writer.

Not covered:

- headers and footers, styles, list numbering and run formatting
- the exact position of tables and images relative to text

Plain-text and PDF output, and DOCX output from the other document inputs, have no verification level, so `--verify` with them is refused before anything is converted. Markdown output has its own level, described in the next section.

The converted bytes are identical with and without `--verify`.

### Markdown structural verification (document routes to Markdown)

`--verify` is also accepted when the output is Markdown and the input is PDF, DOCX, ODT, EPUB, FB2, IPYNB, HTML, RTF, RTFD, a macOS text clipping or plain text. It is the same `structural` level and makes no claim about rendering.

Markup-language inputs (reStructuredText and the like) and mail inputs to Markdown, plain-text output, and Markdown output from any other input are not covered. `--verify` with them is refused before anything is converted.

The check runs after the Markdown writer has staged its file and before the file is published. A failure publishes nothing and is the same `document-refused` error with `code` `verification-failed`. `stage` names the check:

| `stage` | What is checked |
|---|---|
| `encoding` | The staged file can be reopened and is valid UTF-8 without a NUL byte. |
| `length` | The length of the file equals the number of bytes the writer reported. |
| `fences` | Fenced code blocks are balanced. |
| `block-sequence` | The sequence of headings (with level), list items, fenced code blocks, tables, page-break markers and paragraphs equals the one projected from the document model that was handed to the writer, block for block. |
| `table-shape` | Every table row has the cell count the model gives it, and the delimiter row matches the header. |
| `block-text` | The letters and digits (Unicode alphanumerics) of each block equal those of the model. A dropped, reordered or altered paragraph fails. |

The blocks come from a small line scan of the output that is independent of the Markdown writer and reader. Before the text is compared, the Markdown syntax is removed: heading, list and fence markers, escapes, emphasis, code-span backticks, link destinations and titles, and numeric entities.

Not covered:

- whitespace, punctuation and emphasis
- link targets
- line breaks inside a block
- list nesting and numbering
- paragraphs that contain no letter or digit
- images, which the Markdown writer omits

Two correct outputs are reported as failures rather than accepted: a text whose code span looks like a block start on its own line, and an empty list item followed by a continuation paragraph.

The converted bytes are identical with and without `--verify`.

### Value verification (`--verify=values`)

`--verify` without a value is `--verify=counts`. `--verify=values` is a stronger level for Parquet and Arrow IPC output: it compares every value, null and column type, not just the counts. It also checks an `.xlsx` split with `--split-rows` or `--split-by`, as described in [Split workbooks](#split-workbooks); the rest of this section is about Parquet and Arrow IPC.

#### What is compared

The expected data is digested from the Arrow batches handed to the writer, so the expectation comes from the conversion and never from the output. After the writer finishes, the staged file is decoded once more with the Parquet or Arrow IPC reader and digested the same way, before it is published.

Field order and names are compared; field metadata is not. For each column the digest covers, in row order:

- The logical type. A nullable column and a required one differ. `Utf8`, `LargeUtf8` and `Utf8View` count as one text type, and likewise the binary types.
- The null mask.
- Every value in a canonical byte form. Swapping two rows changes the digest.

| Values | Compared by |
|---|---|
| Integers | Value and width |
| Floats | IEEE bit pattern, so `0.0` and `-0.0` differ and every NaN equals every other NaN |
| Decimals | Digits, precision and scale |
| Timestamps | Unit, zone and instant |
| Text and binary | Bytes, so an empty string and a null differ |
| Lists, structs and maps | Their items, recursively |

`--verify=values` is not a claim that the output equals the source file. A documented representation change, such as a Parquet decimal written as text or a nanosecond timestamp written as microseconds, is part of the expected data. A correct conversion therefore passes, and `--fail-on-loss` and the conversion notes still describe the change.

#### When the values differ

Nothing is published: the staged file is removed and an existing destination is untouched. The conversion fails with `verify-image-mismatch`, the same error kind as the image levels, and exit code 1, like the other verification failures.

The message names the first differing column and where it differs. In a table of fewer than 4,096 rows that is the exact row; in a larger table it is the row range that contains the first difference, for example `column 'amount' (Float64?) differs within rows 31745 to 32768`. A different column count, name, type or row count is reported by its own sentence.

#### Cost

The output is read once more and every cell is hashed, in one pass over batches of 8,192 rows. The extra time is proportional to the cell count, so its share of the conversion depends on how fast the conversion itself is. `--verify` without a value also reads the output once.

Times measured on 4 logical CPUs (median of five runs, release build):

| Conversion | Without `--verify` | `--verify` | `--verify=values` |
|---|---|---|---|
| CSV of 2 million rows and six columns (159 MB) to Parquet | 1.24 s | 1.47 s | 1.49 s (about 20% more) |
| The resulting Parquet file to Arrow IPC, a conversion that does almost no work | 0.25 s | 0.29 s | 0.57 s (more than double) |
| CSV of 1,000 rows and 8,000 columns to Parquet | 2.99 s | 4.41 s | 3.79 s |
| CSV of 10 million rows and six columns (4.4 GB) | 13.5 s | 17.0 s | 19.1 s (about 40% more) |

Expect from about 20% more to a little over twice the time of the conversion without `--verify`. The share is largest where the conversion itself does little work, such as Parquet to Arrow IPC.

Memory does not grow with the row count: each column keeps at most 4,096 chunk digests, and no table is held in memory. It does grow with the column count, by roughly 15 to 25 KB per column.

| Conversion | Peak memory without `--verify` | With `--verify=values` |
|---|---|---|
| CSV of 2 million rows and six columns | 96 MB | 95 MB |
| CSV of 10 million rows and six columns | about 130 MB | about 130 MB |
| 8,000 columns to Parquet | 255 MB | 430 MB |
| 10,000 columns to Arrow | 98 MB | 245 MB |

On the 10 million row file, `--verify` without a value also peaked at about 130 MB.

#### Other targets

Every other target refuses `--verify=values` before anything is converted: CSV, TSV, PSV, delimited text, JSON, JSONL, XLSX without `--split-rows` or `--split-by`, ODS, images, documents and PDF. The message is `--verify=values can only check Parquet and Arrow IPC output, so nothing was converted. Convert to Parquet or Arrow IPC, or use --verify to check row and column counts.`

- The level is never silently lowered to counts.
- `--dry-run` reports the refusal as the `refused` reason.
- Writing to standard output is refused as for `--verify`.
- An unknown level is a usage error.

## Topic guides

| Guide | Covers |
|---|---|
| [`cli/json-schemas.md`](cli/json-schemas.md) | `convert --json`, `inspect --json`, and `formats --json` payload schemas and field reference. |
| [`cli/execution-and-planning.md`](cli/execution-and-planning.md) | Exit codes, `IQLEB_*` environment variables, `--dry-run` plan output, shell completions, and man pages. |
