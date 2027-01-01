# Data table, table views and outline

This page describes the preview of a table with its column headers, type cards and caption, the views that Inspect adds to it, and the outline rail that Inspect shows for each family of files. It is part of [Components: data table, previews and fan-out runs](../components-data-and-previews.md).

## Data table

`DataPreview` renders tabular inputs. It shows the rows that the inspection sampled, never statistics. The sample is at most the first 10 rows with every column, and a value over 256 characters is cut there and ends with "…".

```text
div.data[data-card-region]        grid of one column, --s-2xs gap; data-all-text while a guessed input is read as text
├─ div.data__frame                no border and no radius; --canvas, overflow hidden
│  │                              ::before / ::after are the start and end edge fades
│  └─ div.data__scroll[data-card-region]   role="region", aria-label "Preview of {name}", tabindex="0"
│     └─ table
│        ├─ thead > tr            sticky header; keydown moves along the header
│        │  ├─ th.data__row       visually hidden "Row"; button.data__corner where types can be chosen
│        │  └─ th[data-type]      one per column; hovering it opens the card
│        │     └─ span.data__head
│        │        ├─ button.data__typebtn[aria-haspopup=menu]  only where types can be chosen; holds the type icon
│        │        ├─ button.data__col[aria-describedby]     the column's tab stop
│        │        │  ├─ span.icon.icon--<type>.data__type   aria-hidden; here only when there is no type button
│        │        │  ├─ span.data__name[dir=auto]
│        │        │  ├─ span.icon.data__mark[data-mark]     aria-hidden; "changed" or "refused" columns only
│        │        │  └─ span.visually-hidden                ", {type}", and ", can’t be written to Excel" when refused
│        │        └─ span.typecard[role=tooltip]            the type card
│        └─ tbody > tr
│           ├─ th.data__row[scope=row]                   1-based row number
│           └─ td[data-type]                             value, null marker or empty; data-bad on a refused value
├─ span.visually-hidden           one sentence saying what the header icons mean
├─ p.data__caption                rows shown, the box, the target line and its card, the count of changed columns
└─ ul.facts                       background facts, when there are any
```

### Height and scrolling

The table takes the height that the header, its caption and the action bar leave, and never more than its rows need (`flex: 1 1 9rem`, `max-block-size: max-content` on `.data`). Every list and the reading view follow the same rule, so opening Inspect or the terminal takes rows and not the caption.

The least height, caption included, depends on the stage:

| Stage | Least height |
|---|---|
| Any other case | 9rem |
| A finished conversion, in a stage at least 400px wide and 400px high | 6rem, for a table, a document or a list of slides |
| Under 400px wide, where the caption takes three or four lines | 14rem for a table, so rows are left beside an open panel |

With 6rem, a finished table is the only thing that scrolls in a window of 560 x 480, in every language. With a long file name or a line about what changed, the stage can still scroll as well. The bar with its buttons is sticky and stays in view.

`.data` is a grid, and `.data__frame` is at most 100% of its row, because of two behaviors of WebKitGTK:

- It keeps a flex column at 9rem beside free room.
- It keeps the frame of a grid without that limit at the height of all rows where there is no room for them.

`.data__scroll` scrolls both ways inside the frame, with `overscroll-behavior: contain auto` and `scroll-padding-inline-start: var(--data-gutter)`. It is a focusable region, so the keyboard can scroll it. Its focus ring is drawn around `.data__frame`, where no sticky cell or fade can cover it.

The region is named as follows:

| Case | Name |
|---|---|
| Usual | "Preview of {name}" |
| While the box "Read every column as text" is on | "Preview of {name}, every column read as text" |
| The caller passes `label` (the read-back preview) | That label |
| The preview has no `path` | "Data preview" |

### Edge fades

Fades show that rows or columns are hidden. `DataPreview` sets an attribute on `.data__frame` for each side that hides some, measured on scroll and when the scroll area changes its size. The measurement uses `Math.abs(scrollLeft)`, so it also works right to left.

| Attribute | Fade |
|---|---|
| `data-more-start` | A `--data-fade` wide gradient from `--canvas` to transparent, which begins after the row-number gutter (`inset-inline-start: var(--data-gutter)`) |
| `data-more-end` | The same gradient at the other edge |
| `data-more-below` | A fade that sticks to the bottom edge of `.data__scroll` |

