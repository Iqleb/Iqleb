# Shell anatomy, window frame, first light, terminal island, and drag over

This page describes the frame of the desktop app: the top bar, the status line, the islands between them, and the two light effects of the stage. It is part of [Layout, shell and screens](../layout-and-screens.md). Source files and tests are listed in [Implementation](#implementation) and [Tests](#tests).

## Shell anatomy

```text
div.frame                      grid rows 40px / minmax(0, 1fr) / auto, 100dvh, --v8-frame
├─ header.topbar               data-region="topbar", data-tauri-drag-region
│  ├─ button.topbar__logo      the 16px mark; the button back to the start screen
│  ├─ button Conversions       aria-pressed; only when the list has a row
│  ├─ button New conversion    only when something is open; hidden at 560px and under
│  ├─ button.topbar__search    the search field, centered; not drawn at 800px and under
│  ├─ span.topbar__drag        the empty stretch; drags the window
│  ├─ button Search            the search icon; only at 800px and under
│  ├─ button Help              aria-pressed while the Help panel is open
│  ├─ button Settings          the gear; aria-pressed while the Settings panel is open
│  └─ div.topbar__window       Minimize, Maximize or Restore, Close; not on macOS
├─ div.frame__body             the islands: flex, 8px gap, 8px inline and bottom padding
│  ├─ nav.runlist              data-region="runlist"; the Conversions list, while open
│  │  └─ div.widthhandle       role="separator"; the list's width handle, from 900px of frame
│  ├─ nav.outline              data-region="outline"; the Inspect outline, in the list's place
│  │  └─ div.widthhandle       role="separator"; the same handle, named for the outline
│  ├─ div.frame__main          the main column: the stage over the terminal, 8px gap
│  │  ├─ div.stage             the stage island and the `stage` size container; data-drop while a drop would open
│  │  │  ├─ div.light          the edge glow; whenever the start screen is shown, aria-hidden
│  │  │  ├─ main.app           data-region="stage"; the scroll container
│  │  │  │  ├─ h1.visually-hidden "Iqleb", first, so the title sits inside a landmark
│  │  │  │  ├─ screen content  error box (no file open), a panel, or a refusal
│  │  │  │  └─ section.start   the start screen; while idle with no refusal on screen
│  │  │  └─ div.glow           the stage glow; converting, done or stopped, aria-hidden
│  │  └─ section.term          data-region="terminal", dir="ltr"; the terminal island, while open
│  └─ aside.endpanel           data-region="panel"; Settings, Help or Inspect, while open
│     └─ div.widthhandle       role="separator"; the end panel's width handle, from 900px of frame
├─ footer.status               data-region="status", aria-label "Status"; 24px
│  └─ div.status__kept         the settings-kept-aside or settings-not-saved notice, while there is one
├─ p.visually-hidden           aria-live="polite", data-opened-file: the file that was opened
├─ p.visually-hidden           aria-live="polite": runs, actions and notice titles
├─ p.visually-hidden           aria-live="polite", data-drag-heading: what a drop would open
└─ dialog.palette              the search, while open
```

- Every child of `.frame__body` but the main column is an island: `--v8-win`, `--radius-island` (12px), `overflow: hidden`. The main column holds two islands, the stage and the terminal.
- The Conversions list fills the start-side slot while it is open.
- A side slot is another child of `.frame__body`. An empty slot is not rendered, so the stage takes the whole width.
- Scrollbars inside the islands are thin, with a `--v8-ctl` thumb on a transparent track.

## Width handles

A width handle resizes the island at one side of the stage.

| Island | Narrowest | Widest | Default | Settings key |
|---|---|---|---|---|
| Conversions list | 160px | 440px | 240px | `listWidth` |
| End panel | 280px | 600px | 380px | `panelWidth` |

There is one width per side. Settings, Help and the [Inspect](workspace-stage-and-screens.md#inspect) panel share the panel's width, and the Inspect outline has the list's width.

### Structure and look

- The handle is a `div.widthhandle` with `role="separator"`, `aria-orientation="vertical"` and `tabindex="0"`.
- It is the last child of the Conversions list or the Inspect outline, and the first child of the end panel, so it belongs to the landmark of the island it resizes.
- It is 8px wide and lies over the 8px gap between that island and the stage. It is placed against `.frame__body` and the island's own width, so it takes no room of its own.
- A 2px bar in `--v8-tx` at 55% opacity, which reaches 3:1 on the frame in both themes, shows on hover, on keyboard focus and during a drag. The cursor is `col-resize`.
- Its name is "Width of the Conversions list", "Width of the outline" while the Inspect outline has the list's place, or "Width of the panel". `aria-valuemin`, `aria-valuemax` and `aria-valuenow` give the width in CSS pixels.
- It has no tooltip. The cursor and the bar say that it drags, and a bubble under an element as tall as the window would lie far from the pointer.

### Pointer and keyboard

- A drag uses pointer capture. While it lasts, `<html>` has `data-resizing`, which turns text selection off and keeps the resize cursor.
- The width follows the pointer and is saved once, when the pointer is released.
- A double-click gives the default width.
- The keys are in [Width handle keys](../motion-and-accessibility/semantics-and-keyboard.md#width-handle-keys).

### The stage keeps 480px

The widest an island can be drawn is the frame width, less:

1. 16px of frame padding,
2. 480px for the stage,
3. the other island and its gap, when that island is drawn,
4. the island's own 8px gap.

This cap is never under the island's narrowest width or over its widest. The list is capped first, against the saved panel width, and then the panel against the list as shown. At 1280px with a 380px panel the list stops at 388px.

When the window changes size, the shown width is capped again and the saved value is left alone, so widening the window brings the saved width back.

### Where a handle is drawn

A handle is drawn only beside an island that sits next to the stage, and only from 900px of frame width. The list has no handle while an open panel has taken its place under 1280px.

Under 900px the islands have their default widths, whatever is saved, and there is no handle. That covers 560px and under, where the list and the panel lie over the stage.

Under 900px the panel's default gives way before the stage does. It is what 480px for the stage leaves: 380px in a window of 884px, and 280px in one of 784px or less, where every page of a panel still shows its words whole.

### Stored widths

- Both keys are read together with every other setting, so the first frame painted after the settings load already has them.
- The Conversions list opens by itself only after that load, so a history that is read first never shows it at the default width.
- The keys are described in [Island width keys](../../architecture/desktop-settings-file.md#island-width-keys).

## Conversions list

The Conversions list is `nav.runlist`, named "Conversions": an island at the start side of the stage, 240px wide until the person drags its [width handle](#width-handles). It lists the open conversions and the [stored history](../../architecture/desktop-history.md), newest first. A history entry that an open conversion ran is listed once, as the open one.

New conversion (Ctrl+N) keeps the conversion you were on as a row and opens an empty one. It stays enabled while a conversion runs.

Only one conversion runs at a time. On any other open conversion, Convert is disabled and its description reads "Wait for {name} to finish".

### Opening and closing the list

The Conversions button in the top bar (`layout-sidebar` icon, `aria-pressed`, action `toggleConversions`, Ctrl+B) appears with the first row. It is pressed only while the list is drawn.

The list opens by itself once the settings have loaded, when there are at least two rows or at least one history entry. At 560px and under it would cover the stage, so there it opens only when the user asks. After the user toggles it, it stays as they left it for the session.

| Window | With an end panel open |
|---|---|
| From 1280px | The list is drawn beside an open Settings or Help panel. A press on the button hides or shows the list and leaves that panel open |
| Under 1280px | The panel has the list's place. The list is omitted from the DOM, the button is not pressed, and the search offers "Show the conversions list". One press closes the panel and shows the list. Closing the panel also restores the list |

[Inspect](workspace-stage-and-screens.md#inspect) takes the list's place at every width. Choosing a row from the list or the search closes any open end panel.

### Day groups

Rows are grouped under "Today", "Yesterday" or a date ("18 Nov"; the year is added for another year). Grouping counts calendar days.

A window can stay open for days; on macOS, closing it keeps the app running. The current time is therefore read again when the list changes and when the window gets the focus or is shown again. A conversion that was still empty takes the time a file or folder is opened in it, not the time it was created.

### Rows

A row is a two-line button at least 44px tall:

- Line 1 holds the file name, and a mark when there is one.
- Line 2 holds the short label of the target format ("Parquet", "DOCX", "JPG") in `--v8-mut`, or `--v8-cell` on the selected row. It is aligned to the row's start edge in both left-to-right and right-to-left languages.
- The state is hidden text.
- The [tooltip](../components-dialogs-and-menus/inspect-search-and-menus.md#tooltip) says "{name} · {state}" on hover and on keyboard focus, so a name that the row cuts can be read whole.

A folder run has the name of its folder, both while it is open and in the [history](../../architecture/desktop-history.md).

| State | Meaning |
|---|---|
| Done | The run ended and no file failed. A run in which every file was left out is Done too |
| Converting | The run is in progress |
| Failed | The run wrote nothing |
| Stopped | The run was stopped |
| Waiting | Open and ready |
| "41 of 42 converted", or "Stopped, some files failed · 2 of 5 converted" | A run of several files that wrote some and failed on others |

The counts are the same before and after a restart. An open run counts its results, and a stored one its `inputCount`, `outputCount` and `failedCount`, where a file kept after a failed check is a failed file. Neither counts a file that was left out.

Every ended run with a failure has a 16px mark, which is muted on the selected row. No other state has a mark.

| Outcome | Mark |
|---|---|
| Some files were written | `warning` in `--v8-warn-mark`, as on the run's own bar |
| No file was written | `circle-x` in `--v8-err` |

### Selected row

- The row has `aria-current="true"`, a `--v8-sel` background, `--v8-tx` text at weight 500 and a 3px bar at the inline start.
- In forced colors, where the fill is gone, the bar is `Highlight`, 6px wide and as tall as the row. The outline is left to focus.
- When another conversion is selected, the list scrolls by the least amount that shows the whole row, without smooth scrolling and without moving focus.
- A row selected while the list is not drawn is scrolled into view when the list is drawn again. So is a row selected again after New conversion.
- A change in the rows alone never scrolls the list.

### Keys in the list

- The list has one tab stop, so one Shift+Tab leaves it: the row that has the focus, else the selected row, else the first.
- Arrow up and down, Home and End move focus between rows across groups. Enter or Space selects.
- Alt+Up and Alt+Down (`previousConversion`, `nextConversion`) select the neighboring row from anywhere except a focused `select`, which keeps Alt+Down to open its own list. The `nav` carries both chords in `aria-keyshortcuts`.
- After Alt+Up or Alt+Down, the shell's live region says the conversion now shown, once: "{name} · {format} · {state}", without the format while none is chosen.

When a conversion that is not on screen stops converting, the live region says "{name} · {state}".

### Past conversions

Selecting a history row shows the past conversion on the stage. From top to bottom:

1. The name, when it finished and the sizes before and after. A run with the name of its folder has the folder's icon.
2. Source, Output and Verification cards, which do not repeat the actions of the bar. The Verification card is drawn only when the run has a check, a duration or options to show.
3. For a done run whose result is still there, the done action bar with Open and Show in folder. Every other run has a sentence in place of the bar, and its actions are in the header.

| Past run | What it says | What it offers |
|---|---|---|
| Done, but the output is gone | "The result is no longer in {folder}.", with the whole folder on as many lines as it needs | Start over |
| Stopped or failed | That it stopped or failed. When some of its files were written, the line counts them too: "41 of 42 converted · " and the first error, or "The conversion was stopped · 2 of 5 converted" | Start over, and Show in folder while the file that button selects is still there |
| Done, every file left out (`outputCount === 0`) | "Nothing to convert: every file is skipped." | Start over |
| Done with `outputCount > 0` but no stored `outputs` | "Output paths are unavailable for this past conversion." | Start over |

A past run of one file also offers [Convert again](../components-controls-and-feedback/action-bar-and-progress.md#action-bar) when it is eligible.

The done bar of a run of several files differs:

- It says "Converted 3 of 3 files" in place of one format, "the originals are unchanged" and at most "Every result checked by reading it back". Pictures joined into one PDF say "Converted to PDF".
- With several results, the bar names the folder that holds them all and leaves Open out. Show in folder selects a result that lies in that folder, or the first result when none does.
- Results on two Windows drives or two servers have no such folder, so the bar names the folder of the first result.

The status line and the window title follow the past run, with its state and its file name. The status line says Done for a run that wrote some files and failed on others, as it did while that run was open.

Two actions take rows out of the list. Neither deletes a source or a result:

- [Remove from the list](../components-dialogs-and-menus/inspect-search-and-menus.md#more-menu) takes out the conversion on screen.
- [Clear the conversions list](../components-dialogs-and-menus/start-settings-and-help.md#clear-the-conversions-list) empties the stored history. Conversions opened since the app started stay.

After Remove from the list, the stage shows another open conversion, if there is one. When a past conversion on screen leaves the list in any other way, the stage returns to an empty conversion.

### Opening another file

Opening or dropping a file or a folder, and applying a preset, never write over what was open. A finished conversion, a file that was only opened and a plan stay as their own row, with their settings, and the new file opens in a new conversion.

- Opening the same file or folder again before it has run reads it in place, with fresh settings.
- A file that could not be read has no row and is replaced.

A file that can't be opened changes nothing:

- When a file, or a plan that has not started, is on screen, it stays there with its settings. The [error box](../components-controls-and-feedback.md) above it names the file that did not open.
- A text file that a text setting could read opens as unread instead, and the earlier file stays in the list.
- Over a finished conversion, the start screen shows the error instead, and the conversion stays in the list.
- Settings changed during a re-read that a new file interrupts go back to the ones the table on screen was read with.

### At 560px and under

The list opens over the stage, at the start edge, instead of beside it, and only on the user's action. New conversion is hidden.

While the list lies there, everything beside it in the frame is inert, by the [rule the end panel follows](../components-dialogs-and-menus/start-settings-and-help.md#end-panel).

It closes with:

- the Conversions button, Esc, a press on the stage beside it, and the mark;
- a conversion chosen in it or in the search, a file opened or dropped, and New conversion;
- a format, a setting, Convert or the type of every column chosen in the search. The list closes before the choice runs, so the control it leads to can take focus.

Alt+Up and Alt+Down leave the list open. Esc and the press give focus to the Conversions button. A conversion chosen gives it to the conversion shown.

Closing the list in any of these ways is the user's own toggle, so it stays closed when the window widens.

## Returning start

The stage stays empty until the settings and the history are read. The start screen of a first start therefore never shows before the returning one, and the list takes its place with it.

The stage waits half a second at most for the history. Reading it looks up every stored file, which takes longer for a very long history or a server that does not answer. After that the start screen comes first, and the rest joins it.

A history with entries does not change the idle screen: it is the [start screen](../components-dialogs-and-menus/start-settings-and-help.md#start-screen) with the red-and-green border and edge glow of the [first light](#first-light). Past conversions are in the [Conversions list](#conversions-list), which opens by itself from the first history entry when the window is wider than 560px. Each enabled convert-on-drop route has a line (`.start__ondrop`) directly below the lead line inside `.start__drop`.

## The window frame

| System | Title bar | Window controls |
|---|---|---|
| Windows, Linux | None | In the top bar |
| macOS | The system's own, with the system buttons in it | Not rendered |

On macOS the app's top bar leaves no room for the system buttons. It starts at the window's edge as elsewhere, and keeps the same gutter at its end, where nothing follows Settings.

The reasons, the permissions that the frame needs and what was given up are in [Custom window frame](../review-and-maintenance.md#custom-window-frame).

### Top bar

The top bar is 40px high. From the start edge it holds the mark, the Conversions button (while the list has a row), New conversion (the action of Convert another) and the search field. At the end edge are the search icon that replaces the field in a narrow window, Help, the Settings button and the window controls.

- The bar and its empty stretch carry `data-tauri-drag-region`. Tauri starts a window drag on a press there and toggles maximize on a double click. A control never carries it.
- `.topbar .iconbtn` is 32px with a 4px radius in `--v8-mut`. Hover is `--v8-hover`, and press is `--v8-press`.
- A button whose panel or list is open, such as the gear of an open Settings panel, is filled with `--v8-sel`.

### The mark

`button.topbar__logo` is 32px with a 4px radius around the 16px gradient mark.

- Its tooltip is "Start screen" and its name "Iqleb: back to the start screen" (`startScreen`, `startScreenName`). The drawing is hidden from assistive technology.
- Hover fills it with `--v8-hover` over 120ms (at once under reduced motion), and press with `--v8-press`.
- Activating it closes the open end panel and the search, starts a new conversion as New conversion does, so every conversion stays in the Conversions list, and puts focus on Open files.
- It is never disabled. On the start screen it only closes the open panel and focuses Open files.
- It is a control, so it does not drag the window. The bar around it still does.

### Window controls

`div.topbar__window[role=group]`, named "Window", holds three 46px-wide, full-height buttons with 10px glyphs: Minimize, Maximize (Restore, with the restore glyph, while the window is maximized) and Close.

- The glyphs are `--v8-mut` and turn `--v8-tx` on hover. Close turns `--v8-close` with `--v8-on-close`.
- Each shows its name in a tooltip.
- They are `tabindex="-1"`. The keyboard reaches the same actions through the system (Alt+F4, Win+arrows), so they add no tab stops.

While the window is maximized, `.frame[data-maximized="true"]` drops the body padding and the island radius, so the stage meets the screen edges.

### Status line

The status line is 24px high, with 12px text in `--v8-mut`. Every item takes the `--v8-hover` fill under the pointer. From the start edge:

| Item | Content |
|---|---|
| State word | Ready, Reading, Converting, Checking, Done, Stopped or Failed. A file that could not be read is Failed |
| A flexible gap | |
| Terminal | The button that toggles the [terminal island](#terminal-island) |
| Platform sentence | "Runs on this PC" (Windows) or "Runs on this computer" (elsewhere), with the device icon |
| Version | A button that opens About. It shows the bare number ("0.1.0", in a `dir="ltr"` span) |

The state word and the platform sentence are text, not buttons: they have no action.

#### State word

The state word has a tooltip that says the same in a sentence ("Nothing is converting"). For some states the tooltip names the file instead:

| State | Tooltip |
|---|---|
| A file converts | "Converting orders.csv to Parquet" |
| The file is done | "Converted orders.csv in 4 seconds" |
| The file could not be read or converted | "Couldn’t convert {name}: {reason}" |

After a file that Iqleb can't open, known or not, the word gives way to "Can’t convert {name}" until the next file, because "Ready" beside a refusal would deny it. The name comes from the failure. A failure about another file, such as Iqleb's own or one that could not be opened or shown, gives no name. The name comes last in the sentence, so a long one is cut without hiding what happened, and it is whole in the tooltip.

#### Platform sentence

The platform sentence has a tooltip, "Iqleb’s own code contains no networking. Network folders still work.", which is also in the item as visually hidden text. The sentence is focusable, so the keyboard can show the tooltip.

That wording is the claim `SECURITY.md` makes. A broader sentence that rules out every connection is [left out](../canvas-items-left-out.md), because the system web view and network shares are outside Iqleb's control.

#### Version

The button's name and tooltip are "Iqleb 0.1.0, released 30 November 2026", or "Iqleb 0.1.0" when the host knows no date. The date is written in the interface language, day first.

While the [age reminder](../components-dialogs-and-menus/start-settings-and-help.md#about-page) shows, an `info-circle` icon stands before the number, and the name and tooltip end with "A newer version may be available."

### Settings notices in the status line

Two problems with the settings file are named in the status line, on every screen. Each has a row of its own (`div.status__kept`) at the top of the line:

- The row holds an alert triangle in `--v8-warn-mark`, the sentence in `--v8-tx` with a visually hidden "Warning:", and an underlined Dismiss.
- The sentence wraps instead of ending in an ellipsis, because the path of a kept file is at its end. The status line grows, and the islands give up the height.
- The sentence is at most a fifth of the window high and scrolls beyond that, which only a window at 400% zoom needs.
- Dismiss moves focus to the Terminal item and returns the status line to 24px.

The notice token is not used: the start screen has no action bar, and the token's popover is about the next conversion.

| Problem | Sentence | Behavior |
|---|---|---|
| `settings.json` could not be read ([Desktop settings file](../../architecture/desktop-settings-file.md#damaged-file)) | `settingsKeptAside`, with the path of the kept file | Stays until Dismiss |
| Settings could not be saved (a full disk, a folder that can't be written, another window that holds the file) | "Your settings couldn’t be saved.", and then the reason and the next step of the failure | `role="alert"`, because the change that was not saved is lost at the next start |

The next save, of whatever setting, sends an unsaved change along. The second row goes away once the change is stored, or with Dismiss, and a later failure shows it again.

### Window title

The system title, which the taskbar and Alt+Tab show, is "Iqleb" with no file open and "orders.csv — Iqleb" with one. It names the written file once a conversion is done, and the stored name for a past run.

### Small windows

`.frame` is the `frame` size container.

| Frame width | What changes |
|---|---|
| 800px or less | The search icon replaces the search field |
| 560px or less | New conversion is hidden, and [F6](../motion-and-accessibility/semantics-and-keyboard.md#regions-and-f6) skips it. The mark still opens the start screen, Convert another in the done action bar still starts over, and so does the shortcut |
| Under 400px | The top bar closes its gaps and the status line may take two rows, so the window has nothing to scroll sideways at 320px in any language |

The app's own minimum width is 560px, so a frame under 400px is a zoomed window.

### Forced colors

Each island gets a 1px `CanvasText` outline. A pressed button of the top bar, such as the gear while the Settings panel is open, gets a 2px `Highlight` outline.

### Platform and window color

The app asks the host for the platform and the version before the first render, so both are right on the first paint. If the host does not answer, the user agent decides the platform and the status line shows no version.

The body background and the native window background are both the frame color, `--v8-frame` (#E8E8E8 light, #151515 dark), so nothing flashes before the page is drawn.

- On Windows and macOS the native background is set again on every `ThemeChanged` window event. It follows the system while Match system is chosen, and a theme chosen in the app.
- On Linux that event does not reach the app. There the page paints the native background itself, at the start and after every change of the theme.

The native background shows at the edges while a window is resized, and on more than half of the screen for a moment when the window fills it.

With Match system on a Linux desktop that is dark only by the name of its GTK theme, the window is light until the page is there.

## First light

The first light is the red-and-green glow at the edges of the start screen. It is `div.light`, the first child of `div.stage`, at `z-index: 0` under `main.app`. It is `aria-hidden` and ignores the pointer.

### Look

- Four layers, `i.light__green`, `i.light__red`, `i.light__band` and `i.light__rim`, are painted from the `--v8-fl-*` tokens under a grain mask and a mask that keeps the center calm (`src/assets/light/*.svg`).
- It fades in with `light-in` over `--dur-light-in`. The green and the red field then drift slowly (`light-drift-green` 24 s, `light-drift-red` 28 s, alternating).
- The layers are laid out left to right in every language.

### When it shows

It shows whenever the settings have loaded, the start screen is shown (idle, not refused, not loading) and the document is visible. That includes returning starts, a press on the mark and a new conversion.

- When a file opens, it gets `data-leaving`, fades with `light-out` over `--dur-light-out` and unmounts after 240 ms. Returning to the start screen shows it again.
- When the window is hidden (`visibilitychange` with `document.hidden`), it unmounts, and it returns once the window is visible again.
- The first time it shows, it saves `firstLightSeen: true`. The value does not decide whether it shows; it is saved for compatibility of the settings file.

### Under a drag

The light is the drop signal on the start screen, so the ring of the stage is not drawn over it. `data-dragging` has these effects:

- It swaps the band's mask.
- It paints the band with `--v8-fl-band-drag`: full strength at the edges in the dark theme, the calm band in the light theme.
- It widens the rim from 1.5px to 3px.

### Preferences

| Preference | Effect |
|---|---|
| Reduced motion | The light stands still |
| `prefers-contrast: more` | Its opacity is halved (`--light-o: 0.5`), and the ring is drawn again under a drag |
| `forced-colors: active` | It is switched off, and a drag draws the `Highlight` outline of the [stage](#drag-over) |
| Print | It is switched off |

## Terminal island

The terminal island is `section.term`, named "Terminal": the second island of `div.frame__main`, under the stage. It shows a read-only log and holds no input, text area or editable element. What the log lists is in [Terminal log](../components-controls-and-feedback/planning-settings-and-terminal.md#terminal-log).

Open or closed is the setting `terminalOpen` ([Settings file](../../architecture/desktop-settings-file.md#terminal-key)), closed by default. Three controls toggle it:

- The Terminal item of the status line (icon `terminal-2`), a toggle button with `aria-pressed`, the tooltip "Show the terminal" or "Hide the terminal", and the `--v8-sel` fill while pressed.
- The shortcut ``Control+` `` (`toggleTerminal`).
- The search palette.

### Header and log

The header is at least 40px high. It holds, in order:

1. The icon, 16px in a box 20px wide.
2. The title "Terminal".
3. A `role="status"` that reports the outcome of Copy and is empty otherwise. The header grows with a sentence of three lines.
4. A text button "Hide" with a chevron that points down, which closes the island and returns focus to the status item. An island under 340px wide draws no chevron, so a sentence in the status has two lines at most in English.

The body is a `role="log"` (`aria-live="off"`, `tabIndex=0`) in `--v8-mono` 12px/1.7 that keeps its last line in view.

The title, every line and every command start 28px after the icon's edge, under the name of the file above. The `›` of a command stands in the space before it.

A log line never widens the window. `.frame__body` keeps `min-inline-size: 0`, so with the island open the page is exactly as wide as the window (WCAG 2.2 1.4.10 Reflow), and each part of a long line that does not fit ends in an ellipsis.

### Size

The island is 180px tall, or 120px in a window 560px tall or less, with `--radius-island`, `--v8-t-bg` and `dir="ltr"` in every language. Under forced colors it has the 1px `CanvasText` outline of every island.

The stage gives up its height to the island, down to a floor. A table cut at the bottom carries `data-more-below`, a fade over its last line of text. The sticky action bar stays in view at the minimum window, 560 x 480.

In a shorter window:

- The stage keeps `min-block-size: min(100% - 40px - var(--s-2xs), var(--dock-h, 0px) + 6rem)`, room for the measured dock and the file header.
- The island (`flex: 0 1 auto`, `min-block-size: 40px`) gives up its height down to its header. At 512 x 320 the whole done bar, the file header and Hide stay in view.
- While the island is under 72px tall, too short for its header and one log line, the log is `visibility: hidden`, so the clipped log and its links are no Tab stops.

The open and close animations take `min-block-size` to 0 with `block-size`. While it closes the island is `inert`, so Tab and F6 pass it.

## Stage glow

The stage glow is a line of light under the stage that shows how a conversion goes. It is `div.glow`, the last child of `div.stage`, and it is `aria-hidden`.

It is 20px tall, starts 4px above the stage's bottom edge and is inset 40px from its sides, so it shows in the frame's bottom padding. `.stage` keeps the default `overflow: visible` for that. An open terminal sits above the glow (`z-index: 1`).

| State | When | Look |
|---|---|---|
| `progress` | While a single file converts | A line from green to amber whose seam sits at `--p`, the engine's real percentage (6% until the first report) |
| `done` | When that file has finished | Blooms green once (`glow-bloom`, 2100 ms) and fades out |
| `stopped` | On the ready screen after a canceled run | Gray, and fades over `--dur-gl-out` (`glow-out`) |

Nothing shows otherwise. A folder plan or a selection of files has no glow, and neither has a run that writes each sheet, picture, slide or font of one file as a file of its own.

- In a right-to-left language `--gl-dir` turns the line, so it still fills from the start edge.
- Under reduced motion the percentage is rounded to tens, so the glow moves in ten steps, and the two endings do not animate.
- The glow is switched off while the window is maximized (there is no padding to show it in), under `forced-colors: active` and in print.

## Drag over

While files are dragged over the window and the conversion on screen is not running, `div.stage` has `data-drop` and the app shows what a drop would do:

- Over an open file or list, only a ring shows: the stage's `::after` draws a 2px inset ring in `--v8-tx` above the content (a 2px `Highlight` outline in forced colors).
- On the start screen, the heading replaces the title, and the buttons are hidden without moving the layout (`.start[data-dragging]`). The [first light](#under-a-drag) takes the place of the ring. With `prefers-contrast: more` the ring is drawn there as well, and in forced colors the `Highlight` outline.

In both cases the live region `p[data-drag-heading]` says the heading:

| Dragged | Heading |
|---|---|
| One file | "Drop to open orders.csv" |
| One folder | "Drop to open the folder Reports" |
| Several | "Drop to open 3 files" |
| No paths in the event | "Drop to open" |

While the conversion on screen runs there is no ring, that live region says "Wait until the current task finishes" once per drag, and a drop opens nothing. A conversion that runs in another row does not prevent a drop.

While the search or another modal dialog is open, nothing shows and a drop opens nothing.

The drag event carries only paths and cannot tell a folder from a file, so the app asks the host about a single path with [`path_kinds`](../../architecture/desktop-ipc/planning-and-conversion.md#path_kinds). Until the answer arrives, when the path is a file, and when the host cannot answer, one path is named without calling it either ("Drop to open Reports"). An answer for an earlier drag is dropped.

## Implementation

| Part | Source |
|---|---|
| Frame | `AppShell.tsx` renders it. `TopBar.tsx`, `WindowControls.tsx` and `StatusLine.tsx` in `src/components/shell/` render its parts, and `src/styles/frame.css` styles them |
| Width handle | `WidthHandle` in `src/components/shell/WidthHandle.tsx` |
| Island widths | `shownIslands` and `HANDLES_FROM` (900px) in `src/hooks/useIslandWidths.ts`. `AppShell` sets `--list-w` and `--panel-w` on `.frame__body` while the matching handle is drawn. `sessions.css` and `endpanel.css` read them with the defaults as fallbacks, and the panel's default is a `clamp` in `endpanel.css` |
| Stored widths | `useSettings` reads both keys from `load_settings`. `setIslandWidth(side, width, keep)` saves one key through `save_settings` when `keep` is true |
| Conversions list | `RunList` in `src/components/shell/RunList.tsx`, with `src/styles/sessions.css`. `useNarrow` is the 560px limit |
| Rows | `runRows` in `src/sessions/runRows.ts`. `runStatusText` writes the state, and `formatShortName` in `src/formats.ts` the format. Grouping takes the clock as `now`, so tests fix it |
| Past conversions | `PastPanel` in `src/components/stage/PastPanel.tsx`. `sharedFolder` finds the folder that holds all results |
| Returning start | `START_WAIT_MS` in `src/hooks/useHistory.ts` is the half second. The screen is `StartScreen` in `src/components/stage/StartScreen.tsx` |
| Title bar | `"decorations": false` in `src-tauri/tauri.conf.json`. `src-tauri/tauri.macos.conf.json` repeats the window with `"decorations": true`, because a platform file replaces the `windows` array whole |
| New conversion, Convert another, the mark | `conversion.startNew` |
| Maximized state | `useMaximized` in `src/hooks/useWindowState.ts` reads `isMaximized()` and listens for resize |
| State word and window title | `statusWord`, `statusTitle`, `refusedFile` and `windowTitle` in `src/status.ts`. `useWindowTitle` sets the title, which `windowTitle` builds through `displayName` |
| Release date | `formatDate` in `src/numbers.ts` |
| Settings that could not be saved | `save_settings` fails, and `errorBody` gives the reason and the next step |
| Platform facts | `src/main.tsx` awaits `loadAppInfo()` (the `app_info` command) before the first render, so `platform()` and `appInfo()` are ready |
| Window color | `window_background_color` and `follow_theme` in `src-tauri/src/window.rs`, and `keepWindowColour` in `src/theme.ts` on Linux |
| First light | `FirstLight` in `src/components/stage/FirstLight.tsx`. `startShown` in `AppShell` decides when it shows, `LIGHT_OUT_MS` in `src/motion.ts` is the 240 ms, and `markFirstLightSeen` in `useSettings` saves the key |
| Terminal island | `src/components/shell/Terminal.tsx` and `src/styles/terminal.css`. `src/dockReserve.ts` measures the dock |
| Stage glow | `StageGlow` in `src/components/stage/StageGlow.tsx`. `glowFor(phase)` decides what shows, from the phase that the IPC events drive, and `--p` is set through the CSSOM. `.glow::before` uses `filter: blur(9px)`, and `glow.css` is the only stylesheet the guard allows to do so |
| Drag over | `AppShell` sets `data-drop`. `dragHeading` in `src/dragOver.ts` words the heading from the paths in the drag-enter event, and `askDragKind` in the same file asks `path_kinds` and drops late answers |

## Tests

| Part | Tests |
|---|---|
| Width handles | `WidthHandle.test.tsx`, `useIslandWidths.test.tsx`, `useSettings.islandWidths.test.tsx`, `AppShell.widthHandles.test.tsx`, `src/styles/rules.test.ts`; gui-smoke "width-handles" |
| Returning start | `src/App.start.test.tsx` |
| The mark | `AppShell.startScreen.test.tsx`, `TopBar.test.tsx` |
| Settings kept aside | `SettingsKeptAsideNotice.test.tsx`; gui-smoke "settings-kept-aside" |
| Settings not saved | `useSettings.saveFailed.test.tsx`, `SettingsNotSavedNotice.test.tsx`; gui-smoke "open-and-save-failures" |
| First light | gui-smoke starts with `firstLightSeen` true unless a check asks for the unseen state |
| Terminal: the dock, the file header and Hide stay in view, and a long line never widens the window | `src/styles/rules.test.ts`; gui-smoke "terminal-long-lines" at 560 x 480, 512 x 320 and 1280 x 800, in English and Arabic |
| Terminal: the log under 72px | gui-smoke "terminal-fixes" at 512 x 320 |
| Terminal: the status sentence in the header | gui-smoke "terminal-copy" |
| Terminal: the 28px alignment | gui-smoke "terminal" |
