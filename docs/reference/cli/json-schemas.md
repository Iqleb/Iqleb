# CLI machine-readable JSON output and field sets

Part of [Command-line reference](../cli.md). This page describes the JSON that `convert --json`, `inspect --json`, `inspect --list-sheets --json` and `formats --json` print, field by field. The JSON of `iqleb addons` is described in [Install and manage add-ons](../add-ons/manage.md#json).

## Machine-readable JSON output (`--json`)

With `--json`, `convert` writes a structured JSON summary to standard output. `--json` is refused with `-` as input or with `-o -`; see [piping](../cli.md#piping-with-standard-input-and-output).

The example below is the output of `iqleb convert data.csv broken.csv --to parquet --json`, where the last row of `broken.csv`, on file line 3, has an extra field. The `line N` of a field-count refusal is the file line on which the offending record starts. Blank lines, comment lines and the lines inside quoted fields count.

```json
{
  "schemaVersion": 1,
  "total": 2,
  "converted": 1,
  "skipped": 0,
  "failed": 1,
  "results": [
    {
      "input": "data.csv",
      "output": "data.parquet",
      "status": "converted",
      "rows": 2,
      "maturity": "stable"
    },
    {
      "input": "broken.csv",
      "output": "broken.parquet",
      "status": "failed",
      "error": "Failed while reading 'broken.csv': line 3 has 3 fields where 2 expected; every row must have as many fields as the first row, so remove the extra values from line 3, or put double quotes around a value that holds the delimiter",
      "errorKind": "read-failed",
      "errorFields": {
        "detail": "line 3 has 3 fields where 2 expected; every row must have as many fields as the first row, so remove the extra values from line 3, or put double quotes around a value that holds the delimiter",
        "detailTag": "csv-row-field-count",
        "expected": "2",
        "found": "3",
        "line": "3",
        "path": "broken.csv"
      }
    }
  ]
}
```

### Summary fields

| Field | Type | Meaning |
| --- | --- | --- |
| `schemaVersion` | integer | The version of the summary's layout, currently `1`. |
| `total` | integer | The number of conversions in the run. |
| `converted`, `skipped`, `failed` | integer | The number of entries in `results` with each status. |
| `results` | array | One entry per conversion; see [Result fields](#result-fields). |

Every summary carries `schemaVersion`: one file, a batch, a fan-out, a `--combine` run and a run that failed. It rises when a field is removed, renamed, retyped or changes its meaning. Adding a field, a note `kind` or an `errorKind` does not raise it, so a script should ignore what it does not know. The English text of `notes` and `error` may change without raising it.

### Result fields

Fields that do not apply to an entry are left out; `output` is never `null`.

| Field | Type | When present | Meaning |
| --- | --- | --- | --- |
| `input` | string | Always | The input file. For a `--combine` result, the first image. |
| `inputs` | array of strings | `--combine` only | Every image in page order. A `--combine` result is one entry. |
| `status` | string | Always | `converted`, `skipped` or `failed`. |
| `output` | string | `converted`, `skipped` except for a blank sheet, and `failed` once the destination is planned | The file written, the existing file left alone, or the planned destination. |
| `replaced` | boolean | `--overwrite` replaced an existing file | `true`; absent otherwise. A `failed` entry carries it too when the file had already been replaced, as after a `--verify` mismatch. |
| `rows` | integer | `converted`, a tabular conversion without a `document` object, including the tables of a PDF converted to a tabular format | The number of rows. |
| `maturity` | string | `converted`, unless an add-on did the work | `stable` or `beta`, the maturity of the input-to-output route that ran. |
| `document` | object | `converted`, document conversions and PDF output | See [Document and image results](#document-and-image-results). |
| `image` | object | `converted`, an image conversion with `--max-size` | See [Document and image results](#document-and-image-results). |
| `verification` | string | `converted` with `--verify`, when a check ran | The check the result passed: `counts`, `values`, `sample-exact` or `structural`; see [Output verification](../cli.md#output-verification---verify). |
| `sheets` | array | `converted`, a split table | The `name` and `rows` of each sheet written, in sheet order; see [Table splitting](../formats/tabular/table-splitting.md). |
| `columnTypes` | object | `converted`, when a column type was declared | The declared types (`requested`) and the columns that did not follow them (`fallbacks`); see [Declared column types](../cli.md#declared-column-types---column-type-and---schema-file). |
| `notes` | array of strings | `converted`, with advisories | See [Notes](#notes). |
| `noteDetails` | array | With `notes` | The same advisories as data; see [Notes](#notes). |
| `reason` | string | `skipped`, a blank sheet | The empty-sheet message. |
| `error` | string | `failed` | The message. |
| `errorKind` | string | `failed`, when the failure has a structured kind | An identifier such as `read-failed` or `io`; see [Common kinds](#common-kinds). |
| `errorFields` | object | With `errorKind` | The values the message was built from, as strings, such as `path`. |
| `provider` | object | A run in which an add-on takes part | Which program did the work; see [The report](../add-ons/convert.md#the-report). |

### Notes

A conversion that has advisories, such as converting only the first frame of an animation, lists them in `notes`. An entry without advisories has neither `notes` nor `noteDetails`.

The lines printed before reading are the first entries of `notes`, with the same text as the standard error line, so a script that reads only standard output sees them:

| Line | Removed from both by |
| --- | --- |
| The note that a delimited file with no byte-order mark is read as Windows-1252 or Windows-1256 because it is not UTF-8 | `--input-encoding` |
| The note that a `.csv`, `.tsv` or `.psv` file is read with another delimiter that recurs in its first lines (a warning for standard input) | `--delimiter` |
| The warning that a `.txt` file doesn't look like tabular data | `--delimiter` |

Each entry of `noteDetails` has these fields:

| Field | Type | When present | Meaning |
| --- | --- | --- | --- |
| `kind` | string | Always | A stable identifier such as `suggestedDelimiter` or `typeNormalized`, spelled as in `errorFields.kinds` of a `fidelity-loss` refusal. [Note kinds](../notes.md#note-kinds) lists them all. |
| `columns` | array of strings | Only when the note has them | Column names. |
| `count` | number | Only when the note has one | A count. |
| `key` | string | Only when the note has one | Its meaning depends on the kind. |

The first `noteDetails` entries match `notes` one to one and in order. Entries after them have no sentence of their own.

### Document and image results

Only a tabular conversion carries `rows`. A document conversion has a `document` object instead. So does a table or an image converted to PDF, and a presentation converted to PDF or PowerPoint.

| Field | Type | Meaning |
| --- | --- | --- |
| `document.pages` | integer or `null` | The page count, when the route counts pages. |
| `document.fallbackPages` | integer | The pages converted as an image. |
| `document.fidelity` | string | The fidelity tag, listed below. |
| `document.diagnostics` | array | What the conversion dropped or flattened, in the form described under [Diagnostics](#diagnostics). |

| `document.fidelity` | Result |
| --- | --- |
| `markdown-semantic-editable` | Semantic, editable content |
| `reflowed-editable` | Reflowed, editable content |
| `plain-text-flattened` | Flattened plain text |
| `html-semantic-readable` | Semantic, readable HTML |
| `epub-semantic-readable` | Semantic, readable EPUB |
| `table-pages` | A table written as PDF pages |
| `slide-pages` | A presentation written one slide per page |
| `positioned-slides` | A PDF written as slides, one per page, with positioned text and no editable master or layout |
| `image-pages` | A PDF from images in which every page holds a picture |
| `vector-pages` | A PDF from images in which every page is an SVG drawn as PDF paths |
| `vector-and-image-pages` | A `--combine` PDF that holds both |

An image conversion has neither `rows` nor `document`, except that an image converted to PDF carries `document` with the page count in `pages`. With `--max-size` an image conversion carries an `image` object that holds the encoded `width`, `height`, `quality` and `maxBytes`.

### Skipped entries

An entry is `skipped` in two cases:

- `--skip-existing` left the existing `output` file alone.
- `--sheet all` found a blank sheet in a workbook. The entry has no `output` and carries a `reason` that holds the empty-sheet message.

When all sheets print into one PDF, the result is `converted` and its `emptySheetsSkipped` note names the blank sheets.

An explicit `--sheet <name>` on a blank sheet still fails, with `errorKind` `empty-input` and `errorFields.detailTag` `sheet-is-empty`. A sheet whose only cells are error cells fails the same way, with `sheet 'S' holds only error values` where a blank sheet says `sheet 'S' is empty`.

### Failed entries

`errorKind` and `errorFields` are present exactly when the failure has a structured kind, whether or not a destination was planned. A failure without one has neither.

Apart from the exceptions below, any failure after the destination is planned has `output`, `errorKind` and `errorFields`. This includes a `--verify` mismatch and a failed re-read of a tabular output (`verify-read-failed`, with the output path in `errorFields.output`). An output that already exists without `--overwrite` or `--skip-existing` is `output-exists`, with the existing file in `errorFields.path`.

These failures carry `output` and `error` without an `errorKind`:

- The other slides of a deck that one existing slide image stopped, and the slides removed after a failed run.
- An output that would resolve outside `--output-dir`.
- An internal error while a file is converted.

A failure found before the destination is planned has no `output`. These are the usual cases:

| Failure | `errorKind` | `errorFields` |
| --- | --- | --- |
| A conversion between families that has no target to plan, such as `--to bmp` on a CSV | `unsupported-conversion` | `from`, `fromFamily`, `reason`, `to` and `toFamily` |
| A compression wrapper on an input Iqleb does not decompress, such as `source.parquet.gz` | `unsupported-compressed-input` | The input path in `path` |
| An input or an output only an [add-on](../add-ons/README.md) can convert, such as `photo.heic` or `--to aac` | `missing-addon` | `path` and `format`, the format's name |
| An unrecognized input extension | Absent | Absent |
| `--verify` with PDF output, with a table written as Markdown, or with a document input that has no verification level | Absent | Absent |
| An `--output-compression` the destination cannot produce | Absent | Absent |
| A `--sheet`, `--table` or `--page` selector given to an input with nothing to select | Absent | Absent |

Only these document inputs have a verification level: Markdown and PDF input converted to DOCX, and the document inputs listed under [Markdown structural verification](../cli.md#markdown-structural-verification-document-routes-to-markdown) converted to Markdown.

A multi-input run and a `--sheet`, `--table` or `--page all` fan-out build the entries that have an `errorKind` the same way as a single input:

- An unsupported conversion has the same `errorKind` and `errorFields` there, and its message starts with the input's name (`i.png: Converting PNG to PARQUET isn't supported — …`).
- A fan-out that cannot list its input's sheets, tables or frames (a missing, damaged or cut-short file) keeps the `errorKind` and `errorFields` of the same input without `all`.

### Common kinds

These are the kinds of `errorKind` that are not specific to one option or one family of formats. The list is not complete, and later versions can add kinds.

| `errorKind` | Cause |
| --- | --- |
| `io` | The input could not be read from disk, for example because it is missing or not readable |
| `empty-input` | The input holds no data to convert |
| `invalid-data` | The content is not valid for the input format |
| `read-failed`, `write-failed` | Reading the input or writing the output failed; `errorFields.detailTag` names the cause |
| `decompression-bomb` | The input expands past the decompression limit |
| `needs-memory` | The conversion needs more memory than it may use |
| `unsupported-conversion` | Iqleb has no converter between the two formats |
| `sheet-not-found`, `sheet-index-out-of-range`, `table-not-found`, `table-index-out-of-range`, `frame-index-out-of-range`, `invalid-page-selector` | The selector names nothing in the input |
| `excel-row-limit`, `excel-column-limit`, `excel-cell-length`, `excel-date-out-of-range` | The table does not fit in an Excel sheet |
| `json-field-limit`, `json-schema-limit`, `json-record-limit` | The table is over a limit of JSON output |
| `output-exists` | The output already exists and neither `--overwrite` nor `--skip-existing` is given |
| `output-is-input` | The output path is the input file |
| `verify-mismatch`, `verify-read-failed`, `verify-image-mismatch` | `--verify` failed. After the first two the output stays in place; after `verify-image-mismatch` nothing was written |
| `fidelity-loss` | `--fail-on-loss` refused the conversion |
| `document-refused` | A document, or an encrypted file of another family, was refused; `errorFields.code` and `errorFields.stage` say why and where |
| `cancelled` | The run was interrupted; see [Exit code 130](execution-and-planning.md#exit-code-130) |

### Refusals by kind

Some kinds carry a stable refusal identifier in `errorFields.refusal` and its English wording in `errorFields.message`:

| `errorKind` | `errorFields.refusal` | Other `errorFields` |
| --- | --- | --- |
| `audio-refused` | `audio-sample-rate`, `audio-duration-limit`, `audio-sample-limit`, `audio-channel-limit`, `audio-tag-limit`, `audio-art-limit`, `audio-output-limit`, `audio-needs-memory`, `audio-quality-unsupported`, `audio-bitrate-range`, `audio-target-sample-rate` or `audio-target-channels` | The values the message was built from, listed in [audio formats](../formats/audio.md#limits-and-refusals) |
| `video-refused` | An identifier from [video formats](../formats/video.md#limits-and-refusals), such as `video-duration-limit` or `video-protected` | None |
| `font-refused` | An identifier from [font formats](../formats/fonts.md#limits-and-refusals): `font-collection`, `font-collection-members`, `font-collection-bytes`, `font-eot-compressed`, `font-outline-mismatch`, `font-table-count`, `font-table-bytes`, `font-total-bytes` or `font-block-bytes` | None |
| `model-refused` | An identifier from [3D Model Formats](../formats/models.md#limits-and-refusals): `model-input-bytes`, `model-vertex-count`, `model-face-count`, `model-output-bytes`, `model-line-length`, `model-stl-size`, `model-ply-count`, `model-ply-header`, `model-material-count`, `model-texture-count`, `model-sibling-bytes`, `model-non-finite`, `model-stl-multiple-solids` or `model-no-faces` | None |
| `archive-refused` | An identifier from [Archive Formats](../formats/archives/entries-limits-and-testing.md#limits-and-refusals), such as `archive-encrypted`, `archive-name-parent`, `archive-multi-volume` or `archive-same-format` | The values the wording was built from (`path` or `output`, `entry`, the limit and what exceeded it), listed on the same page |

Damaged files are not refusals of these kinds. These are `read-failed`:

- A damaged or cut-short font.
- A cut-short or inconsistent model.
- A damaged, cut-short or unsupported archive: a sparse TAR entry, a ZIP compression method other than stored or deflate, or a failed CRC-32.

A `--fail-on-loss` refusal is `fidelity-loss`, with `output` and `kinds` in `errorFields`. For a font, `kinds` holds `fontBlocksDropped`. For an archive, it holds the archive note kinds, such as `archiveOwnersDropped`.

An add-on failure has one of the kinds listed in [What can go wrong](../add-ons/convert.md#what-can-go-wrong). Its `errorFields` holds:

| Field | Meaning |
| --- | --- |
| `path`, `reason` | The file and the reason. |
| `addon` | The add-on's name with its id in parentheses, such as `Example (example-photo)`. Only its id when it was refused before it was used, and several ids for the code `several`. |
| `code` | `addon-refused` only. |

### Detail tags

When one `errorKind` covers several causes, `errorFields.detailTag` names the cause, such as `sheet-is-empty` under `empty-input` or `not-utf8` under `invalid-data`.

`foreign` marks text from the operating system or a dependency, shown as the source wrote it. The sites that keep it are listed in [`docs/engineering/foreign-detail-sites.md`](../../engineering/foreign-detail-sites.md). A sentence Iqleb writes has its own tag. The tags below, listed by area, are not the full set; others name one narrow cause, such as `json-array-not-closed`.

Tags that apply to any input:

| Tag | Causes |
| --- | --- |
| `input-variant-unsupported` | An Arrow IPC stream, an Avro codec, or an Avro file whose rows are not records. |
| `not-read-as-table` | A file reached as a table although its format converts through its own path, such as audio, captions, archives, video, fonts, presentations or documents, or a fixed-width file without `--fixed-widths`. |
| `read-interrupted` | A parallel text read that ended early because the file changed while it was being read or a worker stopped; a SQLite read worker that stopped before it finished; the consumer of a streamed workbook read stopped. |
| `read-refused` | A read refusal Iqleb words itself where no narrower tag applies; see [Causes of `read-refused`](#causes-of-read-refused). |
| `resources-held` | A conversion started from inside a progress callback while process resources are held. |
| `memory-limit-refused` | A stage that needs more memory than the address-space limit `ulimit -v` leaves, with the limit that would allow it. |

Tags for tabular inputs:

| Tag | Causes |
| --- | --- |
| `csv-option-refused` | A declared column type that names no column of the file or names one twice. |
| `csv-parse-refused` | A delimited file Iqleb cannot parse, in its own words: a late value the column's type cannot hold, which names its line, or a ragged line in a file where no delimiter recurs, which advises `--delimiter`. |
| `json-refused` | A JSON, JSONL, GeoJSON or binary JSON file Iqleb refuses in its own words: a GeoJSON nested more than 128 levels deep, a wrapped array that holds a non-object, a JSON array in a `.jsonl` file (with the advice to name it `.json`), a wrapper object or a record that repeats a key, a GeoJSON that declares another coordinate system or is otherwise refused in Iqleb's words, or a MessagePack, CBOR or BSON record that cannot be read (with its record and byte). |
| `xml-records-refused` | An XML file Iqleb refuses in its own words: a DOCTYPE, a custom entity or a declared encoding other than UTF-8; a document with no root or with no record element; a root whose children are not all one element; a record name or index that matches nothing; records with too many columns or nothing to read; or a limit on depth, elements, names, attributes or values. |
| `html-tables-refused` | An HTML file Iqleb refuses in its own words when it is read as tables: no `<table>` element; a table with no cells; a table name or index that matches nothing; an input over the size limit; a declared encoding Iqleb does not read; a parsing limit such as table columns, expanded cells or nesting depth; or a file whose tables would take more memory than the conversion may use. |
| `workbook-damaged` | A damaged workbook, including an `.xlsx` whose shared strings, sheet XML, styles or worksheet part are cut short, point nowhere or are missing. |
| `workbook-over-limit` | A workbook over a size limit Iqleb enforces: a styles or text-table part, a shared-string index or entry, a sheet cell's XML, an XML element nested past the depth limit, an `.xlsb` cell beyond the last column, or a workbook metadata part over the metadata limit. |
| `ods-refused` | An ODS limit or value Iqleb refuses in its own words: a `content.xml` over the dimension pre-flight limit or one Iqleb cannot prepare for the reader, a date outside 0001-01-01 through 9999-12-31, a character an XML document cannot hold, an ODS `content.xml` structure Iqleb does not read such as nested tables, a boolean value that is no accepted spelling, or a `content.xml` that is empty or not XML. |
| `ods-output-too-large` | An ODS output whose `content.xml` would be over the size limit, one with more than 16,384 columns, or one with a cell over the character limit. |
| `sqlite-refused` | A SQLite table that needs a module this build does not include, a view named as a table, or a database with no readable tables. |
| `avro-refused` | An Avro file Iqleb refuses in its own words over a size or item limit: a record that expands past the batch safety limit, decoded values or strict validation over the expansion limit, an array or map that declares more items than Iqleb reads at once, or rows that produce no batch. Also a schema Iqleb refuses in its own words: a decimal, big-decimal, fixed value, enum or record over its size limit, or a recursive or over-reused schema. |
| `batch-over-budget` | A Parquet, Arrow IPC or ORC record batch, or the list view columns of one, that would need more memory than the memory budget allows, with the advice to re-save the file differently. |
| `orc-top-level-not-struct` | An ORC file whose top level is not a struct. |
| `people-refused` | A vCard or iCalendar file Iqleb refuses: an unclosed or mismatched block, a line that is not a property, a property or component over its size limit, a character set it does not read, or a table that is not in the file. |

Tags for documents, images and media:

| Tag | Causes |
| --- | --- |
| `document-refused` | A `document-refused` error whose sentence Iqleb wrote: every refusal code except `encrypted` and `io`. Also an EPUB or ODT package that could not be assembled, whose code is `io`. |
| `document-encrypted` | A `document-refused` file that is encrypted (refusal code `encrypted`): a password-protected workbook, PDF or DOCX, an ORC file with encrypted columns, or a Parquet file with an encrypted footer. |
| `image-damaged` | A PNG, JPEG, GIF, BMP, WebP or TIFF that cannot be decoded. |
| `image-refused` | An image option or size Iqleb refuses; see [Causes of `image-refused`](#causes-of-image-refused). |
| `media-refused` | A comic, video or audio refusal Iqleb words itself: `--page` on a comic archive, a comic archive that is not ZIP or 7z, a comic archive with no page images, a page image over the memory budget, a packet for an undeclared stream, an overflowed packet queue, a decoder chunk that does not match its stream, or a damaged or unsupported audio or video stream on read or on write. |

Tags for outputs:

| Tag | Causes |
| --- | --- |
| `output-refused` | An output option or limit Iqleb refuses in its own words; see [Causes of `output-refused`](#causes-of-output-refused). |
| `output-replace-refused` | An output that could not replace an existing file. `innerMessage` holds the operating system's text alone. |

A `document-refused` error with the refusal code `io` carries the operating system's text and keeps `foreign`, except in the two cases above: the EPUB or ODT package that could not be assembled, and the output that could not replace an existing file.

#### Causes of `read-refused`

- Bytes after the end of compressed data.
- A caption text over its size limit, or a caption file Iqleb refuses in its own words. An XML caption parser's text stays `foreign`.
- A Parquet file whose columns are all empty groups or that holds a zero-width fixed-size list.
- An ORC file Iqleb refuses in its own words: a damaged or over-limit footer, an unsupported compression kind, or a file shorter than its header.
- A damaged dBase memo.
- A SAS transport member that vanished.
- A dBase, Stata, SAS transport, Shapefile, GeoPackage, KML or KMZ file Iqleb refuses in its own words: a header or record that is wrong, a release or version it does not read, a missing sidecar file, no `.kml` entry or no feature table. Text from the zip, XML and JSON parsers stays `foreign`.
- A KML or GPX file whose XML Iqleb refuses.
- A text that is not valid UTF-8.
- A text file that holds another format or whose compression suffix does not match its bytes.
- A workbook sheet list or relationship that points outside the package or repeats a name.
- A damaged or unsupported archive.
- A damaged font.
- A panic in a reader while it decoded a batch.

#### Causes of `image-refused`

- A maximum output size for a non-JPEG target.
- A raster size for a non-SVG input.
- A slide resolution for a non-presentation.
- An icon or PDF built from no images.
- `--verify` for an icon or PDF, or a verification mismatch.
- A size an icon cannot hold, a repeated icon size, or too many icon images.
- An image over the target's size limit.
- An SVG, Photoshop or camera RAW file Iqleb refuses in its own words.
- An SVG whose layers or an image whose decode would need too much memory.
- A Photoshop image whose data could not be read.
- An SVG renderer that could not start.

#### Causes of `output-refused`

- `--verify` for a PDF or PPTX output.
- `--verify=values` for an output other than Parquet or Arrow IPC.
- A page size or margin for a deck.
- An entry name or kind an archive output cannot hold.
- A MessagePack array past 2^32 - 1 records.
- A BSON, CBOR or MessagePack name or value that cannot be encoded.
- A Parquet row group or encoder over its memory limit.
- The run interrupted, or no unique temporary file to reserve beside the output.
- An unusable temporary directory.
- A presentation PDF whose object table is incomplete.

### File names that are not valid UTF-8

A name that is valid UTF-8 appears in `input` and `output` exactly as it is on disk.

On Unix, a name that is not valid UTF-8 appears with each invalid byte written as `\xHH` (two lower-case hex digits) and each literal backslash doubled: `bad<0xFF>name.csv` is reported as `bad\xffname.csv`. Two names that differ in an invalid byte therefore never share a string. The text summary prints the same strings.

- The escape is unambiguous among non-UTF-8 names only. A valid name that itself contains the characters `\xff` is reported unchanged and can look like an escaped one.
- The `error` text of a failed result still shows an invalid byte as U+FFFD.
- Windows keeps the lossy form.

### Failures before a conversion starts

A conversion that fails before it starts is reported the same way: a summary with `failed: 1` and the message in `results[0].error`. Examples are an unreadable input, `--verify` with a document input that has no verification level, and a destination the requested `--output-compression` cannot produce.

Iqleb still exits non-zero. Under `--json`, standard error never repeats the detail. It carries the same short summary line a multi-input batch failure uses, such as `1 of 1 conversions failed.`, so for a conversion that starts, standard output is the one place to read what went wrong. Without `--json`, a single conversion prints the specific error message on standard error, not a count summary.

An option refused for the inputs prints one `failed` entry per input under `--json`, whether or not `--to` is typed, with exit `1`. These options are `--codec`, `--row-group-size`, `--output-no-header`, `--line-ending`, `--output-delimiter`, `--page-size`, `--margin`, `--orientation`, `--no-repeat-header`, `--split-sheets`, `--svg-pdf`, `--split-rows`, `--split-by`, and `--from` with a file. `--dry-run` keeps its own output.

A batch refused before any conversion starts prints nothing on standard output, even under `--json`; the reason goes to standard error. Examples are an output-name collision, a glob that matches no files, and `-o` with several inputs. A `--jobs` value below 1 is not a refused batch but a usage error (exit `2`).

---

## Inspect and formats JSON fields

Every field below is part of the stable contract: Iqleb does not remove, rename or retype one.

A field that does not apply is present as `null`, `[]` or `false` rather than left out. The exceptions are:

- `split`, `columnTypes` and `model` of `inspect`.
- Optional details inside its other objects, such as `audio.tags` or `statsScope.gaps`. Their rows say when they are absent.
- The fields marked "left out" under `inspect --list-sheets`, and `addonRoutes[].providers` of `formats`.

A failed `inspect` or `formats` run, whether the input is missing, unreadable, refused or has an unrecognized extension, exits `1`, prints nothing on standard output even under `--json`, and writes the one-line message to standard error.

### `inspect --json`

`inspect` takes one input, and `--json` prints one object for it, with the same top-level keys for every input family. Three keys are there only in some cases: `split` with `--split-rows` or `--split-by`, `columnTypes` when a column type was declared, and `model` for `stl`, `obj` and `ply`. The object has no `schemaVersion`. A file that an add-on inspects has other keys; see [The report](../add-ons/convert.md#the-report).

#### Fields by family

| Input | Fields filled |
| --- | --- |
| Tabular: delimited text, JSON, JSON Lines, Arrow, Parquet, Avro, ORC, SQLite, workbooks and the other tabular formats | `columns`, `rowCount`, `sample` and `statsScope` |
| `docx`, `markdown`, `asciidoc`, `rst`, `rtf`, `plaintext` and every other document format except PDF | `document` only |
| `pdf` | `pdf` only |
| An image | `image` only |
| A WAV, AIFF, FLAC, M4A, Ogg Vorbis, MP3, CAF or AU file | `audio` only |
| An MP4, MOV, MKV, WebM, 3GP, 3G2, M4V, MPEG-TS or MPEG-PS file | `video` only |
| An SRT, WebVTT, ASS, SSA, LRC, TTML, SBV or MicroDVD file | `subtitle` only |
| A PowerPoint or OpenDocument presentation | `presentation` only |
| An archive | `archive` only |
| A font | `font` only |
| An STL, OBJ or PLY model | `model` only |

- Every input that is not tabular has no columns, rows, sample or sheet names, and an empty `statsScope` with `rows` `0`. The family objects that do not apply are `null`, for example `audio` for every input that is not audio; only `model` is left out instead.
- Among tabular inputs, only a workbook or a format with tables (see `sheetNames`) has `sheetNames` and `inspectedSheet`. `suggestedDelimiter`, `encoding` and `delimiter` are only ever set for delimited text.
- A Parquet file answered from its footer reports `statsScope.source` `metadata` and `distinct` `null`. A Parquet file answered by scanning and every other tabular format report `scan`.
- A workbook with no worksheet, only chart, dialog or macro sheets, is refused rather than described; use `--list-sheets`.
- `plaintext` is a `.txt` with no recurring delimiter that is not a single-column list, also as `.txt.gz`, with `family` `document`. `inspect` prints `plaintext` as its `format`, and `formats --json` and `--to` spell it `plain-text`. A macOS text clipping is `textclipping` here and `text-clipping` in `formats --json`.

#### Common fields

| Field | Type | Meaning |
| --- | --- | --- |
| `format` | string | The input format, such as `csv`, `xlsx`, `parquet`, `markdown`, `docx`, `pdf`, `png`. |
| `family` | string | `tabular`, `document`, `image`, `audio`, `video`, `subtitle`, `presentation`, `archive`, `font` or `model`. |
| `columns` | array | One entry per column, in file order; `[]` for every input that is not tabular. |
| `columns[].name` | string | The column name. |
| `columns[].type` | string | Display type, such as `integer`, `float`, `string`. |
| `columns[].arrowType` | string | The Arrow type a conversion writes, as described under [`inspect`](../cli.md#inspect). |
| `columns[].stats` | object | Statistics of the scanned rows (see `statsScope`), or of the Parquet footer. |
| `columns[].stats.nullCount` | integer or `null` | Number of null cells. `null` for a list, struct or map column of a Parquet file answered from the footer (`statsScope.source` `metadata`), which counts only leaf nulls; the text table shows `—`. The same column read by scanning, in Arrow, Avro, ORC or a Parquet file answered by scanning, has the integer. |
| `columns[].stats.min`, `columns[].stats.max` | string or `null` | Smallest and largest value as text, capped at 256 characters plus a trailing `…`; `null` when the column has no non-null cell, and always for a list, struct, map or binary column. |
| `columns[].stats.distinct` | integer or `null` | Number of distinct values; `null` for a Parquet file answered from the footer, which does not hold it, and for a list, struct, map or binary column. |
| `columns[].stats.distinctExact` | boolean | `true` when `distinct` is exact; `false` when it is a lower bound because the count stopped growing at an internal cap, or when `distinct` is `null`. |
| `rowCount` | integer or `null` | Total rows. `null` when `inspect` stopped reading before the end of the file, and always for an input that is not tabular. An `.xlsx`, `.xlsm`, `.xltx`, `.xltm`, `.xlam`, `.xls`, `.xlsb` or `.ods` sheet always has its exact count, because its column types need a pass over the whole sheet; see [Tabular Formats](../formats/tabular.md). |
| `sample` | array of arrays | Up to 10 leading rows, each an array of cell texts capped at 256 characters plus a trailing `…`; a null cell is `null`. `[]` for every input that is not tabular. |
| `sheetNames` | array of strings | Names of the sheets that hold cells (workbooks) or of the tables (SQLite, iCalendar, SAS transport, XML, GPX and GeoPackage), in file order, hidden ones included; chart, dialog and macro sheets are not listed. `[]` for every other input. |
| `inspectedSheet` | string or `null` | The sheet, table or, for a multi-frame image selected with `--sheet`, the frame index that `columns`, `rowCount` and `sample` describe: the one you passed, else the first visible worksheet or the first table. `null` for any other input. |
| `looksNonTabular` | boolean | `true` for a `.txt` that is read as one column because no delimiter recurs in it (the single-column list rule in [plain text document ingestion](../formats/documents/word-markdown-and-markup.md#plain-text-document-ingestion-txt)), and `false` otherwise. `inspect` prints the not-tabular warning for it, as `convert` does. A prose `.txt` is reported as `plaintext` and keeps `false`. |
| `suggestedDelimiter` | string or `null` | For a `.csv`, `.tsv` or `.psv` file whose first lines recur with a different delimiter than its extension implies, that character (such as `;`), which the file is then read with and which also prints the standard error note; `null` otherwise, including when `--delimiter` is given or the file starts with a `sep=` line. |
| `encoding` | string or `null` | The text encoding a conversion of the file with the same options decodes it with, spelled as `--input-encoding` takes it (`utf-8`, `utf-16le`, `windows-1252`, `windows-1256`, ...). Set for `.csv`, `.tsv`, `.psv` and delimited `.txt` files; `null` for every other input. It comes just before `delimiter`. |
| `delimiter` | string or `null` | The field delimiter a conversion of the file with the same options reads it with, written as `--delimiter` takes it (`\t` for tab). `null` for every input that is not delimited text and for `--fixed-widths`. It is the last key of the object unless `split` follows it. |
| `notes` | array of strings | Advisories that also print as `note:` on standard error, such as a changed column type or a multi-frame image; `[]` when there are none. The two notes about how a delimited or caption file is read, on its delimiter and on its code page, print on standard error only; see `suggestedDelimiter`, `encoding` and `subtitle.encoding`. |
| `columnTypes` | object | Only when a column type was declared: the same `requested` and `fallbacks` as in a `convert` result. |
| `statsScope` | object | What the statistics cover. |
| `statsScope.source` | string | `scan` when `inspect` read rows, or `metadata` when the stats come from the Parquet footer for the whole file. |
| `statsScope.rows` | integer | Rows the statistics cover; `0` for an input that is not tabular. |
| `statsScope.complete` | boolean | `true` when the statistics cover every row, `false` when the statistics cover only the start of a large file; for an `.xlsx`, `.xlsm`, `.xltx`, `.xltm`, `.xlam`, `.xls`, `.xlsb` or `.ods` sheet the file was still read whole for its types and row count. |
| `statsScope.gaps` | object, may be absent | Parquet footer statistics only: `scanned` names the columns whose minimum and maximum were read from the data, and `leftOut` lists the columns without them, each with `column` and `reason` (`scan-limit`, `scan-failed` or `footer-inexact`). Absent when nothing was scanned or left out. See [Scanning one column of a large file](../formats/tabular/parquet-arrow.md#scanning-one-column-of-a-large-file). |

`encoding` is the first of these that applies:

1. `--input-encoding`, when given.
2. The code page detected for a file that is not UTF-8.
3. `utf-16le` or `utf-16be` for a UTF-16 byte-order mark.
4. `utf-8`.

`delimiter` is the first of these that applies:

1. `--delimiter`, when given.
2. A `sep=` line.
3. The detected or the extension's delimiter for `.csv`, `.tsv` and `.psv`; the sniffed one for a delimited `.txt`.

#### Split fields

| Field | Type | Meaning |
| --- | --- | --- |
| `split` | object | Only with `--split-rows` or `--split-by`: the sheets a conversion to `.xlsx` with the same option writes. |
| `split.rows` | integer or `null` | Data rows on all sheets together; `null` when `tooManySheets` is `true`. |
| `split.values` | integer or `null` | Number of distinct values of the column; `null` for `--split-rows` and when `tooManySheets` is `true`. |
| `split.sheetLimit` | integer | The most sheets one workbook gets, 200. |
| `split.tooManySheets` | boolean | `true` when the split needs more sheets than `sheetLimit`. Reading stopped there, `sheets` is `[]`, and a conversion would be refused. |
| `split.sheets[].name`, `split.sheets[].rows` | string, integer | The name of the sheet and its number of data rows, in sheet order. |
| `split.sheets[].followOn` | boolean | `true` when the sheet continues the one before it, because that one is full. |

#### Image fields

| Field | Type | Meaning |
| --- | --- | --- |
| `image` | object or `null` | Set for an image only. |
| `image.width`, `image.height` | integer | Pixel size. |
| `image.colorType` | string | The decoded color type, such as `RGB8` or `RGBA8`. |
| `image.frames` | integer | Frame count; more than 1 for an animated or multi-page image. |
| `image.transparent` | boolean or `null` | `true` when the decoded picture (the first frame, or the one asked for) has a pixel that is not fully opaque, `false` when every pixel is opaque. `null` when it is not known: an SVG drawing, a picture whose pixels need more memory than the limit so that only its header was read, and a picture with several frames whose decoded frame is opaque. |

#### Audio fields

| Field | Type | Meaning |
| --- | --- | --- |
| `audio` | object or `null` | Set for `wav`, `aiff`, `flac`, `m4a`, `oggvorbis`, `mp3`, `caf` and `au` only; read from the headers, with no sample decoded. |
| `audio.container`, `audio.codec` | string | The container (`WAV`, `AIFF`, `FLAC`, `M4A`, `Ogg`, `MP3`, `CAF`, `AU`) and the codec (`PCM`, `FLAC`, `ALAC`, `Vorbis`, `MP3`, `G.711 µ-law` or `G.711 A-law`). |
| `audio.lossy` | boolean | `false` for WAV, AIFF, FLAC and ALAC; `true` for Vorbis, MP3 and G.711. |
| `audio.durationSeconds` | number or `null` | Length in seconds; `null` when the container does not declare it (an MP3 without a Xing, Info or VBRI frame, or an MP3 made by joining songs). |
| `audio.sampleRate`, `audio.channels` | integer | Rate in Hz and channel count. |
| `audio.bitDepth` | integer or `null` | Bits per sample as the file declares them (the valid bits when narrower than the container); `null` for MP3, which has none. |
| `audio.bitrateBps` | integer or `null` | Bits per second; the source depends on the format, as listed below. |
| `audio.tagCount` | integer | How many of the ten tag fields the file holds; cover art counts as one. |
| `audio.tags` | array | One `{ "field", "value" }` per text or number tag the file holds, in the order `title`, `artist`, `album`, `album artist`, `track`, `disc`, `year`, `genre`, `comment`: `field` is the tag's name as spelled here, a track or disc is written `3` or `3/12`, and each value is cut at 200 characters. Absent for a file with no such tag. |
| `audio.coverBytes`, `audio.coverMime` | integer, string | The size of the cover picture in bytes and its media type as the file states it, cut at 200 characters. The picture itself is never printed. Absent for a file with no cover. |

`audio.bitrateBps` holds:

- The PCM rate for WAV and AIFF.
- The file size over the length for FLAC.
- The nominal bitrate the Vorbis header declares for Ogg Vorbis, or else the file size over the length.
- The Xing byte count over the length for MP3, or else the first frame's bitrate.

For example, an audio file fills `audio` like this and leaves `columns` empty:

```json
"audio": { "container": "FLAC", "codec": "FLAC", "lossy": false, "durationSeconds": 183.4, "sampleRate": 44100, "channels": 2, "bitDepth": 16, "bitrateBps": 812345, "tagCount": 4 }
```

#### Video fields

`video` is an object or `null`, set for `mp4`, `mov`, `mkv`, `webm`, `threegp`, `threeg2`, `m4v`, `mpegts` and `mpegps`. It is read from the container headers, with no packet read. A transport or program stream is read for its first pictures and frames, within a probe window of 64 MiB, because its streams have no header.

The fields are described in [video formats](../formats/video.md#inspection):

| Field | Contents |
| --- | --- |
| `video.container`, `video.brand` | The container and its brand; `brand` is absent when the file declares none. |
| `video.durationSeconds`, `video.bitrateBps` | Length in seconds and bits per second, or `null`. |
| `video.streams` | One entry per stream, with `index`, `kind`, `codec`, `selected`, `bitrateBps`, picture size (`width` and `height`), `frameRate`, `rotationDegrees`, `colorRange`, `hdr`, `sampleRate`, `channels` and `editListSegments`. Also `leftOutBy` when some of the `remuxTargets` leave the stream out, and `language` when the container names one. |
| `video.chapterCount`, `video.metadataCount` | Counts of chapters and metadata fields. |
| `video.remuxTargets` | The containers the file can be remuxed to. |

#### Archive fields

`archive` is an object or `null`, set for archives only. It is read from the entry headers, with no body read, except for the single-file formats, whose size is learned by decoding the stream once.

| Input | `format` of the `inspect` object |
| --- | --- |
| `.zip`, `.tar`, `.7z`, `.cab`, `.iso`, `.cbz`, `.cb7` | `zip`, `tar`, `sevenz`, `cab`, `iso`, `cbz`, `cb7` |
| `.tgz` or `.tar.gz` | `targz` |
| `.tar.zst`, `.tar.xz`, `.tar.bz2` | `tarzst`, `tarxz`, `tarbz2` |
| A `.gz`, `.zst`, `.xz`, `.bz2` or `.lz4` read as an archive of one file | `gzip`, `zstd`, `xz`, `bzip2`, `lz4` |

| Field | Type | Meaning |
| --- | --- | --- |
| `archive.format` | string | The container read: `ZIP`, `TAR`, `TAR.GZ`, `TAR.ZST`, `TAR.XZ`, `TAR.BZ2`, `7z`, `CAB` or `ISO 9660`, from the file's content, or `GZIP`, `ZSTD`, `XZ`, `BZIP2` or `LZ4`, from the name (see [GZIP](../formats/archives/formats-and-routes.md#gzip-an-archive-of-one-file) and [Zstandard, XZ, BZIP2 and LZ4](../formats/archives/formats-and-routes.md#zstandard-xz-bzip2-and-lz4-tar-filters-and-archives-of-one-file)). |
| `archive.entries`, `archive.files`, `archive.directories`, `archive.symlinks`, `archive.hardlinks`, `archive.special` | integer | The entry count and the count of each kind. |
| `archive.declaredBytes` | integer | The unpacked size of the files and hard links, as their headers declare it. |
| `archive.compressedBytes` | integer or `null` | The packed size of the entries; `null` for TAR and TAR.GZ, whose entries are not compressed one by one, and for an archive whose entry list is encrypted; the size of the `.gz` file for `gzip`. |
| `archive.methods` | array of strings | The compression methods used, sorted; the names are listed below. |
| `archive.encrypted` | boolean | Any entry is encrypted. |
| `archive.topLevel`, `archive.topLevelTruncated` | array of strings, boolean | The distinct first path components, at most 64. |
| `archive.topLevelEntries` | array | One `{ "name", "directory", "files", "bytes" }` per name in `archive.topLevel`, in the same order and under the same bound of 64: `directory` says the name is a folder, `files` counts the file entries at or below it and `bytes` adds their declared sizes as `archive.declaredBytes` does. Absent when `archive.topLevel` is empty. When `archive.topLevelTruncated` is `true` the rows cover only the listed names, so their sums are below `archive.files` and `archive.declaredBytes`. |
| `archive.singleRoot` | boolean | Every entry sits under one top-level folder. |

| Archive | `archive.methods` |
| --- | --- |
| ZIP | `stored` and `deflate`; other methods are named but not read |
| TAR | `stored` |
| TAR.GZ | `gzip` |
| GZIP | `deflate` |
| The other filters and single-file formats | The codec name: `zstd`, `xz`, `bzip2` or `lz4` |
| 7z | The main coder of each folder (`copy`, `lzma`, `lzma2`, `bzip2` or `deflate`), and `aes` for an encrypted entry |
| CAB | `stored` and `mszip` |
| ISO | `stored` |

#### Font fields

| Field | Type | Meaning |
| --- | --- | --- |
| `font` | object or `null` | Set for `ttf`, `otf`, `woff`, `woff2` and `eot`, and for a `.ttc` or `.otc` file that holds a plain font rather than a collection; read from the font's tables, with no glyph decoded. A font collection is refused, even one with a single member. |
| `font.format` | string | `ttf` or `otf` for an sfnt or Embedded OpenType font (decided by its outlines), `woff` or `woff2`. |
| `font.outlines` | string | `TrueType` or `CFF`. |
| `font.variable` | boolean | The font has an `fvar` table. |
| `font.tables` | array | One `{ tag, bytes }` per table, sorted by tag. |
| `font.glyphCount` | integer or `null` | From the `maxp` table. |
| `font.family`, `font.style`, `font.license` | string or `null` | From the `name` table. |
| `font.metadataBytes`, `font.privateBytes` | integer or `null` | The decompressed WOFF extended metadata and the private data, when the file has them. |

#### Model fields

| Field | Type | Meaning |
| --- | --- | --- |
| `model` | object, may be absent | Set for `stl`, `obj` and `ply` only; the whole model is read, as a conversion reads it. |
| `model.triangles`, `model.vertices` | integer | The triangles after polygons are split, and the vertices the model stores. `triangles` is the count an STL written from the file declares. |
| `model.objects`, `model.groups`, `model.materials` | integer | The distinct `o` names, the distinct `g` names and the distinct materials the faces use; 0 for STL and PLY. |
| `model.hasNormals`, `model.hasTextureCoordinates`, `model.hasVertexColours` | boolean | Whether the model carries one normal, one texture coordinate or one color per vertex. |
| `model.materialLibrary` | string, may be absent | The name on the OBJ's first `mtllib` line. The library is not opened by `inspect`. |
| `model.polygonsTriangulated` | integer | How many faces with more than three corners were split into triangles. |

#### Presentation fields

`presentation` is an object or `null`, set for `pptx` (also `.ppsx`, `.potx`, `.pptm`, `.ppsm` and `.potm`) and `odp` (also `.fodp`) only: a beta, read-only summary of the deck. Its fields are listed in [Presentation Formats](../formats/presentations.md#inspection).

#### Subtitle fields

| Field | Type | Meaning |
| --- | --- | --- |
| `subtitle` | object or `null` | Set for `srt`, `vtt`, `ass`, `ssa`, `lrc`, `ttml`, `sbv` and `microdvd` only. |
| `subtitle.cues` | integer | Cue count. |
| `subtitle.firstMs`, `subtitle.lastMs` | integer or `null` | The earliest and latest cue time in milliseconds; `null` for a file with no cues. |
| `subtitle.encoding` | string | The encoding the text was read in, such as `utf-8`, `utf-16le` or `windows-1256`. |
| `subtitle.byteOrderMark` | boolean | Whether the file starts with a byte order mark. |
| `subtitle.markup` | array | One `{ "key", "label", "count" }` per construct found, carried or not; the keys are listed in [Captions](../formats/captions.md#markup) plus `italic`, `bold` and `underline`. |
| `subtitle.timing` | array | One `{ "key", "label", "count" }` per timing kind found: `zero-duration`, `negative-duration`, `out-of-order`, `overlapping`. |
| `subtitle.firstCues` | array | The first 10 cues at most, each `{ "startMs", "endMs", "text", "italic" }`: `text` is the cue text without markup, cut at 500 characters, and `italic` says whether the cue opens an italic span. Absent for a file with no cues. |

#### Document fields

| Field | Type | Meaning |
| --- | --- | --- |
| `document` | object or `null` | Set for every document format except PDF: `docx`, `markdown`, `html`, `asciidoc`, `rst`, `rtf`, `rtfd`, `textclipping`, `epub`, `odt`, `fb2`, `ipynb`, `eml`, `mbox` and `plaintext`. A bounded semantic summary. |
| `document.sections`, `document.paragraphs`, `document.runs`, `document.headings`, `document.tables`, `document.images`, `document.hyperlinks` | integer | Counts of each construct found. |
| `document.headerParagraphs`, `document.footerParagraphs` | integer | Paragraph counts in page headers and footers. |
| `document.characters` | integer | Total text characters. |
| `document.textPreview` | string | The start of the text. |
| `document.diagnostics` | array | Constructs Iqleb would drop or flatten in a conversion; `[]` when none. |

#### PDF fields

| Field | Type | Meaning |
| --- | --- | --- |
| `pdf` | object or `null` | Set for `pdf` only. |
| `pdf.pages`, `pdf.positionedText`, `pdf.tables`, `pdf.images`, `pdf.imageFallbackPages` | integer | Page count, positioned text blocks, detected tables, embedded images, and pages that would convert as an image. |
| `pdf.textPreview` | string | The start of the text. |
| `pdf.diagnostics` | array | As `document.diagnostics`. |
| `pdf.pdfTables` | array | The tables the PDF would convert to as a workbook, 32 at most. Absent when no table is found. A file over the conversion's 256-table or 1,024-column limit still lists its first tables, although the conversion refuses it. |
| `pdf.pdfTables[].name`, `pdf.pdfTables[].page` | string, integer | The sheet name and the page. |
| `pdf.pdfTables[].rows`, `pdf.pdfTables[].columns` | integer | The size of the table. |
| `pdf.pdfTables[].confidence` | string | `high` or `low`. |
| `pdf.pdfTables[].firstRows` | array of arrays | 10 rows of 64 cells at most, each cell cut at 256 characters. |

#### Diagnostics

Each entry of `document.diagnostics` and `pdf.diagnostics` has these fields:

| Field | Values |
| --- | --- |
| `code` | `unsupported-content`, `external-resource`, `missing-backend`, `unsafe-content` or `fidelity-loss` |
| `severity` | `warning` or `error` |
| `location` | An object with `packagePart`, `page`, `slide` and `object`, each a string, a number or `null` |
| `construct` | The construct concerned |
| `action` | `normalized`, `omitted`, `substituted`, `flattened`, `rasterized` or `refused` |
| `fidelityImpact` | `none`, `minor`, `partial-content`, `non-editable-fallback` or `refused` |
| `message` | The English sentence |

The translatable `reason` of the desktop app is not part of this output.

### `inspect --list-sheets --json`

`--list-tables` is the same option under another name. It applies to workbooks, SQLite databases, iCalendar, SAS transport, XML, GPX and GeoPackage files, and mailboxes (MBOX), whose messages are listed. Any other input is refused with exit `1`.

| Field | Type | Meaning |
| --- | --- | --- |
| `schemaVersion` | integer | The layout version, currently `1`. The canonical name. |
| `version` | integer | An alias of `schemaVersion`; always the same value. |
| `format` | string | The input format, such as `xlsx` or `sqlite`. |
| `count` | integer | The number of entries in `sheets`. |
| `sheets` | array | Every sheet, table or message in file order, with `index` (zero-based), `name`, `kind` and `hidden`. The canonical list. |
| `sheets[].index` | integer | Zero-based position, the value `--sheet` accepts. |
| `sheets[].name` | string | The name of the sheet, table or message. |
| `sheets[].kind` | string | `worksheet`, `chart`, `dialog` or `macro`; left out for an input that is not a workbook. |
| `sheets[].hidden` | boolean | `true` for a hidden or very hidden sheet; left out for a visible one. |
| `tables` | array | An alias of `sheets`, always equal to it; left out for a workbook. |
| `sheetNames` | array of strings | The `name` of each `sheets` entry that holds cells, in order. A chart, dialog or macro sheet is in `sheets` but not here; for a workbook without one, and for every input that is not a workbook, it equals the `name` of every `sheets` entry. Prefer `sheets`. |

### `formats --json`

| Field | Type | Meaning |
| --- | --- | --- |
| `schemaVersion` | integer | The layout version, currently `1`. |
| `formats` | array | One entry per input format, sorted by `canonicalFormat`. |
| `formats[].canonicalFormat` | string | The format name. The canonical name. |
| `formats[].format` | string | An alias of `canonicalFormat`; always the same value. |
| `formats[].family` | string | `tabular`, `document`, `image`, `audio`, `video`, `subtitle`, `presentation`, `archive`, `font` or `model`. |
| `formats[].acceptedExtensions` | array of strings | The lower-case file extensions that select the format, sorted. `txt` is listed under both `txt` (tabular) and `plain-text` (document); the file's content decides which one a `.txt` input is. |
| `formats[].extensions` | array of strings | An alias of `acceptedExtensions`; always the same value. |
| `formats[].allowedOutputs` | array of strings | The `--to` values the format converts to. |
| `formats[].maturity` | array of strings | `stable` or `beta` for each `allowedOutputs` value, in the same order: the maturity of the input-to-output route. Maturity belongs to the route, not to the extension, so one format can have stable and beta outputs. |
| `formats[].inspectionOnly` | boolean | `true` when `allowedOutputs` is empty. No format sets it today. |
| `formats[].inputOnly` | boolean | `true` for a format Iqleb reads but never writes. |
| `formats[].supportsCompression` | boolean | `true` when the format may carry an outer compression suffix. |
| `compressionExtensions` | array of strings | The compression suffixes a tabular text input may carry. |
| `familyAvailability` | object | Keyed by `archive`, `audio`, `document`, `font`, `image`, `model`, `presentation`, `subtitle`, `tabular` and `video`. |
| `familyAvailability.<family>.registeredInput` | boolean | The family has at least one readable format. |
| `familyAvailability.<family>.registeredOutput` | boolean | The family has at least one writable format. |
| `familyAvailability.<family>.available` | boolean | `registeredInput` or `registeredOutput`; the flag to read. |
| `addonRoutes` | array | The conversions only an [add-on](../add-ons/README.md) can do, whether or not one is installed. |
| `addonRoutes[].input` | string | The input format's name. |
| `addonRoutes[].output` | string | The output format's name. |
| `addonRoutes[].family` | string | `image` or `audio`. |
| `addonRoutes[].options` | array of strings | The options the conversion can take. |
| `addonRoutes[].providers` | array | The enabled add-ons that can do it, each with `kind` (`addon`), `id`, `name` and `version`. Absent when there is none, so always while add-ons are off or where they cannot run. |

The aliases are kept so that a script written against either name keeps working. New scripts should read the canonical name.

## Implementation and tests

- `cli/tests/json_field_sets.rs` pins the key paths of each `inspect` and `formats` output, and the top-level keys of the `convert` summary. Adding or removing a key path fails that test until its list changes. The test does not read this page, so document the field here in the same change.