- The start and end fades are pseudo-elements that fade in over `--dur-1`. Under `:root[dir="rtl"]` their gradients swap direction.
- The bottom fade is a third higher than a row, so it always dims a line of text, also when the cut falls between two rows. WebKitGTK hides the scroll bar until the mouse is over the table, and nothing else would say that rows follow.
- In a stage under 480px high the bottom fade is 24px, so the few rows there stay readable.
- All three end where the scroll bars begin. The frame carries the room that the bars take (`--bar-w`, `--bar-h`), which is 0px where bars lie over the content.
- Forced colors hide all three.

### Rows and cells

The table has no frame and no row rules: one `--border` hairline under the header is its only line. The table is at least as wide as the frame, with `border-collapse: separate`.

| Part | Style |
|---|---|
| Header cell | `--type-meta` (12px) at weight 500 in `--text`, `--data-head-h` (32px) tall |
| Body cell | `--type-body` (13px) in `--v8-cell`, one step below the names; `--data-row-h` tall (30px, 32px in Arabic) |
| Padding of both | `--s-3xs` before the text and 20px after it, no wrapping, a `--canvas` background |
| Row number | `--type-meta` in `--text-tertiary`, aligned to the end |
| Hovered row | `--fill-hover` (`Canvas` in forced colors) |

