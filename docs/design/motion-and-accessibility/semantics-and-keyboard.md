# Semantics, live regions, keyboard shortcuts, and forced colors

This page describes the roles and names that assistive technology reads in the desktop app, what is announced and where focus goes, how the keyboard works, the forced-colors mode and the size of targets. It is part of [Motion and accessibility](../motion-and-accessibility.md).

## Semantics and live regions

### Landmarks and headings

Every control and every piece of content lies inside a landmark (axe `region`).

| Part | Role and name |
|---|---|
| Top bar | `header` (`banner`) |
| Workspace | `main`. Its first child is the one `h1` of the shell, "Iqleb", visually hidden |
| Status line | `footer` (`contentinfo`) |
| Idle start screen, `section.start` | A region named by its `h2` |
| File stage | A `section` named "Convert {name}". Its action bar is a `group` named "Conversion" |
| File, plan, sheet and frame panels | One `h2.filename` each. The meta line is a list |
| Reading view of a document or PDF | A `section` named "Text preview" by `aria-label`, with `tabindex="0"` so the keyboard can scroll it. Its headings start at `h3`, below the file name's `h2` |
| Image thumbnail | A `canvas` with `role="img"` named "Preview of {name}" |
| Table of a PDF preview | Named by its own `h3` |
| Settings panel | A `complementary` landmark named by its page. Its switches are `button[role=switch]` with `aria-checked`, its Remembered targets a `table` with column and row headers, its links to pages a `navigation` named "More settings" |
| Help | A `complementary` landmark with a `tablist` and one `tabpanel` |
| Search | A native modal `dialog` named "Search" that holds a `combobox` and a `listbox` of named groups |
| Width handle | In the landmark of the island it resizes |
| Column type menu | In `main` |
| Progress bar | `role="progressbar"` with a label and a value ([Progress](../components-controls-and-feedback/action-bar-and-progress.md#progress)) |

### Tables

- The scroll container of the data table is a `region` named "Preview of orders.csv".
- The header of the row-number column reads "Row" (visually hidden), and each body row starts with a `th scope="row"` that holds its number, so screen readers announce rows by number.
- Each column header reads its name and type ("id, Whole number"). The type icon is `aria-hidden`. A flagged column reads the flag after the type ("zip, Text, Read as text: …").
- A null reads "null value"; the visible "null" is hidden from assistive technology. Empty text reads "empty text", although nothing is shown.
- The caption is a paragraph after the table, not a `<caption>`. Its target sentence is a `role="button"` toggle for its type card.
- The row headers of a folder plan are named by their words (the kind, or the path of the file) and not by the controls beside them. The bulk row is a `group`, because it has no roving arrow keys.

### Names and descriptions

- The name of a control holds the words it shows, in the same order, so a person who speaks to the computer can say what is on the button (WCAG 2.5.3). A name may add words before, between or after them. Words that belong to one part stand in brackets, as in "A4 (set by you)".
- When there are notices, Convert has `aria-describedby="notice-token"`, so the name of the token (the first title and how many more there are) is read with the button.
- The title of a warning notice starts with a visually hidden "Warning:", so the tone does not rest on the icon alone.
- Text that is no control is a Tab stop only while the window cuts it, and its tooltip then shows it whole ([Cut text](../components-dialogs-and-menus/inspect-search-and-menus.md#cut-text)).

### Refused values

A field whose value was refused is `aria-invalid="true"`, and the reason is added to its `aria-describedby`:

| Field | What describes it |
|---|---|
| Delimiter, quote, escape or comment marker (`invalid-delimiter`, or `invalid-dialect-marker`, whose `option` field names the marker) | `#error-text`, the failure on the action bar, after the hint of the field |
| "Fixed-width layout" (`invalid-fixed-widths`) | The same. The message is localized from a `reason` token and the offending `item`. The Arabic hint wraps the example layouts in left-to-right marks, so they keep their order in right-to-left text |
| Name of a preset that is empty or taken | The status line of the name, until the next edit |
| "Split into sheets", when the file cannot be split as chosen | The sentence under the field that says why |

Save as preset is disabled while the presets of a newer version are hidden, and is described by the sentence that says so.

### What assistive technology does not read

- The first light, the stage glow, the start-screen, gear and type icons, the column flag icon, the visible "null" word, the menu group labels and the tooltip bubble are `aria-hidden`.
- Notice icons are pseudo-elements with empty content.
- Middle dots are drawn in CSS with an empty text alternative (`content: "·" / ""`, after a plain fallback), so an engine that supports it does not read them. This applies to the meta line, the captions, the headings of the PDF tables, the line over the settings of Inspect, the plan line, the notice details and the action bar.
- The items of the meta line, a list, and the parts of a stage caption, each a paragraph, stay apart by their roles as well. The table caption and the headings of the PDF tables have no such roles.

### Live regions

The shell renders three visually hidden `p[aria-live=polite][aria-atomic=true]` after `main.app`, in this order:

| Region | What it says |
|---|---|
| `data-opened-file` | Only "Opened {name}", while the file that was opened is on screen. It is separate because notices, a plan or a second read fill the next region again at once, which would replace the name |
| The shell's region for runs, actions and notices | The start, the steps and the end of a run and what each action did, once each ([Announcements and focus hand-offs](#announcements-and-focus-hand-offs)). Also the titles of the notices in the notice token, joined by ". ", whenever that text changes; it is emptied when the panel unmounts |
| `data-drag-heading` | What a drop would open while files are dragged over the window, or the wait sentence while a conversion runs. Its text does not change during one drag, so it is read once |

`role="alert"` is for an error, a refusal or a question that stops the conversion. The buttons are not part of the alert. It is on:

- `.error__text` in the error box;
- `.bar__failure` and `.bar__refused` in the action bar;
- the sentence over a summary that has to be copied by hand;
- the reason a split into sheets cannot run;
- the sentence of the status line about settings that could not be saved;
- notices that could not be read;
- the sentence of the update check about a page that could not be opened.

Places with `role="status"` include these, and the tables of [hand-offs](#announcements-and-focus-hand-offs) name others:

| Place | What it says |
|---|---|
| The line of a first read, and of a re-read | "Reading {name}…" |
| `p.status-line`, outside a stage | That a conversion was canceled |
| PDF options | The number of pages, which arrives a moment after a choice |
| Video plan | That the video is being checked, or why it cannot be. This also arrives a moment after a choice |
| Presets page, Keyboard page | One status line each |
| Search | A value chosen for a setting, or "Nothing matches “{query}”." where a person sees it |
| Settings tab of Inspect | "No setting matches “{query}”." |

- The status lines of the search and of the Settings tab stand on the page before their words, and are `visually-hidden` while they are empty.
- The value of the image quality is an `<output>`, which has an implicit `status` role.

To keep an event from being read twice, these have no live role:

- Notices: the shell's region says their titles. The results in the PDF options and the video plan are not notices of the token.
- What the stage shows about a run, because the shell's region or an alert says it: the title on the bar, the percentage, the line under a stopped conversion, "Checking the file…" and the heading over the failed files.
- Tooltips.

## Announcements and focus hand-offs

One region speaks for each event, in the language of the window:

- The shell's polite region says what an action did and the start, the steps and the end of a run. It is always on the page and its text changes. A `role="status"` that is added with its text already in it is often not read.
- A `role="alert"` says a failure, and then the shell's region is emptied, so the next start is a change even when its words are the same.
- A sentence that comes twice in a row is said twice: the region is emptied and filled again after 100 ms, because a region whose text does not change is not read.
- Nothing else says the same event.

When each event is said:

- A start or an end is said only when the phase before and the phase after belong to the same row of the list, so choosing another conversion says neither. After a step through the list, the conversion now shown is named.
- While a file is read, the phase before it stays the one to compare with.
- The file that was read is named, unless the same one was on screen by itself before, as when an option reads it again. A file that was one of several is named when it is opened alone.
- Each step of a run is said once. The percentage on the bar keeps changing at every percent.
- Every count and size comes from what the host returned, and plural forms come from the same count keys the stage uses.

Focus moves only when the control that held it disappears or is covered. [Focus](motion-contrast-and-focus.md#focus) describes the two hooks that move it:

- `usePhaseFocus` acts only when nothing holds focus.
- `useLostFocus` catches what it leaves: a control of any region that goes, is hidden or is covered hands focus to the first place that the tables below name for it and that is on screen.
- The explicit hand-offs cover the rest. A pointer action keeps the quiet-focus rule.

In the tables the shell's region speaks unless the row names another one.

### A conversion

| Action | Announcement | Where focus goes |
|---|---|---|
| A conversion or a run of several files starts | Shell: "Converting {name}" | Cancel |
| It passes 25, 50 and 75 percent, for several files by how many are done | Shell: "25%", "50%", "75%" | Unchanged |
| The new file is saved and is being read back | Shell: "Checking the file…" | Unchanged, on Cancel |
| A conversion on screen finishes | Shell: "Converted {name} to {format}." | Show in folder, the done bar's primary action |
| A conversion on screen is stopped | Shell: "Stopped. No new file was saved; the original is unchanged." | Convert |
| A conversion on screen fails | The alert on the bar: the host's error title and its sentence | Try again, or the failed face's first action |
| A conversion that is not on screen ends | Shell: "{name} · {state}", the words of its row | Unchanged |
| A run of every sheet, table, frame, slide or font ends | Shell: "{done} of {n} sheets converted", then "Stopped" and "{n} failed" when they apply | Convert another |
| Convert again, or Read every column as text on a refused Excel file | "Converting {name}" | Cancel; Convert when the file needs a choice first |
| Change and convert again | None | Convert |
| Convert another, New conversion, the mark | None | Open files |
| Dismiss the [What's New banner](../components-dialogs-and-menus/start-settings-and-help.md#whats-new-banner) | None | Open files |
| Convert another or New conversion while Settings or Help is open | None | Open files beside the panel above 560px, or the panel's control when it covers the stage at 560px and under |

### Opening files

| Action | Announcement | Where focus goes |
|---|---|---|
| A file cannot be read | The alert of the error box, or the alert on the bar of an [unread file](../layout-and-screens/workspace-stage-and-screens.md#file-stage): the host's error title and its sentence, after "{name}: " when another file stays on screen | Unchanged; the file name when the start screen opened it |
| A text option in Inspect makes an unread file readable, or a ready file unreadable | The line of an opened file, or of a file that cannot be read | Unchanged, on the same option; Convert when the new panel does not offer it, and the Inspect button where Inspect closes |
| A file Iqleb knows and does not convert opens from the start screen | The refusal block, a `role="status"` | Choose another file |
| A file Iqleb does not know opens from that refusal | The alert of the error box: the host's error title after "{name}: " | Open files |
| One file opens | Shell: "Opened {name}" in a region of its own, then the titles of the notices beside Convert, when it has some | Convert when the control that opened it is gone, as on the start screen; a read long enough to show its own screen gives Cancel first. Else unchanged |
| A folder or several files open as one plan | "Opened {name}: {n} files, {size}, {n} to convert, {n} skipped", for several files "Opened a selection: …" | Convert when the control that opened it is gone, as on the start screen; else unchanged |
| A folder with no files opens | "No files to read." | Unchanged |
| Another file opens over Inspect, with focus in Inspect or its outline | None | The Inspect button; a read long enough to show its own screen gives Cancel, then Convert |

### A folder plan

| Action | Announcement | Where focus goes |
|---|---|---|
| Convert with every file skipped, or in a folder without files | "Nothing to convert: every file is skipped.", or "Nothing to convert: this folder has no files." | Convert |
| A kind's format is chosen | "{kind} become {format}" or "{kind} are skipped" | The kind's select |
| Ticked files are set | "{n} files set to {format}", "{n} files skipped", "{n} files follow their kind again" | The control used |
| A folder run finishes or is stopped | Shell: "Converted {done} of {n} files" or "Stopped after {done} of {n} files", then "{n} files failed" and "{n} files lost something" when some did | The first fix when files failed, unless a panel, the search or the terminal has the focus; else the plan's primary action |
| A folder run fails as a whole | The alert on the bar for a refused output folder, else the alert of the error box | The first action of the failed face, after a refused retry the first fix, else the plan's primary action |
| Choose a folder… on the failed face of a plan, once a folder is chosen | None | Convert |

### Columns

| Action | Announcement | Where focus goes |
|---|---|---|
| Every column read as text, or detected | "Every column is read as text", "Column types detected" | The corner button |
| One column's type is chosen | Once the file is read again: "{column} is now {type}", or "{column} is kept as text" each time a value does not fit | The column's type button |
| The wheel closes a column's type menu, with focus still in the menu | None | The column's type button |

Closing the type menu by scrolling does not scroll the table to the button. Focus that a shortcut moved elsewhere stays there.

### Copying, saving and presets

| Action | Announcement | Where focus goes |
|---|---|---|
| Copy the file name | "Copied the file name" | More |
| Copy summary on the done bar | "Copied", on a status beside the button; the alert over the summary when it has to be copied by hand | Unchanged; the summary when it has to be copied by hand |
| Copy in the terminal | "Copied" or "Couldn’t copy the command", on the terminal's status line | Unchanged |
| Save as preset in Adjust, once the preset is saved | "Saved preset “{name}”.", on the status in Adjust | The first setting |
| The system folder window cannot open, from Save to | "The folder couldn’t be chosen, so nothing changed. Try again; if it happens again, restart Iqleb.", on the status line under Save to | Save to |
| The system folder window cannot open, from Choose a folder… on the failed face of a plan | The same sentence, in the failed face | Choose a folder… |

### The conversions list

| Action | Announcement | Where focus goes |
|---|---|---|
| Remove from the list | "Removed {name}" | More of the conversion now shown, or Open files |
| Hide the conversions list, with focus on a row or its width handle | None | The Conversions button |
| A window narrower than 900px removes the list's width handle, with focus on it | None | The list's current row, else its first |
| The Conversions list opens over the stage, or the window narrows under it, with focus on a control it covers | None | The list's current row, else its first |
| Escape, or a press on the stage beside it, closes the list over the stage | None | The Conversions button |
| A conversion is chosen in the list over the stage | None | The conversion shown, as after any change of conversion; the Conversions button when it was on screen already |
| Alt+Up or Alt+Down to another conversion | "{name} · {format} · {state}" of the conversion now shown | Unchanged while its control stays; else as when another conversion comes on screen, which is the file name in the stage header for a past conversion |
| A narrower window hides the conversions list beside a panel, with focus on a row | None | The Conversions button |
| The conversions list empties, with focus on a row, its width handle or the Conversions button | None | The search in the top bar |
| Past rows leave the conversions list, with focus on one of them | None | The list's current row, else its first; the search when no rows are left |

### Panels, the terminal and the window size

| Action | Announcement | Where focus goes |
|---|---|---|
| Escape, or a press on the stage beside it, closes a panel over the stage | None | The control that opened it, as with its Close; the list's current row when the list covers the stage behind the panel |
| The Conversions shortcut closes the panel that has the list's place, Inspect or, under 1280px, an end panel, with focus in it | None | The panel's button: Inspect, or the gear or Help in the top bar |
| A narrower window puts an open panel over the stage, with focus on a control it covers | None | The panel's first control |
| A window of 560px or less hides New conversion, with focus on it | None | The mark |
| A window of another size draws the search as an icon or as a field, with focus on the other one, or once the search opened from it closes | None | The one that is drawn |
| A narrower window hides the plan line, with focus on it | None | Convert |
| Reset in Adjust | None | The Adjust popover |
| Reset all in Inspect | None | Find a setting |
| Hide the terminal by its shortcut or the search, with focus in the terminal | None | The Terminal item in the status line |

### Settings

| Action | Announcement | Where focus goes |
|---|---|---|
| Forget in the remembered targets | None | The next kind's target, else the previous one's, else Remember targets |
| Reset all shortcuts | "Every shortcut is back to its default.", on the Keyboard page's status line | Reset all shortcuts, now `aria-disabled` |
| Turn off or Reset in a shortcut editor | "{action} has no shortcut now." or "{action} is now {keys}.", on the Keyboard page's status line | The shortcut's row |
| Escape with a shortcut editor open | None | The shortcut's row when focus was in the editor, else unchanged |
| Delete a preset | "Deleted …", on the Presets page's status line | The first preset's Apply, else the preset name field, else Back to Settings |
| Clear the conversions list, from Settings | "Cleared the conversions list." | The About Iqleb row |
| Clear the conversions list, from Settings, with a conversion of this session in it | "Cleared past conversions. Conversions from this session stay in the list." | Unchanged |
| Clear the conversions list, when a newer Iqleb wrote it | "Nothing was cleared: a newer version of Iqleb wrote this list." | Unchanged |
| Clear the conversions list, from the search | The same sentences | The control that opened the search, while it is still there; else, with Settings open and the list empty, the About Iqleb row; else as when the list empties or past rows leave it |

[Escape](#escape) says what Escape closes and where focus goes then.

### Sentences that the app does not have

The design has these sentences, and the app does not say them: "Dates in {column} are read as {order}", the add-on lines, the "Saved …" and "Copying isn't allowed in this view" lines, and "This is an example: nothing was written."

## Keyboard shortcuts

Each action has one default chord, written in the `aria-keyshortcuts` spelling. The Keyboard page of Settings changes it ([Changed shortcuts](#changed-shortcuts)).

| Action | Default | What runs |
|---|---|---|
| `open` | Control+O | The file picker; nothing while the app is busy (`isBusy`; a pending read is not busy) |
| `openFolder` | Control+Shift+O | The folder picker of Open a folder; nothing while the app is busy |
| `newConversion` | Control+N | The New conversion button in the top bar |
| `toggleConversions` | Control+B | The Conversions button in the top bar, once the list has a row |
| `toggleTerminal` | ``Control+` `` | The Terminal item of the status line: shows or hides the terminal island; hiding it with focus inside moves focus to the item |
| `previousConversion`, `nextConversion` | Alt+ArrowUp, Alt+ArrowDown | Select the row above or below in the Conversions list, open or closed; left to a focused `select`, which opens with Alt+ArrowDown |
| `convert` | Control+Enter | The Convert button of the open file or plan |
| `convertAgain` | Control+Shift+Enter | Convert again on the done and stopped faces of the action bar and on an old conversion of the list, and the retry button of the failed face |
| `target` | Control+T | The target list of the open file: opens it with focus on the chosen format |
| `savePreset` | Control+S | Save as preset in Adjust; with Adjust closed, opens it on the preset name. Nothing while no setting is set by hand ("Remove camera and location data" alone does not count) |
| `cancel` | Escape | The Cancel button of a running conversion or plan, of the row count before a conversion to Excel, and of the question that follows it; fixed |
| `closePanel` | Escape | The Close button of an open end panel, or Close Inspect; the Conversions list while it lies over the stage; fixed |
| `settings` | Control+, | The Settings button: opens the Settings panel, or closes it and keeps focus on the button |
| `help` | F1 | The Help button: opens the Help panel, or closes it and keeps focus on the button |
| `search` | Control+K | The search field of the top bar, or its icon in a narrow window |
| `nextRegion`, `previousRegion` | F6, Shift+F6 | Move focus to the next or previous region |

These keys are fixed and belong to no action:

| Where | Keys | What they do |
|---|---|---|
| A [segmented control or a tab list](../components-controls-and-feedback/controls-and-notices.md#segmented-control-and-tab-list) | ArrowLeft, ArrowRight, Home, End | Choose the next, previous, first or last item; reversed in a right-to-left language |
| The Columns outline and the [outline rail](#outline-rail-and-view-switch-keyboard) | ArrowUp, ArrowDown, Home, End | Move focus to the next, previous, first or last row that leads somewhere, without choosing it |

### How a shortcut runs

A shortcut clicks the enabled control that carries its action, so it can never do what its button would refuse. With no enabled control and no handler the key is left alone.

- `useBinding(action)` returns `data-action` and `aria-keyshortcuts` for a control to spread. The dispatcher clicks the control with that `data-action` that is not `:disabled` and not `aria-disabled="true"`.
- `open`, `openFolder`, `previousConversion`, `nextConversion` and the two region actions have handlers in the shell instead. `closePanel` has one while the Conversions list lies over the stage.
- `savePreset` with Adjust closed is the one shortcut that the dispatcher does not run. The action bar listens for it, because the control it presses is not on screen yet.
- `aria-keyshortcuts` comes only from the registry, on every bound control, and no component writes the attribute by hand. On macOS it has `Meta` in place of `Control`.

The registry holds only actions that the app has. To add one, add a line to `KEYMAP` and `{...useBinding("<action>")}` to its control.

### No printed keys

Tooltips, the Help panel, the search and every translated string name actions, never keys, because a printed key is wrong on some layouts and goes stale when a shortcut is changed.

- The Help panel names "Arrow keys" in words, which no layout or override can make wrong.
- The one exception is the Keyboard page, which draws the current chords from the registry.
- A test refuses `Ctrl+`, `Cmd+`, `Esc`, `F1`, `F6`, the Mac modifier glyphs and any `kbd` element or rule.

### Which key matches

| The key types | It matches by |
|---|---|
| A printable ASCII character | That character, in either case, so shortcuts follow AZERTY, Dvorak and similar layouts (Ctrl+Z and Ctrl+A stay on the keys printed Z and A) |
| A name (Enter, Escape, F6) | The name |
| Anything else, such as an Arabic letter | The physical key (`e.code`), so Arabic reaches every chord |
| A dead key, which reports `Dead` | The physical key too. On a German keyboard Control with the key left of 1, the dead circumflex, shows the terminal, and the Keyboard page takes such a key for a shortcut |

On macOS only Command counts as the modifier, and Control stays the text-editing key. Elsewhere Control and Meta both count. Shift and Alt must match exactly.

### When a shortcut does not run

- No shortcut runs while text is being composed (`isComposing`), for an event another handler already claimed, or while a `dialog[open]` exists.
- In a text field (a `textarea`, an `input` other than checkbox, radio or range, or an editable region) only a chord with the modifier or a function key fires, and never one on Enter. Typing, Enter and Esc stay with the field. The exception is `closePanel`, which also fires from a text field.
- A held key runs its action once: repeats are claimed and ignored.

### Escape

Escape closes one thing per press, in this order:

| Order | What closes | Where focus goes |
|---|---|---|
| 1 | The search, one level at a time, in its own key handler | The control that opened it |
| 2 | An open popover, menu or list that nothing covers, each in its own handler | Its opener: the plan line, the notice token, More, the type button of the column |
| 3 | An open shortcut editor, from anywhere in the Settings panel | The row of the shortcut when focus was in the editor, else unchanged |
| 4 | Inspect | The Inspect button |
| 4 | The end panel | The button in the top bar that opened it |
| 4 | The Conversions list, while it lies over the stage | The Conversions button |
| 5 | A running conversion or plan, which is canceled | As when it is stopped, in the tables for [a conversion](#a-conversion) and [a folder plan](#a-folder-plan) |
| 5 | The [row count](../components-controls-and-feedback/action-bar-and-progress.md#counting-the-rows) before a conversion to Excel, or the [question](../components-controls-and-feedback/action-bar-and-progress.md#the-question) that follows it | Convert |

- With none of these open and nothing running, Escape does nothing. It does not cancel the [reading of a file](#a-new-file) either; the Cancel button there does.
- A popover or menu left open under a list or panel that covers the stage waits for the next Escape, because the person sees what covers it.
- `cancel` and `closePanel` share Escape on purpose: at most one of them runs for a press.
- The dispatcher looks for open layers in the capture phase, before a layer's own listener can close it, so one Escape never closes a menu and cancels a conversion. A layer is anything `reachable` that matches `[role=menu]`, `[role=listbox]` or `[data-dismissable]`; the end panel, Inspect and the Conversions list over the stage have `[data-panel]` as well.
- A tooltip is not such a layer. Cancel takes focus when a conversion starts and shows its tooltip, and Escape must stop the conversion then, so one Escape closes the tooltip and cancels.

### Changed shortcuts

The settings file holds an object of action to chord, which the Keyboard page edits ([Settings panel](../components-dialogs-and-menus/start-settings-and-help.md#settings-panel)):

| Value | Result |
|---|---|
| A valid chord | Replaces the default |
| `null` | Turns the action off |
| Anything else, or a chord that the system or the webview keeps | Ignored: the default stays |

- Escape cannot be moved or turned off.
- Apart from `cancel` and `closePanel`, no two actions share a chord. The actions take their chords in the order of the table of shortcuts. One whose chord is already taken gets its default, and has no shortcut when that is taken too.
- So a settings file that gives Control+K to an action above `search` in that table leaves `search` without a shortcut until one is set on the Keyboard page. The field and the icon in the top bar still open the search.

### Width handle keys

A focused [width handle](../layout-and-screens/shell-and-frame.md#width-handles) takes these keys itself and stops them, so they never reach the shortcuts. Every other key passes through; Control+O still opens a file.

| Key | What it does |
|---|---|
| ArrowLeft, ArrowRight | Move the edge 16px the way the arrow points |
| Shift with an arrow | Move it 48px |
| Home | The narrowest width |
| End | The widest width the window allows |
| Enter | The default width |

Each key step is saved. The arrow moves the edge, not the number: on the handle of the list ArrowRight widens the list in English and narrows it in Arabic, and the handle of the panel is the reverse.

### Regions and F6

F6 moves focus to the first focusable control of the next region and Shift+F6 to that of the previous one, wrapping at both ends. The regions follow the DOM order, so a new island joins the cycle when it carries `data-region`:

| Region | `data-region` |
|---|---|
| The top bar, where the first control is the mark | `topbar` |
| The Conversions list while it is open | `runlist` |
| The Inspect outline, in the place of the list | `outline` |
| The stage | `stage` |
| The terminal while it is open | `terminal` |
| An open end panel or Inspect panel | `panel` |
| The status line | `status` |

- F6 passes over a region or a control that is not rendered, that keeps its place but is hidden (`checkVisibility` with `visibilityProperty`), or that lies in an `inert` island:
  - With Settings open at 560px, F6 goes from the top bar to the panel and the status line.
  - Below 1280px the list is not in the DOM while a panel is open.
  - While a file is held over the start screen, F6 goes past the buttons that the drop message hides.
- A region with nothing focusable in it takes focus itself through `tabindex="-1"`.
- A width handle belongs to the region of its island, but F6 passes over it and lands on the first other control of the region. Tab reaches it in DOM order, after the rows of the list and before the controls of the panel.

### Outline rail and view switch keyboard

The rows of the [outline rail](../components-data-and-previews/data-table-and-outline.md#outline-rail-per-family) that lead somewhere are one Tab stop. It is the first of these that exists:

1. The row that has the focus.
2. The current row, while it is drawn.
3. The first drawn row.
4. The nearest row above the view, or below it.

| Key | What it does in the rail |
|---|---|
| ArrowUp, ArrowDown | Move focus to the previous or next such row, without choosing it |
| Home, End | Move focus to the first or last such row, without choosing it |
| Enter, Space | Choose the row, move `aria-current` there and scroll its target in the preview into view |

- A row that leads nowhere is text, and a Tab stop of its own only while it is cut.
- In a long rail the keys draw the row they reach. When a row that leads somewhere had the focus and is scrolled away, the row of the Tab stop takes the focus.
- When a cut text had the focus and is scrolled away, a cut text that is drawn takes it, if there is one, so the arrows scroll on from there. Focus never goes to a row far from the view.

The [view switch](../components-data-and-previews/data-table-and-outline.md#family-views) is a segmented control: the arrows, Home and End move and choose at once, reversed in a right-to-left language. Escape closes Inspect, with focus back on the Inspect button.

### Terminal log keyboard

- The log of the [terminal island](../layout-and-screens/shell-and-frame.md#terminal-island) is a Tab stop, so the arrow keys scroll it. The "Copy" and the output link of its lines follow in the order of the log.
- A cut line that holds neither is focusable as well, because its whole text is only in its tooltip. These lines are one roving stop, the first of them until another has been focused, and ArrowUp, ArrowDown, Home and End move between them.
- The tooltip opens when the cut line, its "Copy" or its link takes keyboard focus.
- A line that fits takes no focus.

### Browser behavior that is switched off

The app is not a web page, so it also swallows what the webview would do on its own:

| Behavior | Keys or action |
|---|---|
| Reload | F5, Ctrl+R, with or without Shift |
| Find again | F3, Ctrl+G |
| Caret browsing | F7 |
| Print | Ctrl+P |
| View source | Ctrl+U |
| Downloads | Ctrl+J |
| History | Ctrl+H |
| Back and forward | Alt+Left, Alt+Right |
| Zoom | Ctrl with +, =, -, _ or 0, and Ctrl+wheel |
| The default context menu | Outside text fields; a text field keeps its menu |

Without zoom, larger text and controls come from the display scale of the system ([Resize, scale and contrast scenarios](resize-scale-and-contrast.md#resize-scale-and-contrast-scenarios)).

Copy, paste, cut, undo and select all are left alone. On macOS Cmd+H and Option with Left or Right are left alone too, because the app menu hides Iqleb and a text field moves by word only when the page leaves the key.

## Data table keyboard

The data table has up to five Tab stops, in this order:

1. The scroll region, where the arrow keys scroll as usual.
2. The corner button, where column types can be chosen.
3. The type button of the active column, where column types can be chosen.
4. The name of the active column.
5. One of the truncated values, when a value is cut off.

The column headers and the truncated values use a roving `tabindex`: the active one has `tabindex="0"` and the others `-1`. Focusing a header by pointer makes it the active one. In the header the keys move from a type button to a type button and from a name to a name.

| Where | Keys | Result |
|---|---|---|
| Column header | ArrowRight, ArrowLeft | Next, previous column. When `<html dir="rtl">`, ArrowLeft goes to the next column and ArrowRight to the previous one, so the key follows the direction on screen |
| Column header | Home, End | First, last column |
| Truncated value | Arrow keys | Next, previous truncated value in reading order. ArrowLeft and ArrowRight swap when `<html dir="rtl">` |
| Truncated value | Home, End | First, last truncated value |

Movement across the columns stops at the first and last column; it does not wrap. Moving focus to a header opens its type tooltip, because keyboard focus is `:focus-visible` ([Tooltip](../components-dialogs-and-menus/inspect-search-and-menus.md#tooltip)).

### Column type menus

A type button and the corner button open a [table menu](../components-dialogs-and-menus/inspect-search-and-menus.md#table-menus). A right-click on the header opens the all-columns menu at the pointer; the corner button is its keyboard way in.

| Keys or action | Result |
|---|---|
| ArrowUp, ArrowDown | Move, and wrap at the ends |
| Home, End | Jump to the first or last item |
| Enter, Space | Choose, and return focus to the button that opened the menu |
| Escape | Close the menu and return focus to that button |
| Scrolling the table | Closes the menu, and returns focus to that button only while focus is still in the menu |

Each choice is announced once in the shell's region: "{column} is now {type}", "Every column is read as text" or "Column types detected".

- The type of one column is announced from the answer of the engine, so a type that does not fit is never named: the region says "{column} is kept as text" instead, each time.
- Types chosen for several columns before the answer are announced together.
- A choice in a file that is no longer on the screen, or that cannot be read again, is not announced.

## Reading and re-reading a file

### A new file

While a newly chosen file is read, the screen shows "Reading {name}…" and a Cancel button.

- Cancel returns to the file or plan that was open and not converted yet, with its settings. Over a finished conversion, or with nothing open, it returns to the start screen, and the conversion stays in the list. The late result of the abandoned read is ignored.
- When Cancel had the focus, the focus then goes to Convert for a ready file or plan, and to Open files on the start screen ([When the screen changes](motion-contrast-and-focus.md#when-the-screen-changes)).
- A drop or the open shortcut during the read starts a new read in the same way. A read does not count as busy, so a stalled one, for example on a network mount, never locks the window.
- When the new file cannot be opened, a file that was open and not converted comes back. A file refused by its extension does not interrupt the read.

### A changed text setting

While the open file is read again after a change of a text setting, the ready panel stays mounted, Convert is `disabled` with `aria-busy`, and a `p.bar__note[role=status]` in the action bar reads "Reading {name}…". The convert shortcut skips the disabled button. A click is never queued, so a failed re-read cannot convert with stale options.

- A re-read that fails after a change of a text setting swaps the ready stage for the [stage of an unread file](../layout-and-screens/workspace-stage-and-screens.md#file-stage): the file name, the failure on the action bar, the text options in Inspect with the refused value kept, and no Convert. So no preview from the old options stays beside the new ones.
- A sheet that fails to read with unchanged options keeps the preview.

## Platform differences

The additions below are for Linux and Windows only.

### Input that WebKitGTK leaves out

On Linux the app adds two things that WebKitGTK 2.52 does not do and WebView2 does:

- After a drop-down list was used with the mouse, the web view never hears that the button was released, so the next press has a `mousedown` and a `click` but no `pointerdown`. It would close no popover and drag no edge. The app sends the missing `pointerdown`.
- After a mouse click no ring shows where an arrow key moves the focus. From a key until the next press, `focus()` asks for the ring (`focusVisible`). A key with Ctrl, Alt or Meta does not count, as in Chromium.

### Speech that WebKitGTK leaves out

WebKitGTK 2.52 tells the desktop nothing when the text of a live region changes, and the screen reader Orca passes over the current row of a list that keeps the focus itself. On Linux `speakChanges` therefore sends the host these texts, each time they change:

- a region with `role="status"`, `role="alert"` or `aria-live="polite"`;
- the current row of the list of targets and of the search: when they open, after an arrow key and after typing.

The host passes the text to the desktop as an announcement ([`announce`](../../architecture/desktop-ipc/app-history-and-files.md#announce)), and Orca speaks it. On Windows the web view does all this itself, and nothing is sent.

A sentence is noted when it comes and sent 150 ms later, because a change of the focus makes Orca stop what it is saying: the sentence has to come after it.

| Within or after that time | What is sent |
|---|---|
| A newer sentence comes within the 150 ms | The wait starts again. The newer sentence replaces the older one if it stands in the same region |
| The region is empty again by then | The sentence, all the same |
| The same sentence comes after its region was empty | The sentence again |
| The arrow keys reach a row with the same words as the last one | The row again |
| The row is no longer the current one | Nothing |
| The region is hidden or gone | Nothing. One that comes back unchanged is not sent again |

The list of targets and the search name their current row with `aria-activedescendant`, and on Linux with `data-current-row` in its place. WebKitGTK takes the focused state from an element with `aria-activedescendant` and gives it to no row: with that attribute Orca says nothing when the search opens, and reads some rows a second time.

### The keyboard that Windows loses

On Windows the Iqleb window can be in front while no key reaches the page. The host gives the page the keyboard back in two cases.

After a press with Narrator:

- In Narrator's scan mode Enter is a mouse click, and for a few milliseconds the keyboard goes to an inner window of WebView2. Now and then it does not come back. A plain WebView2 window without Iqleb loses it too.
- The web view says when its page gets and loses the keyboard. When the page has been without it for five looks 50 ms apart, while Iqleb was the window in front at each of them, the host moves the focus into the page.
- A window of Iqleb's own or of another program in front ends the wait, so a dialog, a system list or the next program keeps the keyboard.
- Taking the focus at once would not do: the page then hears a second loss and answers it forever.

After "Choose another app…":

- A click beside the dialog of Windows closes it while the Iqleb window is still disabled, and Windows then brings no window to the front.
- When none has come there for five looks 50 ms apart and the mouse is over the Iqleb window, Iqleb takes the front.
- Another program that the person clicked keeps the front, also when it is slow to answer, because the mouse is over that program.
- The answer of the dialog is no help: Windows 11 reports success also when nothing was chosen.

## Forced colors and target size

### Forced colors

Forced colors drop every shadow and translucent fill, so a mark or an edge that the design draws with one needs a rule of its own with a system color, in a `forced-colors` block of its stylesheet.

In forced-colors mode:

| Part | How it is drawn |
|---|---|
| Mask icons, among them the notice and error icons, the Details chevron and the column flag | `CanvasText`. The check mark of a menu follows the color of the item |
| Progress bars | A bordered track and a `Highlight` fill |
| The drag ring | A `Highlight` outline |
| The window and each island | A 1px `CanvasText` outline. Windows colors an edge at the sides and at the bottom of the window, but none at the top |
| The menu, the search, the tooltip, the target list, Adjust and the open notices | A `CanvasText` border |
| A key cap and a type card, which have only a shadow | A 1px `CanvasText` border |
| The edge fades of the data table | Hidden |
| A hovered data row | Stays `Canvas` |
| The first light and the stage glow | Off |
| The dots for a setting set by hand on the plan line, in Adjust and in Inspect, for a shortcut set by hand, and for a file of a folder plan with its own target | `CanvasText` |
| The line between two groups of a menu | `CanvasText` |
| The knob of a switch, also under the pointer | `CanvasText` while it is off, `HighlightText` on a `Highlight` track while it is on |
| A width handle on hover, on focus and during a drag | Its 2px bar in `Highlight` at full opacity, with no outline of its own |

What is chosen, current or open:

| Part | Mark |
|---|---|
| The current row of the Conversions list and of the Inspect outline | A 6px `Highlight` bar over the full height of its start edge. In a list of rows the 2px outline means focus, and only focus, so a row can show both |
| The header and cells of the chosen column (`.data [data-current]`), the chosen target in its list, the type or corner button whose menu is open | A 1px `Highlight` outline |
| The place in the preview that the current outline row stands for (`[data-outline-current]`) | A 2px `Highlight` outline |
| The checked item of a segmented control | A 2px `Highlight` border, with 1px less padding so that no word moves. Its outline is left to focus |
| A pressed button of the top bar (Conversions, Settings or Help), the marked row of the search | A 2px `Highlight` outline |
| The pressed Terminal toggle of the status line | A 1px `Highlight` outline |
| The pressed Inspect button | A `Highlight` border. Its outline is left to focus |
| The selected tab | A `Highlight` bottom border. Its outline is left to focus |

A button without an edge gets a 1px `ButtonBorder` border:

- the mark;
- the items of a segmented control;
- the plan line and the notice token, `Highlight` while open;
- Hide on the terminal;
- the Terminal toggle, the version and Dismiss in the status line;
- in Settings, Back, the rows that open a page, and the rows and chords of the Keyboard page.

### Target size

Every control is at least 24 by 24px, the minimum of WCAG 2.2 (2.5.8), except those in the second table. A button, select or input is 36px tall (`--control-h`) unless its place is roomier or tighter:

| Height | Controls |
|---|---|
| 60px | Save to and If it exists |
| 48px | The categories on the first page of Settings |
| 40px | The tabs in the head of Inspect |
| 36px | The default, also for the name of a new preset in Adjust |
| 34px | The rows of the search |
| 32px | The buttons of the action bar, `button.small`, the buttons of the top bar, menu items and the rows of the two lists on the left |
| 30px | Other tabs |
| 28px | The search field of the top bar, Inspect in the stage header, segmented items and the other fields of Settings, Adjust, Inspect and the presets |
| 24px or a little more | The controls inside a table of data, Dismiss in the status line, and the text buttons that stand alone: Reset, the action of a notice and "Supported formats". Where such a button would make its line taller, a negative block margin, counted from its line height, takes the difference back |

These controls are under 24px in one direction and pass by the spacing rule of 2.5.8, because a circle of 24px on their center meets no other target:

| Control | Size |
|---|---|
| "What was checked" in the action bar | 18px high |
| The other items of the status line | 20px in a line of 24px, 4px between two rows |
| A switch | 20px |
| The File tab of Inspect | 21px wide |
| A width handle | 8px, the gap between the two islands it moves |
| The action of a failed file, a text that takes focus while it is cut, Copy and the lines of the terminal | See the accessibility table |

Checkboxes are 16px, or 20px in a folder plan, inside a larger clickable label or cell. The range slider keeps its native height.

The [accessibility table](../accessibility-table.md) gives the size of each control.

## Implementation and tests

| Topic | Source |
|---|---|
| Live regions | `src/components/AppShell.tsx` renders the three regions of the shell. `FilePanel` sends the titles of the notices through `useAnnounce`; `useLiveText` (`src/hooks/useAnnounce.ts`) says a repeated sentence again |
| Statuses | `PdfOptions`, `VideoPlan`; the image quality is in `ImageOptions` |
| Announcements | `src/announcements.ts`: `phaseSaid` compares each phase with the one before it, `runSaid` names the conversion after a step through the list, `fileSaid` names the file that was read. `ConvertingFace` and the controls that change no phase send their sentences through `AnnounceContext` |
| Shortcuts | `src/keymap.ts` is the registry. `useKeymap` (`src/hooks/useKeymap.ts`), called once by `AppShell`, is the `keydown` listener and also holds back the browser behavior; `MACOS_OWN_CHORDS` lists the chords left to macOS |
| Changed shortcuts | `resolveKeymap(settings.shortcuts)` reads the object, `chordOf` names a pressed chord, `keptBySystem` refuses the chords that the system or the webview keeps, and `conflictOf` finds the action that already holds one |
| Regions | `cycleRegion` and `reachable` in `src/regions.ts` |
| Column type menu | `TypeMenu` draws it |
| Reading | `reset` in `useConversion` also bumps the inspection token, so a late result is ignored. `isBusy` does not count `inspecting` |
| Linux input and speech | `completeInput` (`src/webkitInput.ts`); `speakChanges` and `currentRow` (`src/webkitSpeech.ts`) |
| Windows keyboard | `src-tauri/src/keyboard.rs` |

| Test | What it holds |
|---|---|
| `src/testing/labelInName.ts` | The rule that the tests use for a name that holds the words shown. gui-smoke A11Y-2 compares the words and the name of every control on every screen, and measures its size |
| `src/announcements.test.tsx` | Every sentence in English and Arabic against the shell's region |
| `src/announcements.regions.test.tsx` | What all live regions on the page say during a run, each event once, with the steps in every interface language |
| `src/App.test.tsx` | The same for a file that cannot be read. gui-smoke "announcements" checks both in the browser |
| `src/focusHandoffs.test.tsx`, `src/hooks/usePhaseFocus.test.tsx` | The focus hand-offs |
| `src/components/AppShell.listCovers.test.tsx` | The focus hand-offs of the list over the stage, and the order of Escape |
| `src/components/AppShell.inspect.test.tsx`, `src/components/inspect/InspectPanel.test.tsx` | The order of Escape |
| `src/ariaKeyshortcuts.test.tsx` | No `aria-keyshortcuts` written by hand |
| `src/noPrintedKeys.test.ts` | No printed keys |
| `src/keymap.test.ts`, `src/keymap.editor.test.ts` | Matching, dead keys and changed shortcuts. gui-smoke "dead-key" presses a dead key |
| `src/components/inspect/OutlineRail.test.tsx`, `src/components/inspect/ViewBar.family.test.tsx` | The outline rail and the view switch |
| `src/components/shell/Terminal.cutLines.test.tsx` | The cut lines of the terminal, with gui-smoke "cut-text" |
| `src/webkitInput.test.ts` | The added input on Linux, and that Windows keeps its own |
| `src/webkitSpeech.test.ts`, `src/components/palette/Palette.test.tsx`, `src/components/bar/TargetList.test.tsx` | The speech on Linux and the current row |
| `src-tauri/src/keyboard/tests.rs` | The five looks and the two conditions on Windows |
| gui-smoke "forced-colors" | The edges, outlines and fills under emulated forced colors. A new mark drawn by a fill or a shadow needs a line there |
