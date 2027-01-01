# CSP, assets and test-coupled selectors

This page describes the content security policy (CSP) of the desktop app with its rules for assets, and the class names, roles and texts that tests depend on. It is part of [CSP, test-coupled selectors and guards](../csp-selectors-and-guards.md).

## 13. CSP and assets

The webview policy in `src-tauri/tauri.conf.json` is:

```text
default-src 'self'; style-src 'self'; connect-src 'self' ipc: http://ipc.localhost
```

| Allowed | Blocked |
|---|---|
| Same-origin CSS, woff2 and SVG files | `data:` URIs, including inlined assets |
| React `style={{ ... }}` props (written through the CSSOM) | `<style>` elements and CSS-in-JS that injects them |
| Inline JSX SVG (`Logo.tsx`) | Remote URLs, web fonts from a CDN |

`core-formats/tests/csp_guard.rs` fails if the `csp` key disappears or the policy is not exactly this text, for example with `'unsafe-inline'` or another `connect-src`:

```sh
cargo test -p iqleb-formats --test integration csp_guard
```

### How assets stay within the policy

- `vite.config.ts` sets `build.assetsInlineLimit: 0`, so Vite always emits fonts and icons as files instead of `data:` URIs.
- The image thumbnail arrives over IPC as PNG bytes. `ImagePreview.tsx` paints it on a `canvas` through `createImageBitmap`, so no `blob:` or `data:` URL is ever loaded and the policy needs no `img-src`.

### Styles set through the CSSOM

These values are computed at run time and written as style properties:

| Where | Properties |
|---|---|
| The progress fill (`ConvertingFace`) | `inline-size` |
| `.glow` (`StageGlow`) | `--p` |
| The plan line (`PlanLine.tsx`) | `max-inline-size`, the width of the parts that fit |
| A long outline rail | Block padding, and the block margins of its rows |
| A tooltip | `top`, `left`, and `visibility` until it is measured |
| A menu, a type menu | `top`, `left` |
| A type card | `top`, `left`, and `visibility` when it is scrolled out of view |
| The logo (`Logo.tsx`) | The gradient stop colors |
| `WindowedRows` | The heights of the spacers |
| A paper (`PagesOnPaper.tsx`) | The sizes of the paper, its margin and its picture |
| The slide map (`SlideMap.tsx`) | Its grid rows and columns, and its block padding |
| The frame | `--list-w` and `--panel-w`, the widths of the list and the panel |
| The data table | `--bar-w` and `--bar-h`, the room of its scroll bars |
| `div.stage`, or `main.app` outside a stage (`reserveDockSpace`) | `--dock-h` |

### Checks in gui-smoke

gui-smoke serves `dist/frontend/` with the real policy from `tauri.conf.json` as a `content-security-policy` header on every response and records `securitypolicyviolation` events. It runs four checks:

| Check | Passes when |
|---|---|
| FONT-1 | Every `document.fonts` face loads, and the families include Inter, Roboto Mono and Readex Pro |
| ICON-1 | Every `mask-image` URL in the loaded stylesheets (at least 8) is same-origin and returns `image/svg+xml` |
| CSP-1 | No violation was recorded on any screen |
| GUARD-1 | No screen printed a console error, threw an uncaught exception, left a rejected promise unhandled, or made a request that failed or answered 400 or more |

GUARD-1 runs last. When the script ends, also when it stops early, it prints each problem as a `PAGE` line with:

- its text and the address
- how often it came
- the first place: the check that ran before it and the seed of the screen

