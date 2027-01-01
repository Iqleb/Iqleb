# Pages on paper, combined PDF, audio options, folder plan, and fan-out runs

Part of [Components: data table, previews and fan-out runs](../components-data-and-previews.md). This page covers the PDF and audio options and the two screens that write several files: the plan of a folder, and the run of every sheet, frame, slide or font of one file.

## Pages on paper

A picture whose target is PDF shows its planned pages in place of the picture while it is ready or converting. After the conversion the stage shows the read-back facts and caption of the written PDF, and no drawing of its pages.

The plan comes from [`plan_pdf_pages`](../../architecture/desktop-ipc/planning-and-conversion.md#plan_pdf_pages), which gets the Page size, the Margin and the frame choice of the conversion. Only a change to one of those three asks again, 300 ms after the last change.

| State of the plan | The stage shows |
|---|---|
| Before the first plan arrives | "Laying out the pages…" (`role="status"`) |
| Ready | The pages and their caption |
| A new plan is pending | The last plan |
| Refused | No page. The error's title and sentence stand in a `div.bar__failure[role=alert]` row of the ready action bar. Convert stays available, and the conversion reports its own refusal |

### Region and pages

- The view is `div.paperpages[role=region][tabindex=0]`, named "Pages of {name} on paper". It holds `ol.paperpages__row` with one `li` per planned page. The row scrolls sideways inside the region.
- A page is `div.paper[dir=ltr]`, a rectangle of the page's points. `div.paper__pic` stands at the place and size the engine gave the picture.
- The plan measures from the bottom left corner, and the drawing turns that into a distance from the top.
- The whole row has one scale, so that no page is higher or wider than 267px. An A4 page is 189 by 267px.
- Sizes are CSS custom properties set through the CSSOM, never a `style` attribute.
- A page has `--radius-control` corners and cuts a picture without a margin to them.
- The first page, the caption and the line that waits for the plan start 28px in, under the file name, in every window. So does the one page of Inspect.
- When Inspect shows one page alone, that page is at most 520px wide and 440px high, and its caption starts with "One page, larger".

### Thumbnails

- The picture rectangle holds the page's thumbnail, which is asked for with the page's own `frame` and named "Page {n} of {name}".
- A page asks only while it is in view of the region (`IntersectionObserver`). A page scrolled out before its turn in the queue drops its request.
- Once painted, a thumbnail stays.

### Labels and caption

Under each page stand "Page {n}" and one label:

| Label | When |
|---|---|
| "Scaled to {p}%" | The engine's `scale` is below 1. The number is 1 to 99 and never comes from comparing pixels |
| "Its own size" | The `scale` is not below 1, and the Page size is Original or the picture touches the printable area in neither direction |
| "Fills the page" | The `scale` is not below 1, the Page size is not Original, and the picture touches the printable area |

`div.paper__margin` is a 1px dashed line at the margin. It shows while the Adjust popover or Inspect is open and the margin is above zero.

The caption has up to three parts, in this order:

1. "Every page as it will sit in the PDF".
2. "the dashed line is the {n} mm margin", while the line shows.
3. "First {n} of {total} pages", when the plan is `truncated`. A plan holds at most 64 pages; the conversion writes all of them.

## Combined PDF

This section covers the PDF options of pictures and tables, and the switch that puts the pictures of a plan into one PDF.

### Options of a picture

| Option | Values |
|---|---|
| Page size | Original (the default), A4, US Letter |
| Margin | 0 to 50 mm, 0 by default; a value outside the range is set to the nearest end |

- One picture has these rows in Adjust and in [Inspect](../components-dialogs-and-menus/inspect-search-and-menus.md#inspect-panel). A plan has them in Adjust when pictures of the plan go to PDF.
- One animation also has "Put every frame in the PDF, one per page" in place of "Convert every frame".
- A TIFF has no such choice, because all its pages go into the PDF.

### Options of a table

A CSV, TSV or spreadsheet file printed to PDF has these options. For one file they stand in Inspect under All, and for a folder in its settings.

| Option | Control | Values |
|---|---|---|
| Page size | `select` | A4 (the default), US Letter |
| Margin | Number input | 0 to 50 mm, 0 by default |
| "Orientation" | `select` | Automatic (the default), Portrait, Landscape |
| "Repeat the header row on every page" | `label.check` | On (the default), off |
| "Sheets", only for a workbook open on its own with "All sheets" chosen | `select` | "All sheets in one PDF, each starting on a new page under its name" (the default), "One PDF per sheet" |

When a folder also sends pictures to PDF, its Page size offers Original too, which prints a table on A4.

Every control is a native `select`, checkbox or number input with a visible label, so its keyboard and screen-reader behavior is that of the browser. The text is in every interface language, and in Arabic it is laid out right to left.

With "All sheets" chosen, the primary button reads "Convert" for one PDF, and "Convert {count} sheets" for one PDF per sheet.

### Page count of a table

A `p.muted` with `role="status"` at the end of Page layout in Inspect states the counted pages and the ceiling of 5,000 pages:

| State | Line |
|---|---|
| Counted | "About 12 pages (a PDF holds up to 5,000 pages)" |
| The count is pending | "Counting pages…" |
| The table would not fit | The refusal text |
| One PDF per sheet, or a file over 32 MiB | No line |

The count comes from the `estimate_pdf_pages` command, which runs the layout of the conversion without writing a PDF. It starts 300 ms after the last change of an option.

While a table converts, the progress line reads "{done} of {total} pages written" and the bar follows the page count.

### One PDF for all pictures

With two or more pictures going to PDF in a plan, Adjust offers the switch "One PDF for all pictures". It is off by default and has the help line "Writes one PDF with a page for each picture, in the order listed."

A second switch, "Put every frame in the PDF, one per page", follows when the first one is on and one of those pictures is a GIF, PNG, WebP, ICO or ICNS file, which can hold several frames. It is off by default, with the help line "When off, an animation gives only its first frame." A TIFF always gives every page. Another list of files starts with this switch off.

The plan line gains "One PDF", and "Every frame" when the second switch is on. The run then sends `allFrames`.

Convert runs in this order:

1. The other files go through `convert_plan`.
2. The pictures go through `convert_combined_pdf` in the order listed, under the next operation ID. The PDF is written as `<first picture>-combined.pdf` in the saving folder.

Results:

- In the running and the finished plan, each of those pictures says "Page {page} of the one PDF" when the PDF has one page per picture. Otherwise, and until the PDF is written, it says "Part of the one PDF", because a TIFF of four pages moves every picture after it.
- The result table gains one `[data-one-pdf]` row, "One PDF", with the picture count and the PDF's result. The done face counts it as one file.
- A picture that cannot be converted fails the whole PDF, and no PDF is written. The files converted before it stay.
- A failed PDF is tried again with the failed files.
- The pages belong to their run. A later run without One PDF has no such row, and each picture shows a result of its own.

Counts:

- The header and Convert count files, so each page counts: "6 to convert" and "Convert 6 files" for three tables and three pictures. The header then adds "4 results", because the pictures become one. Without One PDF both numbers are the same and only the first is said.
- A picture that is a page of the PDF is not left out, so "{count} skipped" in the header and on the bar never counts it.

## Audio options

Adjust and Inspect, and the Adjust of a plan, show one native `select` per control of the audio target:

| Target | Controls |
|---|---|
| WAV, AIFF | Sample rate (keep the source, or 8,000 to 192,000 Hz) and Channels (keep the source, mono, stereo) |
| FLAC | Sample rate, Channels and the compression level (default 5, or 0 to 8) |
| AU | AU encoding (PCM, µ-law, A-law). PCM is the default and keeps the source depth |
| Any other | None |

- Each `select` is inside a `label.field`, so its name comes from the visible label, and the keyboard and screen readers get the platform select.
- For one file, Sample rate and Channels stand in Inspect under All, and in Adjust only once they are set by hand.
- The settings of a folder always list the controls that all its audio targets have in common. A folder that goes to both WAV and AU has none.
- Quality appears only for a target that declares presets. No registered target declares them.
- Resampling and remixing are reported in the result as notes.

When the target is the input's own format (WAV to WAV, AIFF to AIFF, FLAC to FLAC, AU to AU; not AIFF-C to AIFF), the notice token says "This file is already {format}". Convert stays disabled, described by the notices, until one of the target's options is chosen.

Opening a single audio file never lands on its own format. A remembered target equal to the input's format gives way to the first target that converts away, so a WAV opens on AIFF.

## Folder plan

One folder is one conversion, whether it comes from Open a folder, a drop or the launch arguments. The engine plans it with `plan_folder`, and the stage shows the plan. Two or more paths, files and folders alike, open one plan of a selection in the same way. A plan lists at most 2,000 files that Iqleb reads; [`plan_folder`](../../architecture/desktop-ipc/planning-and-conversion.md#plan_folder) has the other limits, and the [notice token](../components-controls-and-feedback/action-bar-and-progress.md#folder-plan-bar) says when the list was cut.

### Plan header

| | Folder | Selection |
|---|---|---|
| Name | The folder's name | "{count} files" |
| First fact | "Folder" | "Selection" |
| Title of Adjust | "Settings for this folder" | "Settings for these files" |

- The header shows the folder icon, the name and the facts: the first fact, "{count} files", the total size, "{count} to convert" and, when any file is left out, "{count} skipped".
- After the run "{count} to convert" is gone, because the bar says what was converted. The skipped files are then as many as the bar counts.
- The More menu adds Show every file and Hide every file before Remove from the list.
- A plan has no Inspect and no Open with.

### Saving switches

Adjust adds switches to the Saving group. Each is a `role=switch` labeled by its name and described by its help line:

- Keep subfolders: "Writes each result in the same subfolder as its original." It is on by default. It shows only for a folder, not a selection, that is saved to a chosen folder when some files sit in subfolders. The plan line gains "Subfolders kept" or, when off, "One flat folder".
- [One PDF for all pictures](#one-pdf-for-all-pictures), with its switch for every frame.

### Show in folder

After a run that wrote a file, the bar has Show in folder, also when some files failed or the run was stopped:

| Results | Show in folder |
|---|---|
| In a chosen folder | Opens that folder (`open_output_path`) |
| Next to their originals, all in one folder | Shows the first written file in its folder (`reveal_output_path`) |
| Spread over subfolders | Is not drawn, because the results have no single place to show |

The run keeps its [settings](../components-controls-and-feedback/action-bar-and-progress.md#settings-of-a-folder), its folder and its If it exists rule. A later change of Save to therefore changes none of these:

- the place the bar names
- what Show in folder opens
- where Convert the rest and a retry write

When kept results lie elsewhere than the new ones, the bar names no place, and Show in folder is drawn only when every written file is in one folder.

### Plan table

`div.plan__table[role=region]`, named "Plan for {name}", holds one table with the columns Kind, Files, Size and Becomes (Result once it runs). Its layout is fixed, so a long choice never widens the table at 560px or right to left.

Columns and their widths:

- The Kind column takes 34% of the stage, 26rem at most, and Becomes takes what is left, so the columns stay together at the start of a wide window.
- A select is 20rem wide, or as wide as its column. Open alone moves under it when both do not fit.
- A file's select says "Same as the others ({format})" with the format's short name, in full from 700px on. At 560px only Delimited text, MessagePack and Plain text end in an ellipsis.
- The Size column hides when the stage is 720px wide or less.
- A file's name spans the Kind and Files columns.

In a stage of 520px or less:

- The last column takes 46%, so at 320px (400% zoom) a file name keeps at least 12 characters' width and no button is cut.
- A kind's name stands on a line of its own across the Kind and Files columns, without its icon. The line above it holds the checkbox, the disclosure, the count and the choice or result. At 320px every kind therefore has its name, and no word of it is broken.

Names:

- A name or a path that has no room wraps, and none is cut. The same goes for a kind's name.
- "1 set on its own" follows the kind's name in the same text, so a short line breaks between words and never inside one.
- The heading "Kind" goes under its checkbox when it has no room beside it.
- A direction control in a name is drawn as text (`<U+202E>`), here and in the failed files.

The table has no frame and no line between rows, like the data table. One `--border` rule under its header is all. The failed files and a [run of sheets](#fan-out-runs) follow the same rule. Place says what belongs together, also in a contrast theme:

- The first column's text starts 28px in, under the name and the facts of the stage header. Only a checkbox and the mark of a failed file hang before it.
- An open kind's files start under its name, before Convert and after, so nothing moves when the run starts.
- 8px more space stands above the first skipped kind and above the kind after an open one.
- A finished file's name stands on the first line of its result.
- In a stage of 520px or less the text starts 8px in, and a file 16px.

A caption under the table ("Choose what each kind becomes…") is there only while the plan is ready. From the start of the run, the bar says that the originals are unchanged.

### Kind rows

There is one row per input format, most files first. It holds:

- a disclosure ("Show the {count} files")
- the family icon at 16px
- "{format} tables", or the word for pictures, documents, presentations, audio files, videos, subtitles, archives, fonts or 3D models
- the file count and the size
- the select "What {kind} become"

The select offers the format's targets with a beta route marked, but never the format itself, and Skip last. Its first choice is the remembered route, or else the stable default.

The row header is named by "{format} tables" and its "{count} set on its own" (`aria-labelledby`), not by its checkbox and disclosure. Before the run, a kind opens by itself only when it is the only kind and has at most 12 files.

### File rows

- An open kind lists up to 200 files by their path in the folder (left to right), then "and {count} more".
- A selection lists each file by its name. When two files share a name, each also shows its parent folder's name, muted (`.plan__parent`).
- Each file has the select "What {name} becomes", with "Same as the others ({target})", the targets and Skip, and the button Open alone, which opens that file as its own conversion.
- A file set on its own carries a dot named "Set for this file", which is also its tooltip, and its kind says "{count} set on its own".
- The row header is named by the path, the parent folder when shown and that dot, not by its checkbox. Its IDs are built from the row number, because a path can hold spaces.

### Skipped rows

Skipped rows stand below the other kinds and have no select:

- Each format that Iqleb refuses by name has a row with "Skipped." and the refusal sentence.
- Other files comes last, with "Skipped: open to see why". When it is open, each file says "Not a format Iqleb reads", "No file extension", "Not a regular file" or "This folder couldn’t be read". Its header is named by the words "Other files", not by its disclosure.

### Ticking files

While the plan is ready, the Kind heading carries the checkbox "Select every file", each kind row "Select all {kind}" and each file row "Select {name}". Skipped rows have none.

- The heading and a kind report `aria-checked="mixed"` while only part of their files are ticked. A mixed box ticks all of them.
- The column header is still named "Kind".
- Any ticked file shows the [bulk row](../components-controls-and-feedback/action-bar-and-progress.md#folder-plan-bar).
- Ticks are cleared when the plan runs. The running, done and stopped faces have no checkbox.

### Running and results

Once the plan runs, the selects give way to a status. It wraps onto more lines instead of being cut, like the reason of a skipped row.

| Row | State | Text |
|---|---|---|
| Kind | Running, or ended without a failure | "{done} of {total} · {target}", with "mixed" when its files go to different targets |
| Kind | Ended with failures | "{done} of {total} converted, {count} failed" |
| File | Before its turn | "Waiting · {target}" |
| File | Underway | "Converting to {target}" |
| File | Written | The [written file](#fan-out-runs) |
| File | Failed | The error title; its sentence stands under [Failed files](#failed-files) |
| File | Canceled before it was written | Stopped |
| One PDF | Other files are left | "Waiting · PDF" |
| One PDF | It is the last one left | "Converting to PDF" |
| One PDF | Failed | The error title and its sentence, because One PDF is no file of the plan |
| One PDF | Cancel came before it was written | Stopped, and no PDF is left |

The engine runs several files at once. A file is underway from its `plan-file-started` event until its outcome arrives. The One PDF row has no start event. `plan-file-started` and `batch-file-done` share one queue and are applied as for a [fan-out run](#fan-out-runs): the first at once, the rest every 250 ms.

A kind with a failure opens itself when the run ends.

Open, Show in folder, Open alone and each fix appear in every row, so they are named by `aria-labelledby` from their own word and the name of their row ("Open alone a.csv", "Open One PDF"). Files that share a name also say their folder ("Try again orders.csv north"), so no two in the list have one name.

### Failed files

A finished or stopped plan with failed files has `div.plan__failed` between the stage header and the table of kinds, on screen and in the reading and Tab order. It is therefore in view at 1024 x 640. Without a failure nothing moves.

Its heading is "{count} files failed", which the [sentence at the end of the run](../motion-and-accessibility/semantics-and-keyboard.md#announcements-and-focus-hand-offs) also says. A canceled file is not a failure. A table follows, with these columns:

| Column | Content |
|---|---|
| File | The crimson mark and the file's path in the folder |
| Converted to | The target |
| Problem | The title of the file's own error, then its one sentence, muted |
| Fix | One fix, drawn as a link |

The fix is the first that applies:

| Fix | When | What it does |
|---|---|---|
| Try again | The error kind can be tried again, or is `internal`, whose sentence asks for it | Runs `convert_plan` for that file alone |
| Choose another format | The file's kind has another target and the plan lists the file | Returns to the ready plan with that kind open, every choice kept and focus on "What {name} becomes" |
| Open alone | Otherwise | Opens the file as its own conversion |

- Focus moves to the first fix when the table appears, unless a panel, the search or the terminal has it.
- The kinds that failed open in the same render. Nothing above the fix grows, so it stays inside the visible area.
- Cells wrap a long word rather than cut it.
- In a stage of 520px or less a row is a block: the name with the target at its end, then the problem and the fix on lines of their own. Each therefore has the full width at 320px (400% zoom). The column heads are then only for a screen reader.

### What a file lost

Under the result of a written file, and of the One PDF row, stands the [What changed line](../components-controls-and-feedback/action-bar-and-progress.md#action-bar) of a finished single file: the same titles and sentences, one entry per kind, losses first, "+N" for the others.

- The text wraps in the cell.
- It also says how a text file was read (its code page, its separator, "This may not be a table"), because a folder shows no notice before it runs.
- It leaves out the one sentence that points at the preview table.
- A kind does not open itself for a loss. The [bar](../components-controls-and-feedback/action-bar-and-progress.md#folder-plan-bar) counts the files that lost something and lists every change.

### Results kept

- Choose another format keeps the files already converted. Back on the ready plan, Convert writes only the files whose target changed or that did not convert, and the facts and Convert count only those. The notice token says "{count} files already converted are kept".
- Change and convert again converts every file again.
- A retry's outcomes merge back by file, also when the file's target changed between runs.

## Fan-out runs

Converting All sheets, every frame, every slide or every member of one file keeps one surface for the whole run, a `section.panel.filestage`. From top to bottom it holds:

- the [stage header](../layout-and-screens/workspace-stage-and-screens.md#file-stage) of the open file
- the folder plan's table (`div.plan__table.fanout`)
- a stage caption
- the [action bar](../components-controls-and-feedback/action-bar-and-progress.md#fan-out-bar)

It draws no notice box.

### Run columns

- The first column is named after what the file holds: Sheet, Table (SQLite and HTML tables), Frame, Slide or Font. The second is Result.
- The first column takes 40% of the width, or 48% in a window of 480px or less, where button text may wrap. This keeps at least 12ch for a name at 320px.
- A name wraps and is never cut.

### Run rows

There is one `tr.fanout__row[data-status]` per sheet, table, frame, slide or font, in file order, from the first moment of the run.

| Row | Shows |
|---|---|
| No outcome yet | "In progress" |
| Done | The written file, at once also when the row ends during the run |
| Failed | The error title in `--danger-text` and its sentence |
| Canceled, also a slide or font whose file Cancel removed | "Not converted" |
| Skipped: a blank sheet that all-sheets conversion left out | "Skipped" and the engine's reason |

The sentence at the end, "1 of 2 sheets converted", leaves the skipped ones out of its total, as the Conversions list does.

The written file is drawn here and in a folder plan in the same way:

- It shows the output's name, wrapped and never cut, its size, its page count when it is a document in a fan-out run, and the buttons Open and Show in folder.
- The tooltip and `aria-description` of Show in folder name the whole folder, because the bar may shorten it.
- The two buttons are named by `aria-labelledby` from their own word and the row's name ("Open Q1"), so every button in the list has its own name.
- `span.plan__acts` keeps the two together at the end of the row. In a stage under 640px they stand on a line of their own under the first word of the name.

### Findings and caption

Under the result, a row lists its own messages as the notice list the bar's popover uses, and its facts. A row has no preview, so its sentence about a column read as text does not send the reader to marks in a table ([Notices and messages](../components-controls-and-feedback/controls-and-notices.md#notices-and-messages)).

The caption is "One file per sheet, written next to the workbook", with the words of each kind. It is left out when the outputs go to another folder, which the run keeps from its start, and when the run wrote nothing. Under this table and the folder plan's, a caption starts at the first column's text, because neither has a row-number column.

### Updates during a run

The first `batch-file-done` event is applied at once, and the rest are gathered into one update every 250 ms. Each row is memoized on its own fields, so an event re-renders only the rows it changed, and the cost stays proportional to the work.

### Long runs

A run writes up to 10,000 files. A file with more sheets, tables, frames, slides or fonts is refused before the run writes anything. Up to 200 rows, every row is rendered. Above that, rendering cost does not grow with the row count:

- Only the rows within 800px of the scroll viewport of `main.app` are rendered, plus the first and last row that has Open and Show in folder.
- `tr.fanout__gap[aria-hidden]` spacers stand in for the rest. Their height is the sum of the rows they replace: the measured height of a row that was rendered before, and 27px, just under the smallest row, for any other.
- The scroll position of the first visible row is kept when the window of rendered rows moves.
- The table carries `aria-rowcount` and each rendered row `aria-rowindex`, so assistive technology announces its place among all the rows.
- The table clips instead of hiding its overflow, so `main.app` stays the scroll container.
- The row that holds focus stays rendered, as do the next and previous row that has actions. Tab therefore moves through every Open and Show in folder in turn, however far apart the rows are.
- Find in page and a screen reader's browse mode see only the rendered rows.

## Implementation

| Part | Source |
|---|---|
| Pages on paper | `PagesOnPaper` (`src/components/stage/PagesOnPaper.tsx`) with `paperScale` and `pageLabel`; `usePdfPagePlan` and `PAGE_PLAN_DEBOUNCE_MS` (`src/hooks/usePdfPagePlan.ts`) |
| PDF options | `PdfOptions` (`src/components/options/PdfOptions.tsx`); `MAX_PDF_MARGIN_MM` (`src/ipc.generated.ts`), `clampPdfMargin` (`src/formats.ts`), `framesNeedOption` (`src/messages.ts`) |
| Page count of a table | `usePdfPageEstimate` (`src/hooks/usePdfPageEstimate.ts`) |
| Audio options | `AudioOptions` (`src/components/options/AudioOptions.tsx`); `audioControlsFor` (`src/formats.ts`), `audioControlsIn` (`src/components/plan/model.ts`) |
| Folder plan | `src/components/plan/`, `useFolderPlan` (`src/hooks/useFolderPlan.ts`). The `plan` phase holds `values`, `saving` and `savedTo` of the run, and the pictures of One PDF in `together`, compared with `document.pages` of the outcome. `offersEveryFrame`, `leftOut` and `fileCount` are in `src/components/plan/model.ts` |
| Names, failures and losses of a file | `displayName` (`src/names.ts`); `failureMessage` (`src/messages.ts`), with the kinds of Try again in `RECOVERY_KINDS.retry` (`src/components/bar/ErrorNotice.tsx`); `outcomeChanges` (`src/beforeConvert.ts`) |
| Fan-out run | `FanoutRun` with `FanoutRow` (`src/components/stage/FanoutRun.tsx`), `WindowedRows` (`src/components/stage/WindowedRows.tsx`), `WrittenFile` (`src/components/stage/WrittenFile.tsx`); `batchRowMessages` and `backgroundFacts` (`src/messages.ts`); `saveTo` of the phase; `useConversion` (`src/hooks/useConversion.ts`) |

gui-smoke checks at 560 x 480 and 512 x 320 that the first fix of the failed files is inside the visible area.
