# Action bar, progress, folder plan bar, and refusals

This page describes the action bar at the bottom of a file stage in each of its states, the progress track, the bars of a fan-out run and a folder plan, and what Iqleb shows when it refuses a file or a target. It is part of [Components: controls, notices, progress and meta](../components-controls-and-feedback.md).

## Progress

| Part | Look and behavior |
|---|---|
| `.progress__track` | 4px, pill-shaped, filled with `--v8-track`. It carries `role="progressbar"`, an `aria-label`, `aria-valuemin="0"`, `aria-valuemax="100"`, and `aria-valuenow` when the percentage is known |
| `.progress__fill` | Filled with `--progress-fill`. Its `inline-size` is set through the CSSOM and animates over `--dur-3` |
| `.progress__fill--indeterminate` | A 35% slice that slides across, without `aria-valuenow` |

In forced-colors mode the track gets a 1px `CanvasText` border and the fill keeps a `Highlight` background (`forced-color-adjust: none`), so progress stays visible.

- For a single file, the [converting face](#converting) of the action bar holds the track. The bar shows the highest percentage seen in the operation, so it never moves back ([Size and time](planning-settings-and-terminal.md#size-and-time)).
- A [folder plan](#folder-plan-bar) and a [fan-out run](#fan-out-bar) write several outputs and use the same converting face. The track shows the share of files that have ended.

## Action bar

One bar stands at the bottom of a file stage: `div.bar[role=group]`, named "Conversion", with the current face in `data-face`. It is a column of `div.bar__row` lines on `--v8-win` under a 1px `--v8-line` edge.

- The bar has 44px start padding, so its text lines up with the file name above. The plan line of a folder, which has no target button before it, lines up with it too, and its hover ground hangs 8px to the start.
- A row fades in over `--dur-fade` (`bar-in`) when a face replaces another.
- A button in the bar is 32px high with 12px inline padding.
- [Docked action bar](../layout-and-screens/workspace-stage-and-screens.md#docked-action-bar) says where the bar sticks.

### Faces

| Face | `data-face` | First row | Second row |
|---|---|---|---|
| [Ready](#ready) | `ready` | "Convert to", the target list and the plan line; at the end the estimate, when there is one, and Convert (primary) | Only while the file is read again: "Reading orders.csv…" |
| Stopped | `stopped` | The ready row | `p.bar__note`: "Stopped. No new file was saved; the original is unchanged.", then Convert again (ghost, small) at the end |
| [Question](#the-question) | `question` | "Too many rows for Excel" with the row count, what a sheet holds and the number of sheets | "No new file has been saved yet.", then the answers |
| [Converting](#converting) | `converting` | "Converting to Parquet", the progress track, `p.bar__figures` ("58% · about 40 seconds left") and Cancel | The engine's detail when it reports one ("Reading row 1,200", pages for a PDF), then "The Parquet file appears when it’s complete. Cancel leaves nothing behind." |
| [Checking](#checking) | `converting` | "Checking the file…", a track without a value, no figures, and Cancel, which is `aria-disabled` | "The new file is saved and is being read back. The original is unchanged." |
| [Done](#done) | `done` | Green circle-check, "Converted to Parquet", the Beta mark after a [Beta route](../../reference/beta-routes.md), the folder and the duration (`p.bar__res`), Open, and Show in folder (primary, folder-open icon) | The [proof row](#proof-row), then Copy summary, Convert again and Convert another (ghost, small) at the end |
| [Failed](#failed) | `failed` | Crimson circle-x, `div.bar__failure[role=alert]` with the title and one sentence, then the buttons that apply | "No new file was saved; the original is unchanged.", or where the file was kept. Nothing when no conversion failed, as after a refused copy, Open or Show in folder |
| [Excel refusal](#excel-refusal) | `failed` | Crimson circle-x, `div.bar__refused[role=alert]` holding "Couldn’t convert to XLSX" and `p#error-text.bar__res` with the fact and the limit, so a screen reader hears why it failed, and "Read every column as text" at the end where it fixes the refusal | "No new file was saved; the original is unchanged.", then "Choose another format" |

### Ready

The target is the [target list](planning-settings-and-terminal.md#target-list), and the words beside it are the [plan line](planning-settings-and-terminal.md#plan-line-and-adjust). The estimate is absent when there is none or no target is chosen.

A Convert that cannot run stays focusable: it has `aria-disabled="true"`, ignores the click, and gives the reason in a tooltip and in `aria-description`. It is drawn as an outline: transparent, a `--v8-btn-edge` border and `--v8-icon-dim` text at full opacity.

| Situation | Reason |
|---|---|
| The file is read again | "Waiting for the first rows"; the button is also `aria-busy` |
| No target is chosen, or the target is the file's own format | "Choose a format first" |
| The plan of a video for a video target refuses | The refusal's title |
| A [split into sheets](#split-preview) cannot run | The reason the split gives |
| Another conversion runs | A text that names that conversion |

While another conversion runs, every other button that would start a conversion waits in the same way: Convert again, Try again, Read every column as text, Convert the rest and Try the failed files again.

With notices, Convert is described by the notice token (`aria-describedby="notice-token"`). Otherwise it is described by the status line of a video plan while that plan is being checked.

### Converting

- The track is `role="progressbar"` named "Converting orders.csv", with `aria-valuemin="0"`, `aria-valuemax="100"` and `aria-valuenow` once a percentage is known.
- The figures are plain text: the percentage, then the time left once there is one.
- A screen reader hears 25, 50 and 75 percent from the [shell's region](../motion-and-accessibility/semantics-and-keyboard.md#announcements-and-focus-hand-offs).
- "Reading row {n}" shows only when the engine reports rows.
- Cancel is an outlined button with the tooltip and `aria-description` "Stops and removes the unfinished file. The original is untouched." A [run that writes several files](#cancel-in-a-run-of-several-files) has its own text. Once pressed, the button reads "Cancelling…" and is `aria-disabled`.

### Checking

A table is saved first and then read back to compare its rows and columns ([proof](../../architecture/desktop-ipc/planning-and-conversion.md#convert-outcome-proof)). The host sends that step as the `checking` stage of `convert-progress`; the window never guesses it from the percentage.

- Cancel stays where it was, with the focus on it, but the button and Esc do nothing: the new file is already in place, and the engine's comparison cannot be stopped. The tooltip and `aria-description` of Cancel are the note in the second row.
- The shell's region says "Checking the file…" once. The status line reads "Checking", with the note as its tooltip.
- The checks an engine makes before it saves, such as the structure of a document or the pixels of a picture, run inside the conversion and report no step. The bar goes on saying "Converting to…" during them.

### Pointer guard

Cancel takes the place Convert had, Open and Show in folder take the place of Cancel, and Convert takes it back after a stop. A guard keeps the second click of a double-click from landing on the new button:

| Time since the button appeared | A pointer click |
|---|---|
| Under 500 ms | Is ignored |
| From 500 ms to one second | Counts, also as a second click, because the guard may have ignored the first one: somebody who presses Cancel again and again is heard |
| From one second on | Counts, except the second click of a double-click (`event.detail` 2), because what the first click brought can have moved the button under the pointer |

- The Dismiss of a message in the bar has the guard too.
- A keyboard click (`event.detail` 0) and Esc act at once.
- Cancel ignores a repeated `keydown` (`event.repeat`), so the Enter held to start a conversion cannot cancel it when focus moves to Cancel.

### Done

The title names the format. The file name is in the stage header, which now shows the written file with "input → output" and the change in size. After a Beta route the title is followed by the mark "Beta", 12px at weight 500 in `--v8-mut` on `--v8-fill`.

#### Folder and duration

`p.bar__res` holds "Saved in" and the folder in `--v8-tx` at weight 500, then the duration in `--v8-mut` after a `--v8-faint` "·". In a stage under 860px wide they get a line of their own under the first row.

- The folder is the one that holds the result. For a stored run with several results it is [the one that holds them all](../layout-and-screens/shell-and-frame.md#conversions-list), and the face has no Open.
- The folder is written as it is on disk (backslashes on Windows), in `span.bar__path[dir=ltr]` in the mono face. It is cut from the start when it is longer than 48 characters ("…/Projects/2026/Exports").
- While the folder is shortened or has no room, it is a Tab stop and its tooltip holds the whole folder. The same holds after a fan-out run and after a folder plan.

#### Open and Show in folder

Show in folder carries the whole path in its tooltip and `aria-description`:

| System | Button | Tooltip |
|---|---|---|
| Windows | "Show in folder" | "Opens C:\path\to\Documents with orders.parquet selected" |
| Linux, where the file manager may not select the file | "Show in folder" | "Opens /path/to/Documents in your file manager" |
| macOS | "Show in Finder", on every button that shows a file where it lies | "Opens /path/to/Documents in Finder with orders.parquet selected" |

When either button fails, a row above them shows the whole message at every width, and Dismiss. The face stays. The bar stands at the bottom of the stage and grows upwards, so the message comes above the buttons and the pressed button stays under the pointer. In a window so small that the bar moves with the page, another button can come there, and the [pointer guard](#pointer-guard) ignores the second click.

In the failed face, a refused Show in folder is said in the second row, in place of where the file was kept.

#### Convert again

The `convertAgain` shortcut ([Keyboard](../motion-and-accessibility/semantics-and-keyboard.md#keyboard-shortcuts)) and the button do the same. While another conversion runs, the button waits like Convert and says for which one.

| Where | What it does |
|---|---|
| Done face | Opens a new conversion with the same file, sheet and reading options, takes the current output settings and starts it. The finished one stays in the Conversions list |
| Stopped and failed faces | Runs the open file again in place |
| A past row, on its done face, or beside Start over on a stopped, failed or missing-result row | Opens the row's source as a new conversion with the row's target and the current settings for that route. It starts once the file is read with the column types that target calls for |

The tooltip and `aria-description` of the button are "Converts this file again with your current settings", unless the button waits. In the failed face it has neither until it waits.

A past row offers the button when it is a row of one file and not a sheet, frame, slide, member or combined run (no `mode` option in its history; every sheet or page in one PDF counts as combined).

History keeps options as display text only. It keeps no sheet, no encoding and no part of a video, so a past file that needs such a choice opens ready and waits for Convert:

- a workbook with several sheets;
- a text that fits two encodings;
- a video;
- a sound kept in its own format;
- a `.fwf` or `.dat` file, which first asks for its column layout, because history does not keep the layout.

A start that was asked for and did not happen, because another format or row was chosen meanwhile, is dropped. A source that is gone ends in the usual error on the start screen and starts nothing. For a `.fwf` or `.dat` file the error comes once the layout is entered, on that file's own screen.

#### Copy summary

Copy summary is a ghost button with the copy icon. Its tooltip and `aria-description` follow the route:

| Result | Tooltip |
|---|---|
| Table | "Copies the file, rows, size, time, options and version" |
| Checked document | "Copies the file, pages, size, time, checks and version" |
| Unchecked document | "Copies the file, pages, size, time, options and version" |
| Recording | "Copies the file, duration, size, time, options and version" |
| Nothing was counted | "Copies the file, size, time, options and version", with "checks" for "options" when a document was checked |

The summary is in the app language and holds:

- the result and what it was made from: its original, the folder of a stored folder run, or the number of files joined into it;
- what was written, with the sizes, the duration, and "the older file was replaced" when it was;
- the check;
- the options the file was written with;
- the version.

The summary holds no folder path, because it is pasted to other people and a path often contains the user's name.

For 1.4 s after a copy the label reads "Copied". Both labels sit in one grid cell (`span.bar__swap`), so the button keeps its width, and a hidden `role=status` announces "Copied".

When every way to copy is refused, the face claims no copy. It adds a row above its buttons, `div.bar__manual`: "Couldn’t copy to the clipboard. The summary is selected below, ready to copy." (`role=alert`) over a read-only field with one row for each line of the summary, focused and selected. The field is named by that line through `aria-labelledby`, because a `label` is not allowed to hold an alert. The line names no key, because the app prints no shortcut.

### Proof row

`p.bar__proof[data-proof]` stands in the meta type, with its parts separated by a `--v8-faint` "·". The parts, in order:

1. What was written, in `--v8-tx` (`span[data-written]`): "All 1,200 rows written", "All 12 pages written", or "11 of 12 pages written" when a scanned page was left out. A recording whose length was read back from the new file says "All 1:04:31 written", in the clock form of the header. The part is left out when nothing was counted.
2. "{n} to look at": the number of notices on the done face, including losses stated before converting. It is left out when there are none, because the app cannot promise that there are no problems.
3. The claim, described below.
4. "the older file was replaced", when `ConvertOutcome.replaced` says so.
5. "the original is unchanged", or "the originals are unchanged" for a stored run of several files.

The first row keeps "Saved in" whether or not an older file was replaced, so the folder is never pushed out of view.

The claim comes from the outcome's `verification` and the target:

| `verification` | Target | Claim |
|---|---|---|
| `counts` | Any | "rows and columns checked by reading the file back" |
| `values` | Any | "every value checked by reading the file back" |
| `sample-exact` | Any | "every pixel checked by reading the file back" |
| `structural` | Image | "size checked by reading the file back" |
| `structural` | DOCX | "text and tables checked by reading the file back" |
| `structural` | Markdown | "text and structure checked by reading the file back" |

A stored run with several results says only "every result checked by reading it back", without the list below. A route without a check has no claim, and its `data-proof` is `none`.

#### What the check covers

The claim is a button drawn as an underlined link (`button.bar__claim`, with `aria-expanded`, and `aria-controls` while the list is open). On hover the underline takes the text color. While the list is closed, the tooltip and `aria-description` are "Show what the check covers".

The button opens `div.bar__checks[role=list]`, named "What the check covers", between the first row and the proof row. The list is closed when the face appears.

- Each thing checked is one `role=listitem`: a check icon, a title at weight 500 in a 232px column, and one sentence, which stands under the title when the stage is under 480px wide. Rows sit on an 18px line in every language.
- The last item, "Not checked", has the info icon and says what the check leaves out.
- A pixel-exact picture check lists the file opening, the size, every pixel and the color profile, as the engine compares them. Its "Not checked" row names the details stored beside the picture (camera, date), which the engine does not compare.

### Read-back preview

When a conversion finishes, the window reads the new file and the stage shows that reading (`section.filestage[data-readback=file]`). The header carries the result's facts and "from orders.csv, 2.0 KB".

| Result | Preview | Caption |
|---|---|---|
| Table | The table region, named "First rows of orders.parquet, read back from the file" | "First 10 rows, read back from the file" |
| Document | The document. The header adds its table and picture counts ("5 tables", "3 pictures") | "Text and tables, read back from the file", and "pictures are counted, not shown" when it holds pictures |
| Image | The picture | "The picture, read back from the file" |
| Recording | `table.grid`, with one row each for the codec, sample rate, bit depth, channels and tag fields | "From the new file’s header" |
| Cannot be read back | The preview of the original (`data-readback=original`) | "The original, as it was read" |

While the reading runs, the stage shows `p[data-checking]` "Checking the file…" in place of a preview, so no row of the original stands under the Done header. That reading is for the preview; the check of a table is the [Checking](#checking) face before it.

### Failed

The title and sentence are the same words the error box would use. The sentence wraps, so it is whole at every width. The bar is not tinted; the mark and the words carry the failure.

The buttons, in order, each only where it applies:

1. The notice token, when there are notices.
2. Show in folder, when the file was kept.
3. Try again, for a kind of failure that a second run can pass. Any other failure that kept its published file has Convert again (ghost) in its place. All other failures have neither.
4. The offer to [ask about a newer version](#asking-about-a-newer-version), for a missing capability.
5. Dismiss, which returns to the ready face and focuses Convert.

Try again is offered for these error kinds:

- a file that could not be read or written: `io`, `read-failed`, `write-failed`, `output-missing`;
- an output name that could not be found or reserved: `output-name-exhausted`, `output-reservation-failed`;
- too little memory: `needs-memory`;
- a check of the new file that failed: `verify-mismatch`, `verify-image-mismatch`, `verify-read-failed`;
- other work that is still running: `operation-in-progress`, `conversion-running`.

When the error carries `publishedPath`, the check ran after the file was saved:

- The title is "The file was written, but the check found a difference", or "The file was written, but it could not be checked" when the new file could not be read back.
- The second row names the whole folder where the file was kept, on as many lines as it needs.
- Show in folder reveals the file.

### What changed line

What changed is a passive line above the state row of the done face: `div.nline[role=note]` named "What changed", with one `div.nline__row`. It is not a button and opens nothing. A written file of a [folder plan](../components-data-and-previews/pdf-options-and-batches.md#folder-plan) has the same line under its result.

What it says:

- It repeats the losses said before converting in the past tense ("Page 4 was written as a picture"), then what only the conversion found. Losses come first.
- Notes said before converting that are not losses are not repeated.
- The further lines of a notice, for example each scanned page, are not repeated here; the reading view marks those pages.
- The line is absent when there is nothing to say.
- With more than one entry, the first row ends in a "+N" button (`aria-expanded`, named "2 more changes", with the number it shows in every language) that shows the others as further rows. The design canvas draws one entry only, so this toggle is an addition to it.

How it looks:

- The row is at least 28px high with an 8px gap. A longer text wraps under itself, and the icon stays beside its first line.
- A long word breaks with `overflow-wrap: break-word`. With `anywhere`, WebKitGTK measures the words a few pixels too narrow and puts the last one on a second line beside free room.
- The 16px icon hangs in the bar's gutter (`margin-inline: -26px 2px`): alert-triangle in `--v8-warn-mark` for a loss, info-circle in `--v8-mut` for a note.
- `p.nline__text` holds a visually hidden "Changed: ", the title at weight 500 in `--v8-tx`, and the detail in `--v8-mut` after a `--v8-faint` "·".

### Focus in the bar

Each face uses `data-focus` to mark the control that takes focus when the screen changes ([Focus](../motion-and-accessibility/motion-contrast-and-focus.md#focus)):

| `data-focus` | Control |
|---|---|
| `file` | Convert, or the target list while no target is chosen |
| `file` | In the failed face: Try again. Without it, "Choose a folder…" for a [refused output folder](#refused-output-folder), and Dismiss otherwise |
| `file` | In the Excel refusal: Read every column as text. Without it, Choose another format |
| `file` | In the question: Continue on more sheets. Without it, Choose another format |
| `progress` | Cancel |
| `done` | Show in folder. After a fan-out run, Convert another. After a folder plan, its primary button: Convert another, Try the failed files again or Convert the rest |

## Excel refusal

The Excel refusal face replaces the failed face for the four refusals an XLSX target can give. Its two sentences are built from the error's fields, never from the engine's message. Any other kind keeps the ordinary failed face.

| Kind | Fact | Limit | Marked in the table | Read every column as text |
|---|---|---|---|---|
| `excel-date-out-of-range` | "Column “born” holds 1899-12-30" | "Excel dates start at 1900-01-01", "Excel dates end at 9999-12-31" for a year past 9999, or "Excel can’t hold a time of day alone" | The column and each sampled cell that holds the value | Offered |
| `excel-row-limit` | "At least 1,048,576 rows", or the exact count | "A sheet holds 1,048,575 rows under its header row" | Nothing | Not offered |
| `excel-cell-length` | "Column “notes” holds 40,000 characters on line 14" for a text file and "in row 12" for any other, or "A column name holds 33,000 characters" | "An Excel cell holds 32,767 characters" | The column, unless the header itself is too long | Not offered |
| `excel-column-limit` | "20,000 columns" | "An Excel sheet holds 16,384 columns" | Nothing | Not offered |

A timestamp on 1899-12-31, as in a Parquet file that stores a time of day that way, is named as a time of day, and the fact shows the time without that date.

The marks are described under [Data table](../components-data-and-previews/data-table-and-outline.md#data-table). The stage is named "Conversion of {name}, failed".

### Actions of the refusal

The face has no Try again and no Dismiss: the same file and target would be refused again, and each of its actions leaves the refusal.

Read every column as text (`[data-read-as-text]`) shows only when all of these hold:

- The refusal is the date refusal, because text is the one reading under which every date is written as it is spelled. The row, cell-length and column refusals do not offer the button, because a sheet's limits do not depend on the column types.
- The types of the input are guessed.
- The box "Read every column as text" is off.

The button reads the file again with every column as text and then starts the conversion again. It counts as touching the box. Its description is "Reads {name} again with every column as text, so each value is kept exactly as written".

Choose another format always shows. It is the target list in its quiet form: without the "Convert to" label, with the given words in place of a target name, and with `data-quiet` on the button. The list leaves out the refused format. Choosing a format sets the target and clears the refusal, so the ready face returns. For the date and row refusals the tooltip names formats without the limit.

### Layout of the refusal

- In a stage under 860px wide the fact and the limit start on a line of their own under the heading (`.bar__refused > .bar__res`).
- No date in them breaks in two at a hyphen, and they are never cut or drawn over each other. The done face's result differs: it stays on one line and is cut, with its whole folder in a tooltip.
- The mark and the heading stand level at every width, and so does the button where the row has room for it. From 860px of stage the fact stands level too, also when the limit takes a second line.
- In a stage that is narrower than its words the button wraps them, so it never leaves the bar.

## Too many rows for one sheet

A question takes the place of the ready face when Convert is pressed for a table that does not fit one Excel sheet, or may not. Nothing has started: the file stays ready and no run is recorded.

The question belongs to the conversion of one file to one sheet. A run of all sheets, a chosen [split](#split-preview) and a folder plan never ask it. Without a split, a table that is too long fails with the row refusal of the [Excel refusal](#excel-refusal) table.

### Counting the rows

When the row count is already known, nothing is counted: the question appears at once, or the conversion starts. An uncompressed CSV, TSV, PSV, fixed-width or JSON Lines file of at most 1,048,575 bytes is not counted either, because it cannot hold too many rows. Any other table is counted first. Meanwhile the converting face shows "Counting rows", the row it has reached and Cancel.

- A table that fits starts by itself afterward.
- A count that fails starts the conversion too, which then gives the reason.
- Changing the file, the target or a setting that changes how the table is read drops the count.

### The question

The face is `data-face="question"`. An alert gives the row count, what a sheet holds and, up to 200 sheets, the number of sheets the table fits on.

| Button | What it does |
|---|---|
| Cancel (Escape) | Leaves the question |
| Choose another format | Opens the quiet target list |
| Split by a column | Goes back to the ready face with the preview open and the focus on its select |
| Continue on more sheets (primary, takes the focus) | Starts the conversion with a new sheet when one is full. After a drop that converts by itself it still keeps an existing file |

A table that needs more than 200 sheets even so is offered only Cancel and Choose another format.

### Split preview

While a split is chosen, the stage shows its preview:

- the select;
- a line with the number of sheets and rows;
- the list of sheets with their rows, where a sheet that goes on from the one before says "continued". The list scrolls and is a Tab stop.

A refusal stands under the select and is its description:

- Too many sheets, or no column chosen, holds Convert, with the reason in its tooltip.
- A table that no longer has the chosen column waits for a new one.
- Any other refusal is left to the conversion.

While a split is chosen, the notice "Too many rows for Excel" is not shown.

## Fan-out bar

A [fan-out run](../components-data-and-previews/pdf-options-and-batches.md#fan-out-runs) ends in the same `div.bar`:

| State | `data-face` | First row | Second row |
|---|---|---|---|
| Running | `converting` | "Converting…", the track named "Converting {name}", the percentage and time left, and Cancel | "{done} of {total} processed" · "the original is unchanged" |
| Done | `done` | The check mark, or the warning mark when a row failed, "{done} of {total} sheets converted" (tables, frames, slides, fonts), "Saved in {folder}" and Convert another (primary) | "{count} files written", "{count} older files replaced", "{count} failed" and "{count} skipped" when there are any, "the original is unchanged", and "every result checked by reading it back" when every written file carries a check |
| Stopped | `stopped` | The same without a mark | "Stopped", then as above with "{count} not converted" |
| Failed | `failed` | The crimson mark and the count; no folder, because nothing was written | As for done |

Convert another takes the place of Cancel, so the [pointer guard](#pointer-guard) ignores a pointer click on it for the first half second.

The bar of a fan-out run has no Open, Show in folder, Convert again or Copy summary. Open and Show in folder stand in the row of each [written file](../components-data-and-previews/pdf-options-and-batches.md#fan-out-runs).

### Cancel in a run of several files

Once Cancel is pressed, the button is `aria-disabled` (still focusable, clicks ignored) and reads "Cancelling…" until the run returns.

The host checks for the cancellation before each item starts, so an item already converting finishes. The rest come back as canceled rows ("Not converted"), which count as processed and never as failed. A slide or font whose file is removed counts in the same way.

The tooltip and `aria-description` of Cancel say what happens to the files written, which depends on the run:

| Run | What the host does on Cancel | Text |
|---|---|---|
| A folder plan, every sheet, table or frame, and slides or fonts with "Keep the slides (fonts) already written" on | The written files stay | "Files already converting finish and are kept. The rest are not started." |
| Slides or fonts without that option | Removes every file the run wrote, except one that replaced an older file | "Stops and removes the files this run added. The original is untouched." |
| A folder plan with only its one PDF left | The PDF is one conversion, and its unfinished file is removed | The text of a single file, see [Converting](#converting) |

## Folder plan bar

A [folder plan](../components-data-and-previews/pdf-options-and-batches.md#folder-plan) has the same `div.bar` faces without a Convert to list. The search offers "Convert {count} files" while the plan is ready.

### Before and during the run

The ready face has one row: the plan line, the notice token and "Convert {count} files".

The plan line names, in this order:

1. each [setting that is not at its default](#settings-of-a-folder);
2. "If it exists: Replace", when that is chosen;
3. where results are saved;
4. the targets chosen;
5. "Subfolders kept" or "One flat folder", when Keep subfolders is offered;
6. "One PDF", when One PDF for all pictures is on;
7. "Every frame", when every frame goes into the result.

The plan line is titled "Settings for this folder", or "Settings for these files" for a selection. Its Adjust lists [every setting the run applies](#settings-of-a-folder) and the Saving group with the plan's switches ([Folder plan](../components-data-and-previews/pdf-options-and-batches.md#folder-plan)).

The notice token can hold:

- "{count} files skipped";
- "{count} files set on their own";
- "{count} files already converted are kept", after [Choose another format](../components-data-and-previews/pdf-options-and-batches.md#results-kept) on a failed file;
- "Only the first 2,000 of {total} files are listed", when the list was cut.

When nothing can run, Convert is `aria-disabled` and a second row says "Nothing to convert: every file is skipped.", or "Nothing to convert: this folder has no files." without a table above it.

While the run converts, the bar is the [converting face](#converting) with "Converting {done} of {total}…", the progress of files done and Cancel (pointer guard, Esc). Its second row is "the originals are unchanged".

### After the run

| Face | First row | Second row |
|---|---|---|
| Done | Circle-check, "Converted {done} of {total} files", "Saved next to the originals" or "Saved in" the folder [of that run](../components-data-and-previews/pdf-options-and-batches.md#folder-plan), the run's duration, [Show in folder](../components-data-and-previews/pdf-options-and-batches.md#folder-plan), then Convert another | The proof, then Change and convert again |
| Done, every file left out in the run | "Nothing to convert: every file is skipped." without a mark, a place or a duration, then Convert another | The proof with "{count} skipped", then Change and convert again |
| Done with failures | The warning mark, "Converted {done} of {total} files", where results are saved, the duration, Show in folder by the same rule, then "Try the failed files again" (primary), which converts every failed file with its current target and no canceled or converted one | The proof with "{count} failed", then Change and convert again and Convert another |
| Stopped | "Stopped after {done} of {total} files", where results are saved, the duration, Show in folder by the same rule, then Convert the rest (primary), which converts only the files not started | The proof with "{count} not started", then Change and convert again |
| Output folder refused | The [failed face](#failed) with the refusal, "Choose a folder…" and Dismiss. No failed-files table | "No new file was saved; the original is unchanged." |

The place and the duration are shown only when the run wrote a file.

Change and convert again returns to the ready plan with every choice kept. Convert then converts every file again.

The proof gives these parts in order:

1. "{count} files written";
2. "{count} older files replaced", when "Replace" replaced any;
3. "{count} failed", when some did;
4. "{count} not started" in a stopped run, or "{count} skipped" in any other run that skipped files;
5. "the originals are unchanged";
6. "every result checked by reading it back", only when every written file was verified and the run was not stopped.

### Refused output folder

`output-folder-missing`, `output-folder-not-a-folder` or `output-folder-read-only` fails the whole run before any file.

"Choose a folder…" opens the chooser of the Saving group. A chosen folder becomes Save to, for a retry also the folder of its run, and the face closes.

When the chooser itself failed, the second row says, in place of its usual text, that the folder couldn't be chosen, with what to do. It says so in a `role=status` element that is empty until then, so the failure is said once, by the alert.

### What changed in a folder run

When a written file lost something, every ended face starts with a row of its own, where a finished single file has its [What changed line](#what-changed-line): the [notice token](controls-and-notices.md#notice-token-and-before-you-convert) reading "{count} files lost something".

- The token opens the list of changes, each once with its files, the changes of one kind together and losses first.
- When no file lost anything but something was noted, the token reads the first note.
- The bar grows by this row alone, and a run with nothing to say has none.
- The count and the list cover every result, also the files of a closed kind and those past the 200 rows of an open one.

### Bulk row

While any file is ticked, the ready face starts with the bulk row (`role=group`, "Selected files", each control its own Tab stop) on the selected fill. It holds, in order:

1. "{count} files selected".
2. The select "Convert the selected files to". After its first option "Convert to…" it lists only the targets every ticked kind shares. When they share none, "These kinds share no format: tick one kind to choose one" stands in its place.
3. Skip.
4. "Follow their kind", with the hint "Remove the exception: these files follow the choice for their kind again".
5. Clear selection, which unticks every file and returns focus to "Select every file".

A target equal to a file's kind choice puts the file back under its kind. Each action is announced once: "{n} files set to {format}", "{n} files skipped", "{n} files follow their kind again".

The caption reads "Choose what each kind becomes; open a kind to set a single file, or tick several to set them together" · "nothing runs until you press Convert".

## Settings of a folder

What is sent is what is shown. The app remembers the settings of earlier files, and a folder run applies only those that Adjust lists for the files it converts. It sends the default of every other one.

- A listed setting that is not at its default has the mark [set by hand](planning-settings-and-terminal.md#plan-line-and-adjust), is named on the plan line ("zstd compression", "16,000 Hz") and goes back with Reset.
- A setting that is not listed keeps its value for the next single file.
- On the plan line the set settings come before the place and the targets, because the line is cut from its end and the table names the targets anyway. At their defaults the settings add no words.

| Files to convert | Settings listed |
|---|---|
| Text tables (CSV, TSV, PSV, TXT) | Separator, text encoding, first row, column types |
| Captions | Text encoding |
| Tables to PDF | Page size, margin, orientation, repeated header |
| Pictures to PDF, each alone or all in one | Page size, margin |
| Any to Parquet | Compression, row group size; the zstd level while the compression is zstd |
| Pictures to JPEG | Quality |
| Pictures to PNG | PNG compression |
| Pictures, when every one goes to a format that can keep all pixels | Keep every pixel exactly |
| Sound | The controls that every sound target of the run has: sample rate, channels, FLAC level, AU encoding |
| Videos to a video, M4A or FLAC, except from MPEG-TS and MPEG-PS and from WebM to M4A or FLAC; documents, presentations and emails to DOCX, ODT, EPUB, HTML or PPTX, except from Markdown, AsciiDoc, reStructuredText and plain text | Remove camera and location data |

Quote, escape and comment marks, fixed widths, the size of a drawing, the sheet and the parts belong to one file, so a folder never sends them.

A run sends one choice of column types for all its files. The default is therefore "Every column as text" only when each text table becomes a text table again; as soon as one goes to a format with types, the default is "Detected". A choice that is back at the default, by Reset or by hand, follows the default of the next target.

The run keeps its settings: Convert the rest and a retry send them again, whatever the settings are by then.

## Refusal block

The refusal block takes the place of the start screen when a dropped or opened file has an extension Iqleb knows and does not convert. It is a `section.filestage` named after the file.

The stage header shows the file name, the format and, once it is known, the size. It has the plain file icon, because a format Iqleb does not read has no family. It has no More and no Open with button: the file is not in the Conversions list, and Iqleb opened nothing.

Below the header, centered, is `div.refusal[role=status]`, labeled by its heading, with the reason category in `data-reason`:

- a `file-off` icon;
- the heading "Iqleb doesn’t convert {format}";
- one sentence giving the reason;
- for a format an add-on can convert, a [second sentence](#formats-an-add-on-can-convert);
- one primary button, "Choose another file", which opens the file dialog (`data-focus="start"`);
- where it applies, the offer to [ask about a newer version](#asking-about-a-newer-version).

| `data-reason` | Sentence |
|---|---|
| `patent` | "It isn’t built in because {format} isn’t confirmed free of patent claims." |
| `no-specification` | "It isn’t built in because {format} has no published specification." |
| `no-qualifying-engine` | "It isn’t built in because no reader for {format} meets Iqleb’s rules." |
| `would-edit-content` | "It isn’t built in because turning {format} sensor data into a picture means editing it, which Iqleb never does." |

- Choose another file takes focus when the block appears, or when another refused file replaces the one shown, if no control on screen has it ([Focus](../motion-and-accessibility/motion-contrast-and-focus.md#focus)).
- The status line reads "Can’t convert {name}". A name too long for the line ends in an ellipsis, and the sentence is then a Tab stop whose tooltip shows it whole.
- The blocking error banner is not shown beside the block.
- An `unsupported-input` error of a known format uses the same heading and sentence, so a HEIC file refused beside an open file says why in the box above it too.
- An extension that is not in the list of known formats keeps the error box "Unsupported file type", which names the kinds of file Iqleb reads and points to the format list in Help.

### Formats an add-on can convert

For HEIC and AAC, a second sentence with `data-refusal="missing-addon"` names the command `iqleb addons`: "An add-on that you install yourself can convert {format} from the command line on Linux. The command “iqleb addons” lists and enables add-ons." The block offers no download or link.

No add-on runs on macOS, so there the second sentence says that add-ons are not available. For a HEIC photo it also says to open it in Preview, export it as JPEG and convert that file.

A `missing-addon` error is worded the same way and headed with the refusal's heading, not "Needs an add-on".

## Asking about a newer version

Where Iqleb cannot read something, it offers the [Check for updates](../components-dialogs-and-menus/start-settings-and-help.md#about-page) button and dialog in place: on the refusal block, on the error box, on the failed face of the action bar and once for a whole folder plan. No row of a list carries it.

| What happened | Button |
|---|---|
| A file of an unknown type (`unsupported-input`) | "Check if a newer Iqleb supports .{extension}…", or "Check for updates" when the name has no extension to ask about |
| A refused format with no specification or no qualifying reader, and no add-on | The extension button |
| A compression suffix that is not read, a Parquet or Arrow column that is not converted, a document that uses something not supported, or an unsupported codec, encoding or variant of a picture, a table or a video container | "Check for updates" |
| A folder plan whose skipped files share one extension that can be asked about | The extension button, once, under the table; "Check for updates" for several extensions |
| Anything else: a patent or would-edit-content refusal, an add-on, a disk, permission, read, write, output or option error, a cancellation, `internal` | None |

An unsupported audio or video stream codec shares its error with a damaged file and offers nothing.

The extension is the text after the last dot of the file's name, in lower case. It can be asked about when all of these hold:

- it has 1 to 16 ASCII letters and digits, with at least one letter;
- it is not one Iqleb opens;
- it is not the whole of a name that starts with its only dot.

The dialog shows the address with `&ext=` and that extension, which is exactly what opens. A Microsoft Store copy, or a build without an `updatePageUrl`, offers nothing anywhere, the About page included. The button's words wrap rather than leave the window.

## Implementation

### Source files

| Part | Source |
|---|---|
| Bar and its faces, progress announcements | `src/components/bar/ActionBar.tsx` |
| Waiting buttons | `unlessWaiting` in `src/components/controls/waiting.ts` |
| Pointer guard | `usePointerGuard` and `GUARD_MS` (500 ms) in `src/motion.ts` |
| Estimate | `estimateText` in `src/estimate.ts` |
| Time left | `useTimeLeft` in `src/hooks/useTimeLeft.ts` |
| Beta mark | `src/components/bar/BetaBadge.tsx` |
| Folder on the done face | `src/components/bar/SavedFolder.tsx`; `folderOf` and `cutPath` in `src/paths.ts` |
| Show in folder label and tooltip | `showInFolderLabel` and `showInFolderTitle` in `src/shownName.ts` |
| Proof row and its claim | `src/components/bar/ProofRow.tsx`; `checkCover` in `src/proof.ts` |
| What changed line | `src/components/bar/ChangedLine.tsx` |
| Copy summary | `copySummary` in `src/copySummary.ts`, `copyText` in `src/clipboard.ts`, `CopyLabel` in `src/components/controls/CopyLabel.tsx` |
| Excel refusal | `src/components/bar/ExcelRefusal.tsx`; `convertAsText` in `src/hooks/useConversion.ts` |
| Row question and split preview | `src/components/bar/RowQuestion.tsx`, `src/components/stage/SplitPreview.tsx`; `mayOutgrowSheet` in `src/split.ts` |
| Fan-out bar | `src/components/stage/FanoutRun.tsx`; `convert_fanout` in `src-tauri/src/commands/batch.rs` removes the written files on Cancel |
| Folder plan bar, its changes and bulk row | `src/components/plan/PlanBar.tsx`, `planChanges` in `src/components/plan/planChanges.ts`, `src/components/plan/BulkRow.tsx` |
| Settings of a folder | `planSettingIds`, `settled` and `readsEveryText` in `src/components/plan/model.ts`; the `plan` phase keeps the run's `values` |
| Refusal block | `src/components/stage/RefusalBlock.tsx`; `knownUnsupported(name)` in `src/formats.ts` |
| Update offer | `src/components/controls/UpdateOffer.tsx`; the rules and `updatePageUrl()` in `src/updateOffer.ts` |
| Forced-colors rules of the track | `src/styles/feedback.css` |

### Host commands and data

- Open calls `open_output_path` and Show in folder calls `reveal_output_path`. After a folder plan that saved to a chosen folder, Show in folder calls `open_output_path` with that folder. When the results stand next to their originals in one folder, it calls `reveal_output_path` with the first written file. `BarError` draws the row for a failure of either.
- The read-back preview calls `inspect_file`. The refusal block asks `file_sizes` for the size.
- Cancel sends the run's `operationId` to `cancel_conversion`.
- "Try the failed files again" runs `convert_plan`.
- `cancelText` of `ConvertingFace` holds the tooltip of Cancel for a run of several files, and `saved` marks the Checking face.
- The failed face takes its words from `errorTitle` and `errorBody`, and the kinds that offer Try again from `RECOVERY_KINDS.retry`. The refusal block and a `missing-addon` error share their words through the same two functions.
- `excelRefusal(error, t)` returns nothing for a kind that is not an Excel refusal.
- `TargetList` with `quiet` draws the quiet target list.
- `openChoice` in `src/onDrop.ts` decides which file waits for a choice on Convert again.
- The refused formats come from `KNOWN_UNSUPPORTED` in `core-formats/src/unsupported.rs`, generated into `src/formats.generated.ts`.

### Clipboard

The done face reads the version when it appears, so the click handler calls `copyText` with nothing awaited before it. `copyText` tries, in order, `navigator.clipboard.writeText` and `document.execCommand("copy")` on a hidden selected field. No clipboard plugin or crate is used. `COPIED_MS` (1.4 s) is how long the label reads "Copied".

Unit tests cover this chain, and so does gui-smoke in headless Chromium with a stubbed clipboard. It has not been exercised in WebView2 or in WebKitGTK.
