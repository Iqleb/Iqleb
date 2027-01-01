# Inspect panel, search, menus and tooltip

Part of [Components: start screen, Settings panel, Help, About, search, menus and tooltip](../components-dialogs-and-menus.md). This page describes the Inspect panel, the search opened from the top bar, the menus of the stage header and of the data table, and the tooltip.

## Inspect panel

[Inspect](../layout-and-screens/workspace-stage-and-screens.md#inspect) opens an end panel with up to three tabs:

| Tab | Shown |
|---|---|
| Settings | While the open file is ready to convert, also after a stopped or failed conversion, and for an unread file |
| Changes | For every file that was read |
| File | For every file that was read |

Settings is selected when a file opens. While a file converts or is done there is no Settings tab: where it was selected, Changes is.

The parts of the panel:

- The head is `header.endpanel__head.inspect__head`: the tab list, then Close Inspect. The icon of Close Inspect is level with the words of the tabs, or of their first row where they take two.
- The line under the selected tab stands at the foot of the head, or of its row. The head has no line of its own.
- The body is `div.endpanel__body.inspect__body`, the `tabpanel` of the selected tab, with `data-inspect` naming it. It is a [tab stop](../components-controls-and-feedback/controls-and-notices.md#segmented-control-and-tab-list) on File, and on Changes while no message has an action or a choice.

An [unread file](../layout-and-screens/workspace-stage-and-screens.md#file-stage) has the Settings tab alone, on All, with the text options its format takes: nothing was read, so there are no changes and no facts to list.

### Settings tab

The tab holds every setting of the open route once: each row of the [settings registry](../components-controls-and-feedback/planning-settings-and-terminal.md#settings-registry) that applies to the route and whose level is not `later`.

From top to bottom it has the tools row, the list, the why footer and, while the conversion has one, its [command line](../components-controls-and-feedback/planning-settings-and-terminal.md#command-line-and-copy-as-command). Only the list scrolls. In a window at most 400px high the whole tab scrolls instead, because the list alone would have no room left.

"All settings in Inspect" at the foot of Adjust closes Adjust and opens this tab.

#### Tools row

`div.inspect__tools` holds two controls:

- The text field "Find a setting", 28px high with the search icon at its start.
- The [segmented control](../components-controls-and-feedback/controls-and-notices.md#segmented-control-and-tab-list) "Settings shown", with Everyday and All.

| Level | Rows |
|---|---|
| Everyday | The Everyday rows and every row set by hand, the rows Adjust shows |
| All | Every row |

Everyday is chosen each time a file opens, and the choice is kept while the same file stays on the stage. The field keeps 124px, so in a narrow panel the segmented control goes under it.

Find works on the rows of the chosen level:

- It keeps the rows whose visible text (label, hint and choices) holds what was typed, in any case, and hides a group left without a row.
- With no row left, the list says "No setting matches “widht”." under the caption, for the text "widht".
- Focus stays in the field as the list changes.
- The field is emptied when Inspect closes.

#### List of settings

`div.inspect__settings` holds, in this order:

1. The caption `p.inspect__caption`, with the middle dots of a stage caption between its parts:
   - the route, as in "CSV → Parquet", or "CSV" alone for an unread file, which has no route yet
   - "11 settings", which counts every row the tab can show, the two of Saving included, whatever the level shown
   - "2 set by you"
2. One `section.inspect__group[data-group]` for each group that has a row, in the order Input, Selection, Page layout, Output, Run. Its `h3` names it. The page estimate of a table printed to PDF ends Page layout.
3. Saving, with the two rows of [`SavingGroup`](../components-controls-and-feedback/action-bar-and-progress.md#action-bar). An unread file has no Saving group.
4. "Reset all", while at least one row is set by hand. It puts every such row back and moves focus to Find.

A route without a setting of its own says "DOCX → Markdown has nothing to choose but where it is saved." above Saving.

The rows are the `div.adjust__row[data-setting]` rows of Adjust, drawn by the same option components. A control changed here is therefore the control Adjust and the plan line show, and the value the conversion sends.

- A row set by hand has the dot, 11px before the first line of its label, and ", set by you" in that label.
- When the list is less than 296px wide, each control stands under its words and takes the whole line.

#### Why footer

`p.inspect__why` is at least 84px tall. It reads "Point at or focus a setting to read what it does." until the pointer or the keyboard reaches a row. Then it holds that row's label in bold, its `why` sentence, and its command-line flags in monospace, left to right.

- The row it explains is marked `data-current`: a tinted background, and an outline in forced colors.
- When the footer grows, the setting that has focus is scrolled back into view.
- The footer is `aria-live="off"`. Each control is described by the `why` of its row through `aria-describedby`, beside any hint it already had, so a screen reader hears it with the control and not twice.

### Changes tab

The tab reads "Changes", and "Changes 2" when there are two entries.

| State | What it lists |
|---|---|
| Ready, also after a stopped or failed conversion | The messages of the [notice token](../components-controls-and-feedback/controls-and-notices.md#notice-token-and-before-you-convert), in the same order |
| Converting | What was said before the conversion started, without the actions |
| Converted | The messages of the What changed line, in the same order |
| Ready or converting, with nothing to list | "Nothing to note before converting." |
| Converted, with nothing to list | "The conversion reported no changes." |

Each entry is the icon of its tone, the title in bold and the body. Warnings come first because both lists already put them first. An action a notice carries ("Read it with commas", "Got it") works as in the notices popover and leaves focus on the Changes tab.

### File tab

The tab is a description list, `dl.inspect__facts`, with these rows:

1. Name, which is bidi-isolated.
2. Folder, printed as the system gave it, with its own separator, left to right.
3. Size.
4. Format.
5. "Read as", with one `dd` for each fact about how the file was read:
   - the encoding and the separator, each with its source in brackets (chosen by you, declared by the file, detected, the default)
   - the sheet or table that was read
   - the facts of the stage header: rows and columns, pages, picture size and color type, duration

A fact the inspection does not carry has no row: a file with no size reported has no Size row, and a bare file name has no Folder row.

The tab always describes the original, also once the conversion is done, and ends with "Iqleb only reads this file. It is never changed."

## Search

The search of the top bar finds files, formats, commands and options. It lists what the window can do at that moment: a command that could do nothing is not listed, so no row is a dead control.

### Opening and closing

`button.topbar__search`, a 28px field-shaped button in the middle of the top bar that reads "Search files, formats and commands", opens the search. So does the `search` [shortcut](../motion-and-accessibility/semantics-and-keyboard.md#keyboard-shortcuts). At 800px and under the field is not drawn, and `button.iconbtn.topbar__search-icon` beside Help takes its place. Both carry `aria-haspopup="dialog"` and the `search` binding. The field prints no key ([`canvas-items-left-out.md`](../canvas-items-left-out.md)).

Closing returns focus to the control that had it before the search opened, by the [quiet-focus rule](../motion-and-accessibility/motion-contrast-and-focus.md#focus): after a choice with the pointer it shows neither its ring nor its tooltip. A command that opens a panel then moves focus into that panel.

The search is removed from the page before focus moves. While a modal dialog is open the page behind it is inert and cannot take focus, so the shell commits the close first and focuses the control after.

### Frame

The search is a native `dialog.palette` named "Search", opened with `showModal()`, so the page behind it is inert.

- No app shortcut runs while a `dialog[open]` exists ([Keyboard shortcuts](../motion-and-accessibility/semantics-and-keyboard.md#keyboard-shortcuts)). A dragged or dropped file is ignored: no ring or heading shows and nothing opens.
- It is `min(500px, 100vw - 16px)` wide, as tall as its rows and at most `min(440px, 100dvh - 48px)`, 2px under the top edge.
- It is drawn on `--v8-up2` with `--v8-pop-shadow` over a `--v8-scrim` backdrop, and has no open or close animation.
- It is a flex column in which only the list shrinks. WebKitGTK stretches a `1fr` row to the greatest height, which would leave a search without a match mostly empty.
- A press on the backdrop closes it. One that began in the search, as when text is dragged out of the field, does not.

### Field

`input[role=combobox]` has focus for as long as the search is open. It points at the active row with `aria-activedescendant`, on Linux with [`data-current-row`](../motion-and-accessibility/semantics-and-keyboard.md#speech-that-webkitgtk-leaves-out).

- The field is the only Tab stop. The list scrolls, so it carries `tabindex="-1"`, and a press on the list or its scroll bar leaves the focus in the field.
- An arrow key, a new search and a change of level (the list, or the values of an option) scroll the active row into view. The pointer, which marks the row it moves onto, scrolls nothing.

| Key | What it does |
|---|---|
| Down, Up | Moves the active row, and stops at the last and the first one |
| Enter | Chooses the active row |
| Esc | Steps back one level: from an option's values to the list, and from the list it closes the search |

### Rows and groups

`div.palette__list[role=listbox]` holds one `role=group` per group that has a match, always in this order:

| Group | Rows | Choosing one |
|---|---|---|
| Files | Each conversion in the list, past ones too, except the one on screen | Shows it |
| Formats | "Convert to {target}" for each target the open file offers except the chosen one | Sets the target; it does not convert |
| Commands | The [commands](#commands) that can run now | Runs the command |
| Options | The [options](#options) of the open route and of the app | Goes to the setting, or lists its values |

A row is `div.palette__option[role=option][data-item]`, at least 34px tall. Its hint, `span.palette__hint`, stands 6px after the label in the muted caption, or under a label that leaves it no room. Both wrap and neither is ever cut.

The hint of a file is the folder it was opened from, when that is known, and its day and time ("Documents · Today 10:21"). Its state follows only while it is not done for every file ("Converting", "Failed", "41 of 42 converted").

Typing filters the rows: every word typed must appear in a row's label or hint, in any case. With no match the list is replaced by "Nothing matches “{query}”.".

### Commands

The commands stand in this order:

| Command | Hint | Listed |
|---|---|---|
| Open files, Open a folder | None | While no work runs |
| New conversion | None | Once something is open |
| The plan's own Convert, with the words of its button ("Convert 12 files") | None | While a plan that can start waits |
| Conversion settings, which opens [Adjust](../components-controls-and-feedback/controls-and-notices.md#what-gives-way-in-the-bar) | None | While a plan line exists |
| Copy as command | "Conversion" | While there is a command |
| Show or Hide the terminal | "Panel" | Always |
| Inspect or Close Inspect | None | While the stage header has its Inspect button |
| Show or Hide the conversions list | None | While the list has a row |
| "Every column as text", "Detect column types" | "Column types" | While the table on screen can have its [column types chosen](../components-data-and-previews.md) |
| Settings and its File types, Appearance, Presets and Keyboard pages, Help, Supported formats, About Iqleb | None | Always |
| Clear the conversions list, which acts [at once](start-settings-and-help.md#clear-the-conversions-list) | None | While the list has a row |

One open file has no Convert row: converting stays with the Convert button and its shortcut, where the blocked state and its reason are shown.

### Options

The settings of the open route come first, each by its label with "Setting · Output" as the hint, where "Output" is its group.

| Row chosen | What opens |
|---|---|
| An Everyday row, or one set by hand | Adjust, with the control of that setting focused |
| Any other row, or any row while Inspect hides the plan line | Inspect on Settings, with All chosen and the control of that setting focused |

Then come Theme, Language, Remember the target for each kind of file, Convert with Iqleb in Finder (on a Mac), Column types and If it exists, each with its current value as the hint. Such an option changes in place, and Settings is not opened:

1. Choosing the row lists its values in the same dialog. The option's name stands before the field (`span.palette__crumb`), and the listbox is named "Values of {option}".
2. The current value is marked with a check and "Current" and is the active row. Typing filters the values.
3. Choosing a value applies it at once, as the Settings control would, and returns to the list with the option still active. A `role="status"` line says "{option}: {value}".

### Foot of the search

While the open file waits for Convert, `p.palette__foot` says "Commands and options apply to the open file." under the list, in the muted caption below a hairline. It stays in place while the list scrolls, and it describes the field to a screen reader (`aria-describedby`).

With a file open, the line is not there in these cases:

- An option's values are listed, because Theme and Language belong to the app.
- A conversion runs or is done, because no row is then about the file.

## Menu

A menu is a button that opens a short list of actions. The stage header's [More](#more-menu) and [Open with](#open-with-menu) use it, and the [table menus](#table-menus) follow the same recipe.

### Parts of a menu

The component is `Menu({ className, label, items, footer, wide, children })`, and its root is `span.menu`.

- The trigger is a `button` with `aria-haspopup="menu"` and `aria-expanded`; `children` is its content. With `label` it is an icon button: the label is its `aria-label` and its [tooltip](#tooltip). Without `label` the button's text names it.
- The popup is `div.menu__pop` with the items in `div[role=menu]`, named by `label` when there is one.
- Each item is `button.menu__item[role=menuitem]` with `tabindex="-1"`. An item's optional `title` is its [tooltip](#tooltip) and its `aria-description`, never a native `title`. An item with `separated` has `div.menu__sep[role=separator]` before it.
- `footer` is one sentence in `p.menu__foot` after the menu, not an item of it. It describes the menu (`aria-describedby`).

### Keyboard and pointer

| Input | What it does |
|---|---|
| A press on the button, Enter or Space on it | Opens the menu with focus on the first item; closes an open one |
| Arrow Down or Arrow Up on the button | Opens the menu with focus on the first or the last item |
| Arrow Down, Arrow Up in the menu | Move through the items and wrap |
| Home, End | Jump to the first and the last item |
| Enter, Space, or a press on an item | Closes the menu, returns focus to the button and then runs the item |
| Escape | Closes and returns focus to the button, also when a shortcut moved focus elsewhere |
| Tab | Closes, returns focus to the button and then moves on as Tab does |
| A pointer press outside `span.menu` | Closes without moving focus |

While it is open the menu is a layer for the keyboard dispatcher (`[role="menu"]`), so Escape reaches neither a panel nor Cancel ([Keyboard shortcuts](../motion-and-accessibility/semantics-and-keyboard.md#keyboard-shortcuts)). The other shortcuts still run.

### Position and look

- The popup is `position: fixed`, so the stage does not cut it. It stands 4px under the button with its end edge on the button's end edge, so it opens toward the start and mirrors in Arabic. It keeps 4px inside the window.
- It follows the button when `main.app` changes its size or something scrolls.
- It is 220px wide, 260px with `wide`, and never wider than the viewport less 32px. It is never taller than the viewport less 16px, where it scrolls.
- An open menu lifts the stage over the terminal (`src/styles/terminal.css`). A list or panel that covers the stage lies over both.
- It has `--raised`, `--shadow-raised`, the `--s-2xs` radius and `z-index: 15`, under the tooltip.
- Rows are at least 32px tall with `--type-body` and the ghost button's hover fill. The footer is `--type-meta` in `--text-secondary`.
- In forced colors the popup has a 1px `CanvasText` border.

### More menu

More stands at the end of the stage header: a 28px icon button with the three-dots icon, named "More". Its items depend on what is shown:

| Shown | Items |
|---|---|
| One file: ready, stopped, failed, done, [unread](../layout-and-screens/workspace-stage-and-screens.md#file-stage); any past row, also of several files; every sheet or frame, finished | Copy the file name, Remove from the list |
| One file while it converts; every sheet or frame, running | Copy the file name |
| A folder plan or a selection, ready or ended | Show every file, Hide every file, Remove from the list |
| A folder plan or a selection, running | Show every file, Hide every file |
| The refusal block; a file being read | No More button |

- A folder plan or a selection has no single name to copy.
- A running conversion cannot be removed: Cancel is the way out.
- When no item applies there is no button, because a menu with nothing in it is a dead control.

Copy the file name writes the name the header shows: base name with extension and without the direction marks around it. On the done face the name is the result's, and on the past row of a folder run it is the folder's. The live region says "Copied the file name", or "Couldn’t copy the file name" when the clipboard refuses.

Remove from the list removes the shown conversion from the Conversions list at once, with no question. No file on disk is touched: the source and every result stay where they are.

- The window then shows a remaining conversion opened in it: the last one opened before the removed one, else the next one opened after it, else the start screen. Past rows and unread files are not candidates.
- The stored runs of the conversion are deleted from `history.json` with `remove_history_entries` ([history](../../architecture/desktop-history.md#commands-and-the-event)). A past row passes its own id.
- The live region says "Removed {name}" with the name the list showed.
- Focus goes to More on the conversion now shown, else to the start screen's first button, else to the progress of a running conversion.

### Open with menu

Open with is a labeled 28px button, "Open with" and a chevron, before More. It keeps the selected fill while its menu is open. The menu is 260px wide and holds, in this order:

1. "Default app".
2. "Choose another app…", on Windows only.
3. A separator.
4. "Show in folder", with the tooltip the done bar's button has.
5. A footer that says which file is meant: "Opens the result, {name}, in another app. Iqleb doesn’t change it." or "Opens the original, {name}, in another app. Iqleb doesn’t change it."

The file depends on what is shown:

| Shown | File |
|---|---|
| Ready, stopped, failed, unread | The source |
| Done | The result |
| Every sheet or frame, finished | The source; each result row keeps its own Open and Show in folder |
| A past row that is done, with one result that is still there | The result |
| Any other past row of one file whose source path was kept: several results, no result, a result that is gone, stopped or failed | The source |
| Converting, a file being read, an unread fixed-width file, the refusal block, several files, a past row with neither file | No button |

- An unread fixed-width file has no button because the host opens only a file it was asked to read ([Opening a source file](../../architecture/desktop-ipc/app-history-and-files.md#opening-a-source-file)), and it is asked to read such a file only once its layout is entered.
- A past row that is done and has one result shows no button until `file_sizes` has said whether that result is still there.

"Choose another app…" makes Windows show its own "Open with" dialog over the window ([IPC](../../architecture/desktop-ipc/app-history-and-files.md#choosing-another-app)). The menu closes and focus returns to the button before the dialog appears. Choosing an app there opens the file once. Iqleb cannot set the default app, and a canceled dialog shows nothing. Linux and macOS have no such item ([left out](../canvas-items-left-out.md#left-out-for-other-reasons)).

The menu does not name the default app and does not say whether one exists. A refusal is reported after the attempt, on the error surface of the panel, as `output-missing`, `source-missing` ("That file is no longer there"), `no-application` or `no-file-manager`.

The done bar keeps its own Open and Show in folder.

### Table menus

The header of the data table has two menus: the column's [Read as](../components-data-and-previews.md) menu and the all-columns menu. They follow the recipe of [Menu](#menu) and differ where a table needs it.

#### Contents of a table menu

- The popup is `div.menu__pop[data-wide]` around the `div[role=menu]`. It is rendered into `main.app`, so it lies inside a landmark.
- The menu starts with `div.menu__head`, the heading that shows the menu's `aria-label`. The heading is `aria-hidden`, so the name is not read twice as stray text.
- A part about one column is a `role="group"` labeled by its own `aria-hidden` head.
- An item is `button.menu__item` holding an icon, `span.menu__label`, an optional `span.menu__hint` in `--text-secondary`, and a check icon (`.menu__check`) when it is the chosen one.
- Label and hint share `span.menu__text`. A hint that fits stays beside its label, a longer one goes under it, and both wrap inside the item, so they never overlap in any language.
- A choice among alternatives is `role="menuitemradio"` with `aria-checked`; an action is `role="menuitem"`.
- The column's menu ends, under a line, with one sentence (`p.menu__foot`). It is no item: it stands after the `role=menu` element and describes it (`aria-describedby`). It shows whole at 560x480 and 320x640; in a shorter window the menu scrolls to it.

#### Keyboard and pointer in a table menu

| Input | What it does |
|---|---|
| Opening | Focuses the checked item, or the first |
| Arrow Down, Arrow Up | Move through the items and wrap |
| Home, End | Jump to the first and the last item |
| Enter, Space, or a press on an item | Chooses, closes the menu and returns focus to the opener |
| Escape | Closes and returns focus to the opener |
| Tab | Closes, returns focus to the opener and then moves on |
| Any scroll outside the menu | Closes the menu. Focus returns to the opener, without scrolling to it, only while it is still in the menu, so a scroll after a shortcut moved focus elsewhere leaves it there |
| A pointer press outside | Closes without moving focus |

#### Position of a table menu

The popup is `position: fixed`, because the table scrolls and clips. While it is open the stage is drawn over the terminal, so a menu that hangs past the edge of the stage keeps its last choices.

| Case | Where it stands |
|---|---|
| Opened with a button | 4px under its opener, from the opener's leading edge (the trailing edge when `<html dir="rtl">`) |
| Opened with a right-click | At the pointer |
| No room below | Above |
| Room on neither side, as for the Read as menu at 560x480 | It ends at the lower edge of the stage, so it stays by its opener |
| A short window, where the stage goes on under the window's edge | Only the part of the stage that is in the window counts; a menu with room neither below nor above moves up until it ends 4px inside the window |

It keeps 4px inside the file stage at every width.

The stage is a size container, and some engines place a fixed element against such a container instead of the window. The menu is therefore measured where it was drawn and moved by the difference, and again when `main.app` changes its size.

## Tooltip

`Tooltip({ label, disabled })` wraps one element in `span.tooltip-anchor` (`display: contents`) and shows a short text above or below it on hover and on keyboard focus.

It is used on:

- the top bar's icon buttons and the rows of the Conversions list
- the stage header's More button
- the disclosures and the dots of a folder plan
- the status line's state word, platform sentence and version
- the Supported formats button
- a blocked Convert, and Cancel and Show in folder in the action bar
- every hint and every [cut text](#cut-text)

A column header does not use `Tooltip`: it has a type card, described under [Data table](../components-data-and-previews/data-table-and-outline.md#data-table).

No element has a native `title`, because the keyboard cannot open one.

### Hints

A hint is a sentence about a control that is not its name. The control says it as its `aria-description`, or as a hidden text that describes it. Hints tell:

- the default of a setting that was set by hand
- the rule of If it exists
- what "Depends on the target" means
- what the claim of the done bar opens
- which folder Show in folder opens
- why a view cannot be chosen yet
- what Open alone and Follow their kind do

"Fixed" on the Keyboard page is in the text of its row, which takes no focus.

### When it opens

The common cases:

- With the pointer, it opens 250ms after the pointer moves onto the control.
- With the keyboard, it opens at once on focus, only when the target matches `:focus-visible` and has no `data-quiet-focus`.
- It never opens while `disabled`.

A control that comes to a resting pointer shows nothing until the pointer moves. After a refusal, for example, "Choose another format" stands where Convert was pressed, and its bubble would open over "Read every column as text". The first movement on such a control counts by itself: when what lay there before has left the page, Chromium sends a `mouseover` without a `mouseout`, and React then calls no `onMouseEnter`.

The entries of a drop-down list are a window of the system, and the page sees no movement over them. So after a press on a list, and after a choice in one that the keyboard opened, the place where the pointer comes back counts as rest: the control under the chosen entry opens no bubble over the new value until the pointer moves on it.

From a press until the next key no focus opens a tooltip. WebKitGTK counts a drop-down list as `:focus-visible` after a press as well, and its bubble would open behind the open list.

### When it closes

- 100ms after the pointer leaves both the control and the bubble. It stays open while the pointer is on the bubble.
- On blur.
- On Esc.
- On every press of the pointer, and when the anchor is pressed by keyboard, so it never covers what the press says.
- When the window changes size, or another window comes to the front.
- When files are dragged in. This is a case of its own because Explorer stays behind Iqleb during the drag.
- Once its anchor is scrolled out of view. Until then it moves with the anchor when something scrolls or the anchor is drawn at another place.

After Esc, a press, a resize, a change of window, a drag or a scroll out of view, its anchor stays without a tooltip until the pointer comes back to it, or on Windows the window to the front while the focus is on it.

### The bubble

The bubble is `div.tooltip[aria-hidden=true]`, rendered through a portal into `document.body`. Assistive technology gets the same information from the control's name or description, and on a truncated value from the value itself.

- It takes no press (`pointer-events: none`): a press on it reaches the control that lies under it. A bubble that took the press would close with it, and the web view drops the click of a press whose target is gone.
- While the pointer is on the bubble, what lies under it opens no tooltip and no type card of its own.
- It is not a layer for the keyboard dispatcher: Esc closes the tooltip and still reaches the action, so Esc stops a conversion while the tooltip of the focused Cancel button is open.
- It is `position: fixed`, 6px below an anchor in the upper half of the window and 6px above one in the lower half, so in the action bar it never covers the buttons of the row that follows. It also goes above when it would come within 8px of the viewport bottom.
- It is centered on the anchor but kept 8px from the side edges, and stays hidden until measured.
- It uses `--tooltip-bg` and `--tooltip-fg`, `--type-caption`, `--radius-control` and `z-index: 20`. It is at most 280px wide, with a long name or path broken over lines.
- It never shows a key ([Keyboard shortcuts](../motion-and-accessibility/semantics-and-keyboard.md#keyboard-shortcuts)).

### Cut text

A text with no room wraps. Where it must stay on one line, it ends in an ellipsis and its tooltip holds it whole, on hover and on keyboard focus, never in a `title`. A text that is not itself a control is a Tab stop only while it is cut, so the keyboard can reach the tooltip and nothing stops the Tab key without a reason.

| Cut text | What takes focus |
|---|---|
| The folder a result was saved in (`.bar__path`), "Saved next to the originals" (`.plan__saved`) | The text |
| The folder part of the planned path in Saving (`.adjust__path`) | The path |
| The first notice's title (`.ntoken__title`) | The notice token |
| The plan line (`.planline__parts`) | The plan line |
| The words of the search field (`.topbar__search`) | The search field |
| A refused file in the status line (`.status__item[data-status]`) | The text |
| A name in the Conversions list (`.runlist__name`) | The row |
| A row of an Inspect outline (`.outline__row`) | The row |
| The command in Inspect (`.inspect__command code`) | The command, always |
| A column name (`.data__name`), in its [type card](../components-data-and-previews/data-table-and-outline.md#data-table) | The column's name button |
| A value of the table (`.data__value`) | The value; all of them are one Tab stop |
| A line of the terminal's log (`.term .ln`) | The control in the line; the cut lines without one are one Tab stop together |

Everything else wraps, such as the names and paths of a folder plan, the facts of a file, the head of a table menu, the title of a panel, the names of presets, the remembered targets and the folder of a result that is gone. A `select` is cut by the browser and shows its choices whole in its own list.

## Implementation and tests

### Source files

| Part | Where |
|---|---|
| Inspect panel | `InspectPanel`, `SettingsTab`, `ChangesTab` and `FileTab` in `src/components/inspect/` |
| Rows of the Settings tab | `routeSettings`, and `unreadSettings` for an unread file, in `src/settingsRegistry.ts` |
| Messages of the Changes tab | `beforeConvert` while the file is ready, `whatChanged` (which includes `doneMessages`) once it is converted. `NoticeList` in `src/components/bar/NoticeList.tsx` draws the entries for the tab and for the notices popover |
| Facts of the File tab | `src/fileFacts.ts` builds the encoding, the separator and the sheet or table, `src/stageFacts.ts` the facts it shares with the stage header |
| Search | `Palette` in `src/components/palette/Palette.tsx`. `paletteItems()` in `src/components/palette/items.ts` builds the rows from the state `AppShell` already holds |
| Closing the search | `closePalette` in `src/components/AppShell.tsx`, which commits the close with `flushSync` |
| Files dragged while a dialog is open | `useConversion` ignores them |
| Menu of the stage header | `Menu` in `src/components/stage/Menu.tsx` |
| Escape in a menu | `useEscape` in `src/hooks/useEscape.ts`, shared by the stage header's menus, the table menus and the target list |
| Position of a menu | `moveMenu` in `src/components/table/TypeMenu.tsx`, shared by all menus. It measures the drawn menu and moves it; `placeMenu` chooses the side of the opener, and `placeOnScreen` limits it to the part of the stage in the window |
| More menu | `HeaderTools` in `src/components/stage/HeaderTools.tsx`; `copyText` in `src/clipboard.ts`; `removeConversion` in `src/sessions/conversions.ts` |
| Open with menu | `OpenWith({ path, role, onError })` in `src/components/stage/OpenWith.tsx`. "Choose another app…" (`openWithChoose`) is rendered only when `platform()` is `windows` |
| Table menus | `TableMenu` and its item `MenuChoice` in `src/components/table/TypeMenu.tsx` |
| Cut text | `useCut` in `src/hooks/useCut.ts` says whether a box cuts its text; it measures after each render and when the box changes size. `CutText` in `src/components/controls/CutText.tsx` is a `span` that has the tooltip and the Tab stop |

The Open with menu calls these [IPC commands](../../architecture/desktop-ipc/app-history-and-files.md#opening-a-source-file):

| Item | Result | Source |
|---|---|---|
| Default app | `open_output_path` | `open_source_path` |
| Show in folder | `reveal_output_path` | `reveal_source_path` |
| Choose another app… | `choose_app_for_path` | `choose_app_for_path` |

### Tests

- `src/components/AppShell.paletteFocus.test.tsx` models the inert page behind the search.
- gui-smoke "narrow-windows" opens More, Open with and a type menu over the terminal in Arabic and French, down to 320x256.
- gui-smoke "table-menus" opens the table menus at 512x320 and at the three window sizes in the four languages it lays out.
- gui-smoke "column-menu" checks that the sentence that ends the column's menu shows whole at 560x480 and 320x640.
- `src/components/nativeTitles.test.ts` holds that no element has a native `title`, and `src/components/controlHints.test.tsx` opens each hint by mouse and by keyboard.
- `src/styles/rules.test.ts` pins the rules for cut text and for text that wraps, `src/components/cutText.test.tsx` the tooltips, and gui-smoke's [cut-text](../csp-selectors-and-guards/guards-and-gui-smoke.md#gui-smoke-checks) checks every screen it photographs.
