# Target list, plan line, settings registry, command line, terminal and meta line

Part of [Components: controls, notices, progress and meta](../components-controls-and-feedback.md). This page describes how the window proposes a target, shows and changes the settings of a conversion, spells it as a command, logs what it did, and states sizes, times and facts about a file.

## Target list

The target list is the one boxed control of the ready row. It is the muted label "Convert to" and `button.targetlist__button` (`aria-haspopup="listbox"`, `aria-expanded`), which shows the target's name and a chevron.

| State | Shown | Accessible name |
|---|---|---|
| A target is chosen | Its name | "Convert to: Parquet. Choose target" |
| The chosen route is Beta | Its name and a muted " (beta)", in the button and in the list | "Convert to: PNG, beta. Choose target" |
| No target is chosen | A muted "Choose a format" (`data-unset`) | "Convert to: not chosen. Choose a format" |

The format name sits in a `bdi`, so a Latin name keeps its place in a right-to-left row.

### Opening and choosing

The `target` [shortcut](../motion-and-accessibility/semantics-and-keyboard.md#keyboard-shortcuts), a click, ArrowDown or ArrowUp opens `ul.targetlist__list[role=listbox]` on the bar's top edge, starting at the button, and moves focus to it.

| Input | Effect |
|---|---|
| Arrows, Home, End | Move the active option (`data-active`, `aria-activedescendant`, on Linux [`data-current-row`](../motion-and-accessibility/semantics-and-keyboard.md#speech-that-webkitgtk-leaves-out)) |
| Typed letters within 700 ms of each other | Match the start of a format token, the name shown or its full name, so "xl" and "excel" both reach Excel |
| Pointer moving onto a row | Marks the row and does not scroll the list |
| Enter, Space or a click on a row | Chooses and returns focus to the button |
| Esc | Closes without choosing and returns focus to the button |
| Tab, or a pointer press elsewhere | Closes |

- Only a key and the opening scroll the list. If the list scrolled under the pointer, another format could be there before the click.
- A list that a key scrolls under a resting pointer keeps the row of the key. WebKitGTK reports a pointer move there, but one of no distance, and that is ignored.
- The list carries `data-dismissable`, so Esc never reaches Cancel while it is open.

### Proposed target

For a newly opened file the target is the first of these that the file offers:

1. The route remembered for the source format.
2. The single target that an older settings file stored ([Remembered routes](#remembered-routes)).
3. The format's usual counterpart, when that route is stable.

Otherwise no target is proposed. These cases change the order or its result:

- A preset and an Explorer verb take precedence over the proposal.
- Reading the same file again keeps the chosen target. Switching to another table proposes again while the target is still the proposed one.
- A file that could not be read as it was opened, such as a fixed-width file without its layout, still counts as newly opened when it is first read. A target chosen before it was opened stays.
- A file already known to hold more than 1,048,575 rows gets CSV when its usual counterpart is Excel. A remembered Excel target is still proposed. A note and the tooltip give the row limit and the file's row count.
- An opened PDF in which no table was found is not proposed a table format, not even a remembered one. The list still offers them.

The usual counterpart depends on the source:

| Source | Usual counterpart |
|---|---|
| A workbook (`.xlsx`, `.xls`, `.xlsb`, `.ods`) | CSV |
| Any other tabular input with a stable route to Excel | Excel |
| SRT, WebVTT | WebVTT for SRT and SRT for WebVTT, which keep the times |
| MP4, MOV | MKV, which keeps the video. The route is Beta, so it is not proposed for a single file |
| Anything else | The first stable route that leaves the format, or the first Beta one when no stable route does |

In a folder plan the row counts are not known. A kind with no remembered route starts with its usual counterpart even when that is Beta, so that the folder can be converted without a choice for each kind: MP4 and MOV start with MKV. The plan writes "(beta)" after such a target, and nothing is converted before Convert is pressed.

Command-line defaults come from `default_output_format` and do not use these rules.

### Target tooltip

| Case | Tooltip |
|---|---|
| The target is the remembered one | "Remembered for CSV" |
| The target is the stable usual counterpart | "Proposed: CSV’s usual counterpart" |
| CSV is proposed in place of Excel | The row limit and the file's row count |
| Any other target | "You chose JSON. CSV’s usual counterpart is XLSX." The second sentence names the remembered target when there is one, or says that the format has no usual format |
| No target, and the usual counterpart is Beta | The usual counterpart: "MP4’s usual counterpart is MKV." |
| No target and no usual counterpart | The offered formats, and that none is proposed |

### No target chosen

While no target is chosen, the button takes `data-focus="file"` in place of Convert. There is no plan line and no estimate, and Convert waits with "Choose a format first".

### Remembered routes

A conversion that finishes, or a fan-out that writes at least one file, stores its target under the source format in the `routes` key of `settings.json`:

```json
{ "csv": { "to": "xlsx", "updatedAt": 1764500000000 } }
```

- A run started from a preset is recorded like any other.
- A conversion that is refused, fails or is canceled records nothing.
- An opened PDF without a table leaves a remembered table format in place.
- "Remember the target for each kind of file" in the Settings panel is the `rememberTargets` key, on by default. While it is off, nothing is proposed from memory and nothing is recorded. The stored routes are kept.
- The table of remembered targets on the [File types page](../components-dialogs-and-menus/start-settings-and-help.md#file-types-page) of Settings changes or forgets a single route.
- An older settings file is one without a `routes` key. Until the first route is stored, the single `target` it holds stays the fallback, across restarts, kept in the `legacyTarget` key. The `target` that the app itself saves is never taken as a choice.

## Plan line and Adjust

The plan line is one `button.planline` (`aria-haspopup="dialog"`) that says what the route will write and where. It shows the setting parts, then the destination parts, joined by middle dots. Each part is in a `bdi`, so the order holds in a right-to-left row.

### Setting parts

There is one part for each of the route's main settings ("A4", "No margin"), or one for what a fixed route writes ("Editable text, not the page layout"). The line says only what the engine does:

| Route | Part |
|---|---|
| Table to PDF | A4 unless Letter is chosen. The Page size of a table offers these two; "Original" belongs to pictures |
| Picture to an image format | "Lossless" only while "Keep every pixel exactly" is on, because only then does the engine refuse a write that changes samples |
| WAV, AIFF or FLAC output | Also a sample rate or a channel count that is not "Keep the source" |
| Presentation to PDF or PPTX | The slide size in millimeters, when the file states one |
| Archive target | The default level of the format; TAR says "Not compressed" |
| PDF table to XLSX | Always a sheet for each table |
| PDF table to ODS | A sheet for each table until a table is picked, then "The chosen table, as text" |
| PDF table to a format that holds one table | "The first table, as text", "The chosen table, as text" for a picked table, or "Tables as text" for every table |

The words of a setting are the same for a single file and for a [folder](action-bar-and-progress.md#settings-of-a-folder).

### Destination parts

| Case | Parts |
|---|---|
| Default | "Next to the original" |
| A chosen folder | "In {folder}", with the folder's own name |
| The new file gets a numbered name | The folder part, then "Saved as {name}" |
| The planned file will be replaced | "Replaces {name}", then only a chosen folder |
| The stored folder is refused (`output-folder-missing`, `output-folder-not-a-folder`, `output-folder-read-only`) | The title of that error, which a polite status under Save to says too |

- "Replaces {name}" stands first because the line is cut from its end, and the one destructive fact must not sit behind a folder name. The line's tooltip then reads "The older {name} is replaced when the new file is complete". It promises no Recycle Bin, because none is used.
- "Replaces {name}" and a refusal have `data-strong`: the text color and no dot. A replacement is a consequence, not a setting set by hand.
- The name is the planned output of a single-file conversion. A folder plan and a fan-out have no single name to ask for. With "Replace" chosen, the destination parts of a folder plan start with "If it exists: Replace", also with `data-strong`. A file with all its sheets or frames says the same in the notice token beside Convert, where one file has "Replaces {name}".
- Planning the output runs the same write probe as Convert: it creates and removes one hidden file in the chosen folder. A folder that can't be written to is therefore named on the plan line before Convert, not only after it.

### Set by hand

A part whose setting differs from the built-in default has `data-set`: a dot before it, also when a Latin value stands in an Arabic line, and the text color instead of the muted one.

The accessible name of the line says which parts are set by hand:

| Case | Accessible name |
|---|---|
| A route with settings | "Settings: A4 (set by you), no margin, next to the original. Change them" |
| A file is replaced; the replacement is a sentence of its own | "Settings: A4, no margin. Replaces scan-0412.pdf, next to the original. Change them" |
| A route with nothing to choose | "Written as editable text, not the page layout, next to the original. Change where it is saved" |
| A route with no part of its own | "Saved next to the original. Change the settings" |
| The same once the destination is not the default | The visible destination parts and "Change where it is saved" |

The destination is said as "in Field photos" or "in Field photos, saved as scan (1).pdf", so the name holds the words that the line shows, in their order.

### Cut rule

The parts wrap inside one line's height, so a part that does not fit is dropped whole, never cut inside a word.

| State | Drawing |
|---|---|
| A part is dropped, `data-cut="parts"` | An ellipsis stands right behind the last part that fits; the line is no wider than those parts |
| Even the first part is too wide, `data-cut="text"` | That part is shortened with an ellipsis of its own. The second ellipsis keeps its place but is not visible |

In both states the tooltip holds the whole sentence.

In a stage under 640px only the plan line of a folder is drawn, with its set settings and its place. These wrap and are never cut; see [What gives way in the bar](controls-and-notices.md#what-gives-way-in-the-bar).

### Adjust popover

A click on the plan line opens `div.adjust[role=dialog][data-dismissable]` on the bar's top edge, starting at the line. Its accessible name is "Settings for CSV to Parquet".

- It lists the route's Everyday rows of the [settings registry](#settings-registry) and any other row of the route that is set by hand, in the groups Input, Selection, Page layout, Output and Run, then Saving.
- A group has `role="group"` and its name as `aria-label`, no visible caption, and a line between it and the next.
- Each row is `div.adjust__row[data-setting]` with the same control that the Settings tab of Inspect shows.
- Under a control stands only what the control itself carries: the help line of a text option ("Leave empty for the extension’s default…") and, once the file is read, the encoding or separator in use. The `why` sentence belongs to [Inspect](../components-dialogs-and-menus/inspect-search-and-menus.md#inspect-panel).

A row set by hand has the dot, and ", set by you" joins the control's label. Its tooltip, which also describes the control, reads "Set by you; the default is …". A row at its default has no tooltip, because it already shows that default. Only "If it exists" always has one, which says what the chosen rule does.

The sheet that the app opens in place of a blank first one is a default, not set by hand. Reset opens the file on its default sheet again.

Reset is a quiet link in the head. It appears only while a row is set by hand and puts those rows back to their defaults.

Esc closes Adjust wherever focus is and returns focus to the plan line, or to Convert where the line is not drawn. A pointer press elsewhere closes it and leaves focus where the press put it.

### Saving group

Saving is the last group of Adjust on every route, a fixed one included. A fixed route says above it "PDF → Markdown has nothing to choose but where it is saved.", unless Inspect lists a setting under All for it.

"Save to" is a `select` with "Next to the original", up to five recent folders by their own names, and "Choose a folder…":

- A recent folder's option has its name inside U+2068 and U+2069, so a Latin name keeps its order in a right-to-left list. It has the whole path as its text when two recent folders share a name.
- A folder counts once whether or not its path ends in a separator. The stored `saveTo` is always among the options.
- "Choose a folder…" opens the system folder dialog through `choose_output_folder`. The choice is unchanged when the dialog is dismissed.
- When the dialog itself fails, the polite status under Save to says "The folder couldn’t be chosen, so nothing changed. Try again; if it happens again, restart Iqleb." until the next choice. Adjust stays open and Save to keeps focus. A folder that was not chosen is no failed conversion, so the bar does not say that nothing was written.

Under "Save to", `p.adjust__path` shows the planned output path, or the chosen folder until the name is planned:

- It is monospace 12px and left to right in every locale. Save to is described by it (`aria-describedby`).
- The folder part is muted and cut with an ellipsis. The file name is in `--v8-cell` and never cut; a name with no room wraps.
- While the folder part is cut, the line is a Tab stop and its tooltip holds the whole path.

"If it exists" offers two rules, which its tooltip and description explain:

| Choice | Tooltip and description |
|---|---|
| "Add a number", the default | "An older file with the same name is kept; the new file gets a number" |
| "Replace" | "An older file with the same name is replaced when the new file is complete" |

"Replace" never replaces a file that the run converts, and never a file with a numbered name. When the planned name belongs to a file that the run converts, the new file gets a number instead. The [`onExisting` rules](../../architecture/desktop-ipc/app-history-and-files.md#saving) list every case. A file that [converts as soon as it is dropped](../components-dialogs-and-menus/start-settings-and-help.md#convert-on-drop) always keeps the older file.

Both rows write the `saveTo`, `ifExists` and `recentFolders` settings at once, so they are the defaults of the next conversion too. They are not part of Reset or of a preset.

### All settings in Inspect

The first button of the foot closes Adjust and opens Inspect on its Settings tab. It is there on every route of a single file, a fixed one included. The Adjust of a folder plan has no foot, because a folder plan has no Settings tab.

### Save as preset

"Save as preset", the button after "All settings in Inspect", is `aria-disabled` until a row is set by hand. "Remove camera and location data" does not count, because a preset leaves it alone.

- Its tooltip names what a preset keeps: the output format and that format's settings. A preset does not keep what the file needs to be read, such as its separator or its layout.
- It asks for a name, saves in the same way as the Presets page of Settings, and reports the result in a polite status.
- The `savePreset` shortcut presses it. With Adjust closed, the shortcut opens Adjust on the name field. It does nothing while no row is set by hand or while the search is open.

## Settings registry

The registry is the one table of conversion settings. A row has an `id`, a `group`, a `level`, the command-line `flags` it mirrors and the IPC option fields it sends (`ipc`). Every row that is drawn also has a label key and a `why` key: one sentence saying what the setting does.

| Level | Meaning |
|---|---|
| `everyday` | Shown in Adjust and in the Settings tab of Inspect at both levels; may appear on the plan line |
| `all` | Shown in the Settings tab under All; joins Everyday and Adjust once it is set by hand. A folder plan has no Settings tab, so its Adjust lists every row its run applies, at any level |
| `later` | The engine has the option and no control is drawn yet |

Adjust and the Settings tab render the same options once per group, and a row shows only when the group lists it. A setting therefore has one control and one handler in both places. Every row a route can draw is tracked for "set by hand" and Reset. The Saving rows are app defaults, not route settings, and are never counted as set by hand.

### Remove camera and location data

A row is drawn only where it can change the new file. "Remove camera and location data" needs one of these, because the setting changes no other output:

- a video that becomes a video, M4A or FLAC file
- a document, presentation or email that becomes a DOCX, ODT, EPUB, HTML or PPTX file

| Source without the row | Reason |
|---|---|
| Markdown, AsciiDoc, reStructuredText and plain text | They bring no photos along |
| MPEG-TS and MPEG-PS | Their tags are not read |
| WebM to M4A or FLAC | The sound of a WebM file is always decoded and written anew without such data |

The check looks at the two formats only. The row is therefore there for a document without photos too, and for a video whose sound has to be decoded, such as MP3 in an MP4 file.

### Column types

The row `columnTypes` ("Column types", flags `--all-strings` and `--column-type`, fields `dialect.allStrings` and `extras.columnTypes`) holds both ways of typing the columns. It is one select:

| Option | Offered |
|---|---|
| "Every column as text" | Always. Choosing it clears every per-column choice |
| "Detected" | Except for a table cut by a [column layout](../../reference/formats/tabular/dbf-fixed-width.md#fixed-width-text). Choosing it clears every per-column choice |
| "Set per column" | Only while a column is set by hand in the [table header](../components-data-and-previews.md) |

- The row is set by hand when a column is, or when the mode differs from the default of the route's column types. In the first case the plan line says "Types set per column".
- An unread file and a folder plan have the same select.
- A table cut by a column layout holds text only, so the `why` of its row speaks of the type icons alone. The layout hides the choice made before it, and putting the layout back puts that choice back too.
- An unread `.fwf` or `.dat` file has no such row, because nothing is left to choose.

## Command line and Copy as command

The window spells the conversion it is about to send as an `iqleb convert` command. The command is built from the same request that is sent to the engine and from the outputs planned for it.

The argument list is `iqleb convert <absolute inputs> --to <target>`, then the flags of every setting that differs from the command-line default, in registry order. A value that starts with `-` is written `--flag=value`.

| Output | Arguments |
|---|---|
| One file | `-o <path>`, and `--overwrite` when the output replaces a file |
| One PDF from several files | `--combine -o <path>`, and `--overwrite` when the output replaces a file |
| A folder plan or a fan-out into a chosen folder | `--output-dir <folder>`, and `--overwrite` under Replace |
| A folder plan or a fan-out beside the originals | No folder option, and `--overwrite` under Replace. The tables of an HTML page name their folder with `--output-dir` |
| Keep subfolders | `--output-dir <folder> --source-root <root>`, and `--overwrite` |

| Setting | Written |
|---|---|
| Text-table flags | Only when every input is a delimited or fixed-width text file |
| `--input-encoding` | Also for captions and other text files, when an encoding is chosen |
| PDF flags | Only for a PDF target |
| `--strip-metadata`, while "Remove camera and location data" is on | For a video whose format can hold such data ([private tags](../../reference/formats/video.md#private-tags---strip-metadata)), and for a conversion to a document format that stores photos ([pictures in documents](../../reference/formats/images/encoding-and-color.md#pictures-in-documents)) |
| Slides | `--page all`, and `--keep-partial` when that setting is on |
| A table split into sheets | `--split-rows`, or `--split-by` with the column |

### When there is no command

The window shows no command, never an approximate one, for:

- a folder plan or a fan-out in which any planned output is renamed
- a plan whose items have different targets
- a plan where only some of the files take a text setting that is on (separator, encoding, heading row, column types), because the command line refuses it for the others
- a sheet that is called `all`
- a fan-out of the fonts of a collection
- Keep subfolders with numbered names, because the folder plan cannot show the mirrored paths, or under Replace with files in the folder that the run must not replace
- a past run
- a window that is idle or inspecting, an unread file, or a refusal

The command goes with its request, so Convert again asks for the output's name anew instead of showing the name of the first run.

### Quoting

The command is quoted for the platform and stays on one line with no path shortened:

| Platform | Bare | Otherwise |
|---|---|---|
| Linux, macOS | Letters, digits and `_@%+=:,./-` | POSIX single quotes; an inner quote closed, escaped and reopened |
| Windows | Letters, digits, `_+=:./-` and the backslash; a leading hyphen only for a plain option | Double quotes, unless the argument holds `$`, a backtick, `"`, a typographic double quote, `%`, `^` or `!`; then PowerShell single quotes with the quote doubled |

Windows leaves `@`, `%` and `,` out of the bare set: PowerShell reads a bare `@` as splatting and `,` as an array, and Command Prompt expands `%`.

### Where the command shows

The command shows in the Settings tab of Inspect, under the why box: the prompt `›` in `--v8-mut`, the command in `<code dir="ltr">` on one line with an ellipsis, and a 28px icon button "Copy as command". The tooltip is the whole command. When `AppInfo.cliInstalled` is false, the tooltip adds a sentence:

| Platform | Sentence |
|---|---|
| Windows, Linux | "Needs the Iqleb command-line tool, which is not part of this install" |
| macOS, where the tool ships inside the app | "The Iqleb command-line tool is inside Iqleb.app, at Contents/MacOS/iqleb" |

The palette lists "Copy as command" (hint "Conversion") while a command exists, which also covers a folder plan. Copying announces "Copied the command", or "Couldn’t copy the command" when the clipboard refuses.

## Terminal log

The [terminal island](../layout-and-screens/shell-and-frame.md#terminal-island) lists what this window did, from engine events only. The log lives in memory, holds the last 200 lines and is never written or sent anywhere. With nothing done yet the body says "Only what this window does is listed here."

| Line | Text | Color |
|---|---|---|
| Opened | `opened <name> · <facts>`, the facts of the stage header | `--v8-t-mut` |
| Command | `› ` and the exact command sent, one line with an ellipsis; the start time and a link "Copy" that copies it | prompt and time in `--v8-t-dim` |
| Result | `<input> → <output> · <size> · <duration>`; the output name is a link to `reveal_output_path`; a ✓ ends the line when the outcome carries a verification | `--v8-t-tx` |
| Notice | One line per notice of the outcome, with its sentence | `--v8-t-warn` |
| Several files | `<name> → <ok> of <n> files converted · <duration>`, then one line per failed file. `<name>` is the folder, or "Selected files" for a run without one | `--v8-t-tx`, failures `--v8-t-err` |
| Failed | `<input>: <reason title>` | `--v8-t-err` |
| Stopped | `<input>: stopped` | `--v8-t-mut` |

The terminal tokens meet 4.5:1 on `--v8-t-bg`.

- A file gets its opened line once the app has read it, so one that waits for its layout or its encoding gets it after that. Opening the same file again writes a second line, and so does another sheet. Reading the same table again with other settings writes none.
- In a failed or stopped line the joined PDF is called "One PDF". A run of several files that is refused or stopped as a whole is named as in its "Several files" line.

### Runs without a command

A run without a command shows `› ` and the plan line's sentence, with no "Copy". A file's stage carries the sentence in `data-sentence`, so it is there while Inspect hides the plan line and after a failure. "Convert the rest" and "Try the failed files again" repeat the folder plan's sentence, although a finished plan draws no plan line.

### Runs of several files

| Case | Change to the line |
|---|---|
| The run was stopped | `<name> → Stopped after <done> of <n> files · <n> not started · <duration>` instead |
| Files of a folder run lost something | Adds `· <n> files lost something` before the duration |
| Files were skipped | Adds `· <n> skipped` before the duration and leaves the skipped files out of `<n> files`, as in the action bar |

### Direction and cut lines

The island is left-to-right in every language, so each part of a line sits in its own `bdi`:

- A name takes its own direction, a command is always left-to-right, and a translated word, fact or sentence carries the language's direction.
- The facts of an opened line are one part each, so they keep their order in Arabic.
- Only the separators, the start time and "Copy" stand outside a part.

A line that fits is plain text. A line too long for the island gets `data-cut` and becomes a flex row whose parts are shortened one by one, each with an ellipsis at its own end:

- Every part but the last keeps at least 30% of the line, 20% in a result line with its two names, and takes the room that is left over.
- The last part gives way first, so the link to the output and its focus ring always show whole.
- Only a line that is too long becomes a row, because Chromium gives a row no paragraph role and copies each of its parts on a line of its own.

A cut line shows its whole text in the shared [tooltip](../components-dialogs-and-menus/inspect-search-and-menus.md#tooltip) on hover and on [keyboard focus](../motion-and-accessibility/semantics-and-keyboard.md#terminal-log-keyboard). The tooltip spells the same parts inside one left-to-right isolate, so their order also holds in the right-to-left tooltip of the Arabic interface. The tooltip of a command is the command alone, without its time.

### Copy in the terminal

"Copy" says "Copied" for 1.4 seconds (`COPIED_MS`), as Copy summary in the [action bar](action-bar-and-progress.md) does, in a place as wide as the longer of the two words, so nothing in the line moves. The status in the island's header announces "Copied" once for each press. When the clipboard refuses, it shows "Couldn’t copy the command" in `--v8-t-err` until the next press.

## Size and time

The window shows sizes and times at three points and no throughput or statistics.

Sizes are 1024-based, in whole "B" or with one decimal in "KB", "MB", "GB" and "TB", in French "o", "ko", "Mo", "Go" and "To". Percentages are plain integers; Spanish puts a no-break space and French a narrow no-break space before "%".

### Before converting

The meta line gives the file size, and `span.bar__estimate` beside Convert gives a band: "under 10 seconds", "under a minute" or "2–4 minutes". Two kinds of routes have an estimate:

| Route | Condition | Calculation |
|---|---|---|
| CSV, TSV, PSV, JSON, JSON Lines, XLSX or SQLite to Parquet | The size is known and the file is not compressed | The size divided by about half of the rate measured in [conversion baselines](../../engineering/conversion-baselines.md), so the band leans long |
| Sound to WAV, AIFF or FLAC | The duration is known | The inspected duration divided by a speed: 300 times real time for WAV and AIFF, 80 for FLAC |

Every other pair shows no estimate. A sound going to its own format has none until a choice makes it convertible.

The sound speeds are at or below the measured ones. The measurement used a 10-minute stereo 44.1 kHz WAV and a release build on four cores:

| Work | Times real time |
|---|---|
| WAV and AIFF output | about 3,000 |
| FLAC output at level 5 | 100 |
| FLAC output at level 8 | 80 |
| FLAC decoding | 330 |

Resampling halves the speed, so a resampled conversion can take up to twice the band.

### While converting

The action bar adds "about 15 seconds left" after the percentage, updated once a second. The time stays hidden:

- for the first 3 seconds
- below 3%
- for 1 second after the stage changes or the percentage drops, which starts the rate over

The projection takes the time and the progress since the rate last started over and extends that rate to the remaining progress. The shown value counts down between updates and follows a new projection by the first row that applies:

| New projection | Shown value |
|---|---|
| Half the shown value or less | Follows at once |
| Differs by less than 5 seconds or less than 5% | Does not change |
| Lower | Moves 30% of the way |
| Higher | Moves 10% of the way |

Up to 10 seconds the value rounds up to the second, then up to 5 seconds, and from a minute it says "about N minutes". At 99.5%, or under a second, it says "Finishing…".

### After converting

The stage header gives the size of the result, then one of these:

- "from {name}, {size}", once the result was [read back](action-bar-and-progress.md#action-bar)
- for any other result, "input → output" and the change: "N% smaller", at most 99%, or "N% larger". It gives no change when the sizes match or one is zero

The action bar gives the duration after the folder: "under a second", seconds, then minutes. It is measured around `convert_file`.

## Meta line

`ul.meta` sits under `h2.filename` in the file head. It is one line of short facts about the file, each an `li`, in `--type-meta` and `--text-secondary` with tabular figures. It wraps as a flex row.

- Every item but the last ends with a `·` from `li:not(:last-child)::after`, in `--text-tertiary` with `--s-2xs` on each side. The separator is never part of an item's text, and no wrapped line starts with it.
- Each `li` has `unicode-bidi: isolate`, so a Latin format name or a number keeps its own direction inside an Arabic line.
- The counts are plural messages ([section 12](../rtl-and-i18n.md#12-rtl-and-i18n)).

The order of the items and the facts of each family are in the table under [Facts line of the header](../components-data-and-previews/reading-and-media-previews.md#facts-line-of-the-header).

### Format names

| Name | Examples | Used in |
|---|---|---|
| Short name | "DOCX", "XLSX", "JPG", "VTT", "Parquet", "Markdown" | The header, the target button and its list, the kind selects of a plan, the bar ("Converted to DOCX"), the run list, the start screen and every message |
| Long name | "Word (DOCX)", "Excel 97–2003", "OpenDocument (ODS)" | Only the Format row of Inspect's File tab. Typing in the target list also finds a target by it ("word", "excel") |

The long name is the engine's output label without its leading "to ", or a fixed name for an input. Every format the app opens has such a name written out, so none is drawn as its bare id ("Shapefile", "Ogg Vorbis", "TAR.GZ"). `txt`, `delimited-text` and `plain-text` are translated in both names ("Text", "Delimited text", "Plain text").

## Implementation and tests

| Part | Source |
|---|---|
| Target list | `src/components/bar/TargetList.tsx` |
| Proposed target and tooltip | `proposeTarget` and `targetTitle` in `src/targets.ts`; the `firstRead` field of the `unread` phase marks a file that is still newly opened |
| Usual counterpart | `usual_target` in `core-formats/src/usual.rs`, which reaches the frontend as `USUAL_TARGETS` in `src/formats.generated.ts` |
| Plan line | `src/components/bar/PlanLine.tsx`; the parts from `src/plan.ts`, with the words of a setting written once in `setParts` and the archive levels from `ARCHIVE_LEVEL_RANGES` |
| Destination parts | `place` in `src/saving.ts`; the planned name from `plan_output` through `src/hooks/usePlannedOutput.ts` |
| Adjust | `src/components/bar/AdjustPopover.tsx`, `src/components/bar/SavingGroup.tsx` |
| Presets | `presetHolds` in `src/settingsRegistry.ts` decides whether there is something to save; `savePreset` saves |
| Settings registry | `SETTINGS` in `src/settingsRegistry.ts`. `routeSettings` decides which rows a route has, `setByHand` which differ from the defaults, and `resetSettings` puts them back. `DEFAULT_NAMES` holds the names of the defaults |
| Setting rows | `src/components/options/SettingRow.tsx` |
| Camera and location data | `carriesCameraData` in `src/formats.ts` |
| Command line | `commandArgs` and `commandText` in `src/commandLine.ts`, `src/hooks/useCommandLine.ts`, `copyText` |
| Terminal log | `src/terminalLog.ts`; `logParts` and `lineText` in `src/components/shell/logParts.ts` |
| Size and time | `estimateSeconds` in `src/estimate.ts`, `src/eta.ts` driven by `useTimeLeft`, `sizeChange`, `durationText`, and `formatBytes` with the locale keys `sizeUnitBytes` to `sizeUnitTb` |
| Meta line | `metaItems(info, t)` in `src/stageFacts.ts` |
| Format names | `formatShortName`, `formatName` and `INPUT_NAMES` in `src/formats.ts` |

- The option components (`AdvancedOptions`, `ImageOptions`, `PdfOptions`, `AudioOptions`, `VideoOptions`, `TextOptions`, `SvgSizeField`, `StripMetadataField`, `SplitField`) wrap each control in `<SettingRow setting="…">`. Outside a `RowsContext` a row renders its control unchanged. Adjust and the Settings tab render the components once per group inside one. There a `SettingNote` is not drawn, except one placed `beside` a row in the Settings tab (the PDF page estimate).
- `commandArgs(request, planned)` takes the request that `useConversion` or `useFolderPlan` builds once, for both `invoke` and the command, and the outputs `plan_output` plans for it. It returns the argument list or `null`.

| Test | Covers |
|---|---|
| `src/settingsRegistry.test.ts` | Every option field of the IPC contract has exactly one row; every drawn row has a renderer, a label and a `why` in each language; every option of the design canvas's Options map has one verdict |
| `src/commandLine.test.ts` | The argument lists of the fixture plans in `src/testing/commandLines.json` |
| `cli/tests/desktop_command_lines.rs` | Parses each fixture with the command line's own `clap` parser, checks the conversion it names, and checks that the long options are exactly those of `iqleb convert` |
| `src/components/shell/Terminal.copy.test.tsx`, gui-smoke "terminal-copy" | Copy in the terminal |
| gui-smoke "terminal-fact-order" | The order of the facts in the Arabic terminal |
| gui-smoke "terminal-links" | The link and its focus ring in a cut line |
| `src/styles/contrast.test.ts` | The contrast of the terminal tokens |
