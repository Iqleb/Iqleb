# Start screen, end panel, Settings panel, Help, and About

This page describes the idle screen of the desktop app, the What's New banner, the frame that panels share, and the Settings, Help, and About pages. It is part of [Components: start screen, Settings panel, Help, About, search, menus and tooltip](../components-dialogs-and-menus.md). The source files are listed in [Implementation](#implementation).

## Start screen

The start screen is the idle screen: `section.start`, labeled by its `h2`. It shows inside `main.app` while no file is open, after any error box.

It is a centered flex column that fills the stage, with no dashed box and no logo. The [first light](../layout-and-screens/shell-and-frame.md#first-light) shows behind it. From top to bottom:

| Part | Content | Look |
|---|---|---|
| `span.icon.icon--file-import-lg.start__icon` | The icon, `aria-hidden` | 32px, `--v8-icon-dim` |
| `h2.start__title` | "Drop files or a folder". While files are dragged over the window it says what a drop would open ([Drag over](../layout-and-screens/shell-and-frame.md#drag-over)) | `--type-headline`, balanced wrapping |
| `p.start__lead` | "Check what was found, then convert. By default, each result is saved next to its original, which never changes." | `--type-body`, `--v8-mut`, at most 52ch wide |
| `p.start__ondrop` | One line for each route that [converts on drop](#convert-on-drop): "A {from} file converts to {to} as soon as it’s dropped." | As the lead |
| `div.start__actions` | Open files (primary, bound to `open`) and Open a folder (outlined, bound to `openFolder`) | Each with a 16px icon |
| `button.start__formats` | "Supported formats", whose tooltip and `aria-description` say "Every format Iqleb reads and writes, in Help" | A text button with a 1px `--v8-ctl` underline 3px under the text, `currentColor` on hover |

- Open a folder asks the dialog plugin for a directory (`open({ directory: true })`). The directory opens as a dropped folder does, as a [folder plan](../components-data-and-previews/pdf-options-and-batches.md#folder-plan).
- Supported formats opens the [Help panel](#help-panel) on its Formats tab.

Spacing:

- `div.start__drop` stacks the icon, the title, the lead and the convert-on-drop lines 6px apart, with 10px more under the icon.
- The buttons sit 20px under that stack, and the link 20px under the buttons.
- The block has 8px more padding below than above, so it reads as centered.

## What's New banner

The banner shows once after an upgrade that has something to say. It stands inside `main.app` above the start screen, and only while the app is idle. It does not show when Iqleb is launched into a file, and a fresh install shows nothing. A launch into a file does not use the banner up: the next launch without a file shows it.

- `section.whatsnew` is named by its `h2`, "What’s new in Iqleb {version}", and has a 1px `--v8-line` border.
- `ul.whatsnew__list` holds the highlights in `--type-meta` and `--v8-mut`.
- A ghost Dismiss button removes the banner and moves focus to Open files.
- The version is recorded as seen when the banner is rendered. The banner stays until it is dismissed, for that session only.

## End panel

`EndPanel` and `PanelPage` are the frame of every panel at the end edge: Settings, with its pages, and Help. One panel is open at a time. The [Inspect panel](inspect-search-and-menus.md#inspect-panel) uses `EndPanel` alone, with its own head.

`aside.endpanel` is a `complementary` landmark named by its page ("Settings", "Settings: Keyboard"). It is an island of `div.frame__body`, after the stage. Two attributes connect it to the keyboard:

- `data-region="panel"`, so F6 reaches it.
- `data-dismissable` with `data-panel`, which is how the keyboard dispatcher knows that a panel is open.

### Width

These are the default widths. From 900px the [width handle](../layout-and-screens/shell-and-frame.md#width-handles) changes the width of a panel beside the stage.

| Window | Panel | Around it |
|---|---|---|
| 1280px and wider | 380px beside the stage | An open Conversions list stays drawn |
| From 884px to under 1280px | 380px beside the stage | The Conversions list is not drawn while a panel is open, so the stage keeps its room. The Conversions button closes the panel and shows the list |
| Over 560px and under 884px | Down to 280px beside the stage, so that [the stage keeps 480px](../layout-and-screens/shell-and-frame.md#width-handles) as long as it can | The same as from 884px |
| 560px and under | Over the stage at the end edge, with an 8px inset and a 1px `--v8-sel` ring. It is 380px wide, and never wider than the window less 8px | The Conversions list as from 884px. A press on the stage beside the panel closes it, as beside the list. A press that began in the panel does not |

### The stage beside or under a panel

Over 560px the stage beside an open panel is not modal and never inert: a drop still opens a file, the action bar still converts, and a running conversion keeps its Cancel.

`coverStage` is the one rule for an island that lies over the stage, which is a panel or the [Conversions list](../layout-and-screens/shell-and-frame.md#conversions-list):

- An island lies over the stage when its computed `position` is `absolute`. Only the `@container frame (inline-size <= 560px)` rules in `endpanel.css` and `sessions.css` set that.
- The other islands of `div.frame__body` are then `inert`, so no covered control takes focus (WCAG 2.4.11).
- `AppShell` runs the rule when the list or a panel opens or closes. The rule looks again whenever `div.frame__body` resizes. `inert` goes when the window widens or the island closes.
- A panel that opens over the list takes its place, and the list is back when the panel closes.
- `AppShell` closes a panel and the list inside `flushSync`, so the stage is no longer inert when focus returns to the control that opened it.

### Head and body

`PanelPage` draws the head. It is 52px high, or more when a long title wraps, which it does between words. It holds, in order:

1. On a sub-page, a Back button (`button.endpanel__back`) with the arrow and the parent's name, named "Back to Settings", and a chevron.
2. The page title as the `h2`.
3. A Close `button.iconbtn` bound to the `closePanel` action.

`div.endpanel__body` below the head scrolls. It starts the width of a focus ring (`--focus-w` plus `--focus-offset`) above its first line, and keeps the same room when it scrolls to a focused control, so no ring is cut. The ring of Back has no offset, so it leaves the chevron beside it free.

### Focus

- Opening a panel, and opening a page, moves focus to the first control of the body.
- About, whose first control stands below text, and a page without a control put focus on Back, so the page opens at its start.
- Back moves focus to the row that opened the page.
- Esc, Close, the panel's top bar button, its shortcut, and a press beside a panel that covers the stage all close the panel. Focus returns to the control that opened it when that is still on screen, such as the version in the status line for About. Otherwise it goes to the panel's button in the top bar: the gear, or Help.

### Esc closes one layer

Esc closes the first of these that is open:

1. The search.
2. A list, menu or editor inside the panel (`[data-dismissable]` without `data-panel`).
3. The panel, from a text field too.

Only with no panel open does Esc cancel running work ([Keyboard shortcuts](../motion-and-accessibility/semantics-and-keyboard.md#keyboard-shortcuts)).

## Settings panel

The gear in the top bar opens the Settings panel: `button.iconbtn` with the settings icon, `aria-label` "Settings" and `aria-pressed`, bound to the `settings` action. `AppShell` holds which page is open. Above 560px the start screen stays live beside Settings and Help. At 560px and under, the panel covers the stage and `.frame__main` is `inert`.

### Root page

The root page holds the two choices that shape every conversion, on a Mac the Finder menu switch, and then the categories. It holds no other value, table or switch. In order:

| Row | Control | Setting |
|---|---|---|
| Save to | The select of the action bar's Saving group (`SaveToSelect`), which shows a chosen folder's name. The whole folder stands under it and also describes the select. A `role=status` line says when the folder dialog failed | `saveTo`, `recentFolders` |
| If it exists | Select: Add a number, Replace | `ifExists` |
| Convert with Iqleb in Finder, on a Mac only | `button[role=switch]` after a rule, one line under it and a `role=status` line ([Finder menu switch](#finder-menu-switch)) | `finderMenu` |
| File types | Navigation row | Opens the [page](#file-types-page) |
| Presets | Navigation row | Opens the [page](#presets-page) |
| Appearance and language | Navigation row | Opens the [page](#appearance-and-language-page) |
| Keyboard | Navigation row | Opens the [page](#keyboard-page) |
| About Iqleb | Quiet button at the foot | Opens the [About page](#about-page) |
| Clear the conversions list | Quiet button beside it, `button[data-menu="clear-conversions"]`, only while the list has a row | Empties the [stored history](#clear-the-conversions-list) |

There is no Add-ons row, no Connection row and no strip that says the app is managed: the app has no add-ons, has no networking code of its own and is not managed.

- The options of Save to and If it exists are listed in [Saving group](../components-controls-and-feedback/planning-settings-and-terminal.md#saving-group).
- Each of the two choices (`.setlead`) is a 60px row that is one select from edge to edge: its name as a caption over its value in `--type-title`.
- A 1px `--v8-line` rule with 16px on each side stands above the four categories, which are 48px rows with a 20px icon and a chevron.
- On the other pages a select (`.pick`) has no edge at rest, only the chevron at the end of its row, and a `--v8-hover` fill under the pointer. It is at most 182px wide, and a longer choice is cut while it is chosen. Rows are 48px high, and 44px in the table.

### Clear the conversions list

The button empties the [stored history](../../architecture/desktop-history.md) at once, without a confirmation. Source files and converted files stay. When the host has cleared it or left it alone, the shell's region says one of these sentences, and the search's command says the same:

| Result | Sentence |
|---|---|
| The list is empty | "Cleared the conversions list." |
| The list still holds a conversion of this session | "Cleared past conversions. Conversions from this session stay in the list." |
| A newer Iqleb wrote the history file, so the host leaves it alone | "Nothing was cleared: a newer version of Iqleb wrote this list." |

When the list is empty the button goes and focus moves to About Iqleb.

### Finder menu switch

The switch shows the stored choice, and `set_finder_menu` saves it ([Finder menu](../../architecture/desktop-ipc/app-history-and-files.md#finder-menu)). Off a Mac, and in a build that holds no menu, there is no row.

The line under the switch depends on the state of the menu:

| State | The line says |
|---|---|
| Usual | To right-click a file in Finder and choose Quick Actions, and to turn the menu on under Customize there if it is missing |
| The app runs from the disk image or translocated | To move Iqleb to Applications |
| Another menu of the same name, which Iqleb did not install, exists | That one is left as it is |

The row's `role=status` line says "The Finder menu couldn’t be changed." when the system refuses a change. It says the same while the menu is switched on but not there, as after an install that failed at start. It stays empty while a change is still being made.

### File types page

In order:

1. "Remember the target for each kind of file", a `button[role=switch]` (`rememberTargets`).
2. `table.routes`, the remembered targets (`routes`), only while that switch is on.
3. After a rule, Column types (`columnTypesDefault`), a select with "Depends on the target", "Guessed, as on the command line" and "Text", over the line "In CSV, TSV, PSV and TXT tables".

The table has one row per remembered route (`tr[data-route]`), sorted by the source format's name, with the columns From, To and Convert on drop:

- While the switch is off, nothing is proposed from memory and nothing converts on drop. The stored routes are kept ([Remembered routes](../components-controls-and-feedback/planning-settings-and-terminal.md#remembered-routes)).
- To is a select of every target the format offers. Its last option, "Forget this target", removes the route and moves focus to the next row's select, else the previous row's, else the Remember switch.
- Every cell and heading wraps between words instead of being cut. The From column is 104px, so that the longest one-word names, MessagePack and GEOPACKAGE, stay on one line.
- With no route yet, "A target is remembered after your first conversion of each kind of file." takes the place of the table.

"Depends on the target" guesses the types for Parquet, Arrow, Excel, ODS, JSON and JSONL, and reads every column as text for CSV, TSV, PSV and delimited text. A tooltip says so while it is chosen.

### Convert on drop

The switch in a row is named "Convert {from} to {to} as soon as it is dropped". It is stored on the route, so changing the route's target turns it off. The row of fixed-width text has no switch, because such a file first needs its layout.

A dropped file converts by itself only when all of these hold:

- One file was dropped, not picked or opened another way.
- Its format has a remembered route with the switch on.
- The target proposed for the file is that route's target, and the format still offers it.
- Its letters do not fit two encodings, which the person has to choose from.
- It is not a video, whose plan is not known yet.
- It is not an audio file kept in its own format with no audio option chosen.
- The route is not in beta.
- Nothing would be lost: there is no "Before you convert" notice with the loss tone.

Otherwise the file opens as usual and waits for Convert. It never converts without a target, and never while another conversion runs, because the conversion starts through the same `startConvert` as the Convert button.

Nobody sees the "Replaces {name}" line before a dropped file converts. Such a conversion therefore always keeps both files (`onExisting: "number"`), whatever If it exists says.

### Appearance and language page

The page holds two selects, and a choice applies at once:

- Theme: Dark, Light, Match system, in that order. A fresh profile has Match system chosen.
- Language: each language in its own script, tagged with its own `lang`.

### Presets page

`ul.presetlist` has one `li[data-preset]` per preset: its name and its target, and under them Apply, Rename and Delete, each named with the preset ("Apply Archive").

| Control | Effect |
|---|---|
| Apply | Applies the preset to the file that is ready. At any other time it opens the file picker with the preset. A preset can also change the default Column types of the [File types page](#file-types-page); for a ready file the status line then says so |
| Rename | Edits the name in place. Enter or Rename saves; Esc gives up and closes only the field |
| Delete | Removes the preset |
| "Preset name" and "Save as preset", at the end of the page, only while a file is ready | Save the current settings |

- The name has a line of its own, because beside the three buttons it would have only 23px in French. It wraps when it is wider than the panel.
- A name field takes at most 40 characters.
- The field for a new name keeps 140px, and its button goes under it when both do not fit.

A `role="status"` line reports the last result only, and a refusal says what to do next:

- What was done.
- A refused name, which is an empty one or one that another preset has, in any letter case. The field is then `aria-invalid` and described by the line.
- A preset that does not fit the open file.

With no preset saved, "No presets yet. Save one from a conversion’s settings." takes the place of the list.

Two lines of plain text stand above that line for as long as they are true:

- When a newer version wrote the presets, "Presets saved by a newer version of Iqleb are hidden and left unchanged. Update Iqleb to see them and save new ones." takes the place of the list, so the page never says that there are none. "Preset name" and "Save as preset" are not drawn, because nothing could be saved.
- Presets that could not be read are counted once, under the list.

### Keyboard page

Every action of the keymap is listed once, in four groups (Start, Convert, Look, Panels), with its chord drawn as key caps. The caps (`span.keycap`) always run left to right, and on macOS they read Cmd and Option in place of Ctrl and Alt. This page is the only place where the app prints a key.

| Row | How it works |
|---|---|
| One action | The row is a button. Pressing it opens the editor under it (`div.keyedit`, a `group` named "New shortcut for {action}") |
| "Previous or next conversion" and "Next or previous region" | The row holds a pair of actions and is not a button. Its two chords are (`button.keyrow__chord`, named "Previous conversion" and "Next conversion" in the first row), with "or" between them, and each opens its own editor. The second row pairs F6 with Shift+F6, which keeps Shift+F6 changeable without a row of its own |
| Cancel or stop, Close the panel | The Esc rows are fixed and not buttons. Their tooltip and hidden text say "Fixed" |
| "Move between tabs and view options", the last row of Panels | Not a button. It shows the caps ← and → and the tooltip "Fixed", because the arrow keys of a segmented control or a tab list cannot be changed |

One visually hidden `role="status"` line on the page announces every outcome. It is emptied and set again each time, so a repeated refusal is read again. A change is read as "{action} is now {keys}." or "{action} has no shortcut now.".

A change applies at once and is saved in `shortcuts` in the settings file ([Routes and shortcuts](../../architecture/desktop-settings-file.md#routes-and-shortcuts)).

#### Shortcut editor

The capture control has focus and reads "Press the new shortcut". It takes the next chord pressed there. Tab, Enter and Space keep their meaning, so the editor stays operable, and a lone modifier is waited through.

| Chord pressed | Answer |
|---|---|
| A free chord | It becomes the shortcut of the action |
| A key without a modifier that is not a function key | "A shortcut needs a modifier key or a function key." |
| A chord that the system or the webview keeps | Refused with "This shortcut is kept by the system. Press another one." |
| A chord that another action holds | "Already used by {action}." Nothing changes until "Use it here" is pressed, which turns the other action's shortcut off and gives the chord to this one |

The kept chords are:

- Alt+F4, Ctrl+W, reload, print, zoom and the developer tools.
- The text-editing chords Ctrl+A, C, V, X, Z, Y and Ctrl+Shift+Z.
- The rest of `SYSTEM_CHORDS`.
- On macOS also Cmd+Q, Cmd+M and Cmd+Option+H (`MACOS_MENU_CHORDS`), because the app menu takes them before the window sees them.

Three buttons undo or remove shortcuts. They are `aria-disabled` when they have nothing to do, so they never drop focus:

- Turn off leaves the action without a shortcut ("Off" in the row).
- Reset, beside it, restores the default, with the same conflict check.
- "Reset all shortcuts", at the end of the page, restores every default and says "Every shortcut is back to its default.".

Esc closes the editor only, wherever focus is in the panel. Focus goes back to the row only when it was in the editor. The next Esc closes the panel.

## Help panel

The Help panel is an end panel named "Help". The Help button in the top bar (`aria-pressed`, bound to the `help` action) opens and closes it, and so does the `help` shortcut. The start screen's Supported formats button and the search open it on the Formats tab. `AppShell` holds one end panel at a time, so opening Help closes Settings and the other way round.

- A [tab list](../components-controls-and-feedback/controls-and-notices.md#segmented-control-and-tab-list) named "Help topics" holds three tabs: Start, Command line and Formats. Opening the panel puts focus on the chosen tab.
- `div.help[role=tabpanel][data-help]` is named by the chosen tab. Every tab begins with text, so the tab panel is a [tab stop](../components-controls-and-feedback/controls-and-notices.md#segmented-control-and-tab-list) and scrolls with the keyboard.
- The tabs are 30px tall with a 2px `--v8-tx` line inside the chosen one, on its bottom edge, and a 1px `--v8-line` rule under the row.
- Headings in Help and About are `--type-caption` at weight 600 in `--v8-mut`.

### Start tab

`ol.help__steps` holds the three steps of a conversion: open, check, convert. Each has its number in a 22px `--v8-fill` circle, a lead in `--v8-tx` and a muted sentence. The first says "Iqleb only reads them.", not that nothing is written yet, because a kind of file can [convert as soon as it is dropped](#convert-on-drop).

A `nav` named "Where things are" has four `button.help__row`, each with an icon, a title, a muted sentence and a chevron:

| Row | What it does |
|---|---|
| Search | Opens the search over Help, which gives the focus back to the row |
| Keyboard shortcuts | Opens that page of Settings in Help's place. The row also says in words what the fixed arrow keys do; no key is printed |
| Terminal | Closes Help, opens the terminal and gives the focus to its item in the status line, at every window size, because Help covers the terminal in a narrow window |
| About Iqleb | Opens that page of Settings in Help's place |

"What Iqleb never does" is a line of short items that follow the [product boundaries](../../architecture/product-boundaries.md). It wraps only between two items. It has no item about the internet, because such a statement [is too broad](../canvas-items-left-out.md).

### Command line tab

The tab shows two commands, each under one sentence and isolated left to right (`code.help__command`):

- `iqleb convert orders.csv --to parquet`
- `iqleb inspect orders.csv`

The last line says where the tool is, from `cliInstalled` and the platform ([`app_info`](../../architecture/desktop-ipc/app-history-and-files.md#app_info)):

| Copy | Last line |
|---|---|
| The Windows installer and the `.deb` package, which put the tool on PATH | "The tool is already installed." |
| macOS, where the tool ships inside the app | It is at `Contents/MacOS/iqleb` in `Iqleb.app` |
| Any other copy, such as the Windows zip | The download for its platform, `iqleb-cli-x64.exe` or `iqleb-cli-x64.tar.gz` |

### Formats tab

`table.formats` has one `tr[data-format]` per format in `TARGETS`, sorted by its short name: the format, then every target's short name, joined with `listSeparator` ("، " in Arabic).

`formatRows()` builds the rows from the generated `TARGETS`, so the table cannot drift from what the app converts. It neither drops a format nor merges names: a test fails when a format has no target or two of its targets share a short name.

## About page

About Iqleb is a page of the Settings panel. The About Iqleb row, the version in the status line and the search open it, and Back returns to Settings.

At the top stand the 20px mark beside "Iqleb 0.1.0" and `<span lang="ar">إقلب</span>`, with "Released 30 November 2026" under them, from `appInfo()` ([`app_info`](../../architecture/desktop-ipc/app-history-and-files.md#app_info)). The version is left out when the host gave no answer, and the date when the build had none.

### How to update

`section[data-about="update"]` depends on the kind of copy that is running (`installKind`):

- Every copy except `microsoft-store` gets one paragraph. It says that Iqleb never checks for updates itself, that its own code contains no networking, and how to get a newer version. One sentence for the kind of copy follows: run the new installer, unpack the new zip and use that folder, or install the new `.deb` package. Another kind of copy gets no such sentence.
- A `microsoft-store` copy gets only `aboutUpdateStore`, and no button. That text says that Iqleb never checks for updates, that its own code contains no networking and that updates come through Microsoft Store.

Under the paragraph is the Check for updates button, shown when `appInfo` has an `updatePageUrl`. It opens a small modal dialog:

- The dialog says that the web browser will open the address and that Iqleb's own code contains no networking. It shows the whole address left to right.
- It offers Cancel, which has the first focus, and Open.
- Escape and a press outside close only the dialog, and focus returns to the button.
- When the browser cannot be opened the dialog stays and says so, and the address can be selected and copied.

No link is used, because the window has no `opener` permission ([the desktop surface](../../security/security.md#the-desktop-surface)).

### Age reminder

The reminder shows when more than 120 days have passed since `appInfo().releaseDate`, in UTC calendar days by the computer's clock. It never shows a number of days and contacts nothing.

- How to update says "This copy of Iqleb is several months old. A newer version may be available." above Check for updates, with Dismiss reminder beside that button.
- The version in the status line carries an `info-circle` icon, and its name and tooltip end with "A newer version may be available."

Nothing shows in these cases:

- The date is missing, malformed or in the future.
- `updatePageUrl()` gives no address, as for a `microsoft-store` copy.
- The settings have not answered yet.

The clock is read when the app starts and when the Conversions list changes; there is no timer. Dismiss reminder moves focus to Check for updates and stores the running version as `buildAgeDismissedFor`, so another version is reminded about again.

### Details

`dl.about__facts` holds five facts. Build and Publisher are left out when the host gave no answer.

| Fact | Content |
|---|---|
| Build (`.about__build`) | The version, the processor and the commit, "0.1.0 · x64 · 1a2b3c4d5", without the commit when the build has none. Left to right in every language and selectable, for a fault report |
| Publisher | "Signed · {publisher}", or "Not signed" when the build names no publisher ([Build inputs](../../engineering/releases/local-builds.md#build-inputs-of-the-desktop-app)) |
| "Licence" | The MIT license line, whose copyright notice never breaks across lines |
| Privacy | "Works offline. Iqleb’s own code contains no networking; the app window uses the system web view." |
| Video and audio | The copy-only sentence |

There is no fact about the installation, because the app knows no install folder.

### Open-source notices

The section has one `li lang="en"` each for:

- Inter, Readex Pro and Roboto Mono (SIL Open Font License 1.1).
- Tabler Icons (MIT License).
- The Apple Lossless Audio Codec decoder and encoder (Apache License 2.0).

Each has the copyright line from `public/licenses`. They stay in English because they are legal text. A new font, icon set or ported third-party code needs a line in `NOTICES`.

A navigation row, "Third-party notices" (`button[data-nav="notices"]`), opens the notices page.

### Third-party notices page

The page is under About, and its Back button is named "Back to About Iqleb". It asks the host for the text with the [`third_party_notices`](../../architecture/desktop-ipc/app-history-and-files.md#third_party_notices) command.

- The text is plain text in `pre.notices`, a `region` named "Third-party notices" with `tabindex="0"`, `lang="en"` and `dir="ltr"`, so the keyboard scrolls it and it reads left to right in Arabic.
- It starts at the first notice, without the file's own heading and the line that says what generated it.
- Nothing in the text is rendered as markup or as a link.
- While the answer is awaited, a `role="status"` line says "Reading the notices". If the answer does not come, a `role="alert"` line says "The third-party notices could not be read.".

## Implementation

| Part | Source |
|---|---|
| Start screen | `src/components/stage/StartScreen.tsx`, rendered by `AppShell` |
| What's New banner | `src/components/stage/WhatsNew.tsx`, rendered by `AppShell`, with styles in `src/styles/stage.css`. `src/whatsNew.ts` holds the version rule, the highlights and the version they belong to |
| End panel | `EndPanel` and `PanelPage` in `src/components/panel/`, `coverStage` in `src/coverStage.ts`, and `usePressBeside` in `src/hooks/usePressBeside.ts` for the press beside a panel |
| Settings panel | `SettingsPanel` in `src/components/settings/SettingsPanel.tsx`, with its pages and `FinderMenuRow` in the same folder |
| Convert on drop | `dropRefusal` in `src/onDrop.ts` decides |
| Keyboard page | The actions, `SYSTEM_CHORDS` and `MACOS_MENU_CHORDS` are in `src/keymap.ts` |
| Help panel | `HelpPanel` in `src/components/panel/HelpPanel.tsx`. `TARGETS` is in `src/formats.generated.ts`, and `src/components/panel/HelpPanel.test.tsx` checks the Formats rows |
| About page | `AboutPage` in `src/components/panel/AboutPage.tsx`, with the age reminder in `src/buildAge.ts` |
| Third-party notices page | `src/components/panel/NoticesPage.tsx` |
