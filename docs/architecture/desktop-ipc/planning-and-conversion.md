# Desktop IPC: output planning, folder plans, outcomes and previews

This page covers the commands with which the desktop window plans an output, lists a folder and converts it, and what a conversion outcome, a declared column type and a stage preview carry. It is part of the [Desktop IPC notes](../desktop-ipc.md).

## `plan_output`

`plan_output(inputs, to, mode, saving?)` returns one `PlannedOutput` for each
output a convert command would reserve for the same arguments at that moment:

| Field | Content |
|---|---|
| `path` | The path the output would get. |
| `replaces` | `true` when the file at `path` would be replaced. |
| `renamed` | `true` when `path` is a numbered name. |

`mode` names the command: `files` (`convert_file` and `convert_plan`),
`sheets`, `frames`, `slides`, `members` or `combined`. `saving` is the `saving`
field of [the convert request extras](app-history-and-files.md#convert-request-extras).

The command runs the same name search as the reservation and leaves nothing
behind. A reservation first sweeps the output folder, which removes abandoned
Iqleb files, and then creates a hidden marker file for each name it takes
([how both work](../notes.md#abandoned-staging-and-reservation-files-are-reclaimed));
`plan_output` does neither. It also runs the same writability probe as a
conversion, creating and removing one hidden file in a chosen folder. A folder
that is missing, is a file or can't be written to is therefore refused as by a
conversion, and the window shows that refusal in the plan line and under
Save to (`src/hooks/usePlannedOutput.ts`).

The answer is advice for the plan line. The conversion reserves its names
again and may get another one if the folder changed in between.

## `plan_folder`

`plan_folder(paths)` lists what a folder conversion would cover, without
opening any file: it reads names and sizes only, on the blocking pool
(`src-tauri/src/commands/plan_folder.rs`). It returns a `FolderPlan`:

| Field | Content |
|---|---|
| `root` | The one dropped folder as an absolute path, when `paths` is a single folder. Absent for a selection. |
| `files` | One `PlannedFile` per entry, ordered by `rel` in byte order. |
| `truncated` | The real total of entries with a `format`, present only when that total is over 2,000 (`MAX_FANOUT_FILES`). `files` then holds the first 2,000 of them in order. Skipped entries are not capped. |

Each `PlannedFile` has these fields:

| Field | Content |
|---|---|
| `path` | The absolute path. |
| `rel` | The path inside `root` with the platform separator; for a selection, the path from each dropped item's own name. |
| `bytes` | The size. |
| `format` | The input format token the engine reads the name as. Absent for a skipped entry. |
| `family` | The family of that format; the folder plan's kind rows take their name and icon from it. Absent for a skipped entry. |
| `skip` | Why the entry is not converted. Present only when `format` is absent. |

The values of `skip` are:

| Kind | Meaning |
|---|---|
| `unsupported` | A known format that Iqleb does not read, with the format `name` and the `reason` id of `core-formats/src/unsupported.rs` |
| `unknown-extension` | An extension Iqleb does not know |
| `no-extension` | A name without an extension |
| `not-a-regular-file` | A missing path, a broken link, a device or a FIFO |
| `unreadable-folder` | A folder that cannot be read, with the system `message`; `bytes` is 0 |

### Walk rules

- Every folder in `paths` is walked recursively, and a plain file is taken as
  it is.
- An `.rtfd` package is a folder on disk but counts as one file: it is listed,
  not walked, and never becomes `root`.
- Some names are not listed: a leading `.`, `~$` lock files, `Thumbs.db` and
  `desktop.ini`.
- A linked folder or junction inside the tree is not walked; a dropped link to
  a folder is.
- A file reached twice is listed once (`input_key`).
- The walk visits at most 100,000 entries (`MAX_WALK_ENTRIES`) and goes at most
  64 folders deep (`MAX_WALK_DEPTH`), so a network or looping folder cannot
  stall it. What lies beyond either bound is not listed or counted in
  `truncated`.

## `path_kinds`

`path_kinds(paths)` answers `"file"`, `"folder"` or `null` for each path, in
order, from one `stat` that follows links. An `.rtfd` package answers
`"file"`. `null` is a missing path or anything that is neither (a device, a
FIFO).

The drag heading uses the command to call one dragged folder a folder.
`loadFile` (`src/hooks/useConversion.ts`) uses it to recognize a folder named
like a `.fwf` or `.dat` file.

## `convert_plan`

`convert_plan(items, codec, rowGroupSize, dialect, image, delimited, pdf,
audio, extras, mirror?, operationId, namedAfter?)` converts several files in
one run where each file carries its own target: `items` is `{ input, to }[]`.

The other arguments up to `extras` are those of `convert_file`, without its
`sheet` and `video`, and one set serves every target. Their types are in
`src/ipc.generated.ts`, and the fields of `extras` are described in
[Convert request extras](app-history-and-files.md#convert-request-extras).

An option group is left out for a target it does not apply to, so value verification only reaches Parquet and Arrow IPC outputs and an archive
level only archive outputs. An archive level outside one target's range fails
the files going to that target alone.

### The run and its events

The run has one operation id in the single-run guard, so `cancel_conversion`
stops it and a second convert command is refused with `conversion-running`.

When an item starts, a `plan-file-started` event with `operationId` and the
item's `index` in `items` is sent, always before that item's one
`batch-file-done` event, which carries the same `index`.

Canceling keeps every finished file and leaves no partial file. An item not
started returns `cancelled` with stage `queue` and still gets its
`batch-file-done` event. It has a start event only when the cancel arrives in
the moment between sending that start event and starting the conversion.

### Checks for each item

An input that is a folder fails that item with `input-is-folder`; an `.rtfd`
package is accepted. A `to` the engine does not list for the input's format
fails that item with `unsupported-conversion`. Every other item converts.

### Names

`extras.saving` works as for every convert command
([Saving](app-history-and-files.md#saving)). All outputs are reserved
together before the first conversion, so two results that would take the same
name in one folder get "name (1)", and an input is never overwritten: `a.csv`
to JSON and `a.json` to CSV in one folder write `a (1).json` and `a (1).csv`.

### Bounds

More than 2,000 items are refused with `fanout-truncated` before anything is
written. Items left out as `inside-output-folder` (see
[Keep subfolders](#keep-subfolders)) do not count.

On Linux and macOS, as for a fan-out, the whole run is refused with
`output-reservation-failed` before any conversion when the soft open-file limit
is below the number of processor threads available to Iqleb plus 64. Windows
has no such check.

### Keep subfolders

`mirror: { root }` writes each result in the same subfolder of the chosen
folder (`extras.saving.folder`) as its input has under `root`, creating the
subfolders it needs. A run that fails removes the subfolders it created and
left empty.

| Case | Result |
|---|---|
| An input outside `root` | That item fails with `outside-source-folder`. |
| A subfolder that resolves outside the chosen folder through a link | That item fails with `outside-output-folder`, and nothing is written for it. |
| The chosen folder lies inside `root` | Each file already in the chosen folder is left out with a skipped outcome of kind `inside-output-folder`, so the plan shows it as skipped instead of waiting. |
| No chosen folder | `mirror` is ignored, since every result is written next to its input. |

The chosen folder is recorded as a known output, so the done face's Show in
folder can open it.

### History

The run has one history entry, with every input. Its target token is the
shared target when every item has the same one, and `mixed` otherwise. A
skipped outcome is not counted
([Desktop conversion history](../desktop-history.md#what-an-entry-holds)).

The entry is named after `namedAfter`, the path of the folder. The window sends
none for a selection, so that run is named after its first input, as the open
row is.

### What the window sends

The folder plan sends only the files a run still has to convert:

| Action | Files sent |
|---|---|
| Convert the rest | The files not started |
| Try again | The one failed file |
| Try the failed files again | Every failed file with its current target |
| Convert after Choose another format | Every file that did not convert or whose target changed |

The window merges each run's outcomes into the earlier ones by input. Convert
the rest and a retry send the settings, the folder and the If it exists rule of
the run they belong to, not those of the moment. The window sends only
[the settings it lists](../../design/components-controls-and-feedback/action-bar-and-progress.md#settings-of-a-folder)
for the files of the run, and the default of every other one.

### One PDF for all pictures

One PDF for all pictures runs `convert_combined_pdf` with the pictures in the
order the plan lists them and the same `namedAfter`. Its outcome is one result
row for the whole PDF. The one setting of its own is `pdf.allFrames`, true
while every frame of an animation goes into the PDF.

- In a mixed run it runs after `convert_plan` and takes the next operation id,
  so history holds one entry per command and Cancel stops the command that is
  running.
- It records the chosen folder as a known output, like `convert_plan`, so Show
  in folder opens it after a run that only combined pictures.
- A retry or Convert the rest that leaves out a converted one PDF keeps its row
  and its pages.

## `plan_split`

`plan_split(input, sheet?, dialect, columnTypes?, split, operationId)` returns
the sheets a workbook would get, without writing anything. `split` is the
`SplitArg` that a conversion sends as `extras.split`: `{ by: "rows" }` or
`{ by: "column", column }`.

The answer is the engine's `SplitPlan`: `rows`, `values`, `sheetLimit`,
`tooManySheets` and, in `sheets`, one `PlannedSheet` (`name`, `rows`,
`followOn`) per sheet. With `tooManySheets` the count stops at the
ceiling, `rows` and `values` are `null`, and `sheets` is empty. The rules are
those of
[Splitting a table for Excel](../../reference/formats/tabular/table-splitting.md).

The command reads the whole table, so it reports `convert-progress` under its
`operationId`, and `cancel_conversion` with that id stops it. It holds no place
in the single-run guard. At most one count runs: a new count cancels the one
before it, and so does the start of a conversion.

The window calls it through `useSplitPlan` (`src/hooks/useSplitPlan.ts`): 300 ms
after the split, the sheet or a text option last changed, for the preview on
the stage, and at once with `{ by: "rows" }` when Convert is pressed for a table
that may be too long for one sheet (`src/hooks/useRowQuestion.ts`). The
request is built from the same arguments as the conversion.

## `plan_pdf_pages`

`plan_pdf_pages(input, pdf?, sheet?)` returns where each page of a picture
would sit in the PDF a conversion with the same page options writes. It writes
nothing and decodes no pixel data: it reads each frame's header for its size,
resolution and orientation, then calls the `plan` and `place` the writer calls
(`core/src/image_pdf/plan.rs`, `core/src/image_pdf/layout.rs`) through
`iqleb_core::plan_pdf_pages`.

`FilePanel` calls it through `usePdfPagePlan` (`src/hooks/usePdfPagePlan.ts`)
for a single picture whose target is PDF, 300 ms after the page size, the
margin or the frame choice last changed, and draws the answer as
[pages on paper](../../design/components-data-and-previews/pdf-options-and-batches.md#pages-on-paper).
A refusal shows in the action bar and does not block Convert.

`pdf` is the `PdfArgs` of a conversion: `pageSize`, `marginMm` and
`allFrames` are read, the rest is ignored. `sheet` is a zero-based frame
number as text. As in a conversion, a TIFF plans every page unless one is
named, and any other picture plans its first frame unless `allFrames` is set.

The answer is a `PdfPagePlan`:

| Field | Content |
|---|---|
| `pages` | One `PdfPagePlacement` per page, in page order, at most 64 (`MAX_PLANNED_PDF_PAGES`). |
| `totalPages` | The number of pages the conversion would write, however many are listed. |
| `truncated` | `true` when `totalPages` is larger than the list; left out otherwise. |

Each `PdfPagePlacement`, with lengths in PDF points (1/72 inch) and the
origin at the bottom left of the page, as in the PDF:

| Field | Content |
|---|---|
| `frame` | Zero-based frame or page of the input. |
| `sourceWidthPx`, `sourceHeightPx` | The picture as it is shown: after its stored orientation is applied. |
| `pageWidthPt`, `pageHeightPt` | The page: the `MediaBox` the writer gives it. |
| `imageXPt`, `imageYPt` | The bottom-left corner of the picture on the page. |
| `imageWidthPt`, `imageHeightPt` | The size the picture is drawn at. |
| `marginPt` | The margin asked for, in points. |
| `scale` | Drawn size over natural size (the pixels at the picture's own resolution); 1 when the picture is not resized. Page size `original` always gives 1 and a page of the picture plus the margin. |

Refusals carry the engine's own error kind:

| Request | Error kind |
|---|---|
| An input outside the image family | `unsupported-conversion`, decided from the name before the file is opened |
| A folder | `input-is-folder` |
| A path that is not a regular file | `io` |
| A frame the file does not hold | `frame-index-out-of-range` |
| A `sheet` that is not a number | `invalid-page-selector` |
| A margin over `MAX_PDF_MARGIN_MM` or an unknown page size | `internal`, refused before the file is read, as in `estimate_pdf_pages` |
| A plan over the PDF page ceiling | `write-failed`, the same refusal the conversion gives |

An SVG is planned at its own size; the plan takes no SVG size.

`core/tests/image_pdf/page_plan.rs` holds every rectangle to the `MediaBox`
and the image matrix read back from the PDF the engine writes with the same
options, and plans a file whose pixel data is cut off after the headers.

## `choose_output_folder`

`choose_output_folder()` opens the system folder dialog from the backend, on
the calling window, and returns the chosen absolute path or `null`. The path
is recorded in the session's `KnownFolders` (`src-tauri/src/known_folders.rs`)
before it is returned, which is what lets a later `extras.saving.folder` or a
`saveTo` patch name it.

The webview has no command that records a folder it names itself:
`save_settings` drops a `saveTo` and every `recentFolders` entry that is not
known, so a script in the window cannot store a folder for the next launch
either.

## Island widths

The widths of the Conversions list and the end panel have no command of
their own. The window reads them from `load_settings` and saves one with a
`save_settings` patch of `listWidth` or `panelWidth`. `src/ipc.generated.ts`
carries `LIST_WIDTH` and `PANEL_WIDTH`, each with the key's name, its
narrowest and widest value and its default, from `src-tauri/src/settings.rs`.
The window is the side that validates a stored value; see
[Island width keys](../desktop-settings-file.md#island-width-keys).

## Convert outcome proof

Every single-file conversion (`convert_file`, and each file of
`convert_plan`) runs the check its route has, without being asked; the
funnel is `src-tauri/src/publish.rs`. `iqleb_core::output_check` names the
check from the input format and the target, and it is the same decision the
CLI makes for `--verify`.

| Route | Check | When it runs | `verification` |
|---|---|---|---|
| A table to CSV, TSV, PSV, delimited text, JSON, JSONL, Parquet, Arrow IPC or Excel | `iqleb_core::check_published` reads the published file back and compares the row and column counts | After publishing | `counts` |
| An image to an image | The engine's image comparison | Before publishing | `sample-exact` for a lossless target, `structural` for a lossy one |
| Markdown or PDF to DOCX, and a document to Markdown | The engine's structural check | Before publishing | `structural` |
| Any other route | None | | absent |

When `extras.verification` is `values`, the engine compares the values of a
Parquet or Arrow IPC output before publishing. That check replaces the count
check, and `verification` is `values`, also for a table with no rows.

Without value verification, a table with no rows is published without a claim,
because the count check does not run for it.

`ConvertOutcome` carries:

- `verification`, a `CheckLevel`, absent when nothing was checked.
- `durationMs`, the time the conversion and its check took, never 0.
- `replaced: true` when the output replaced an older file under "Replace",
  absent otherwise.

A `BatchFileOutcome` of a finished file carries the check, the time and
`replaced` too. `replaced` is also set on a file that was published and then
failed its count check, because the older file is gone. The sheet, frame, slide
and member commands report the check of each file they write; the combined-PDF
command reports a duration and no check.

### When a check fails

A check that fails before publishing leaves no output. The count check runs
after publishing, so its failure (`verify-mismatch`, `verify-read-failed`)
keeps the published file: the error carries the field `publishedPath`, the
path is recorded as a known output so Show in folder works, and the window
says that the file was written. For `verify-mismatch` it adds that the check
found a difference, and for `verify-read-failed` that the file could not be
checked.

### Progress during the count check

`convert_file` announces the count check: right before `check_published` it
sends `convert-progress` with `stage: "checking"`, no percentage and no rows.
At that moment the output stands under its own name, `check_published` takes
no cancellation, and the next thing the window hears is the outcome.

The `checking` stage has no other sender. The structure and pixel checks before
publishing run inside the engine's conversion, which has no progress event for
them, and the files of a folder plan or a fan-out report no stage. `ProgressStage` in
`src-tauri/src/commands/convert.rs` holds it beside the PDF-to-DOCX stages
(`reading`, `reflowing`, `writing`, `complete`).

### The preview after a conversion

After a conversion finishes the window calls `inspect_file` on the output
path and shows that reading as the preview. When it fails, the window keeps
the preview of the original and says so.

### The format a fixed-width file reports

The `format` that `inspect_file` returns decides which targets and settings the
window shows. The engine reads a fixed-width file as `txt` once it has a layout;
the command still returns `fwf` for a `.fwf` or `.dat` path (`offered_format`),
so the window hides the separator and marker fields, which the engine refuses
beside a layout, and offers delimited text as a target.

### `not-yet-supported`

`not-yet-supported` is a desktop error kind with the generic title; see the
[kinds with the generic title](../notes.md#kinds-with-the-generic-title).

## Declared column types

`inspect_file { path, sheet, dialect, columnTypes? }`, `convert_file`
(`extras.columnTypes`) and `plan_split` (`columnTypes`) take the same optional
list of `ColumnTypeArg { name, readAs }` and pass it to the engine as
`CsvOptions.column_types`. `readAs` is one of `text`, `int64`, `float64`,
`boolean`, `date32` and `timestamp`. The engine reads each named column as the declared
type in the sampled inspection, in the conversion and in the sheet count; a
declared type replaces inference and `dialect.allStrings` for that column.
`name` is the name the engine reported for the column, after its own renaming
of repeated or empty headers.

The inspection's columns carry the type the engine really used.

When a value of a declared column does not fit, the engine keeps the whole
column as text and reports one `declaredTypeFallback` note detail: the requested
type in `key` (`Text`, `Int64`, `Float64`, `Boolean`, `Date32` or
`Timestamp(us)`, for the `readAs` values in the order above), the column in `columns` and the first line that does not fit
in `count`.

`inspect_file` reports a misfit among the rows the inspection reads;
`convert_file` reports it in the outcome's `noteDetails` for the whole file.

These requests are refused before anything is read or written
(`declared_types` in `src-tauri/src/commands/extras.rs`):

| Request | Error |
|---|---|
| An empty name, or a name given twice | `internal` |
| A non-empty list for an input that is not CSV, TSV, PSV, TXT or fixed-width text | `internal` |
| A non-empty list with `dialect.allStrings: true`, unless every entry is `text` | `internal` |
| A non-empty list sent to `convert_plan`, `convert_sheets`, `convert_frames`, `convert_members`, `convert_slides` or `convert_combined_pdf` | `not-yet-supported` with the fields `option` and `column` |

A name that is not a column of the file stays the engine's `read-failed`
refusal (`detailTag: csv-option-refused`). The desktop adds the field
`column` with that name (`naming_column`), so the window can drop that one
choice and read again.

Because `allStrings: true` is refused beside a declared type other than `text`,
the window never sends `allStrings: true` with a typed column. While every
column is read as text and one column is set by hand, it sends `allStrings: false`, the hand-set entries, and
`{ name, readAs: "text" }` for every other column (`declaredRequest` in
`src/components/table/readAs.ts`). While types are detected it sends
exactly the hand-set entries.

## Stage preview accessors

This section lists what the preview stage reads beyond the basic inspection.
Every list is bounded. A field that would be empty, false or unknown is left
out of the JSON, so each is optional in `src/ipc.generated.ts`.

| Where | Field | Bound |
|---|---|---|
| `DesktopInspection` | `previewTruncated` | boolean |
| `previewBlocks` | kind `image` | 16 picture blocks of 200 characters each |
| `pdf` | `pdfTables` | 32 tables, 10 rows, 64 columns and 256 characters a cell |
| `subtitle` | `firstCues` | 10 cues, 500 characters each |
| `video.streams[]` | `language` | one code (up to 128 bytes) |
| `model` | whole object | one object |
| `archive` | `topLevelEntries` | 64 rows, the bound of `topLevel` |
| `audio` | `tags`, `coverBytes`, `coverMime` | 9 tags of 200 characters each |
| `font` | `memberFonts` | 32 members |

### Document and PDF blocks

`previewTruncated` is `true` when the document or PDF holds more than
`previewBlocks` shows: a block other than a picture was left out or its text
was cut. Picture blocks never set it.

There is one `image` block per picture that has alternative text or a
description, and `text` is that text. A picture without either adds no block. A
PDF page whose only blocks are pictures stays one `imagePage` block.
`readingItems` in `src/preview.ts` turns an `image` block into a `picture` item
and skips one whose text is blank.

Picture blocks are counted apart from the 80 readable blocks and their
character budget, so pictures never shorten the readable preview.

### PDF tables

`pdfTables` holds the tables the PDF to XLSX, ODS, CSV and TSV writers would
write, named, ordered, mirrored and rated by the same rules. Each has `name`
(the sheet name), `page`, `rows`, `columns`, `confidence` (`high` or `low`) and
`firstRows`.

The list reads the tables the PDF reader already found and copies only the
previewed cells, so a file over the writer's 256-table or 1,024-column limit
still lists its first tables.

### Caption cues

Each entry of `firstCues` has `startMs`, `endMs`, `text` (the cue text without
markup) and `italic` (the cue opens an italic span).

### Video stream language

`language` is the stream's language code as the container gives it:

- MP4 and MOV read `und` as none.
- Matroska reads `LanguageBCP47` first. When it is present, `Language` and the
  `eng` default are ignored, and `und` or an empty value reads as none.
- Without `LanguageBCP47`, Matroska reads `Language`. There, `und` or an empty
  value reads as none, and a missing language reads as `eng`, its default.

### 3D models

`model` holds `triangles`, `vertices`, `objects`, `groups`, `materials`,
`hasNormals`, `hasTextureCoordinates`, `hasVertexColours`, `materialLibrary` and
`polygonsTriangulated` for an STL, OBJ or PLY. The fields are described in
[3D models](../../reference/formats/models.md#inspection).

### Archives, audio and font collections

- `topLevelEntries` has one `{ name, directory, files, bytes }` per name in
  `topLevel`, in the same order.
- `tags` has one `{ field, value }` per tag the file holds, `field` being the
  name `AUDIO_TARGET_KEEPS.tags` uses. `coverBytes` and `coverMime` are the size
  and media type of the cover picture, never the picture.
- `memberFonts` has one `{ family?, style?, outlines, glyphCount? }` per member
  of a TTC or OTC, in file order; `members` keeps the full count.

### Thumbnails

`image_thumbnail` takes `{ path, frame? }`. `frame` is the zero-based frame of
an animation or a multi-page picture and defaults to 0; a frame the file does
not hold is refused with the engine's error. The answer is PNG bytes no
larger than 512 px on a side, and the command refuses anything outside
the image family and anything that is not a single regular file.

### What a target keeps

`src/formats.generated.ts` carries four tables for the same stage, generated
from `core-formats` and keyed by the target's token. The linked pages name their
sources and the tests that tie them to the writers.

| Table | Content | Described in |
|---|---|---|
| `ARCHIVE_LEVEL_RANGES` | `min`, `max` and `default`. A target without a level has no row. | [Archives](../../reference/formats/archives/formats-and-routes.md#level-ranges-as-data) |
| `AUDIO_TARGET_KEEPS` | `maxBitDepth`, the widest sample the encoder stores with its default encoding; `compandedMaxBitDepth`, present only for AU, the widest sample its lossy µ-law and A-law encodings store; `tags`, the tag fields the container holds. | [Audio](../../reference/formats/audio.md#what-a-target-keeps-as-data) |
| `CAPTION_TARGET_DROPS` | The keys of the caption constructs the writer leaves out, the same keys a `captionConstructsDropped` note carries. | [Captions](../../reference/formats/captions.md#what-a-target-drops-as-data) |
| `MODEL_TARGET_KEEPS` | `normals`, `textureCoordinates`, `vertexColours`, `groups` and `materials`: whether the STL, OBJ or PLY writer stores each. | [3D models](../../reference/formats/models.md#what-a-target-keeps-as-data) |