- Numbers and row numbers have [tabular figures](../tokens-and-typography.md#4-typography). Dates and texts do not.
- Every column is as wide as its longest value. An empty end cell (`tr::after`) takes the width that is left, with the hairline, the hover fill and the ground of a chosen row. So a narrow table still fills the frame, and a last column of numbers stands beside the others instead of at the far end.
- `thead th` is sticky at the block start (`z-index: 1`).
- `.data__row` is sticky at the inline start (`z-index: 1`, and 2 for the corner cell in the header) and `--data-gutter` (24px) wide. With the cell's `--s-3xs`, that puts the first column, its values and the caption 28px from the frame's start edge, under the file name. The row numbers hang beside it, under the file's icon.

### Header cells

`.data__col` is a `button` with no chrome: a flex row with a 6px gap and `--radius-control` corners. It holds the type icon (`--icon-sm`, `--text-tertiary`), the column name, a mark when the column has one, and a visually hidden ", {type}". The header reads "id, Whole number".

- The button is at least 24px wide and high, whatever the length of the name. A transparent 8px border carries the clickable area into the cell's end padding, so the name stays where it is and the hover fill stays around it.
- On hover, on keyboard focus and while its card is open, the name fills with `--fill-selected` and the type icon brightens to `--text`. The focus ring is drawn inset.
- The header is one tab stop for the names and one for the [type buttons](#type-button), where there are any. The arrow keys, Home and End move between columns ([Data table keyboard](../motion-and-accessibility/semantics-and-keyboard.md#data-table-keyboard)).
- `aria-describedby` points at the column's type card, so a screen reader reads the card after the name.
- One visually hidden sentence after the table says that each header shows its type as an icon and that the card holds more.
- The header of an integer or float column is aligned to the end, like its cells.

### Type names and icons

`columnTypeLabel` maps the column type through `TYPE_KEYS`, and `TYPE_ICONS` picks the icon ([Iconography](../logo-and-icons.md#6-iconography)). An unknown type shows its raw name and the text icon.

| Column type | Name |
|---|---|
| `integer` | Whole number |
| `float` | Decimal number |
| `string` | Text |
| `boolean` | True or false |
| `date` | Date |
| `timestamp` | Date and time |
| `binary` | Binary |
| `nested` | Nested |

### Values

A value is `span.data__value[dir=auto]`, an `inline-block` placed by the cell's `text-align`.

| Value | Drawing |
|---|---|
| Integer or float | Aligned to the end |
| Binary or nested | `--type-meta` (12px) in `--text-secondary`, so it is quieter |
| `false` in a boolean column | `data-false` and `--text-secondary`, so true and false differ by more than the word |
| Null | `span.data__null`: a visible "null" (`aria-hidden`) and a visually hidden "null value", in `--type-mono` and `--text-tertiary` with no box, so it cannot be mistaken for the text "null" |
| Empty text | Nothing visible, and a visually hidden "empty text" |

The null marker and the stored type in a card are the only parts in `--type-mono`. While a guessed input is read as text (`.data[data-all-text]`), every cell is start-aligned, because each value is text.

Names and values stop at 28ch with an ellipsis, numeric values at 20ch. A value that is cut off, measured after layout and on resize, can be read as far as the sample holds it (256 characters):

- It becomes focusable (`tabindex`) and is wrapped in `Tooltip` with its sampled text as the label, so hover and keyboard focus both show it and Esc closes it. There is no `title`.
- Cut values form one tab stop (roving `tabindex`). The arrow keys move to the next or previous cut value in reading order; Left and Right swap in right-to-left. Home and End move to the first and last.
- The focus ring is drawn inset on the value.

Values that fit are not focusable and have no tooltip.

### Marks

A column has at most one mark, a 14px icon after its name. Notices explain the change marks once.

| Mark | When | Element | Last line of the type card |
|---|---|---|---|
| Changed | `columnFlags` names the column, or a type set by hand did not fit | `span.icon--warning.data__mark.data__flag` with `data-mark="changed"` in `--v8-warn-mark` | The reason (`[data-line="changed"]`) in `--text`, such as "Read as text: a later value didn’t match" or "Empty objects written as text" |
| Refused | An Excel refusal names the column | `span.icon--circle-x.data__mark` with `data-mark="refused"` in `--danger-text`, and the hidden text ", can’t be written to Excel" | The refusal's sentence (`[data-line="refused"]`) in `--danger-text` |

A refusal takes the place of a change mark on the same column. Every sampled cell of the refused column that holds the refused value gets `data-bad`, drawn in `--danger-text`, and the hidden text ", a date Excel can’t hold".

### Type card

`TypeCard` is a `span.typecard[role=tooltip]` inside the header cell, on `--raised` with `--shadow-raised` and `--radius-layer`, between 220px and 300px wide. It is hidden until it has `data-open`.

It holds, in this order:

1. the type icon (`--text-secondary`) and the type word in weight 600
2. the full column name, when the header cut it off at 28ch
3. the source line (`[data-origin]`)
4. the target line (`[data-target]`)
5. the leading-zeros line, when there is one
6. the reason of the column's mark, when it has one

#### Source line

`sourceLines` says where the type came from:

| Input | Line |
|---|---|
| CSV, TSV, PSV, delimited text, JSON and JSONL | "Guessed from the first 10,000 rows" (the reader's `INFER_SAMPLE_ROWS`) |
| Parquet, Arrow, Avro and ORC | "From the file’s schema" |
| Workbooks | "Read from the sheet’s cells" |
| Fixed-width text, and CSV, TSV, PSV and delimited text while the file is read as text, for every column not set by hand | "Kept exactly as written" |
| A column set by hand | "Set by you" |
| Any other input | No line |

Two kinds of guessed text columns say more, judged by the sampled values:

- Zero-padded numbers add the line "Leading zeros kept: stored as text".
- Times of day change the line to "Guessed from the first 10,000 rows: a time of day alone is text".

#### Target line

`targetLines` says where the column goes:

| Target | Line |
|---|---|
| Parquet and Arrow | "Stored in {format} as " followed by the stored type in `code`; no line for an unknown type |
| XLSX and ODS | How a cell stores the value, such as "Excel stores it as a date" |
| CSV, TSV, PSV and delimited text | How the value is spelled, such as "Written to CSV as an ISO date", with a second line for binary (base64) and nested (JSON) columns; "Written to {format} as text" while the file is read as text, for every column not set by hand |
| Any other target | No line |

`storageType` gives the stored type. For Parquet it maps the column's `arrowType` to the physical or logical type and keeps a timestamp's unit and zone and a decimal's precision. For Arrow it keeps the Arrow name.

#### Opening and closing

`useCards` opens one card at a time:

- after 500ms of hover over the header cell (`CARD_HOVER_MS`), counted once no tooltip lies under the pointer
- at once on keyboard focus (`:focus-visible`)
- on a press, which also closes an open card

Leaving the cell, blur and Esc close it. Esc is not consumed: like a tooltip, the card is not a layer of the keymap, so the same press also reaches the shell and cancels a running conversion.

#### Placement

A column's card is `position: fixed`, so the scrolling region neither clips it nor grows a scroll bar for it. It is whole over a table of one row, and opening it moves nothing.

- `pin` places it 4px under the header cell with `placeMenu`, the rule of the [type menu](#choosing-how-columns-are-read). It is held between the side edges of the nearest `[data-card-region]`, goes above the header when the stage (`.app`) has no room below, and starts from the right edge in a right-to-left layout.
- A card too tall for both sides leaves the stage rather than cover its own header. It goes above when the window has room there, else below.
- A long name without spaces breaks inside the card.
- While open, the card is placed again on every scroll, resize and redraw. It is hidden while its header is scrolled out of the region or the stage.
- The offset is measured from where the card is drawn, because a size container (`.stage`, `.frame`) can be the containing block of a fixed box.
- The header cell of an open card gets `z-index: 4`, so the card covers the sticky corner, its neighbors and the fades.

The [caption's card](#target-sentence-and-its-card) is placed by the same function from the start of its sentence, with two differences:

- It opens above the caption when the stage has room there, else below, because the rows are above it.
- When the stage has room on neither side, it lies over the caption and stays whole inside the stage, because it repeats the sentence as its title.

### Caption

`TableCaption` renders `p.data__caption` below the frame, in `--type-caption` and `--text-secondary`, as a wrapping row of parts separated by a middle dot. Its inline-start padding is the row-number gutter plus the cell's start padding, so it starts under the first value column and the file name.

| Order | Part | Shown |
|---|---|---|
| 1 | The rows shown | Always |
| 2 | The checkbox "Read every column as text" | While the types of the file are guessed and can be chosen |
| 3 | The target sentence, `span.data__line` | See [Target sentence and its card](#target-sentence-and-its-card) |
| 4 | `span.data__changed[data-changed]`: "1 column changes in CSV" after a 14px warning icon in `--v8-warn-mark` | When a target is chosen and `columnFlags` names at least one column that is not refused |

- A caller that passes `caption` (the read-back preview) gets that text alone.
- The Differences view adds its note after the first part ([Wording](#wording)).
- The fourth part is a plural message. It counts neither the refused column nor a column whose type set by hand did not fit.

The first part says how much of the file is shown. Each text is a plural message, and the header still renders when there are no rows.

| Case | Text |
|---|---|
| The file has more rows, or may have more | "First {count} rows" |
| The row count is known and every row is shown | "All {count} rows" |
| The sample is empty | "This file has {count} columns and no rows." |

#### The box for reading every column as text

The checkbox is `span.data__check > label.data__alltext`, a 16px box 6px before its words in a 24px row that fills with `--fill-hover` on hover and takes the focus ring. It shows only for inputs whose types are guessed (`GUESSED_INPUTS`: `csv`, `tsv`, `psv`, `txt`, `fwf`), and only while the file is ready, since that is when it can read the file again.

The same choice is the Column types setting of Inspect. The settings of a folder have it too, and so has an unread file, except captions, `.fwf` and `.dat`, which hold text only.

The box is mixed (`aria-checked="mixed"`, `indeterminate`) while a column is set by hand. Ticking it then reads every column as text and clears the types set by hand.

A table cut by a column layout has no box, because the engine reads it as text and guesses nothing ([Fixed-Width Text](../../reference/formats/tabular/dbf-fixed-width.md#fixed-width-text)):

- Its target sentence speaks of text cells until a column is set by hand.
- Its card has no `[data-source]` line.
- The setting and the menu for all columns do not offer detection, and the search lists neither of the two column type commands.

#### Target sentence and its card

The sentence says what the target gets (`captionCopy`). {app} is "Excel" for XLSX.

| Target | With types | Every column read as text |
|---|---|---|
| Parquet, Arrow, Avro, ORC | "{format} gets numbers and dates" | "{format} readers see only text" |
| XLSX, ODS | "{app} gets number and date cells" | "{app} gets text cells" |
| CSV, TSV, PSV, delimited text | "{format} gets values as their types spell them" | "{format} keeps every value as written" |
| Any other | "{format} gets each column’s guessed type" | "{format} gets every value as text" |

- For an input that stores its types (Parquet, Arrow, Avro, ORC) the sentence is "Types set by the file", and its card says that nothing is guessed.
- Every other input outside `GUESSED_INPUTS` shows no sentence, also JSON and JSONL, whose type cards say that the types are guessed. A guessed input with no target shows none either.

Once a column of a table that is otherwise text is set by hand (`perColumnCopy`), neither the sentence nor the card speaks of guessing. The card says "Types set per column" and, while the file is ready, how to change one. The sentence is then the one under "With types", and for a target of the last row, such as JSON, "Types set per column" as well.

The sentence is a tab stop (`[data-target-line]`, `role="button"` named by the sentence, with `aria-expanded`). Enter and Space toggle its card. It turns `--text` on hover, on focus and while the card is open.

The card opens above the caption, or below it over a short table, and is between 240px and 320px wide. It holds an info icon, a title, at most three lines, and a last line, `[data-source]`, that says where the choice came from. The card's line about the box differs by target: for a columnar target it adds that apps reading the file then get text, and for XLSX and ODS that the values land in text cells.

| Choice | Source line |
|---|---|
| The box was touched, or a column was set by hand | "Set for this file" |
| `"byTarget"`, read as text | "On by default for text targets" |
| `"byTarget"`, guessed | "Guessed by default for {format}", with "Excel" for XLSX |
| `"text"` | "On by default" |
| `"guessed"` | "Guessed by default" |

While the choice is untouched, the line ends with " · Settings › File types" (`[data-source-where]`, kept on one line). It names where the default is set: the Column types row of the File types page.

#### Announcement

When a new target flips the untouched box, the caption sends one sentence to the app's live region: "Every column is now read as text. {sentence}." or "Column types are guessed again. {sentence}.". It stays silent when the user flips the box and when another file opens.

### Choosing how columns are read

For a table read from CSV, TSV, PSV, TXT or fixed-width text, while the file is ready, the header lets the user choose how each column is read. Every other input, the converting and done states and the read-back preview keep the read-only header and get no button and no menu.

The choice sets how the file is read. It never edits a value and never renames or reorders a column, and the preview is never cast in the webview: every choice reads the file again through `inspect_file` with `columnTypes` ([IPC](../../architecture/desktop-ipc/planning-and-conversion.md#declared-column-types)).

#### Type button

The type icon moves out of the name into `button.data__typebtn`. The type card stays on the name.

- The button is 24px square with no chrome, `--fill-selected` on hover and while its menu is open, and an inset focus ring. Negative margins keep the icon where a smaller button would draw it, 6px before the name as without a button.
- Its name is "{column}: {type}, set by you. Change the type" for a column set by hand, "{column}: {type}, detected. Change the type" while types are detected, and "{column}: {type}. Change the type" while every column is read as text.
- Its tooltip is "{type}. Click to change it; right-click for every column".
- The visually hidden sentence after the table says that each header shows its type as a button that changes how the column is read.

#### Menu of one column

The button opens `TypeMenu`, a [table menu](../components-dialogs-and-menus/inspect-search-and-menus.md#table-menus) named "Type of {column}". It has one `menuitemradio` per type that the engine reads, with the words of `TYPE_KEYS` and the icons of `TYPE_ICONS`:

| Item | `ReadAs` value |
|---|---|
| Text | `text` |
| Whole number | `int64` |
| Decimal number | `float64` |
| True or false | `boolean` |
| Date | `date32` |
| Date and time | `timestamp` |

The requested type is checked. The type that the engine guessed carries the hint "Detected", never on Text. The menu ends with "If a value doesn’t fit, the whole column is read as text.", which is what the engine does.

#### Menu of all columns

`button.data__corner` in the row-number header cell ("Column types for every column", the `adjustments` icon) and a right-click anywhere on the header open `AllTypesMenu`, named "All columns":

- "Every column as text", with the hint "As written"
- "Detect types", with the hint "Numbers, dates, true or false"

Opened by right-click on a column, the menu adds a rule, the column's name and "Change type…" with the current type as its hint, which opens that column's menu. The name and the item are a `role="group"` labeled by the name, so the column that the item acts on is spoken with it.

#### Detected, requested and effective type

Three states stay visible:

| State | Where it shows |
|---|---|
| Detected | The "Detected" hint in the menu |
| Requested | The checked item, and ", set by you" in the button's name |
| Effective | The header itself |

When the engine reports `declaredTypeFallback`, the effective type differs from the requested one. The header shows Text with the change mark, and the card adds "Set to {type} by you. A value at line {n} doesn’t fit, so every value of this column is kept as written.", or "A value doesn’t fit" when the line is not known.

A notice "{column} is kept as text" with that body is listed in the notice token and the Changes tab. After converting, the same notice comes from the outcome.

#### How long a choice lasts

The conversion holds a list of the columns set by hand. A column is in the list only while its type differs from the type of the mode: the guess while types are detected, Text while every column is read as text.

- Choosing an item for all columns clears the list. So does opening another file, changing the sheet, or changing the separator, the first-line or the fixed-width choice.
- An entry that names a column that no longer exists is dropped.
- A reading that returns after a newer one is ignored.
- Convert sends the list as it was when it started, and Change and convert again keeps it.

While every column is read as text, the guesses are fetched once, by a second `inspect_file` without a list, when a column's menu first opens. The same second reading runs when the encoding, quote, escape or comment changes while a column is set by hand. So the "Detected" hint stays, and a column returned to its detected type still leaves the list.

### Column types default

`columnTypesDefault` decides the box for a file whose box was not touched. Its setting is the Column types row of the File types page ([Settings panel](../components-dialogs-and-menus/start-settings-and-help.md#settings-panel)).

| Value | Reading |
|---|---|
| `"byTarget"`, the default | Every column as text when the target is CSV, TSV, PSV or delimited text, so values go out exactly as written; guessed types for every other target |
| `"guessed"` | Guessed types |
| `"text"` | Every column as text |

`useConversion` keeps `columnTypesTouched` per conversion. Flipping the box or choosing the type of a column sets it, and opening another file clears it. While it is clear, a change of target or of the saved default reads the open file again when the rule gives the other answer, so the value sent to the engine is always the one that the box shows.

The command line does not follow this setting. It guesses types unless `--all-strings` is passed. A column declared with `--column-type` or `--schema-file` takes the declared type, and this changes nothing for the other columns.

## Table views

While [Inspect](../layout-and-screens/workspace-stage-and-screens.md#inspect) is open and the stage shows the source table, `ViewBar` draws `div.viewbar` between the sheet field and the table, 28px in, under the name in the header. The source table is the one of a ready or converting file, not the read-back of a finished conversion. The bar never changes what is converted: it only chooses how the rows already shown are drawn.

In a narrow window the bar wraps, and the status moves under the control.

### When there is a choice

| Table | Bar |
|---|---|
| CSV, TSV, PSV, delimited text or fixed width (`GUESSED_INPUTS`) with at least one column that is not text | A choice of views and a status |
| Any other input with at least one column that is not text | The status "Types set by the file" alone |
| Any input whose columns are all text | The status "Every column is read as text" alone |

JSON and JSONL belong to the second row, although their types are guessed from the first 10,000 rows ([Source line](#source-line)). The footer of the [outline](#outline-of-a-table) groups them the same way.

### Views

The choice is a [segmented control](../components-controls-and-feedback/controls-and-notices.md#segmented-control-and-tab-list) named "View". `.data` carries `data-view`.

| View | Shows |
|---|---|
| As stored, the default | The typed reading |
| As written | The reading of every column as text, start-aligned |
| Differences | The typed reading, with the cells marked where the two readings differ |

Differences is offered only while at least one value shown differs. When the count drops to zero, the view falls back to As stored.

### Second reading

`useWrittenSample` asks the engine to inspect the same path, sheet and dialect once more with `allStrings: true`, through its own queue of one request at a time.

- The request is keyed by path, sheet, dialect, target and the stored sample. Another file, sheet, dialect or target asks again, and a late answer for the previous key is ignored.
- Closing Inspect or leaving the source table cancels a request still queued and drops the answer of one in flight.
- While it runs, the status reads "Reading the file as written", and As written is drawn but not available (`aria-disabled`, with the same sentence as its description).
- If the reading fails, or its columns or row count do not match the typed reading, As written is not offered and the status reads "Couldn’t read the file as written".

### What counts as a difference

`differences(stored, written)` compares the two samples cell by cell, as sampled, so values over 256 characters are compared in their cut form. It returns, per cell, the two values and their common prefix, and also a count per column and a total. Null and the empty text are compared as the engine reports them.

| In the file | Stored | Difference |
|---|---|---|
| `129.00` | `129.0` | Yes |
| `2024-03-05 10:00` | `2024-03-05T10:00:00` | Yes |
| An empty field | Null, as in the written reading | No |
| `05/03/2024` | The same text, because the engine never guesses the order of day and month | No |

### How a difference is drawn

A cell that differs is `td[data-diff]`. Cells that are equal are drawn as stored. The drawing holds, in this order:

1. the common prefix
2. the rest of the stored value in `<ins>` (600 weight, underlined)
3. the rest of the written value in `<del>` (struck, `--text-tertiary`), 4px apart when a cell has both

The ground is `--v8-sel`. It reaches 4px past the value and leaves the value in line with its column.

The drawing is `aria-hidden`. Assistive technology reads "Written {written}, stored {stored}", which is also the tooltip of a cell that is cut, one of the table's cut values like any other. That hidden sentence has its own `dir="auto"`, so the cell takes its direction from the value alone and a cut number keeps its beginning in Arabic.

Three things in the cell are there for Orca, which reads the text of a cell and gets the hidden drawing with it from WebKitGTK ("129.00Written 129.00, stored 129.0"):

- The drawing has `role="img"`, so that text holds a placeholder in its place.
- The `td` has the sentence as `aria-label`, because Orca then reads the name of the cell.
- The sentence comes before the drawing. With the placeholder first, Orca's keys for the next cell answer "Not in a table".

The sentence cannot be selected, so a copied cell holds only the drawing. On Linux the sentence can be selected and is copied too: Orca's keys put the caret at the beginning of the cell, and WebKit puts none into text that cannot be selected.

### Wording

Every count is of the rows shown, never of the file.

- The status reads "{count} of the values shown differ" or "The rows shown are stored exactly as written".
- The caption's row text becomes "{rows}, as {format} will hold them" in As stored and Differences, and "{rows}, as the file has them" in As written.
- Differences adds the note "a struck character is one the file wrote and the result doesn’t store" (`span[data-view-note]`).

## Outline

`Outline` fills `nav.outline`, the island that `AppShell` draws in the place of the Conversions list while Inspect is open. A table and a picture get the outlines below. Every other family gets `OutlineRail` with the rows that `familyOutline` reads from the inspection.

- A file with nothing to outline draws no island: a document with no heading, list, table, code or picture, or an archive without its top-level entries.
- A row's name is written in `--v8-cell` and its note in `--v8-mut`.
- The outline uses the Conversions list's width and its [width handle](../layout-and-screens/shell-and-frame.md#width-handles), named "Width of the outline". Under 1280px it is not drawn, like the list beside an open panel.

### Outline of a table

`ColumnsOutline` has the heading "Columns" with the column count, one `button.outline__row` per column and a footer.

A row holds the type icon, the name in a `bdi`, and "{count} differ" when the second reading found differences in that column. The count is held to 9em like a note, so it never takes the name's room. Each row has a `Tooltip` (no `title`) on hover and keyboard focus with the column's name, drawn through `isolatedName`, its type and, when values differ, the count in full.

The footer is one of these:

| Case | Footer |
|---|---|
| A column is set by hand | "Types set per column." |
| Every column is text | "Every column is read as text." |
| CSV, TSV, PSV, delimited text or fixed width | "Types detected from the first 10,000 rows." |
| Any other input | "Types set by the file." |

Where the types can be chosen, the footer adds "Click a type icon in the table’s header to change one column, or right-click the header for all.".

Choosing a row marks it `aria-current` and marks the column's header and cells `data-current`. The table scrolls the header into view and makes it the header row's tab stop, so the header's own arrow keys go on from there. Choosing the row that is already current does both again.

The rows are one tab stop: the row that has the focus, else the current one, else the first. ArrowUp, ArrowDown, Home and End move within them.

### Outline of a picture

`PictureOutline` has the heading "The picture" and a `dl.outline__facts` of Size ("1200 × 800 px"), Format, On disk, "Colour" and, for more than one frame, Frames. The picture's caption reads "The file as it is" while Inspect is open, because the picture shown is the source and not a preview of the result.

### Outline rail per family

`OutlineRail` draws an `h2` heading, which names the `nav`, with the row count in `.outline__count`, and then one row per entry. A row holds:

- a warning icon when the result changes what the row stands for, read out as "the result changes this"
- the name in a `bdi`
- a quiet note in `.outline__note` of at most 9em

| Family | Heading | Rows |
|---|---|---|
| PDF | "Pages" with the page count | "Page {n}" for every page; the note "{n} tables" from `pdfTables`, or "Picture" with the icon for a page that the `rasterized` diagnostics or an `imagePage` block mark as scanned |
| Other documents | "Outline" with the row count | In the order of the reading view: each heading by its text, "List" ("{n} items"), "Table" ("{rows} × {columns}"), "Code" ("{n} lines") and "Picture", with "Left out" and the icon when the document's notice marks the picture |
| Picture to PDF | "Pages" with the planned total | "Page {n}" with "Landscape", "Its own size", "Fills the page" or "Scaled to {p}%" from the page plan |
| Decks | "Slides" with the slide count | "Slide {n}"; the note holds the words of the [slide map](reading-and-media-previews.md#slide-map), with the icon when the slide gets a gray box |
| Video | "Streams" with the stream count | "Video {n}", "Audio {n}" with the codec, and "{codec} · {language}" when the stream names a language, both [by name](reading-and-media-previews.md#codec-and-language-names) |
| Audio | "Streams", 1 | "Audio 1" with the codec |
| Captions | "Cues" with the cue count | One plain row per `subtitle.markup` and `subtitle.timing` entry, its label and count, with the icon when the key is in `CAPTION_TARGET_DROPS` for the target; with none, the line "Only text and times" |
| Archives | "Folders" with the entry count | The top-level entries with "{n} files" |
| Fonts | "Families" for a collection; "The font" for one file | A collection's members with their style; one font as key and value: Family, Style, Outlines, Glyphs, Variable |
| Models | "The model" | Key and value: Triangles, Groups, Materials |

#### Names and notes that are cut off

A row whose name or note is cut off, measured after layout and on resize, is wrapped in a `Tooltip` with "{name} · {note}", shown on hover and on keyboard focus. There is no `title`, and a row that fits has no tooltip.

In a list of slides, streams or pages (`data-numbered`) only the note is cut, so that every number can be read. In the others the note keeps up to 9em and the name gives way.

#### Rows that lead somewhere

A row is a `button.outline__row` only while the preview holds its target: a page rule or scanned line of the reading view, a PDF table, a paper, a slide cell, or a stream, entry or font row. Choosing it does the following:

- It sets `aria-current="true"` on the row, shown as a 6px start bar in forced colors, where the outline means focus.
- It marks the target with `data-outline-current`: a fill, and on a paper or a slide a 2px ring. The ring is drawn inset on a slide, because the map clips an outer one.
- It scrolls the target into view (`block: "nearest"`). A block of a text has 8rem under it, so a heading brings its text along. A windowed slide map scrolls to the slide first.

The choice is forgotten when Inspect closes or another file opens.

Every other row is a plain `span.outline__row`, which is a tab stop only while it is cut. These are the caption constructs, the pages of a PDF beyond the bounded preview, and every row while the view on show holds no rows (Structure, Tags).

#### Keys

The buttons are one tab stop: the row that has the focus, else the current row while it is drawn, else the first drawn one. ArrowUp, ArrowDown, Home and End move focus between them without choosing, stepping over plain rows.

#### Long outlines

Over 200 rows (`RAIL_WINDOW_FROM`) the rail draws only the rows near the view, each `li` with `aria-posinset` and `aria-setsize`. End reaches and draws the last row.

- The block padding of the list stands for the rows left out, so `.outline__scroll` scrolls around the list. A list that scrolled itself could not be lower than its own padding.
- `overflow-anchor: none` keeps the browser from correcting a scroll position that is already exact.
- When no row near the view leads somewhere, as among the scanned pages of a PDF, the last one above that does is drawn too, at its own place, else the next one below. So Tab reaches the rail while at least one row leads somewhere.

### Family views

`familyViews` gives each family the views that its present state has. `FamilyViewBar` draws them as a [segmented](../components-controls-and-feedback/controls-and-notices.md#segmented-control-and-tab-list) choice named "View", followed by "Nothing here changes the file". A family with fewer than two views draws no bar.

| Family | Views | When |
|---|---|---|
| PDF and documents | "Result" (the reading view) and "Structure" | While Structure has a row |
| Picture to PDF | "All pages" and "One page" | While the plan has more than one page |
| Audio | "Streams" and "Tags" | While the file has tags or cover art; a WAV without tags has no switch |

No view draws more rows than the stage draws outside Inspect.

#### Structure

`StructureFacts` lists key and value rows of what was read, each only where the inspection holds the fact. Its caption is "What was read from the file".

| Row | Value | Files |
|---|---|---|
| "Pages" | The page count | PDF |
| "Headings", "Paragraphs" | Their counts | Files with a `document` inspection; a PDF never shows them |
| "Tables" | The count; for a PDF also the pages from `pdfTables` ("3, on pages 1 and 3"), unless the page of a table is not known | PDF and documents |
| "Pictures" | "4, counted, not shown" | PDF and documents |
| "Scanned pages" | Their count and their numbers ("1, on page 2"); the count alone when not every page is known | PDF |

#### One page, Streams and Tags

- One page draws the page chosen in the rail, or the first, alone and at most 440px high and 520px wide, captioned "One page, larger". It has the thin edge of any page; only among other pages does the chosen one get a thick one.
- Tags shows the tag facts alone and Streams the stream alone, each with its own caption item.

## Implementation and tests

| Concern | Files |
|---|---|
| The table | `src/components/table/DataPreview.tsx` |
| Type card, its lines and the type words | `TypeCard.tsx`, `targetLine.ts` and `types.ts` in `src/components/table/`; `src/storage.ts` for `storageType` |
| Caption | `src/components/table/TableCaption.tsx` |
| Type menus and the rules of types set by hand | `TypeMenu.tsx`, `AllTypesMenu.tsx` and `readAs.ts` in `src/components/table/` |
| State of a conversion (`columnTypes`, `guessedTypes`, `columnTypesTouched`) | `src/sessions/conversions.ts` |
| Column types default | `src/columnTypes.ts` |
| View bars | `src/components/inspect/ViewBar.tsx`, `src/components/inspect/views.ts` |
| Second reading and its comparison | `src/hooks/useWrittenSample.ts`, `src/components/inspect/differences.ts` |
| Outlines | `Outline.tsx`, `OutlineRail.tsx` and `outlines.ts` in `src/components/inspect/`; `src/names.ts` for `isolatedName` |

`FilePanel` passes `types` to `DataPreview` only while the file is ready; without it the header is read-only.

`src/testing/writtenSamples.json` holds files with both readings and the counts of their differences. A test in `src-tauri/src/commands/inspect/column_type_tests.rs` checks the readings with the engine, and `differences.test.ts` checks the counts.