`pageProblem` in `scripts/e2e/checks.mjs` decides what counts as a problem, for gui-smoke and for the [real-app tests](../../engineering/real-app-tests.md#what-every-scenario-checks).

For the thumbnail, gui-smoke answers `image_thumbnail` with a PNG drawn on an `OffscreenCanvas` and checks a painted pixel.

## 14. Test-coupled selectors: do not rename

Tests read these class names, roles and DOM facts. Renaming or restructuring them breaks a test even when the UI still looks right.

In the tables, "gui-smoke" stands for `scripts/gui-smoke.mjs`, and a name such as SHELL-1, parquet-target or settings-panel is the start of a check's name there ([gui-smoke checks](guards-and-gui-smoke.md#gui-smoke-checks)).

### Text rules

- No `text-transform` anywhere.
- None of the words from [section 12](../rtl-and-i18n.md#12-rtl-and-i18n) in shell text.

### Shell, window and stored settings

| Selector or rule | Relied on by | Keep |
|---|---|---|
| `div.frame`, `header.topbar[data-region=topbar]`, `div.frame__body`, `footer.status[data-region=status]`, `main.app` | `AppShell.test.tsx`; `TopBar.test.tsx`; `WindowControls.test.tsx`; `StatusLine.test.tsx`; `src/App.test.tsx` (buttons found by name: Open files, Settings); gui-smoke SHELL-1 to SHELL-6 | `div.frame` holds the top bar, `div.frame__body` with one island, and the status line; `main.app` is `data-region="stage"` |
| What the shell leaves out on the start screen | The same tests as for `div.frame` | With the terminal closed and no message in the status line, the shell adds no combobox and none of `.primary`, `.ghost`, `.error`, `table`, `h2`, `.check`, `[role=alert]`, `[role=status]` or `[role=progressbar]` |
| The three live regions of the shell | The same tests as for `div.frame` | Each is `p[aria-live=polite]` with no role; the first carries `data-opened-file`, the last `data-drag-heading` |
| `h1.visually-hidden`, `header.topbar`, `button.topbar__logo > svg.logo`, `footer.status` | `AppShell.test.tsx` (`banner` and `contentinfo`); `TopBar.test.tsx`; gui-smoke SHELL-2 and A11Y-1 | The only `h1` is the hidden "Iqleb"; the mark in the top bar is `aria-hidden` inside its named button |
| `[data-action]`, `[data-region]`, `[data-window]`, `[data-status]`, `[data-dismissable]`, `data-tauri-drag-region`, `.frame[data-platform][data-maximized]` | `useKeymap` (clicks `[data-action]`, yields Esc to `[data-dismissable]`), `cycleRegion`, Tauri (the drag region), `frame.css` (platform and maximized), `useKeymap.test.tsx`, `regions.test.ts`, `ariaKeyshortcuts.test.tsx`, gui-smoke SHELL and KEY checks | A bound control gets both `data-action` and `aria-keyshortcuts` from `useBinding`; the window buttons are `data-window="minimize\|maximize\|restore\|close"`; the status word carries `data-status` |
| `main.app` | `src/App.test.tsx` (`.app > .error`); gui-smoke reads the stage's box and scrolls it | The class name of `main` |
| `nav.runlist`, `[data-run]`, `.runlist__day`, `.runlist__to`, `.runlist__mark` | `RunList.test.tsx`; gui-smoke RUNS checks | A `nav` named "Conversions" with `data-region="runlist"`; one `section` per day named by its `h2`; each row a `button[data-run][data-status]` with `aria-current="true"` when selected and a roving `tabindex`; `data-panel` and `data-dismissable` on the `nav` while it lies over the stage |
| `iqleb.language`, `lang` and `dir` on `<html>` | gui-smoke SET-4; `language.test.ts`; `useSettings.firstPaint.test.tsx` | The key is the remembered-language mirror read before the first render |
| `data-theme`, `iqleb.theme`, the `theme` patch key, dark `--v8-frame` | gui-smoke SET-2 and SET-3 (SET-3 expects the body background `rgb(21, 21, 21)` after a reload with a stored dark theme); `useSettings.test.tsx` | Changing the dark `--v8-frame` means updating SET-3 and `window_background_color` |

### Start screen and stage

| Selector or rule | Relied on by | Keep |
|---|---|---|
| `.start`, `.start .primary`, `[data-focus]` | gui-smoke `load()` waits for `.start`; `openFile()` clicks `.start .primary`; `usePhaseFocus` and Dismiss on the error box target `[data-focus="start"\|"file"\|"progress"\|"done"\|"reading"]`; `usePhaseFocus.test.tsx` | Open files is the one primary in `.start` and carries `data-focus="start"`; Convert and Try again carry `file`, Cancel `progress`, Show in folder `done`, the inspecting Cancel `reading` |
| `section.start`, its `h2`, `.start__icon`, `.start__formats` | `StartScreen.test.tsx`; `AppShell.test.tsx` | A `section` named by its `h2`; Open files with `data-action="open"` and `aria-keyshortcuts="Control+O"`, Open a folder with `data-action="openFolder"` and `aria-keyshortcuts="Control+Shift+O"`, Supported formats; an `aria-hidden` icon; `data-dragging` while a heading is passed |
| `.stage`, `.stage[data-drop]` | `AppShell.test.tsx`; the gui-smoke stage-states drag checks | `data-drop` only while a drop would open |
| `.light` | `AppShell.startScreen.test.tsx`; `App.start.test.tsx`; `FirstLight.test.tsx`; gui-smoke IDLE-1 to IDLE-3 (`.light`, its four layers, its computed `display` and `--light-o`) | Present whenever the start screen is shown, `aria-hidden`, with four `i` layers |
| `.glow[data-state]` | `StageGlow.test.tsx`; the gui-smoke stage-states glow checks | `aria-hidden`; `data-state` is `progress`, `done` or `stopped` |
| `h2` | `src/App.test.tsx` (`getByRole("heading", { level: 2 })` in ready and converting) | The stage header has exactly one `h2` (`.filename`) in ready and converting. The Conversions list, the outline, the end panel and the Adjust and notices popovers have an `h2` of their own. Idle's `h2` is the start-screen title. The shell uses a hidden `h1` |
| `.panel > .muted` | gui-smoke `openFile()` waits until `.start` and `.panel > .muted` are both gone | A direct `p.muted` child of `.panel` means "inspecting". The only other is the canceled `p.muted.status-line`, and it is never the only child |
| `section.panel[data-family]` | `FilePanel.test.tsx` | The attribute names the input family; no CSS reads it |
| `[data-quiet-focus]` | `usePhaseFocus.test.tsx`, `RefusalBlock.test.tsx`, `clipboard.test.ts` | Set on the focus target after a pointer-led phase change, or on Choose another file when a refusal takes focus after a pointer or with no input yet; removed on any `keydown` and on blur. `copyText` sets it only while it gives focus back |
| `.refusal`, `[data-reason]` | `RefusalBlock.test.tsx`; gui-smoke stage-cards refusal block | One `div.refusal[role=status]` under the stage header, in place of the start screen, with the reason category in `data-reason` |
| `.updatecheck__offer` | gui-smoke update-offer | The offer to ask about a newer version, in the refusal block, the error box, the failed face and the folder plan |
| `.bar__refused` | `ExcelRefusal.test.tsx` (by its role); `rules.test.ts`; gui-smoke stage-cards Excel date refusal | `div.bar__refused[role=alert]` holds the state, fact and limit of an Excel refusal |

For the whole run gui-smoke emulates `forced-colors: none` and `prefers-contrast: no-preference`, so a Windows contrast theme on the host cannot change the result.

### File header and meta line

| Selector or rule | Relied on by | Keep |
|---|---|---|
| `.meta li` | `FilePanel.test.tsx`; `stageFacts.test.ts` and `FilePanel.audioMeta.test.tsx` (the order per family); gui-smoke TBL-6, TBL-8 (`unicode-bidi: isolate`), audio-facts and the size and time check (an item "700.0 MB") | One `li` per item; its text is exactly the item, with the `·` separator only in CSS. The [expected items](#expected-meta-items) are listed below |
| `.filehead__tools`, `.filehead__more`, `.filehead__open` | `StageHeader.test.tsx`; `OpenWith.test.tsx`; `RemovedNotice` (focus after a removal); `src/App.test.tsx`; gui-smoke stage-menu | The tools row is the last child of `.filehead`; Open with comes before More; More is named "More" by `aria-label`; `.filehead button` matches Choose another file first |

#### Expected meta items

| Test | Items |
|---|---|
| `FilePanel.test.tsx` | `["CSV", "10 rows", "1 column"]` |
| `FilePanel.test.tsx` | `["PDF", "3 pages", "1 table", "2 pictures", "1 scanned page"]` |
| `FilePanel.test.tsx` | `["Markdown", "1 table"]` |
| `FilePanel.test.tsx` | `["PNG", "60 × 20 px", "Has transparency"]` |
| gui-smoke TBL-6 (`.filehead .meta li`) | "CSV\|47.1 KB\|2 columns" |
| gui-smoke audio-facts | "WAV\|30:00\|47.1 KB\|PCM 16-bit\|44.1 kHz\|Stereo" |

`FilePanel.test.tsx` also checks that the size comes after the main count or length.

### Action bar, progress and result

| Selector or rule | Relied on by | Keep |
|---|---|---|
| `button.primary` | gui-smoke `click("button.primary")` (clicks the first match) | The first primary in DOM order is the screen's main action. The notice action is `button.small`, never primary |
| `.bar`, `.bar[data-face]`, `.bar__estimate`, `.bar__failure`, `.bar__path`, `.bar__figures` | `ActionBar.test.tsx`, `cancelGuard.test.tsx`, `FilePanel.test.tsx`, `dockReserve.test.tsx`; gui-smoke waits on `.bar[data-face=converting\|done\|stopped\|failed]`, reads `.bar .bar__estimate` and `.bar__failure`, and measures `.panel > .bar` as the dock | One `div.bar[role=group]` per file stage, a direct child of the panel, with the face in `data-face` and `ref={reserveDockSpace}`; the estimate renders only when there is one; the failed face's buttons read "Try again" and "Dismiss" in that order |
| `[data-action=convert]`, `[data-action=cancel]` | `useKeymap` (the convert and cancel shortcuts) | Convert in `ReadyFace` and `PlanBar`, and Cancel in `ConvertingFace`, spread `useBinding`; gui-smoke cancels with `click("[data-action=cancel]")` |
| `.progress__track[role=progressbar]`, `.progress__fill`, `.progress__fill--indeterminate` | `FilePanel.test.tsx`, `FanoutRun.test.tsx`, `usePhaseFocus` | Named "Converting {name}"; no `aria-valuenow` when unknown; the percentage is in `p.bar__figures` |
| `.bar__proof[data-proof]`, `.bar__claim`, `.bar__checks` | `ProofRow.test.tsx`; `DoneFace.summary.test.tsx`; `rules.test.ts`; gui-smoke PROOF checks | The proof row is a `p` of `span`s; the claim is a `button` with `aria-expanded` that opens a `role=list` named "What the check covers" |
| `[data-copy]`, `[data-copied]`, `.bar__manual`, `[data-kept]`, `[data-written]` | `ProofRow.test.tsx`; `DoneFace.summary.test.tsx`; `FilePanel.readback.test.tsx`; `clipboard.test.ts`; gui-smoke PROOF checks | Copy summary keeps both labels in `span.bar__swap` and announces through `[data-copied][role=status]`; a refused clipboard adds `div.bar__manual` with a read-only `textarea` |
| `section.filestage[data-readback]`, `[data-checking]` | `FilePanel.readback.test.tsx`; `rules.test.ts`; gui-smoke PROOF checks | `[data-checking]` stands in for the preview while the result is read back |
| What a finished conversion found | `FilePanel.test.tsx` (no `.notices` or `.facts` when nothing is new); `calmBar.states.test.tsx` (the done face's `[role=note]` line and its name); gui-smoke "Done repeats the loss as one past-tense line and draws no boxes" (no `.filestage .notice`) | The done face renders `whatChanged` as one `div.nline[role=note]`, and the stage adds no boxes and no live role |
| `.fanout__row[data-status]`, `.fanout__name`, `.fanout__gap`, `.panel > .plan__table` | `FanoutRun.test.tsx`, `FanoutRun.names.test.tsx`, `App.test.tsx`; gui-smoke `clickRow()` (by row index), the finished-files checks and `FANOUT_ROW_REFLOW_SCRIPT` | One `tr` per output with its name in the row header; `data-status` is `converting`, `done`, `failed`, `cancelled` or `skipped`; only a done row has buttons, Open then Show in folder |
| `.plan__bulk[role=group]` | `BulkRow.test.tsx`; `noDeadControls.test.tsx`; `announcements.test.tsx`; gui-smoke bulk-row | The folder plan's bulk row, a `group` named "Selected files" whose controls are each a Tab stop |

### Settings of a conversion

| Selector or rule | Relied on by | Keep |
|---|---|---|
| `.filehead__inspect`, `.inspect__head [role=tab]` (ids ending `-settings`, `-changes`, `-file`), `.inspect__tools [role=radio]`, `.inspect__settings [data-setting]` | gui-smoke `openAllSettings()` opens Inspect, chooses the Settings tab and All, and the checks then reach a control through its row; the `SettingsTab.*.test.tsx` files and `src/testing/settingsTab.tsx` | The second radio of the tools row is All. A control of a setting is inside `[data-setting="<registry id>"]`, in Adjust and in Inspect alike |
| The text of a `select` option or of a row of the target list | gui-smoke `selectOption(label)` picks the first select that has an option with that text, and with none it opens the target list and picks the row (`selectOption("JPG")`); the parquet-target check looks for "Parquet" in the target list; `FilePanel.test.tsx` expects the targets `["Parquet"]` | Native selects, except the target list; option labels unique across the screen; a plan's kind selects and the target list show the same names (`formatShortName`) |
| `label.check` | gui-smoke finds the boxes "Convert every frame", "Convert every slide" and "Convert every font" by their words | A native checkbox inside its label |
| `.inspect__settings input[type=text]` (indexes 0–3), `input[type=checkbox]`, `input[type=range]` | gui-smoke `setTextOption()`, `setInput()` and the image-options checks | Native inputs; the separator, quote, escape and comment fields come first, in this order |
| `.splitplan`, `.splitplan__refusal`, `.bar[data-face="question"]` | `FilePanel.split.test.tsx`; gui-smoke rows-question | The split select with its preview on the stage, the refusal that describes that select, and the question before a table that is too long for one sheet |
| `[data-read-as-text]`, `.targetlist__button[data-quiet]` | `ExcelRefusal.test.tsx`; gui-smoke stage-cards Excel date refusal | The two actions of an Excel refusal bar |

### Errors and notices

| Selector or rule | Relied on by | Keep |
|---|---|---|
| `.error` | gui-smoke `bothGone()` stops waiting when `.error` exists; the basics Dismiss and canceled checks; `src/App.test.tsx`, `FilePanel.test.tsx` and `ErrorNotice.test.tsx` (`role="alert"`); the `.app > .error` rule | Only a blocking error has the `.error` class. With no file open it is a direct child of `main.app`; a file stage has none, its action bar says the failure. `role="alert"` is on its `.error__text` |
| `.error__actions` | `ErrorNotice.test.tsx` (Try again and Choose another file found by name, per kind) | Wraps the recovery buttons and Dismiss inside `.error`; there is one `.error` element with one `role="alert"` child |
| `.error__dismiss` | gui-smoke clicks it and expects `.error` gone and focus on `.start .primary`; `ErrorNotice.test.tsx` and `FilePanel.test.tsx` find "Dismiss" by name | A button inside `.error`, labeled "Dismiss" |
| `.status-line`, `.bar[data-face=stopped]` | gui-smoke "a cancelled conversion reads as the stopped face, not an error" (`.panel .bar[data-face=stopped]`, no `.error`, no `[role=alert]`); `ErrorNotice.test.tsx` (`role="status"`, no `.error`) | A canceled file conversion shows the stopped face; outside a file stage a cancel renders `p.muted.status-line[role=status]`, never `.error`. A past conversion that was stopped, failed or lost its result says so on the same line |
| `#notice-token`, `.bar .ntoken` | `FilePanel.test.tsx` (the dialog's titles, Convert's `aria-describedby`); `NoticeToken.test.tsx` (name, `data-tone`, `data-count`, focus return); gui-smoke notice-token (count, chip, popover edge, Escape, 560px row) | The token is a `button` inside `.bar` with `id="notice-token"` on the ready face and on a finished folder plan, `data-tone` of its first notice and `data-count` of the list; it is absent when the list is empty |
| `.npop`, `.npop__list > li` | `NoticesPopover.test.tsx` (rows, tones, Escape, Got it); gui-smoke notice-token and long-paths (`.npop__list span[dir]`, `.npop__list b`) | The popover is `div.npop[role=dialog][data-dismissable]` inside `.bar`; one `li[data-tone]` per notice, its title in `b` and its detail in `span[dir]` |
| `.npop__action` | gui-smoke clicks it and expects `inspect_file` to be re-sent with the extension's delimiter; `FilePanel.test.tsx` finds "Read it with …" by name | A `button` in the notice's row; gui-smoke clicks the first match, the separator notice's |
| `.notices`, `.notice`, `[data-tone]` | `Notices.test.tsx` (three `.notice` until Show all); `FilePanel.test.tsx` and `calmBar.states.test.tsx` (no `.notices` or `.notice` in the file stage); gui-smoke (no `.notice` beside the token, `.filestage .notice`) | One `.notice` per message with its tone in `data-tone`; `Notices` renders nothing for an empty list |
| `.notice__title` | `Notices.test.tsx` | Its `textContent` is "Warning:", a space and the title |
| `.notices__more` | `Notices.test.tsx` finds it by name | Text exactly "Show all {count}"; removed once clicked |
| `details.notice__details` | `Notices.test.tsx` (closed, summary text "Details", `li[dir=auto]`) | A native `details`, closed by default |
| `.facts` | gui-smoke reader-note (`.data .facts` text); `FilePanel.test.tsx` and `Notices.test.tsx` (`.facts li[dir=auto]`) | A `ul` of `li[dir=auto]`, not rendered when empty; for a table it is inside `.data`, after the caption |

### Data table

| Selector or rule | Relied on by | Keep |
|---|---|---|
| `.data`, `.document-preview`, `.image-preview` | gui-smoke "stage-states the action bar spans the stage under the image preview at 1280 px"; gui-smoke TBL-2 to TBL-5 and TBL-8 (`.data tbody tr`, `.data thead th`, `.data td[data-type=integer]`, `.data .data__row`) | Direct children of `.panel`; the table stays a real `table` with `thead` and `tbody` |
| `.data__scroll` (`role="region"`) | `DataPreview.test.tsx` finds the region by its name "Data preview" and checks `tabindex="0"` and its rows | The only region in the table, focusable, named by `previewLabel` |
| Caption and empty-cell text | `DataPreview.test.tsx` (`previewFirstRows`, `previewAllRows`, "This file has 4 columns and no rows.", "empty text"); gui-smoke waits for "First 10 rows" and "كل الصفوف" | The caption wording and the visually hidden "empty text" |
| Column header text | `DataPreview.test.tsx` (`columnheader` text "Row", then `.data__col` text "id, Whole number"); gui-smoke TBL-3 ("id, Whole number\|city, Text") | A `.data__col` button's `textContent` is exactly the name, ", " and the type name, then ", can’t be written to Excel" on a refused column; the gutter header's is "Row" |
| `.data__col` | `DataPreview.test.tsx` (roving `tabIndex`, arrow keys, Home, End, right to left); gui-smoke TBL-7 | One per column, inside its `th`; the active one has `tabindex="0"`, the others `-1`; `keydown` is handled on the header `tr` |
| `.data__row` | gui-smoke TBL-2 (`.data tbody tr:last-child th` reads "10") and TBL-8 (its computed `inset-inline-start`); `DataPreview.test.tsx` (`rowheader` "10") | The first cell of every row; a body row's is a `th` holding the 1-based number |
| `.data__name`, `.data__value` | gui-smoke TBL-8 (their position inside an Arabic cell); `DataPreview.test.tsx` (`dir="auto"` on `.data__value`) | Both carry `dir="auto"`; values are `inline-block` |
| `.data__null` | `DataPreview.test.tsx`; `DataPreview.card.test.tsx`; gui-smoke TBL-4 (text "nullnull value", no border, the mono face) | The visible "null" followed by the visually hidden "null value", in `--type-mono` with no border |
| `.data__value[tabindex]` and `td .tooltip-anchor` | `DataPreview.accessibility.test.tsx` (cell value in the tooltip on focus, roving arrows, full column name in the header card); `ViewBar.differences.test.tsx` (a cut difference) | Truncated values are focusable with a tooltip; a truncated column name is spelled out in its type card |
| `[data-type]`, `[data-false]` | `DataPreview.test.tsx` (`data-type="integer"` on a `td`, `data-false` on a `false` boolean); gui-smoke TBL-3 and TBL-5; the alignment, mono and false-boolean rules in `preview.css` | `data-type` holds the raw column type (`integer`, `string`), not its label |
| `.icon--<type>` in each `th[data-type]` | `DataPreview.test.tsx` (`.icon--integer` with `aria-hidden="true"`, `.icon--text`); gui-smoke TBL-3 maps `string` to `text` and every other type to its own name | Icon class names from `TYPE_ICONS` |
| `.data__flag` | gui-smoke "a column read as text is marked in its header" (exactly one `.data thead .data__flag`); `FilePanel.test.tsx` (`.data thead .data__flag`) | One per flagged column, inside its `th`; none on other columns |
| `.typecard`, `[data-open]` | `DataPreview.card.test.tsx`; `TableCaption.test.tsx`; gui-smoke stage-cards type card and caption card | One `span.typecard[role=tooltip]` per column header and one in the caption, each the `aria-describedby` target of its trigger; `data-open` on the one shown |
| `[data-mark]`, `td[data-bad]`, `[data-line]` | `DataPreview.marks.test.tsx`; `ExcelRefusal.test.tsx`; gui-smoke stage-cards Excel date refusal | `data-mark="changed"` or `"refused"` on the header mark, `data-bad` on a refused cell, `data-line` on the card line that gives the reason |
| `.data__check`, `.data__alltext`, `[data-target-line]`, `[data-source]`, `[data-changed]`, `[data-origin]`, `[data-target]` | `TableCaption.test.tsx`; `DataPreview.card.test.tsx`; gui-smoke stage-cards caption | The checkbox wrapper and label, the target sentence (`role=button` with `aria-expanded`), the card's source line and the count of changed columns, all inside `p.data__caption`; `data-origin` and `data-target` are the source and target lines of a column card |
| No `.badge` on the table screen | gui-smoke TBL-1; `DataPreview.test.tsx` | `.badge` is only the beta badge (`BetaBadge`). No text on the table screen shows "distinct" |

### Document, image and other previews

| Selector or rule | Relied on by | Keep |
|---|---|---|
| No `dl`, `dt` or `dd` in `.document-preview`; its "Text preview" name | `DocumentPreview.test.tsx` (`region` "Text preview" with `tabindex="0"`); `FilePanel.test.tsx` (`region` "Text preview"); gui-smoke "a Word document reads as headings…" (`.document-preview[aria-label="Text preview"]`) | No summary figures in the reading view; the section keeps its `aria-label` |
| `.reading__h--1`, `li[data-level]`, `.reading__page`, `.reading__scanned` | `DocumentPreview.test.tsx`; gui-smoke "a Word document reads as headings…" (`h3.reading__h--1`, the `li` levels "1,2", two cells per `tr`) and "the PDF reading view labels its pages" ("Page 1\|Page 2 is a scanned image") | Headings start at `h3`; a page label and a scanned-page line are each one `p` |
| `.image-preview canvas` | `ImagePreview.test.tsx` (`hidden` until painted, `img` "Preview of sunset.png", the bitmap's size); gui-smoke "an image shows the host's thumbnail" (480×320, a green pixel, `role` and `aria-label`) | One `canvas` with `role="img"`; the failure line is a `p.muted` beside it |
| `table` | gui-smoke "image-without-table an image shows no row statistics or schema table" and "stage-previews a deck opens on a slide map" | No `<table>` on image or deck screens |
| `.factlist`, `.factlist .data__scroll`, `table.grid tbody td`, `.factlist__text`, `tfoot` | `StagePreview.*.test.tsx`; `FilePanel.stagePreviews.test.tsx`; `FilePanel.readback.test.tsx`; `rules.test.ts`; gui-smoke stage-previews audio and font checks | The first cell of each row is the row-number `th`; untrusted text is `.factlist__text[dir=auto]`; the scroll region is named "Preview of {name}" |
| `.factlist [data-number]`, `.factlist__stream > .icon` | `FactList.numbers.test.tsx`; `StagePreview.streams.test.tsx`; gui-smoke layout-details list checks | `data-number` is on the heading and every cell of a number column; the icon of a stream stands right before the `bdi` with its name and is `aria-hidden` |
| `.kvfacts`, `dl.kv > div`, `[data-left-out]`, `.kv__mark` | `StagePreview.fonts.test.tsx`, `StagePreview.model.test.tsx`, `StagePreview.tags.test.tsx` | One `div` per fact with a `dt` and a `dd` whose first node is the value; `[data-left-out]` rows carry `.kv__mark` with the icon and "Left out" |
| `.slidemap`, `.slidemap__grid > li`, `li[data-mark]`, `li small` | `SlideMap.test.tsx`; `SlideMap.kinds.test.tsx`; `FilePanel.stagePreviews.test.tsx`; gui-smoke "stage-previews a deck opens on a slide map" and the slide-marks checks | One `li` per slide with the number in `bdi`, right after the `.icon--warning` of a slide that warns; `data-mark` is `unsupported` or `hidden`; the words are in `small`, one `span` each |
| `.stagecap > span` | `StageCaption.test.tsx` and the stage preview tests; gui-smoke stage-previews checks | One `span` per caption item |

### End panel and search

| Selector or rule | Relied on by | Keep |
|---|---|---|
| `.topbar [data-action=settings]` | gui-smoke `chooseFromSettings()` and the settings-panel checks; the language-and-direction check reads the gear's `aria-label`; `SettingsPanel.test.tsx`; `App.test.tsx`; `AppShell.test.tsx` | The gear carries `data-action="settings"`, `aria-pressed` and `aria-keyshortcuts="Control+,"` |
| `aside.endpanel`, `[data-nav]`, `.endpanel__back`, `.endpanel select` | The same tests as for the gear | The panel is a `complementary` landmark with `data-region="panel"`, `data-dismissable` and `data-panel`; a nav row is `button[data-nav="appearance\|presets\|keyboard\|about\|notices"]`, Back is `[data-nav="back"]`, and the chosen Help tab is `[data-nav="tab"]`; an option's text is exactly its label |
| Focus of the end panel | The same tests as for the gear | Focus is inside the panel after it opens; Esc closes it and refocuses the gear |
| `[data-route]`, `[role=switch]`, `[data-preset]`, `[data-do]`, `[data-key]`, `[data-capture]`, `.keycap`, `.keyedit [role=status]`, `.start__ondrop`, `[data-source-where]` | `RoutesTable.test.tsx`; `PresetsPage.test.tsx`; `KeyboardPage.test.tsx`; `TableCaption.test.tsx`; gui-smoke settings-panel checks | A route row is `tr[data-route="<format>"]` with one switch, except the row of `fwf`, which has none; a preset row is `li[data-preset="<id>"]` with `data-do="apply\|rename\|delete"` buttons; a shortcut row is `[data-key="<action>"]` whose caps are `.keycap` in order; the editor has `data-do="off\|reset\|take"` and Reset all is `data-do="reset-all"` |
| `[role=tab]`, `[role=tabpanel][data-help]` (`.help`), `.help__row`, `tr[data-format]`, `.help__command`, `.about__build`, `[data-about="update"]`, `.about__notices li`, `pre.notices` | `HelpPanel.test.tsx`; `AboutPage.test.tsx`; `NoticesPage.test.tsx`; `AppShell.test.tsx`; `AppShell.helpRows.test.tsx`; `noDeadControls.test.tsx`; gui-smoke help-rows checks | `data-help` is `start\|cli\|formats`; a row of the Start tab is a `button.help__row` that begins with its icon; a format row's `data-format` is the format's id in `TARGETS`; the How to update note is the first `p` of its section, and the Check for updates button follows it when there is an `updatePageUrl`; the notices are one `pre` and never markup |
| `dialog[open]`, `dialog.palette`, `dialog.palette input`, `.palette__option[data-item]`, `.topbar__search`, `.topbar__search-icon` | gui-smoke search-dialog checks (`focusControl()`, `dialogState()`); `Palette.test.tsx`; `AppShell.palette.test.tsx`; `TopBar.test.tsx`; `useKeymap.test.tsx` | The search and the update-page question (`dialog.updatecheck`) are the only `dialog`s; the search's field is the only `input` in it; a row's `data-item` is `file-<id>`, `format-<target>`, `command-<name>` or `option-<name>`, or a value while an option's values are listed; nothing in it is a `kbd` |

### Menus, tooltips and terminal

| Selector or rule | Relied on by | Keep |
|---|---|---|
| `span.menu`, `.menu__pop > [role=menu]`, `.menu__item[role=menuitem]`, `.menu__sep`, `.menu__foot` | `terminal.css` (an open `.menu__pop` lifts the stage over the terminal); `Menu.test.tsx`; `StageHeader.test.tsx`; `OpenWith.test.tsx`; `rules.test.ts`; gui-smoke stage-menu and narrow-windows | The trigger is a `button` with `aria-haspopup="menu"` and `aria-expanded`; items are `button`s with `tabindex="-1"`; `[role=menu]` holds the items and separators, and the footer `p` follows it; `[data-wide]` on the 260px popup |
| `.tooltip` in `document.body` | `Tooltip.test.tsx`; gui-smoke pointer-and-tooltips | `aria-hidden`, no `data-dismissable`, text is the label alone, parent is `body`, a press goes through it |
| `.tooltip-anchor` with a Tab stop inside: `.bar__path`, `.plan__saved`, `.adjust__path`, `.status__item[data-status]`, `.outline__row` | `cutText.test.tsx`; `OutlineRail.test.tsx`; gui-smoke cut-text | A text the window cuts is inside a `Tooltip` anchor, has `tabindex="0"` only while it is cut, and has no `title` ([Cut text](../components-dialogs-and-menus/inspect-search-and-menus.md#cut-text)) |
| `section.term .ln`, `.ln[data-cut]`, `.ln__text`, `.term .o`, `.term__body[role=log]`, `.term__head [role=status]` | `Terminal.test.tsx` and its sibling tests; `App.terminalRetry.test.tsx`; `rules.test.ts`; gui-smoke terminal, terminal-long-lines, terminal-fixes, cut-text, terminal-fact-order, terminal-links and terminal-copy | One `p.ln` per log entry inside its own `span.tooltip-anchor`, in the order of the log. The last child of a line is the part that gives way first. The output link is the only `.o` of a result line, and "Copy" the only one of a command line |
