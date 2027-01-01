# Controls, fields, and notices

This page describes the buttons, segmented controls, tabs, fields and notices of the desktop app, the notice token on the action bar, and what gives way in the bar when the window is narrow. It is part of [Components: controls, notices, progress and meta](../components-controls-and-feedback.md).

## Buttons

| Variant | Look | Tokens and use |
|---|---|---|
| Base `button` | 4px corners (`--radius-control`), 36px min height, 1px outline, no fill, `--type-body` weight 500 | `--border-control`, `--text`; hover `--fill-hover`; pressed `--fill-selected` |
| `button.primary` | Filled monochrome (dark on light, light on dark), weight 600 | `--action-bg` fill and edge, `--action-text`; hover `--action-bg-hover`; pressed `--action-bg-pressed` |
| `button.ghost` | Transparent edge | `--text-secondary`; hover `--fill-hover` and `--text` |
| `button.small` | 32px min height, `--type-meta` weight 500 | The notice action; with `.ghost`, Show all and the buttons of the error box |
| `.iconbtn` | 32px square button with 4px corners, transparent edge, 18px icon | `--text-secondary`; hover `--text`; with `aria-expanded="true"` `--fill-selected` and `--text` |
| `:disabled`, `[aria-disabled="true"]` | Opacity 0.5, `not-allowed` cursor, no hover or pressed fill | `aria-disabled` is for a button that holds keyboard focus when it goes inert ([Focus](../motion-and-accessibility/motion-contrast-and-focus.md#focus)) |

Color changes transition over `--dur-1`.

The focus ring comes from `base.css`: a 2px `--focus-ring` outline with a 2px offset on `:focus-visible`. Programmatic focus targets (`tabindex="-1"`) get `--radius-control` corners on the ring, and no outline when the browser decides the focus is not `:focus-visible`, for example after a mouse click.

## Segmented control and tab list

| Control | Group | Item | State |
|---|---|---|---|
| `Segmented` | `div.seg[role=radiogroup]` | `button.seg__item[role=radio]` | `aria-checked` |
| `TabList` | `div.tabs[role=tablist]` | `button.tabs__tab[role=tab]`, named `{id}-{value}` and controlling `{id}-panel` | `aria-selected` |

Both take a label, the items, the chosen value and `onChange`. The Help panel and the [Inspect panel](../components-dialogs-and-menus/inspect-search-and-menus.md#inspect-panel) use the tab list.

### Keyboard

Both controls use one keyboard rule, the hook `useRovingArrows`:

- The chosen item is the only tab stop (`tabindex="0"`, the others `-1`), so Tab leaves the group in one press.
- ArrowRight chooses the next item and ArrowLeft the previous one, the other way round where the group's computed `direction` is `rtl`. Both wrap. Home and End choose the first and the last. Focus moves with the choice.
- A key held with Control, Alt, Shift or Meta is left alone, and so is every other key. Menus keep their own rule, ArrowUp and ArrowDown.
- A segmented item may carry `unavailable`, a sentence that says why it cannot be chosen yet. It is then `aria-disabled` with that sentence as its `aria-description` and tooltip, and a click or a key that lands on it chooses nothing, though the key moves focus to it. The [view bar](../components-data-and-previews/data-table-and-outline.md#table-views) uses it for As written while the file is being read a second time.

The `tabpanel` of Inspect has `tabindex="0"` only when it holds no focusable control, so Tab reaches it after the tabs and the arrow keys, Page Down and End scroll it. The `tabpanel` of Help is always a tab stop, because its Start tab begins with text.

### Look

| State | Segmented item | Tab |
|---|---|---|
| Base | 28px tall, 4px radius, `--v8-mut` text | 30px tall, 40px in the head of Inspect, `--v8-mut` text |
| Under the pointer | `--v8-hover` fill, `--v8-tx` text | No fill, `--v8-tx` text |
| Chosen | 1px inset `--v8-ctl` ring, `--v8-tx` text | `--v8-tx` text, 2px inset `--v8-tx` line on its bottom edge |
| Forced colors | 1px `ButtonBorder` border; chosen, a 2px `Highlight` border | Chosen, a 2px `Highlight` bottom border |

Items and tabs wrap when a line is too short for them, so each can be pressed.

## Fields and native controls

- `.field` is a label wrapping a `span` (`--type-meta`, weight 500, `--text-secondary`) and a control.
- `select`, `input[type=text]` and `input[type=number]` have a 36px min height, a 140px min width, `--radius-control` corners and a 1px `--border-control` edge on `--canvas`, with a `--text-secondary` border on hover. Placeholders are `--text-tertiary`.
- Checkboxes and ranges use `accent-color: var(--action-bg)`.
- `.check` is a label with a 16px checkbox and its text. The whole label is the click target.

### Select arrow

Selects keep the native arrow, which follows `color-scheme` and direction, except on Linux.

On Linux (`.frame[data-platform="linux"]`) the page draws the field and an 8px chevron at its inline end, so it looks as on Windows. GTK draws a gray button with 5px of its own on every side, which cuts the last letter of "Depends on the target" and moves the word of a 22px select down. A value that is still too long ends in "…"; the web view of Linux needs `overflow: hidden` for it.

The list that opens is the system's on Linux too.

### Help lines

A field with a help line holds it in the same label, as a `small.muted` across the whole row, 4px below the field. The text settings and Picture size use one.

- The label's first `span` alone names the control (`aria-labelledby`), so ", set by you" joins the name and the help line does not.
- The help line is the description of the control (`aria-describedby`) and stays visible after typing.
- The slider for the quality of a picture is also named by its first `span` alone, because its label also holds its value.

### Fixed-width layout

The "Fixed-width layout" field is a text field with a help line in Text options. It is shown for `.txt`, where it is optional, and for `.fwf` and `.dat`, where it is needed.

- It takes widths (`10,5,8`) or 1-based inclusive start-end pairs (`1-10,11-15`), and applies on blur or Enter like the marker fields.
- While it holds a layout, the separator, quote, escape and comment fields are disabled, because the engine refuses the combination.
- For `.fwf` and `.dat` the marker fields are not shown, and the help line does not offer an empty field.
- A `.fwf` or `.dat` file opened without a layout is not read. It opens the [stage of an unread file](../layout-and-screens/workspace-stage-and-screens.md#file-stage) with this field in Inspect.

### Reflow

- The head of a file, `.filehead`, wraps all its buttons under the name column (`flex: 1 1 16rem`), so nothing leaves a 320px viewport.
- Text that can hold a long unbroken path or name (`.error__text p`, `.notice__title`, `.notice__body`, `.facts li`, `.fanout__name`, `.fanout__result .plan__why`) sets `overflow-wrap: anywhere`, as `.filename` does.

## Notices and messages

A message is `{ id, title, body?, details?, detailsAreNames?, action?, choices?, tone?, once?, place? }`:

- `tone` is `loss` or `note`.
- `choices` are several buttons, each with one line of the file.
- `once` marks a note that leaves for good when the user answers it.
- `place` names the page, slide, cue or column a notice is about.

Everything known before a conversion goes into the [notice token](#notice-token-and-before-you-convert) on the action bar. The stage draws no notice boxes above the bar, except for a file that has no target. The full list of notices is in [Desktop notices](../../reference/notices.md).

### Where a message goes

A message sits next to the thing it is about:

| Kind | About | Where |
|---|---|---|
| Target consequences | What this conversion, to this target, will change | The notice token on the action bar; Convert gets `aria-describedby="notice-token"` |
| Data issues | The file itself: not a table, a different separator, columns read as text, empty objects | The notice token, as notes, and a flag on each affected column header. A file with no target has no bar, so its data notices stay as boxes in the stage |
| Background facts | How the file was read, for example the JSON list used as rows | `ul.facts` under the table caption; for a document or an image, a panel child where the preview ends. No icon |
| New findings | What only the conversion found | The "What changed" line on the done face, after the losses said before converting; facts stay in the stage above the bar |
| Folder run findings | What each file of a folder run lost, or how it was read | The "What changed" line under the file's [result](../components-data-and-previews/pdf-options-and-batches.md#folder-plan), and the notice token of the finished [bar](action-bar-and-progress.md#folder-plan-bar), each change once with its files |
| Fan-out findings | One sheet, frame, slide or font of a run | A quiet list, losses first, and facts inside its [row](../components-data-and-previews/pdf-options-and-batches.md#fan-out-runs) |
| Beta route | The chosen route is still maturing (see [Beta routes](../../reference/beta-routes.md)) | A `once` note at the end of the notice token's list, with the action "Got it"; shown once per route. The entry reads `<name> (beta)` in the picker, and the done face of the action bar carries `span.badge[data-tone=beta]` with a visually hidden sentence |
| Blocking error | The action failed | `.error`: at the top of `main.app` with no file open, and above the open file for another file that did not open. A failure of the open file is the [failed face](action-bar-and-progress.md#action-bar) of the bar |

### Target consequences

The consequences of a target are found in this order:

1. PDF to Word reflow.
2. Scanned pages. Word and PowerPoint keep them as pictures, and every other target leaves them out. One page is named in the title. When several are kept as pictures, they are listed.
3. A plain-text target.
4. The inspection's document or PDF diagnostics, minus the actions that a notice above already explains: `rasterized` for a PDF with scanned pages, `flattened` for PDF to Word and for a plain-text target.
5. Transparency, for a JPG target. It is a loss when the inspection found a transparent pixel, and nothing when every pixel is opaque. It is a note when that is not known and the color type has alpha. The done face lists it as a loss when the outcome of a JPG or a GIF holds `transparencyFlattened`.
6. Frames, when the image has more than one and the option for every frame is off. A TIFF converted to PDF has no such option and no such notice.
7. Excel rows, when the target is XLSX and the known row count is above 1,048,575. The notice is not shown when "Split into sheets" is set to anything but "One sheet".
8. What the target leaves out of the file, each as a loss that the done face does not repeat: the slides of a deck that get a gray box in a picture or a PDF, the tags of a sound file, and the parts of a 3D model.

The token shows them only in ready, and only when the file has targets. While a file converts, Inspect lists the consequences and the data notices without their buttons.

### Data notices

The data notices come from reading the file, in this order:

1. Not a table. This also opens Inspect on Settings. It points at Inspect, or, in a row of a run, at "Settings for this folder" or "Settings for these files".
2. An empty first sheet that was skipped.
3. A detected code page: "Read as {name}", pointing at the same place. When two readings fit, the notice is "{name} or {other}?" with one line of the file and a "Read as {name}" button for each, which reads the file again. The done face repeats "Read as {name}", and a fan-out row shows it too.
4. A separator that is not the usual one of the file's extension. It is named as tabs, semicolons, pipes or commas, and any other character in quotes. The title names the separator in use, and a "Read it with {name}" button reads the file again with the extension's own separator.
5. A table that reads as one column.
6. The found messages, from the inspection's notes.

They show only in ready, and in Inspect while the file converts.

For a table, the found messages include these:

| Note kind | Finding | The title counts |
|---|---|---|
| `typeRecovery` | Columns read as text | Columns |
| `emptyObjects` | Columns with empty objects | Columns |
| `typeNormalized` | Changed column types | Columns |
| `valueDetailLost` | Lost column detail | Columns |
| `uncalculatedFormulas` | Formulas never calculated | The count that the note carries |
| `numbersAsText` | Long numbers stored as text | The count that the note carries |
| `integerPrecision`, `decimalPrecision`, `timestampPrecision` | Rounded integers, decimals and timestamps | The count that the note carries |
| `timestampZoneDropped` | Timestamps whose UTC marker was dropped | The count that the note carries |
| `emptyStringsAsNull` | Empty strings written as null | The count that the note carries |
| `blankHeaderRenamed` | Unnamed columns renamed to keep the file readable | The count that the note carries |

Each of them has the columns in Details. The counts are isolated in Arabic.

Column flags are described in [Data table](../components-data-and-previews/data-table-and-outline.md#data-table). A column with both empty objects and the read-as-text finding gets the read-as-text flag. In done the flags come from the outcome.

### Facts

Facts are the inspection notes that have no notice. They show in ready and converting, not in done.

- A note whose kind already has a notice is dropped. So are `multiFrame`, `frameChosen`, `transparencyFlattened`, `nonTabular`, `suggestedDelimiter` and `detectedEncoding`.
- `documentScope` is never shown. It is the engine's statement that a DOCX, PDF, Markdown or HTML inspection is bounded, which the command line prints and the reflow notice and the diagnostics already cover. `missingMarkersAsText`, `statisticalFileReport`, `geodataReport` and `sparseColumns` are not shown either.
- A `jsonWrapper` note becomes "Rows come from the “{key}” list, the largest in the file."
- A `deletedRecordsSkipped` note becomes "Skipped {count} records flagged as deleted".
- A note without structured detail is shown as the engine wrote it.

### What the conversion found

After the losses said before converting, the done face adds the diagnostics that the inspection did not report and whose action no notice before converting predicted, then the found messages from the outcome's details. Losses come before notes. Its facts are the outcome notes without structured detail.

- A column that the preview already flagged for the same finding is left out, so the line names only columns that the full conversion found. A loss is always said again, and so is a column that could not keep its declared type.
- Labels that the target cannot hold (`labelsLeftOut`) are known only here. The title counts the columns, and Parquet and Arrow output has no such notice.
- The objects and effects of a slide that Iqleb does not write are a gray box in a picture or PDF. For a PPTX, which has no boxes, they are said to be left out.

A fan-out row shows these messages:

1. At most one code page message, at most one separator message (no button), and not a table.
2. The frames left out and transparency made white, in the past tense as on a finished file.
3. The found messages.
4. Every diagnostic, as a note.

Losses are then moved first. The facts of a row keep the notes that have no other place, and rewrite the JSON list note and the deleted records note as above.

### Loss or note

Before a conversion, the tone depends on the notice:

| Notice | Tone |
|---|---|
| Target consequence other than a diagnostic | Loss, except PDF to Word reflow and transparency that is not known, which are notes |
| Diagnostic | Loss when its fidelity impact is more than minor, except for three Markdown reasons (front matter that is left out, table alignment, a code block that becomes one paragraph). A diagnostic whose reason has no title is also a loss when its action is refused, omitted or rasterized |
| Video plan | Loss when the plan is refused. Otherwise its first message is a note and the others are losses |
| Data notice | Always a note, even when the finished file reports the same finding as a loss |

After a conversion, a found message is a loss when its kind is in `LOSS_NOTE_KINDS`, the engine's own rule behind `--fail-on-loss`. The finished file, a file of a folder run and a fan-out row share this rule.

A document diagnostic of a finished file or of a file in a folder run is judged by its fidelity impact. In a fan-out row it is a note.

Every engine note kind needs a place: a found message, a predicted or batch-only notice, one of the two facts that the app words itself, or the list of hidden kinds. An English engine sentence with a note kind is never shown in another language.

### Diagnostics

Diagnostics grouped by action give one notice per action, most serious first: refused, omitted, rasterized, flattened, substituted, normalized. Fan-out rows use this grouping, and so does a diagnostic whose reason has no title.

- The title counts the items ("2 items lose their formatting").
- Each diagnostic is one Details line, "Page N · sentence", without the page part when there is none.
- The sentence is the translated `reason<PascalCaseId>` string for the diagnostic's `reason` id with its parameters. Numbers use the locale's formatting, and Arabic wraps Latin code points in direction isolates.
- A missing, unknown or incomplete reason shows the English "construct: message" text instead.

### Order before you convert

Losses come first, then notes, and last the beta note. Within losses and within notes the order is:

1. A sound file converted to its own format with no option changed, and the notices of a preset, as losses. For such a sound file Convert waits until an option is changed or another target is chosen. CAF output and a file with the AIFC extension are exempt.
2. The file that Replace would replace. It is the first note, because a narrow bar shows only the first notice.
3. The target consequences, without their diagnostics, then what the target leaves out.
4. One notice per diagnostic reason.
5. The video plan.
6. The Excel row limit, as a note, when the target is CSV, CSV is not the remembered target and the rows do not fit on an Excel sheet.
7. The data notices.

A reason notice takes its title from `reasonTitle<PascalCaseId>`, and reasons with the same title share one notice. It counts its diagnostics (a `count` parameter adds up) and shows each distinct sentence once: the first as the detail, the rest as a list. A diagnostic whose reason has no title falls back to its action group.

### Copy budget

- A title is at most 45 characters.
- A body is one short sentence where possible and at most 90 characters.
- The action label "Read it with {name}" and "Show all" are at most 45 characters, and the column flags at most 90.
- Anything longer (column lists, page lists, diagnostic lines) goes in Details, which shows at most 12 lines and then "and N more" ([Right-to-left layout and i18n](../rtl-and-i18n.md#notices)).

These limits hold in every locale and every plural form, for the strings listed in `NOTICE_TITLE_KEYS` and `NOTICE_BODY_KEYS`, counted in code points with long sample values filled in. A reason title has its own limit of 64 characters, and the sentence of a beta note may be longer than 90.

### Boxed notice

Only a file with no target uses a box. The notices about settings that were kept aside or could not be saved are rows of the [status line](../layout-and-screens/shell-and-frame.md#shell-anatomy).

```text
div.notices                            grid, --s-xs gap
├─ div.notice[data-tone=warning]       ::before is the icon
│  ├─ p.notice__title                  visually hidden "Warning: ", then the title
│  ├─ p.notice__body                   optional
│  ├─ button.small.notice__action      optional
│  └─ details.notice__details          optional, closed
│     ├─ summary                       "Details", chevron at the inline start
│     └─ ul > li > bdi                 dir=auto, or rtl for an Arabic sentence that starts with an isolate
└─ button.ghost.small.notices__more    "Show all {count}", only when more than three
```

- A notice is a grid of a 16px icon column (one line tall) and the text, in `--type-meta` and `--text-secondary`, with no fill or border. The title is weight 500 in `--text`.
- Its icon is alert-triangle in `--warning-text`, and a visually hidden "Warning:" stands before the title.
- At most three notices show. Show all reveals the rest and goes away.
- The Details summary is `--text-tertiary` (`--text` on hover), with a 1em chevron that turns 90deg when open. The list has 18px start padding and breaks long words.
- Facts are `ul.facts`: no bullets, no icon, `--type-caption` in `--text-tertiary`.

### Error box

The box is for errors with no file stage to carry them:

| Box | When | Buttons |
|---|---|---|
| No file open | The action failed and no file is open | Choose another file, Dismiss |
| Above the open file | Another file did not open while one is open | Try again, which opens that file; Choose another file; Dismiss |

The title of the second box starts with the name of the file that did not open. Its reason for a format that Iqleb knows and does not convert is the one of the [refusal block](action-bar-and-progress.md#refusal-block). The open file keeps its own bar, so Convert still means the file on screen. When Inspect, a panel or the Conversions list lies over the stage, it closes as the box appears, so the message can be read and its buttons reached.

A conversion of an open file that fails is said by the [action bar](action-bar-and-progress.md#action-bar), which is not tinted.

#### Layout of the error box

The error box is the only tinted notice: `--danger-surface`, a 1px `--danger-border`, `--radius-control` and `--s-xs` / `--s-sm` padding. Its grid holds, in order:

1. A 16px alert-circle in `--danger-text`.
2. `div.error__text[role=alert]`: a `strong` title, weight 600, and a `p` body, in `--text`.
3. `div.error__actions` at the inline end: ghost small recovery buttons, then, for a missing capability, the offer to [ask about a newer version](action-bar-and-progress.md#asking-about-a-newer-version), then Dismiss (`.error__dismiss`).

The box is the `error` inline-size container. When its content box is narrower than 30rem (a narrow or zoomed window), `div.error__actions` drops to a second row under the text, its first word under the first word of the text. The text then spans the full width beside the icon, so the message never shrinks to a sliver or runs under the buttons.

#### Buttons and focus of the error box

- A recovery button shows only when the box offers it and the error kind allows it.
- Try again is for transient kinds (`io`, `write-failed`, `needs-memory`, `verify-mismatch` and similar). On a file stage the failed face of the action bar offers it, and there it runs the conversion again.
- Choose another file opens the picker again and is for input-bound kinds (`unsupported-input`, `empty-input`, `invalid-data` and similar), on both boxes.
- Dismiss moves focus to the first selector that matches, in order: `[data-focus="start"]`, `[data-focus="file"]`, `[data-focus="done"]`, an enabled `.panel .primary`, an enabled `.panel button`. Then it clears the error.
- When the box appears it is scrolled into view. If that leaves the focused control of `.app` fully outside the visible area, focus moves to the first button of the box.

#### What the error box says

- Tauri refuses argument, unknown-command and plugin failures with a plain string, and a web view can fail with an `Error` or nothing at all. A string or an `Error` becomes an `internal` error carrying its text, and anything else without an error kind becomes an `internal` error with an empty message.
- For an `internal` error with an empty message the box shows the localized "Something went wrong" title and the localized "No details were provided." body instead of an empty paragraph.
- A failed file dialog or event registration is reported the same way, as an error in this box.
- On macOS an output that can't be reserved or written with "Operation not permitted" (`os error 1`) says that macOS did not let Iqleb write it. It also says where to allow the folder, under Privacy & Security in System Settings, or to choose another folder under Save to. A refused replace of an existing file keeps its own advice.

A canceled conversion is not an error. On a file stage the action bar shows its stopped face. Elsewhere the page shows `p.muted.status-line[role=status]` ("Conversion cancelled") in `--type-meta`, with no icon, box or Dismiss.

### Announcing notices

Notices have no live role. The titles of the notices in the token, joined with ". ", go to the shell's visually hidden polite live region for runs, actions and notices ([Semantics and live regions](../motion-and-accessibility/semantics-and-keyboard.md#semantics-and-live-regions)). The region empties when there are no notices or the panel closes.

## Notice token and Before you convert

The notice token holds every notice that the ready face has. It sits between the estimate and Convert, and renders nothing when the list is empty. The failed face keeps the same token before Try again, so a second run never starts with its notices out of sight.

```text
span.ntoken-anchor
├─ button.ntoken#notice-token[data-tone=loss|note][data-count]   aria-haspopup="dialog", aria-expanded
│  ├─ span.icon                 alert-triangle in --v8-warn-mark for a loss, info-circle in --v8-mut for a note
│  ├─ span.ntoken__title        the first notice's title at regular weight, one line, ellipsis
│  └─ span.ntoken__more         "+N" for the others, aria-hidden, 5px inline padding
└─ div.npop[role=dialog][data-dismissable]
   ├─ div.npop__head            h2 "Before you convert" and the count ("3 notices")
   └─ ul.npop__list > li[data-tone][data-once]
      ├─ span.icon
      ├─ div                    b (title, visually hidden "Warning: " for a loss), span (detail), ul (further lines)
      └─ button.npop__action    optional: "Got it", "Read it with commas"
```

### Names

- With one notice the token is named "Before you convert: {title}". With several it is "Before you convert: {title}, 2 more", the words the token shows in their order.
- The token's name carries no "Warning: ". The hidden word is on each loss row of the popover, and the token shows a loss by its icon.
- The first notice's detail is the token's tooltip. While the title is cut, the whole title stands before it.
- The dialog is named "Before you convert: 3 notices".
- On a finished folder plan the token holds what changed. The names and the heading start with "What changed" (`done`), and `title` puts the count of files that lost something in place of the first notice, without a "+N".

### Size of the token

- The token is 32px high with no border, `--v8-hover` on hover and `--v8-sel` while open.
- Beside Convert it is as wide as its title while the row has room. A title of the app's own words, 45 characters at most, is whole then. One that holds a user's text ends at 400px.
- The token is never drawn under 72px wide, and its "+N" count is never cut.
- In a stage under 640px, where the row wraps, the token asks for 190px and takes the room that is left beside Convert, up to the width of its title. When 190px do not fit beside Convert, it stands on a line of its own above it.
- On the failed face it stands in one group with Try again and Dismiss, which goes under the sentence when the row is too short for both. See [What gives way in the bar](#what-gives-way-in-the-bar).

### Size of the popover

- The popover is 404px wide (the window width less 32px when that is smaller). It sits 100px from the bar's inline end, and at the bar's start on a finished folder plan. In a stage under 640px it spans the bar.
- It hangs on the bar's top edge like Adjust and the target list, with its own scroll.
- Like Adjust it is at most 70dvh high. The target list is at most 320px or 60dvh, whichever is smaller.
- All three stop 8px under the top of the stage (`100cqb - var(--dock-h) - 8px`), so their first line stays in view in a low window and over an open terminal. None is limited to less than 80px.
- An action link in the popover darkens its underline to the text color on hover.

### Keyboard and focus

- Enter or Space on the token opens the popover and moves focus to it, with the focus ring around the popover.
- The popover is a Tab stop of its own, because a list of notices without a button has nothing else to stop at. The arrow keys scroll it, and Shift+Tab comes back to it.
- Escape closes it and returns focus to the token. The popover is a `[data-dismissable]` layer, so the shell's Escape handling leaves it alone: one Escape, from the popover or from the token, closes the popover and never cancels a conversion.
- A click outside closes it without moving focus.
- When the last notice leaves, focus moves to the bar's `[data-focus]` control.

### The beta note

"Got it" on a beta note records the route in `betaNoticesSeen` ([Desktop settings file](../../architecture/desktop-settings-file.md)), so the note does not come back after a restart.

Pressing Convert or Try again records it too, but only when the note was shown: it was the token's first notice, or the popover was opened for this file and target. Otherwise the note stays for the next conversion. The note never blocks Convert.

## What gives way in the bar

The bar keeps its buttons whole, and the words beside them give way first. Every rule is a container query on the `stage` container ([Workspace width](../layout-and-screens/workspace-stage-and-screens.md#workspace-width)), so the width that counts is the stage island's, with any side island already taken off.

| Stage width | What changes |
|---|---|
| Any | The "Convert to" list, Convert and every other button of the row have `flex: none`. The plan line shrinks first (`flex: 0 10000 auto`, down to 48px), and only then the notice token (`flex: 0 1 auto`, down to 72px), which cuts its title. |
| Under 860px | Between a plan line and a notice the [time](planning-settings-and-terminal.md#size-and-time) is not drawn. In the default window with the list of conversions open it can leave the plan line one letter. While Inspect is open the row has no plan line, and the time stays. |
| Under 720px | The time is not drawn in any case. |
| Under 640px | The plan line of a file is not drawn and the row wraps; see [In a stage under 640px](#in-a-stage-under-640px). |
| 480px or less | The list of targets spans the bar like the two popovers. In Adjust each label stands 4px above its control, clear of its focus ring, and the control takes the whole width, so no label runs under it. The dot of a changed setting stands beside the first line of its label, as at every width. |

### In a stage under 640px

- The plan line of a folder plan keeps the [settings still set](action-bar-and-progress.md#settings-of-a-folder), "If it exists: Replace" and where the results go, on as many lines as they need, without middle dots.
- The row wraps. "Convert to" stands above its button, and the notice token above Convert, when both do not fit on one line.
- A button and the figures beside the progress bar write their words on two lines before they pass the edge of the bar.
- The bar loses its start indent.
- The Adjust and "Before you convert" popovers span the bar with `--s-sm` insets in place of their fixed widths.

The settings of a file are then in Inspect, and the search offers the command "Conversion settings" whenever a plan line exists. The command opens Adjust, which holds every setting the line showed and Saving. Esc then returns focus to Convert, because the plan line is not drawn. The command is listed at every width. A folder has no Inspect, so its plan line stays and opens Adjust.

### How each line gives way

- Plan line: while parts are dropped by the [cut rule](planning-settings-and-terminal.md#plan-line-and-adjust), an ellipsis (`span.planline__more`, `aria-hidden`) follows the parts that fit.
- Done: the folder in the result line `p.bar__res`, or "Saved next to the originals" after a folder plan, is cut before any button shrinks. Its [tooltip](../components-dialogs-and-menus/inspect-search-and-menus.md#cut-text) holds it whole.
- Done, for a folder plan or a fan-out run: from 860px of stage the result line asks for 24ch instead of 12ch (`.filestage:has(.plan__table) .bar__res`), so its buttons go to the next row before "Saved next to the originals" is cut. Under 860px it has a line of its own, like a file's. Its duration is left out whole when it does not fit.
- Failed: the failure sentence wraps at every width and is never cut, because it ends with what to do next. Neither is the title above it.
- Second row: the promise about the original, or about a file that was kept with its whole folder, wraps at every width.

### Middle dots of wrapped lines

The file facts (`ul.meta`), the table caption (`.data__caption`) and the proof row (`p.bar__proof`) wrap. Each item but the last carries its middle dot after it (`::after`), so a wrapped line never starts with a dot, in either direction of writing.

- In a stage under 360px wide the box of the caption and the claim of the proof row carry no dot, because their text fills the line and the dot would stand alone.
- While converting, the progress (`.bar__plan`) carries the dot before the note that follows it for the same reason.

## Implementation

| Part | Source |
|---|---|
| Segmented control, tab list, keyboard rule | `Segmented` (`src/components/inspect/Segmented.tsx`), `TabList` (`src/components/controls/TabList.tsx`), `useRovingArrows` (`src/hooks/useRovingArrows.ts`) |
| What each notice says and where it goes | `src/messages.ts`, `src/beforeConvert.ts` |
| Boxed notices and facts | `Notices.tsx`; `VISIBLE` is the three notices that show |
| Error box | `ErrorNotice.tsx`; `RECOVERY_KINDS` lists the kinds of each recovery button; `revealError` in `App.tsx` scrolls the box into view; `notOpened` in `useConversion` is the box above the open file |
| Errors without a kind | `toAppError` in `src/i18n.ts`; the empty body is `errorBodyUnknown` |
| Notice token and popover | `NoticeToken.tsx` and `NoticesPopover.tsx` in `src/components/bar/` |
| Announcing notices | `FilePanel` passes the joined titles to `useAnnounce` |
| Conversion settings in the search | `paletteAdjust` |

The functions that build the messages:

| Messages | Function |
|---|---|
| Everything before a conversion | `beforeConvert(input, t, actions)` |
| Target consequences | `railMessages(info, target, allFrames, t)`, with `imageFallbackPages` for scanned pages, `PICTURE_PAGES` for the targets that keep them, `predictedActions` for the explained actions, `image.transparent` and `XLSX_MAX_DATA_ROWS`; then `partsLeftOut` |
| Data notices | `dataMessages(info, t, readWith, readAs)`, from `looksNonTabular`, `empty-first-sheet`, `textReading.encodingSource` (`detected`), `textReading.encodingChoices`, `suggestedDelimiter` and `one-column`; then `kindMessages` |
| Code page in a fan-out row | The `detectedEncoding` detail |
| Column flags | `columnFlags` |
| Facts | `backgroundFacts` |
| What the conversion found | `whatChanged` over `doneMessages`; the facts are `unexplainedNotes`; `LEFT_OUT_OF_PPTX` has the words for a PPTX |
| Folder run | `outcomeChanges`, `planChanges` |
| Fan-out row | `batchRowMessages`, `backgroundFacts` |
| Loss or note | `foundMessages`, with `LOSS_NOTE_KINDS` exported into `src/ipc.generated.ts` |
| Diagnostics | `diagnosticMessages` |
| Beta badge | `BetaBadge` |

The reason titles are in `titles/` in each language folder of `src/locales/`.

## Tests

| Covers | Tests |
|---|---|
| Segmented control and tab list | `Segmented.test.tsx`, `TabList.test.tsx`, `src/styles/rules.test.ts` |
| Every `NoteKind` has a place | `src/messages.test.ts` reads the union from `src/ipc.generated.ts` and fails for a kind that is not listed |
| Every kind in `LOSS_NOTE_KINDS` has a loss message | `src/beforeConvert.test.ts` |
| Reason titles | `src/reasonTitles.test.ts` reads the reason ids from `core/src/rich_content/reasons/*.rs` and fails when a reason has no title in one of the locales, or a title has no reason |
| Copy budget | `src/messages.test.ts` ("notice copy budget") |
| Error box scrolled into view | gui-smoke at 512 x 320 and 560 x 480, in English and Arabic |
| Notice token and popover | `NoticeToken.test.tsx`, which mounts `useKeymap` with a `cancel` handler beside an open token; `NoticesPopover.test.tsx`, `ChangedLine.test.tsx`, `calmBar.states.test.tsx`, `src/beforeConvert.test.ts`; gui-smoke "notice-token" in dark, light, Arabic and at 560px |
| What gives way in the bar | `src/styles/rules.test.ts`, `PlanLine.test.tsx`, `AppShell.adjustFromSearch.test.tsx`; gui-smoke "width-handles" and "layout-details the settings line" |
