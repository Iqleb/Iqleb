# End panel, workspace, file stage, Inspect, action bar and screens

Part of [Layout, shell and screens](../layout-and-screens.md). This page describes the end panel, the workspace width, the file stage, Inspect, the docked action bar, the window and the platform value, and lists every captured screen in section 8.

## End panel

The Settings button sits in the top bar, between Help and the window controls. It opens `aside.endpanel`, an island after the stage, 380px wide until its [width handle](shell-and-frame.md#width-handles) is dragged.

| Window width | End panel |
|---|---|
| 1280px and more | Beside the stage; the Conversions list stays |
| 561px to 1279px | Beside the stage; the Conversions list is not drawn while the panel is open |
| 560px and under | Over the stage at the end edge; the Conversions list is not drawn while the panel is open. The stage is inert while the panel covers it, so Tab never lands on a covered control |

The rules, the focus order and the pages are in [End panel](../components-dialogs-and-menus/start-settings-and-help.md#end-panel) and [Settings panel](../components-dialogs-and-menus/start-settings-and-help.md#settings-panel). The [Inspect](#inspect) panel takes the same place and the same width.

## Workspace width

`main.app` is a flex column that scrolls on the block axis only (`overflow: hidden auto`), with `--s-md` padding and a `--s-md` gap. Its children are centered and capped at `--column`, which `.app` sets to `--measure` (800px). A [file stage](#file-stage) does not use the column: it reaches across the stage with `--s-sm` padding.

`main.app` never scrolls sideways. Otherwise an opening caption card makes Chromium show a horizontal scrollbar, which lifts the dock over the focused line.

The inline padding depends on the width:

| Width | Inline padding | Reason |
|---|---|---|
| Window of 960px or more, whatever the width of the stage | `--s-lg` | |
| Narrower window, stage of 400px or more | `--s-md` | |
| Narrower window, stage under 400px | `--s-sm`, the inset of a file stage | At 320px (a 1280px window at 400% zoom) the error box keeps more than 200px for its words |

`div.stage` is the `stage` size container (`container: stage / size`). The action bar and its popovers ask it, not the window, how much room they have, so an open Conversions list, end panel or terminal counts. The rules are in [What gives way in the bar](../components-controls-and-feedback/controls-and-notices.md#what-gives-way-in-the-bar).

The idle `.start` grows to fill the height and centers its content there. It never shrinks under its content (`flex: 1 0 auto`), so in a short window the stage scrolls and nothing of the start screen is cut, down to 560x480.

### Scroll padding

Scroll padding keeps a focused control in view at both edges:

- `scroll-padding-block-end` keeps focused controls clear of the [docked action bar](#docked-action-bar). It is the measured height of the dock (`--dock-h`) plus `--s-3xs`.
- While focus is in the bar, or the bar flows with the page, it is `--s-3xs` alone. A control of the bar needs no room before the bar; with that room, a folder longer than the window would open scrolled to its end.
- `scroll-padding-block-start` is the width and offset of a focus ring, so a control that is scrolled back to the upper edge keeps its whole ring.

### Blocking error box

With no file open, the blocking error box (`.app > .error`) is the first visible child of `main.app`, so it sits at the top of the content. This covers the start screen, the reading of a file, a past conversion, the folder plan, and the sheets and frames runs.

Some errors are shown in another place:

- With a file open, or an unread one, the action bar says the error ([Notices and messages](../components-controls-and-feedback/controls-and-notices.md#notices-and-messages)).
- In a folder plan, an output folder that is missing, is not a folder or is read-only is said on the action bar.
- On the start screen, a file of a format that Iqleb knows but does not convert gets the refusal block instead.

Another file that did not open has its own error box at the top, also while a file is open.

The box is not capped like the other children. Its inline margins, `max(0px, (100% - var(--column)) / 2)`, line it up with the column below it.

When the error changes, or another file did not open, the box scrolls into view:

- `App` calls `scrollIntoView({ block: "nearest" })` on that error's box, so a failure from a row far down a long list (Open or Show in folder) comes into view and an error already in view does not move the page. It repeats the call once the fonts are loaded.
- The call is instant, so it needs no reduced-motion branch.
- Focus stays where it is. Only when the scroll moves the focused control out of view does the focus go to the first button of the box.
- `role="alert"` announces the error.

## File stage

`FilePanel` renders `section.panel.filestage`, named "Convert orders.csv". `.app:has(> .filestage)` drops the workspace padding and gap, so the stage runs edge to edge with `--s-sm` padding and is not capped at `--column`. It is one column at every width. From top to bottom:

1. The [stage header](#stage-header): the file name, the file's facts and the tools.
2. The sheet or table select, when the file has more than one: under the file name (28px in), as wide as its names, 180px at least.
3. The preview: data table, reading view, image, or a [stage preview](../components-data-and-previews/reading-and-media-previews.md#stage-previews) (slide map, stream list, cue list, archive entries, font or model facts).
4. Facts. Notices are not drawn in the stage: they are in the notice token on the action bar ([Notice token](../components-controls-and-feedback/controls-and-notices.md#notice-token-and-before-you-convert)).
5. The [action bar](../components-controls-and-feedback/action-bar-and-progress.md#action-bar), pushed to the bottom (`margin-block-start: auto`).

The stage draws no setting but the sheet or table select and, once a split is chosen, [Split into sheets](../components-controls-and-feedback/action-bar-and-progress.md#too-many-rows-for-one-sheet) with its preview. The everyday settings are in [Adjust](../components-controls-and-feedback/action-bar-and-progress.md#action-bar) and every setting is in the Settings tab of [Inspect](#inspect).

A file that does not look tabular, or one whose text options were asked for, opens Inspect on its Settings tab with the Input group in view, so the separator choice is on screen when it is needed. Focus stays where it was, and closing the panel keeps it closed for that file. This also holds at 560px and under, where the panel lies over the stage.

### Stage header

`StageHeader` renders `div.filehead` with `h2.filename` (a 20px family icon, then the name) and `ul.meta`, the file's facts. It ends with one row of buttons, `div.filehead__tools`, in this order:

1. The panel's own buttons: Choose another file while the file is ready, Convert again and Start over for a past conversion.
2. [Inspect](#inspect), only in `FilePanel` and `UnreadStage`.
3. Open with.
4. More ([Menu](../components-dialogs-and-menus/inspect-search-and-menus.md#menu)).

The row is pushed to the end (`margin-inline-start: auto`). It stands beside the name while the name keeps 16rem. Otherwise the whole row goes under the name, where it wraps within the width of the header, so a stage narrowed by an open panel does not scroll sideways. Each button is 28px tall. The row is not rendered when it would be empty.

### Unread file

Two kinds of file get a file stage without a preview and without Convert (`UnreadStage`):

- a file the engine could not read with the current text options: another encoding, a repeated header name, a refused separator;
- a `.fwf` or `.dat` file that has no layout yet.

The header has the name, the format and the same tools, but no Open with for a `.fwf` or `.dat` file. The action bar shows one of these:

| State | Action bar |
|---|---|
| The file could not be read | The [failed face](../components-controls-and-feedback/action-bar-and-progress.md#action-bar), whose text describes the refused option. It has no Dismiss, because the file stays unread |
| A `.fwf` or `.dat` file without a layout | No failure, but "To read this file, enter its layout under Fixed-width layout in Inspect." |
| The file is read again | "Reading {name}…" |
| A header tool such as Open with is refused | That failure, in place of the other text, until Dismiss or the next read |

Inspect opens by itself on the Input group with every text option drawn, without moving focus, and closing it keeps it closed while the file stays unread. At 560px and under it would lie over the failure, so there it stays closed while there is one, and the Inspect button opens it.

A read that succeeds goes on to the ready stage, which opens Inspect on the Input group at Everyday.

### Runs and folder plans

A [fan-out run](../components-data-and-previews/pdf-options-and-batches.md#fan-out-runs) (every sheet, frame, slide or font of one file) is a file stage too. Its preview is a table with one row per result, and it has no Inspect button.

The [folder plan](../components-data-and-previews/pdf-options-and-batches.md#folder-plan) is a file stage without a file name or an Inspect button. Its header sits where a file's does. Its action bar stays at the bottom edge, so Convert, Cancel and the progress are in view however many files are listed.

## Inspect

Inspect is a closer look at the one open file. It is a panel at the end edge, in the place of the [end panel](#end-panel), and it shows only what the engine reported. Its tabs are described in [Inspect panel](../components-dialogs-and-menus/inspect-search-and-menus.md#inspect-panel).

### Inspect button

`button.small.filehead__inspect`, "Inspect", stands in the tools row of the stage header, before Open with and More. It is a toggle with `aria-pressed`. Its tooltip, also its `aria-description`, reads "A closer look: view options, every setting, how the file was read".

| Screen | Inspect button |
|---|---|
| An open file: ready, converting, done, stopped or failed | Yes |
| An unread file | Yes |
| The start screen, a refusal, and the plan, sheets, frames and past panels | No |

The search lists "Inspect", or "Close Inspect" while it is open, among its commands whenever the button is on screen.

### Panel and tabs

The panel is `aside.endpanel`, named "Inspector", with `data-region="panel"`, the last island of `div.frame__body`. It uses the end panel's width, its [width handle](shell-and-frame.md#width-handles) and its rules: beside the stage, and over it at 560px and under. No second width is stored.

The head is a [tab list](../components-controls-and-feedback/controls-and-notices.md#segmented-control-and-tab-list) and the icon button "Close Inspect", bound to the fixed `closePanel` action. Settings comes first and is the tab shown when a file opens.

| File | Tabs |
|---|---|
| Ready, also after a stopped or failed conversion | Settings, Changes, File |
| Converting or done | Changes, File |
| [Unread](#unread-file) | Settings |

The tab that was shown is kept while the same file stays on the stage. Where Settings was shown, Changes takes its place while the file converts or is done.

### One panel at a time

- Opening Inspect closes the end panel and any popover of the action bar.
- Opening Settings, Help or About closes Inspect. So do opening another conversion, New conversion and Remove from the list.
- Converting, and reading the same file again, leave it open.

### What gives way to Inspect

While Inspect is open the Conversions list is not drawn and the action bar draws no plan line. The Conversions button of the top bar and "Show the conversions list" in the search close Inspect and show the list.

From 1280px up, the [outline](../components-data-and-previews/data-table-and-outline.md#outline) takes the list's place for every family with something to outline. It is `nav.outline` with `data-region="outline"`, at the list's width and with its width handle. It shows Columns or The picture, or the [outline rail](../components-data-and-previews/data-table-and-outline.md#outline-rail-per-family) of the other families.

The stage gains a bar above the preview:

- above the table, the [view bar](../components-data-and-previews/data-table-and-outline.md#table-views);
- above a document, a picture going to PDF or a tagged sound file, the [view switch](../components-data-and-previews/data-table-and-outline.md#family-views), when the file has two views.

### Focus

- Opening Inspect moves focus to the selected tab, or to the control of the setting that was asked for from the search.
- Close Inspect, Esc, and a press beside an Inspect that covers the stage return focus to the Inspect button. The order Esc follows is in [Keyboard shortcuts](../motion-and-accessibility/semantics-and-keyboard.md#keyboard-shortcuts).
- Focus inside Inspect goes to the Inspect button when another file opens over it.
- An open Inspect does not take focus when the file on the stage goes from ready to unread or back.

## Docked action bar

The action bar of a file stage (`.filestage > .bar`) sticks to the bottom of `main.app` (`position: sticky; inset-block-end: 0`), on `--v8-win` with a 1px `--v8-line` top edge. There is no shadow.

The bar gives way in these cases:

| Case | Action bar |
|---|---|
| [Unread file](#unread-file) | Not sticky (`position: static`) |
| Window 300px tall or less | Not sticky (`position: relative`), so it cannot cover the content |
| The bar would leave less than 36px of the stage, room for one control | It has `data-flows` and scrolls with the stage; the control in it that has focus stays in view |
| Window 400px tall or less | Its rows stand closer together |
| Stage under 640px wide | It gives up its start indent |

The controls at the end of a row are one group (`span.bar__acts`): the notice and Convert before a conversion, the buttons after it. The group stays at the end when the row wraps. After a spacer (`.bar__grow`) it stays in one line, except in a stage under 640px wide, where the group itself may wrap. The notice is cut before it would leave Convert. A single control after a spacer goes to the end of its new line as well.

### Stacking order

The bar is drawn over the table that scrolls under it. Both count in the stacking context of `.stage > .app`:

| Part | `z-index` |
|---|---|
| Sticky cells of the table | 1 and 2 |
| Edge fades of the table | 3 |
| Action bar, later in the document than the table | 3 |
| Header cell of an open [type card](../components-data-and-previews/data-table-and-outline.md#data-table), so the card shows whole over the bar | 4 |
| Action bar while Before you convert, Adjust or the target list is open, because a popover counts inside the bar and must cover that card too | 5 |

Do not isolate `.data__frame` while a card is open: a stacking context of its own would push the card under the bar.

### Scroll reserve

The dock wraps as the window narrows. It is about 97px tall at 640px wide and 145px at 320px, which is a 1280x1024 window at 400% zoom. The scroll reserve therefore follows its real height instead of a constant:

- The dock takes the ref callback `reserveDockSpace`. A `ResizeObserver` writes the dock's height to `--dock-h` on the enclosing `div.stage` (on `main.app` outside a stage), and removes it when the dock unmounts.
- It also writes the height once as soon as the dock is drawn, because a control of the new screen can take the focus before the observer reports.
- When the dock grows over the focused control of the stage, as it does when a file of a folder is ticked, the stage scrolls that control back into view.
- `main.app` inherits `--dock-h`, and the [Terminal island](shell-and-frame.md#terminal-island) reads it too.

A `div.bar` must always take this ref.

### Containing blocks

Never make `.panel`, or any element between it and `main.app`, a scroll container (for example with `overflow: hidden` or `overflow: auto`). The dock would stick to that element instead of the workspace.

`main.app` is `position: relative`. It is the containing block for the absolutely positioned `.visually-hidden` status words in sheet and frame rows. Without it they resolve against `div.stage`, and a long list overflows the document and adds a second page scrollbar.

## Window

With no file open the window is titled "Iqleb"; with one, the title also names the file ([Window title](shell-and-frame.md#window-title)). Its default size is 1024×640 and its minimum 560×480. It is created hidden (`visible: false`) and shown once its size, position and background are set:

- Size: the saved size, or the default when no size has been saved. The window and its frame are fitted within the work area of the selected monitor. The startup minimum can shrink when needed to fit the available area. A narrower window, as in the 320px cases on this page, comes from a high [display scale](../motion-and-accessibility/resize-scale-and-contrast.md#resize-scale-and-contrast-scenarios) of the system, because Iqleb has no zoom of its own.
- Position: the saved position when it still overlaps the work area of a monitor, moved as needed to lie inside it. Otherwise the window is centered. On Linux under Wayland no position is kept.
- A window that was maximized when it was saved is maximized again.
- Background: an opaque background in the frame color, `--v8-frame`, which is the color the page paints first: `#E8E8E8` for Light and `#151515` for Dark. System and invalid saved values use the effective window theme.

Windows applies the background to both the native window and WebView. Tauri does not apply it to the WebView layer on macOS.

`decorations: false` makes the app draw its own frame. The macOS configuration restores the system decorations.

## Platform

`platform()` returns `"windows"`, `"linux"` or `"macos"`. Wording, window controls, keyboard shortcuts and theme handling depend on it. For example, the frame reads it for the window controls, the status line for its sentence, and the done action bar for the wording of Show in folder.

It is a function, not a constant, because the authoritative value arrives after the module loads. It starts from the user agent (`detectPlatform`), and the app renders only once `loadAppInfo()` has asked the host ([`app_info`](../../architecture/desktop-ipc/app-history-and-files.md#app_info)). The user agent stays the fallback for a host that gives no answer and for vitest, whose tests choose another platform with `setPlatform`.

## 8. Screens

The screens below are what gui-smoke's screenshot mode captures. Review images come from that mode ([section 17](../review-and-maintenance.md#17-visual-review-screenshot-mode)); no screenshots are committed to the repository.

- File names are `<state>-<width>x<height>-<scheme>.png`, unless the row says otherwise.
- Every screen has the top bar above the stage and the status line under it.
- Unless its row names other sizes, a state is captured at 560×480, 1024×640 and 1280×800.

How to read the table:

- A row holds one state, or a few that belong together. An ending in brackets belongs to every name of its list: "(also `-ar`)" means the name alone and the name with the ending, "(with `-ar`)" only the name with the ending.
- The rows stand in the order in which gui-smoke first captures one of their states. `SHOT_STATES` in `scripts/gui-smoke-shots.mjs` holds the exact order, and `src/docs.designCurrent.test.ts` fails when this table and that list differ.

What gives way as the window narrows, and which check decides it, is in [Resize, scale and contrast scenarios](../motion-and-accessibility/resize-scale-and-contrast.md#resize-scale-and-contrast-scenarios). The [contact sheet](../contact-sheet.md) says which artboard each state is compared with.

One screen has no picture, because it is gone too soon: while a file is read, the panel holds a centered spinner line, "Reading {name}…", with a Cancel button (`.inspecting__actions > button.ghost`) under it.

| State | Narrow (560×480) | Wide (1024×640, 1280×800) |
|---|---|---|
| `idle` | The start screen: the 32px file-import icon, "Drop files or a folder", the sub line, Open files (primary) and Open a folder, and the Supported formats link, centered. With the glowing border of the first light, still | Same |
| `help` | The Help panel on its Start tab, over the stage at the end edge | The Help panel beside the stage, 380px wide, with the start screen live beside it |
| `search` | The search under the top bar over the idle screen: Commands and Options | Same, 500px wide |
| `about` | The About page of the Settings panel: the mark beside "Iqleb 0.1.0" and "إقلب", how to update with the Check for updates button, the license, privacy and video facts, and the open-source notices | Same, beside the stage |
| `help-cli`, `help-formats` (each also `-ar`, `-es`, `-fr`) | Help over the open `data.csv`: the Command line tab with its two commands, left to right in every language, and the Formats tab with every format Iqleb reads and what it converts to | Same, beside the stage |
| `search-groups`, `search-nothing`, `search-values` (each also `-ar`, `-es`, `-fr`) | The search over the open `data.csv` with two finished conversions in the list: the Files and Formats groups, each file with its folder and time, a long file name on two lines, and "Commands and options apply to the open file." at the foot; "Nothing matches “zzz”."; and the values of Theme, the current one checked | Same, 500px wide, over the dimmed window with the Conversions list open |
| `notices` (also `-ar`, `-es`, `-fr`) | The Third-party notices page with the text of the build, left to right in every language | Same, beside the stage |
| `about` (with `-ar`, `-es`, `-fr`) | The About page in Arabic, Spanish and French, of a dated copy from the Windows installer, opened with the keyboard: the page at its start and the focus ring on Back | Same, beside the stage |
| `help` (with `-es`, `-fr`) | The Start tab of Help over the open `data.csv`, in Spanish and French | Same, beside the stage |
| `about-old` (also `-ar`) | The About page of a copy released more than 120 days ago: the age reminder above Check for updates and Dismiss reminder, and the marked version in the status line | Same, beside the stage |
| `terminal-running`, `terminal` | `orders.csv` going to Parquet with the terminal open under the stage: while it converts, the line of the opened file and the command with its start time and Copy; then done, with the result line and its link under them. The stage scrolls behind the done bar, which takes most of its height | Same; the whole table fits above the bar |
| `returning-list-open` | The start screen with a history: the centered "Drop files or a folder" canvas with its red-and-green edge glow (`FirstLight`), Supported formats, Open a folder and Open files. The Conversions list stays closed at this width | The same centered start canvas with its edge glow, and the Conversions list open beside the stage: Today and Yesterday, a failed conversion marked |
| `returning-list-closed` | The same screen after the list was closed | The centered start canvas alone, with its edge glow |
| `past-result` | A past conversion chosen in the Conversions list, which lies over the stage at the start edge with the focus ring on its row; Open and Show in folder stay in reach beside it | The list beside the stage: `orders.csv` with its time and its sizes, Open with and More, Source/Output/Verification provenance cards, and the done bar: "Converted to Parquet", the folder, the time it took, the proof, Copy summary, Convert again and Convert another |
| `past-failed` | A past conversion of `notes.csv` that failed: provenance cards, what went wrong and what to do, Convert again, Start over, Open with and More, no bar. The Conversions list lies over the start of the stage | Same, with the list beside the stage, its row marked with a cross |
| `past-partly` (with `-en`, `-ar`) | A past folder run whose first file is gone, named after its folder: provenance cards, "41 of 42 converted · a.csv is no longer in /tmp/shoot. It may have been moved, renamed or deleted.", Show in folder, Start over and More, no bar; also in a window 320px wide; then the same in Arabic | Same, with the Conversions list beside the stage, its row marked with a warning |
| `settings-keyboard`, `settings-keyboard-system`, `settings-keyboard-modifier` | The Keyboard page with the editor of Open files waiting for a chord, refusing Alt+F4 and refusing a key without a modifier | Same, beside the stage |
| `width-handles` | The Settings panel over the stage, 380px wide: no width handle at this width | The panel at its stored 370px beside the stage, and at 1280px the Conversions list at its stored 316px. A handle itself is drawn only under the pointer or with the focus |
| `settings`, `settings-files`, `settings-appearance`, `settings-presets`, `settings-keyboard-held` (each also `-ar`, `-es`, `-fr`) | The Settings panel over the stage, page by page: the root; File types with six remembered targets, CSV with Convert on drop on; Appearance and language; Presets with one preset; Keyboard with the editor of Open files open, refusing the chord of New conversion and offering "Use it here" | The same pages beside the stage, 380px wide, with the Conversions list at 1280px |
| `on-drop-done` | `data.csv` dropped while Convert on drop is on for CSV: already done, `data.parquet` in the header with both sizes and "50% smaller", the table captioned "The original, as it was read", and the done bar | Same |
| `list-over-stage` (with `-en`, `-ar`) | At 560×480 and 512×320, a past conversion with the Conversions list open over it at the start edge (the right edge in Arabic): its row current, the stage visible beside it | Not taken |
| `adjust-folder-failed` | `orders.csv` with Adjust open after the folder window failed to open: the sentence under Save to, which has the focus ring. Adjust spans the bar and covers the preview | Same; Adjust stands on the bar’s top edge, over the end of the preview |
| `ready-tabular` (also `-ar`) | Stage header with the meta line (CSV · 2 rows · 47.1 KB · 2 columns), and Choose another file, Inspect, Open with and More on one row under it; the data table and its caption with Read every column as text; no Inspect panel; the action bar with Convert to and Convert, without the plan line; then the same in Arabic, right to left | Same; the tools beside the name, and in the bar the plan line and "under 10 seconds" beside Convert |
| `save-to-failed` (also `-ar`) | Adjust open after Save to was refused: "The folder couldn’t be chosen, so nothing changed. Try again; if it happens again, restart Iqleb."; then the same in Arabic | Same |
| `presets-newer` (also `-ar`) | The Presets page over the open file, with presets a newer Iqleb saved: the sentence that they are hidden and left unchanged, without a field or a button to save one; then the same in Arabic | Same, beside the stage |
| `inspect-settings` (also `-ar`) | `orders.csv` with Inspect open on its Settings tab at Everyday: Find a setting, the Everyday and All levels, the caption (CSV → Parquet, the count of settings, "0 set by you") and the Input, Output and Saving groups. The panel lies over the stage; then the same in Arabic, right to left | Same, with the panel beside the stage, 380px wide, and at 1280px the Columns outline at the start edge |
| `inspect-settings-all` | The same tab with All chosen: every setting of the route once, the quote, escape and comment characters and the row group size among them, in groups that end with Saving | Same, beside the stage |
| `inspect-changes`, `inspect-file` (each also `-ar`) | The Changes tab with its two notices, the separator with "Read it with commas" and the column that was read as text; then the File tab: Name, Folder, Size, Format, Read as, and "Iqleb only reads this file. It is never changed."; both also in Arabic | Same, beside the stage |
| `inspect-view-stored`, `inspect-view-written`, `inspect-view-differences` (each also `-ar`) | `orders.csv` (four typed columns, three rows) with Inspect open and the view bar on As stored, As written and Differences: the status "6 of the values shown differ", and in Differences the struck and underlined parts of the six cells; then in Arabic, right to left. No outline at this width | Same; at 1280px the Columns outline at the start edge, with "2 differ", "3 differ" and "1 differs" |
| `inspect-picture` (also `-ar`) | `photo.png` with Inspect open: the picture captioned "The file as it is", no view bar, and the Quality slider in the panel | Same; at 1280px the outline "The picture" with Size, Format, On disk and Colour |
| `ready-notices` | `orders.csv` with a suggested `;` and one column read as text: a warning flag in the `a` header; on the action bar, the notice token open on "Before you convert" with the separator notice, its "Read it with commas" action and a "1 column was read as text" notice; no boxes above the bar | Same |
| `sheets` | One row per sheet with its file, Open and Show in folder after "All sheets" ran, and the done bar: "2 of 2 sheets converted" and Convert another | Same |
| `ready-table` | Ten sampled rows with a null marker, "First 10 rows", a meta line without a row count (CSV · 47.1 KB · 2 columns), and the type card of `city`, open because its header has the focus | Same |
| `table-type-menu` | `data.csv` with the Read as menu of the `id` header open: "Type of id", six types, Whole number checked with the hint "Detected", and under them the sentence about a value that doesn’t fit | Same; the menu stays inside the stage |
| `table-type-menu-opened` (also `-ar`) | The Read as menu opened at this width (one file per size, named `<state>-<width>x<height>.png` without a scheme): under the `id` button, at 560x480 over it for want of room, starting at its start edge (its right edge in Arabic), inside the stage | Same |
| `table-all-types-menu` (also `-ar`) | The all-columns menu of the corner button opened at this width (one file per size here too): "All columns", Every column as text and Detect types checked, from the corner’s start edge (its right edge in Arabic), inside the stage | Same |
| `open-with` | The Open with menu under its button: Default app, Choose another app… and Show in folder, then the sentence that another app opens the original and Iqleb doesn’t change it | Same |
| `table-menu-all-types-detected`, `table-menu-all-types-corner`, `table-menu-column-type`, `table-menu-all-types-text` (each with `-en`, `-ar`, `-es`, `-fr`) | The all-columns menu opened on the `a` header with Detect types checked, then by the corner button, the Read as menu of `a`, and the all-columns menu with Every column as text checked, each in English, Arabic, Spanish and French and also at 512x320 (one file per language and size, named `<state>-<width>x<height>.png` without a scheme): a hint that does not fit beside its label sits under it | Same |
| `table-type-card` (also `-ar`) | `orders.csv` with the type card of the `id` header open: Whole number, "Guessed from the first 10,000 rows" and "Stored in Parquet as INT64"; then the same in Arabic | Same |
| `table-caption-card` (also `-ar`) | The same file read as text: the box ticked in the caption, "Parquet readers see only text", and its card open above the caption, ending "Set for this file"; then the same in Arabic | Same |
| `excel-date-refusal` (also `-ar`) | `people.csv` refused by XLSX: the `born` header and the 1899-12-30 cell marked, and the bar with "Couldn’t convert to XLSX", the fact, the limit, Read every column as text and Choose another format; then the same in Arabic | Same |
| `refusal-block` (also `-ar`) | `IMG_0412.heic` opened: "Iqleb doesn’t convert HEIC", the patent sentence and Choose another file, in place of the start screen; then the same in Arabic | Same |
| `status-long-name` (also `-ar`) | The same refusal for a file with a long name: the status line cuts the name with an ellipsis and keeps Terminal and the version in place; then the same in Arabic | Not taken |
| `dropped-locked` | `data.csv` open with Inspect, a locked workbook dropped on it, and the window made this small after that: Inspect lies over the end of the error box "locked.xlsx: Reading failed"; the separator is still `;`. A drop in a window this small closes Inspect first | Same, with Inspect beside the stage: the box has Try again, Choose another file and Dismiss, and Convert stays in reach |
| `dropped-unsupported` | The same with `IMG_0412.heic` dropped: the error box names it and says why | Same; the box offers Choose another file and Dismiss |
| `dropped-picture` | The CSV chosen again from the Conversions list after a dropped picture opened: no box, the separator still `;` | Same |
| `help-rtl` | The Help panel in Arabic with the Arabic CSV open, right to left | Same, with the panel at the left of the stage |
| `ready-table-ar` | Arabic data table, right to left: Arabic and Latin text values, a decimal column, a null marker and an empty cell | Same |
| `error` | The error box above the start screen: a compressed file that expands too much, with Choose another file and Dismiss | Same |
| `locked-workbook` (also `-ar`) | The same box for a workbook with a password: "The file is encrypted", what to do, Choose another file and Dismiss; then the same in Arabic | Same |
| `rows-question` (also `-ar`) | `orders.csv` with 2,500,000 rows and target XLSX after Convert: the data table, and on the bar "Too many rows for Excel" with the row count, the limit and "Fits on 3 sheets", then Cancel, Choose another format, Split by a column and Continue on more sheets | Same |
| `split-preview` (also `-ar`) | The same file split by `city`: the select, "5 sheets · 2,500,000 rows" and the list of sheets, "Oslo (2)" marked "continued", above the data table | Same |
| `split-refused` (also `-ar`) | The same split by `total`: under the select, that more than 200 sheets are needed; Convert waits | Same |
| `ready-docx` | Meta line (DOCX · 47.1 KB · 1 table · 1 picture), reading view with a heading, a paragraph, a nested list and a two-row table, action bar | Same |
| `notices-latin-first-ar` | `references.docx` in Arabic with the notice token open: seven notices whose sentence starts with a Latin word, each from right to left | Same |
| `ready-pdf` | Meta line (PDF · 2 pages, a table, a picture and a scanned page), reading view with "Page 1", its text and "Page 2 is a scanned image" marked "Stays a picture", and on the action bar the closed notice token "1 page stays a picture" with +1 | Same |
| `done` | PDF to DOCX: the header shows the written file with the sizes, the reading view, and the action bar: the notice "1 page was written as a picture", circle-check, "Converted to DOCX", "Saved in /tmp · under a second", Open and Show in folder, the proof with "1 to look at", then Copy summary, Convert again and Convert another | Same |
| `scanned-left-out` (with `-en`, `-ar`) | A PDF with a scanned page written as Markdown, which cannot keep the page: above the result, "Page 2 left out · Scanned: it has no text to read. Word keeps it as a picture.", then "Converted to Markdown" with "1 of 2 pages written" and "1 to look at"; then the same in Arabic | Same, with the caption "The original, as it was read" in view |
| `lost-labels` (with `-en`, `-ar`) | A done conversion that lost value labels: above the result, "2 columns lost their labels · Only the stored values were written. Parquet and Arrow files keep the labels."; then the same in Arabic | Same |
| `notice-token` (also `-ar`) | The PDF with the notice token closed again by Escape, the focus ring on it; then the same in Arabic | Same |
| `converting` | The table under the header, and the action bar: "Converting to Parquet", the progress bar, the percentage (the time left joins after a few seconds of real progress), Cancel, and the line that the file appears when it is complete. The glow runs under the stage | Same |
| `stopped` | After Cancel: the ready controls again, with "Stopped. No new file was saved; the original is unchanged." and Convert again under them | Same |
| `failed` | A conversion that failed: crimson circle-x, the title, one sentence, Try again and Dismiss, and "No new file was saved; the original is unchanged." | Same |
| `done-proof` | `orders.parquet` with "from orders.csv, 100 B" in the header, its first rows captioned "First 2 rows, read back from the file", and the proof with the link "rows and columns checked by reading the file back" | Same |
| `done-proof-check-open` | The same with the link pressed: the new file opens, the row count matches, the column count matches, and what was not checked, the values in the cells. The list takes the place of the table | Same |
| `done-copy-refused` | The same after the clipboard refused Copy summary: "Couldn’t copy to the clipboard. The summary is selected below, ready to copy.", and the selected text in a box with the focus ring | Same |
| `failed-kept` | A file that was written but differs on reading back: "The file was written, but the check found a difference", the two counts, Show in folder, Try again and Dismiss, and the folder it was kept in | Same |
| `open-failed` (also `-ar`) | The done face after Open was refused: above the result, "Couldn’t open the file or folder" with the reason of the system and Dismiss; then the same in Arabic | Same |
| `drag-over` | The start screen while orders.csv is dragged over it: the ring around the stage, "Drop to open orders.csv", the buttons hidden | Same |
| `checking-file` (also `-ar`) | The moment after the last row: "Checking the file…", the bar full, Cancel dimmed, "The new file is saved and is being read back. The original is unchanged." and the status Checking; then the same in Arabic | Same |
| `selection-ready` | Two chosen files as one plan: "2 files" and "Selection" in the stage header, one CSV kind, open, with both files, their own Becomes lists and Open alone | Same |
| `ready-image` | Meta line (format, size in pixels, "Has transparency"), the thumbnail made as small as the room above the bar, and the action bar with the notice token "Any transparent area becomes white" | Same; the thumbnail at its own 480×320, captioned "The file as it is · 1200 × 800 px", and the plan line "Quality 90 · Next to the original" |
| `image-settings`, `png-compression` | Inspect at All over a picture: PNG to JPG with the Quality slider at 90 and "JPG has no lossless mode" beside the switched-off lossless box; then PNG to PNG with PNG compression set to "Fast, larger file" | Same, beside the stage |
| `camera-data` (with `-en`, `-ar`) | A photo converted: above the result, "Picture details (EXIF) were left out · Camera, date and place are not copied to the new file."; then the same in Arabic | Same |
| `jpg-opaque`, `jpg-clear` | A PNG going to JPG: without transparent pixels there is no notice; with them the token says "Transparency becomes white" | Same |
| `gif-transparency` (with `-en`, `-ar`) | A PNG written to GIF: above the result, "Partial transparency was written over white · GIF can’t store partly transparent pixels."; then the same in Arabic | Same |
| `ready-audio` (also `-ar`) | `song.wav` going to FLAC with Inspect open over it on the Settings tab at All: a sample rate and a FLAC level set by hand, each with its dot; then the same in Arabic, right to left | Same, beside the stage: the meta line (WAV · 30:00 · 47.1 KB · PCM 16-bit · 44.1 kHz · Stereo) and the one-row stream list; at 1280px the Streams rail at the start edge |
| `audio-same-format` | The same file with WAV chosen: the notice "This file is already WAV" in the action bar, and Convert switched off | Same |
| `ready-table-pdf` (also `-ar`) | Two-sheet workbook with PDF chosen and Inspect open over it on the Settings tab at All: the Page layout group with landscape chosen and the header repeat cleared, each with its dot; then the same in Arabic, right to left | Same, beside the data table |
| `frames` | One row per frame with its file, Open and Show in folder after "Convert every frame" ran, and the done bar "3 of 3 frames converted" | Same |
| `slide-map` (also `-ar`) | A three-slide deck going to PNG: the slide map with "Chart" on slide 2 and "Hidden" on slide 3, and both caption items; then the same in Arabic, right to left: slide 1 at the right, "مخطط" and "مخفية" | Same |
| `slide-marks` (also `-ar`) | A 24-slide deck going to PNG with up to three words on a slide, each on its own line: the warning icon beside the number and the amber edge on the slides that get a gray box, plain words for animations, transitions and hidden slides; then the same in Arabic, right to left | Same |
| `stage-cues` (also `-ar`) | An SRT file going to VTT: the cue list with Start, End and Text, an italic Arabic cue, markup shown as text, and the caption "First 3 cues, read as Windows-1256"; then the same in Arabic, right to left | Same |
| `stage-archive` (also `-ar`) | A ZIP going to TAR: three folders and an Arabic-named file with Files and Declared size, the line "More entries are not listed" and the archive caption; then the same in Arabic, right to left | Same |
| `stage-model` (also `-ar`) | An OBJ going to STL: the key-value facts with Triangles, Vertices, Groups, Materials, "Left out" and "Polygons become triangles", and the caption "No picture: Iqleb doesn’t draw 3D models"; then the same in Arabic, right to left | Same |
| `stage-tags` (also `-ar`) | A tagged FLAC going to WAV: the one-row stream list, the tag rows with the fields WAV cannot hold marked "Left out", and both caption items; then the same in Arabic, right to left | Same |
| `stage-pdf-marks` (also `-ar`) | A three-page PDF going to Word: the facts line with tables, pictures and one scanned page, the reading view with "Stays a picture" on the scanned page line, and the caption "The whole file, as it was read"; then the same in Arabic, right to left | Same |
| `stage-pdf-tables` (also `-ar`) | The same PDF going to Excel: two ruled tables with name, page, rows and columns, "Low confidence" on the second, and the caption; then the same in Arabic, right to left | Same |
| `stage-picture-pair` (also `-ar`) | A PNG converted to JPG: "The original" and "The result" under their format and size, one above the other, and the caption "The picture as JPG holds it"; then the same in Arabic | Same, side by side; in Arabic the original on the right |
| `stage-pages-on-paper` (also `-ar`) | A four-page TIFF going to PDF on A4 with a 20 mm margin: four papers in one scale (portrait, portrait, landscape, portrait) with "Scaled to 44%", "Fills the page", "Scaled to 73%" and "Its own size"; then the same in Arabic | Same |
| `stage-pages-margin` (also `-ar`) | The same pages with Inspect open: the dashed margin line on every paper and the caption item "the dashed line is the 20 mm margin"; then the same in Arabic | Same, with Inspect beside the pages, which scroll sideways |
| `inspect-outline-slides`, `inspect-outline-streams`, `inspect-outline-audio`, `inspect-outline-cues`, `inspect-outline-folders`, `inspect-outline-model`, `inspect-outline-pages`, `inspect-outline-document`, `inspect-outline-families`, `inspect-outline-font` (each also `-ar`) | Each family with Inspect open, after choosing a rail row where one leads somewhere: the marked slide, stream, entry, page or heading in the preview. No outline at this width; the view switch above a PDF, a DOCX and the tagged FLAC | Same at 1024px; at 1280px the rail at the start edge: Slides, Streams, Cues with two plain construct rows, Folders, The model as key and value, Pages, Outline, Families and The font, the chosen row current |
| `inspect-view-structure` (also `-ar`) | The PDF with Structure chosen: Pages 3, Tables "2, on pages 1 and 3", Pictures "1, counted, not shown", Scanned pages "1, on page 2", captioned "What was read from the file"; then the same in Arabic | Same; at 1280px the Pages rail with plain rows |
| `inspect-view-tags` (also `-ar`) | The tagged FLAC with Tags chosen: the tag facts alone; then the same in Arabic | Same; at 1280px the Streams rail with a plain row |
| `inspect-view-one-page` (also `-ar`) | The four-page TIFF going to PDF with One page chosen: page 3, landscape, drawn alone and larger, captioned "One page, larger"; then the same in Arabic | Same; at 1280px the Pages rail with Page 3 current |
| `slides` | One row per slide with its file, Open and Show in folder after "Convert every slide" ran, and the done bar "3 of 3 slides converted" | Same |
| `done-ar` | The done face in Arabic, right to left, after a CSV is written to Parquet; each size in the header keeps its unit and the folder stays left to right | Same |
| `stage-unread` (also `-ar`) | `latin1.csv`, refused as not UTF-8, with Inspect open over the stage on the Input group: "CSV", "7 settings", "0 set by you" and the text options, which scroll; then the same in Arabic. The file is opened in a wider window, because [one opened this narrow](#unread-file) keeps Inspect closed while there is a failure | The stage header (CSV) with Choose another file, the failed face at the bottom with the reason, and Inspect beside the stage |
| `sheets-running`, `sheets-stopped` (each with `-en`, `-ar`, `-es`, `-fr`) | A workbook with three sheets in the four languages. Running: the first sheet with its long file name, Open and Show in folder, the others in progress, "1 of 3 processed". Stopped: one sheet written, one that couldn’t be read with its reason, one canceled before it started, and "1 of 3 sheets converted" | Same |
| `plan-kinds-ready`, `plan-kinds-finished` (each with `-en`, `-ar`) | At 320×1300 only: eleven files, one of each kind Iqleb converts and one it does not. Every kind keeps its name, under its controls, with its Becomes list; then finished, with the format each one became; both also in Arabic | Not taken |
| `fact-line-wrapped` (with `-en`, `-ar`) | A header whose facts do not fit beside the tools: each fact on a line of its own with its dot after it, never before it; then the same in Arabic | Same; the tools on one row |
| `bar-beside-settings` | A ready file with Settings over the stage. Also at 640×400, where both stand side by side: the tools wrap to three rows and Convert goes under the Convert to list | Settings beside the stage: the tools on a second row, and the bar without its plan line and its time |
| `plan-ready` (also `-ar`) | A folder of three CSV files, two JPG pictures, a HEIC photo and a README: the folder header with its file count, size, "5 to convert" and "2 skipped", the table with CSV tables and JPG pictures and their choices, HEIC with its refusal sentence and Other files, the caption, and the bar with "Next to the original", the notice token and "Convert 5 files"; no Size column at this width; then the same in Arabic, right to left | Same, with the Size column, and the plan line "Next to the original · Parquet · PNG" |
| `plan-running` (also `-ar`) | The same plan converting: Result in place of Becomes, "0 of 3 · Parquet" on the kinds and "Converting 0 of 5…" on the bar; then the same in Arabic, right to left | Same |
| `plan-done` (also `-ar`) | "Converted 5 of 5 files", "Saved next to the originals", Show in folder, Convert another, the proof with "every result checked by reading it back"; then the same in Arabic, right to left | Same |
| `plan-replaced` (also `-ar`) | The finished plan where results took the place of older files: the proof adds "3 older files replaced"; then the same in Arabic | Same |
| `plan-lossy`, `plan-lossy-list` (each with `-en`, `-ar`) | At 320×1600 and 560×900: a finished plan with one lossy file, its kind open, the loss under the file, "1 file lost something" above the result; then that line pressed, its list "What changed" with the file each notice is about; both also in Arabic | Same |
| `plan-lossy-list-terminal` (with `-en`, `-ar`) | A finished plan of fourteen files that all lost something, with the terminal open: the list "What changed" over it, which scrolls under its heading; then the same in Arabic | Same |
| `plan-sound` (with `-en`, `-ar`); `plan-sound-settings` | At 320×1600 and 560×900: a folder with sound files whose sample rate and channels are set: the bar names both and where the files go; then in Arabic, and Adjust open in French | Same, followed by the targets, and Adjust as "Réglages de ce dossier" with Réinitialiser and a dot at both settings |
| `plan-set` (with `-en`, `-ar`) | At 320×1600 and 560×900: a folder of tables, pictures and a sound file with six settings set by hand; the bar names them, each behind its dot, and then "Next to the original"; then the same in Arabic | Same, followed by the targets as far as the line goes |
| `plan-settings` (with `-en`, `-ar`) | The same plan with "Settings for this folder" open: the settings of every kind once, a dot at each of the six, and Reset; then the same in Arabic | Same; the list scrolls |
| `plan-one-pdf` | A folder of an animated GIF and two JPG pictures, all to PDF, with "Settings for this folder" open: One PDF for all pictures and Put every frame in the PDF both on | Same, with "Next to the original · PDF · One PDF · Every frame" on the plan line |
| `plan-one-pdf-done` | The same folder converted: the row One PDF with the picture count, the file, its size, Open and Show in folder, and "Part of the one PDF" at the file of the open kind | Same |
| `plan-stopped` (also `-ar`) | "Stopped after 2 of 5 files", "3 not started" and Convert the rest; then the same in Arabic, right to left | Same |
| `plan-bulk` (also `-ar`) | Every file ticked: the bulk row above the bar with "5 files selected", its "Convert to…" list, Skip, Follow their kind and Clear selection; then the same in Arabic | Same |
| `plan-failed` (also `-ar`) | A run where one CSV file and one JPG failed: the table "2 files failed" first, with Choose another format and Try again, and on the bar the warning mark, "Converted 3 of 5 files" and Try the failed files again; then the same in Arabic | Same; under that table both kinds are open with "2 of 3 converted, 1 failed" and "1 of 2 converted, 1 failed", each file with its result or its reason |
| `plan-failed-narrow` (with `-en`, `-ar`) | The same run in a window 320px wide and 1300px high, without the Size column: "2 files failed" with the target, the problem and the fix of each file, the kinds with Open and Show in folder under each result, and the whole bar; then the same in Arabic | Not taken |
| `terminal-long` (with `-en`, `-ar`) | A finished conversion of a file with a very long name, the terminal open: the name wraps in the header, and in the terminal each part of a line is cut with an ellipsis of its own; then the same with an Arabic name, the terminal still left to right | Same |
| `terminal-copy-refused` (with `-en`, `-ar`) | The same after the clipboard refused: "Couldn’t copy the command" in the terminal’s header | Not taken |
| `settings-kept-aside-start`, `settings-kept-aside-file` (each with `-en`, `-ar`) | Settings that could not be read: above the status line, the sentence that Iqleb started with the defaults and kept the file, with its path and Dismiss; over the start screen, then with a file open; both also in Arabic | Same |
| `settings-not-saved` (with `-en`, `-ar`) | Settings that could not be saved, with a file open: above the status line, the sentence with the path and the system’s reason, and Dismiss; then the same in Arabic | Same |
| `whats-new` (with `-en`, `-ar`) | The start screen after an upgrade, with the What’s New banner above it; also in a window 320px wide; then the same in Arabic | Same |

## Implementation and checks

Source files:

- `src/components/stage/FilePanel.tsx`, `src/components/stage/UnreadStage.tsx` and `src/components/stage/StageHeader.tsx` render the file stage and its header. `textOptionsOpen` says that the text options of a file were asked for.
- `src/components/inspect/` holds `InspectPanel`, which `FilePanel` and `UnreadStage` render. `AppShell` renders the empty `aside` and `InspectPanel` fills it through a portal, because the notices and the facts it shows are computed in `FilePanel`. The two meet in `InspectContext` (`src/hooks/useInspect.ts`). `panelWidth` is the stored width of the end panel and of Inspect.
- `src/dockReserve.ts` holds `reserveDockSpace`, which sets `--dock-h` and `data-flows`.
- `src-tauri/tauri.conf.json` and `tauri.macos.conf.json` hold the window's title, sizes and decorations. `src-tauri/src/window.rs` restores the window.
- `src/currentPlatform.ts` holds the platform value and its functions, and `src/platform.ts` re-exports them. `src/i18n.ts` words errors by platform and imports `src/currentPlatform.ts` alone, because the test setup loads `i18n` before a test can mock the Tauri host that `loadAppInfo()` calls. `src/main.tsx` waits for `loadAppInfo()` before it renders.

Checks:

- `src/dockReserve.test.tsx` fails when a `div.bar` does not take the ref `reserveDockSpace`, and when there is more than one `div.bar` in the components.
- gui-smoke "error-width" measures the error box: at 320px its text is at least 200px wide.
- gui-smoke "bar-popovers" opens each popover of the bar over a wide table at 400px, in English and Arabic, with and without an open type card.
- gui-smoke "tab-stops-in-view no Tab stop is hidden under the dock" moves with Tab through the ready, sheets, image and folder plan screens at 320x256, 640x400 and 1024x700, in English, Arabic, Spanish and French.
- gui-smoke "tab-stops-in-view the dock sits on the bottom edge or in place" checks, at the two larger of those sizes, that a docked bar still sits on the bottom edge.
- gui-smoke "status-line-clear nothing lies over the status line" hit-tests 48 points of the status line before and after each of those walks. None may belong to the dock or to anything else but an open type card.
