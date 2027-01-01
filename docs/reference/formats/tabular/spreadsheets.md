# Spreadsheets

This page describes how Iqleb reads Excel and OpenDocument workbooks: file types and names, the choice of a sheet, the header row, and how each kind of cell becomes a value. It is for users of the command line and of the desktop app.

## Spreadsheets (Excel & ODS)

Iqleb reads `.xlsx`, `.xlsm`, `.xltx`, `.xltm`, `.xlam`, `.xls`, `.xlsb` and `.ods` workbooks. It writes `.xlsx` and `.ods`.

| Subject | Page |
|---|---|
| Reading workbooks: types, sheets, cells, dates, blank rows, one file per sheet | This page |
| Writing `.xlsx` and `.ods`, and what a text cell becomes in Excel | [Spreadsheet output](spreadsheet-output.md) |
| Size and memory limits, encrypted workbooks, damaged `.xlsx` and `.ods` packages | [Workbook limits](workbook-limits.md) |
| Cases that only `.xls` and `.xlsb` have | [Legacy Excel](legacy-excel.md) |

## File types and names

### The reader follows the content

The workbook reader is chosen from the content of the file, not from its extension. An XLSX saved as `report.xls`, or an ODS saved as `.xlsx`, converts as what it is, in any letter case.

A file that is none of XLS, XLSX, XLSB or ODS, such as an HTML page saved as `.xls`, is refused with `invalid-data` and a message that says it is not a workbook.

### Macro workbooks, templates and add-ins

Iqleb reads `.xlsm` workbooks. It does not create or preserve workbook macros.

An Excel template (`.xltx`, `.xltm`) or add-in (`.xlam`) is the same Open XML package as an `.xlsx` with another main-part content type. Iqleb reads all three through the `.xlsx` reader, matched in any letter case, exactly as it reads an `.xlsm`.

- Macro and VBA parts are ignored, and no macro is run.
- An add-in usually has no data sheets, so converting one may give an empty result or be refused because there is no sheet to read.
- A file with one of these names that is not a workbook is refused as an `.xlsx` that is not a workbook is.
- `book.xltx` converts to `book.csv`, as `book.xlsm` does.

### Output names that are refused

Iqleb writes only `.xlsx` workbooks of this family, never `.xlsm`, `.xltx`, `.xltm` or `.xlam`. Excel opens an `.xlsm` file only as a macro-enabled workbook, and it refuses a package whose content type does not match its extension. Iqleb therefore never writes an ordinary workbook package under a macro, template or add-in name.

The command line refuses `-o` with one of these four names, in any letter case, whether the name implies XLSX (`-o out.xlsm`) or `--to xlsx` requests it. The error names the matching `.xlsx` path: `-o out.xltx` is refused with `-o out.xlsx` as the suggestion. Nothing is written, and an existing file is left untouched. Name the destination `.xlsx`.

Names with trailing dots or spaces, such as `-o "out.xlsm."` and `-o "out.xlsm "`, are refused too, because Windows drops those characters when it saves the file, so the file would have the refused name. With `--to xlsx` this applies on every platform. Without `--to`, the format is inferred from such a name on Windows only.

## Choosing a sheet or table

### The sheet that is read by default

Without a sheet selector, Iqleb reads the first visible worksheet. The other sheets are not in the output. A [`sheetChosen`](../../notes.md#one-sheet-or-table-chosen) note says how many, and `--fail-on-loss` refuses the conversion. Blank `.xlsx` and `.xlsm` sheets can be left out of the count; when nothing is counted, there is no note and no refusal. `--sheet all` converts every sheet.

A hidden or very hidden lookup or configuration sheet placed first does not hide the data, and neither does a chart sheet. If every worksheet is hidden, the first one is read.

`--sheet all`, the sheet names of `inspect` and the sheet list of the desktop app still include hidden sheets. A hidden sheet selected by name or index converts like any other. `inspect --list-sheets` marks each hidden sheet.

### Selecting by name or index

`--sheet` and `--table` take a name or a zero-based index, in XLSX, XLSM, XLS, XLSB, ODS and SQLite alike.

- A value made of digits selects the sheet or table with exactly that name, as typed, when there is one. So a sheet or table named after a year (`2024`) or a month (`03`) is reached by that name, and `007` or `+1` select tables so named rather than index 7 or 1.
- When no name matches, the value is the index.
- If the number is also a valid index of a different sheet or table, the name wins. That other sheet or table is selected by its own name.
- A number that matches no name and is not a valid index is refused as out of range.

### Chart, dialog and macro sheets

These sheets hold no cells that Iqleb reads:

- A chart sheet holds a chart and no cells.
- An `.xlsx` dialog sheet (relationship type `dialogsheet`) holds no cells either.
- A macro sheet is not read. An `.xlsx` macro sheet is recognized by its relationship type, whether it ends in `macrosheet` (ECMA-376), `xlMacrosheet` or `xlIntlMacrosheet` (Microsoft), in any letter case. An `.xls` macro sheet is recognized by its `BOUNDSHEET` sheet type `1`, and an `.xlsb` macro sheet by its sheet type too.

All three are handled alike:

- Without a sheet selector, the first visible worksheet is read, even when one of these sheets comes before it.
- `--sheet all`, the sheet names of `inspect`, and the sheet list and the all-sheets conversion of the desktop app leave them out.
- Selecting one by name or index is refused with `empty-input`, and the message says whether it is a chart, dialog or macro sheet.
- Sheet indices still count them, as `inspect --list-sheets` shows.

### An empty first sheet

On the command line, a workbook whose first visible worksheet is empty is refused with `empty-input` and the detail tag `sheet-is-empty`, and the user names another sheet with `--sheet`.

The desktop app looks for a sheet with data instead. When the default sheet is refused as empty and the workbook has another visible worksheet, the app opens on the first visible worksheet that has data. The sheet picker shows that sheet, every sheet and All sheets can still be selected, and a notice says that a blank first sheet was skipped. Converting from that panel converts the sheet shown.

If every visible worksheet is empty, the refusal is the same as on the command line. A sheet named on purpose that is empty is refused too.

The search runs only after the refusal, so a workbook whose first sheet has data costs nothing extra. It has these limits:

- In an `.xlsx`, it skips a later sheet whose part holds no value, formula or inline string without parsing the workbook again. It reads at most 8 MiB of decompressed XML per sheet and 32 MiB in all. A sheet that exceeds a limit is left to the normal read and its guards.
- It opens at most 16 of the remaining sheets in full.

A 4,000-sheet workbook whose last sheet holds the data opens in about 0.2 seconds.

### Sheet entries without a part (`.xlsx`)

A sheet listed in `xl/workbook.xml` has no data to read when its `r:id`:

- is empty, as Apache POI bug 60825 writes it (`r:id=""`);
- is not a relationship of `xl/_rels/workbook.xml.rels`, a missing rels part included;
- names a part that the package does not hold.

openpyxl and LibreOffice also find no data there. A target is looked up with backslashes read as slashes, as written and percent-decoded, in any letter case. The entry is skipped only when none of these spellings is in the package.

A skipped entry is left out of the sheet list, and the other sheets convert:

- `inspect --list-sheets`, `--sheet all` and the desktop sheet list omit it, and `--sheet NAME` for it is refused as not found.
- It adds no note, because an entry with no data is not a loss, and `--fail-on-loss` is unaffected.
- The index of `--sheet N` counts the readable sheets only, so it is the position in `inspect --list-sheets`. It shifts down when an earlier entry is skipped. A chart sheet, in contrast, keeps its index.

An entry whose relationship id is declared twice, or whose target cannot be checked because it is external or leaves the package, stays in the list and is handled by the reader.

These workbooks are refused:

| Case | Kind | Message |
|---|---|---|
| Every entry is skipped. The message names the first entry | `invalid-data`, detail tag `workbook-damaged` | `sheet 'Module' has no part to read: its relationship ID is empty`, `...: relationship rId9 does not exist` or `...: relationship rId2 names the missing part xl/worksheets/missing.xml` |
| An entry has no name, or no `r:id` attribute at all | `read-failed` | `sheet is missing a name or relationship ID` |

These rules do not apply to `.xlsb`, `.xls` and `.ods`, which the `calamine` library reads.

## One file per sheet or table

`--sheet all` and `--table all` write each sheet or table to its own file. See [multi-part fan-out](../../cli.md#multi-part-fan-out---sheet---table---page) for the options.

### File names

Each file is named `<input>-<name>.<ext>` after the sheet or table. The name comes from the file being converted, so these characters in it become `_`:

- characters that are invalid in file names;
- control characters;
- the Unicode bidirectional controls: U+202A to U+202E, U+2066 to U+2069, U+200E, U+200F and U+061C.

Otherwise the name is kept exactly, so Arabic, Hebrew, CJK, emoji, combining marks and the joiners inside emoji sequences and Persian words stay as they are.

The bidirectional controls are replaced because they can disguise a file type. With them, a table named `invoice<U+202E>fdp.exe` would be shown as `d-invoicevsc.exe.pdf` for the file `d-invoice<U+202E>fdp.exe.csv`.

Names that become identical after replacement, such as `a<U+202E>b` and `a_b`, are not overwritten. The command line refuses them, and the desktop app numbers them (`a_b (1)`).

`--page all` on images names files by frame number, so its names carry no input text.

### At most 10,000 files per input

`--sheet all` and `--table all` write at most 10,000 files per input. A workbook or database with more sheets or tables is refused before the first file is written. The message names the count, the ceiling and `--sheet N` or `--table N`. Nothing is written, and no output directory is created.

- Exactly 10,000 files are allowed.
- The ceiling applies to each input of a batch, not to the batch in total.
- The same constant bounds `--page all` on images.
- The check adds no pass, because it uses the sheet or table list that the fan-out reads to plan its outputs.

The "All sheets" and "All tables" actions of the desktop app apply the same ceiling, which is defined once in `iqleb-core`. The app does not start the run when the inspection already lists more sheets or tables. The `convert_sheets` command refuses with the error `fanout-over-ceiling` after one listing of the sheet names and before it reserves an output, so no file and no `.iqleb-reserve` marker is made. The command takes one input per call, so the refusal is per input.

## Header row

The first non-empty row of the selected sheet is always the header row, in `.xls`, `.xlsx`, `.xlsm`, `.xlsb` and `.ods`. A sheet that starts with blank rows, or whose real column titles sit lower, is read from that first non-empty row. The general header-row rules are in [Delimited text and header rows](delimited.md).

- A title row above the table becomes the column names, and the rows after it become data. The same happens with a multi-row or merged header, such as pandas writes for `MultiIndex` columns. Empty header cells are named `column_N`.
- A header cell that holds only white space is named `column_N`, and so is one that holds an error value.
- In an `.xlsx` or `.xlsm` that Iqleb streams, a first row that holds only error cells is skipped as an empty row. In `.xls`, `.xlsb`, `.ods` and an `.xlsx` that `calamine` reads, that row is the header row, and its columns are named `column_N`.

A name that the header row repeats is refused with `duplicate-column` and the sentence `Column 'Donee' appears twice — fix the header row and try again.`, which names the column and does not call the file damaged. Iqleb does not make a repeated name unique, rename a column or choose a different row as the header, because that would change the data or guess. Such a sheet is a layout, not a table, and its header must be fixed in the spreadsheet program first. `--no-header` applies to delimited input only, so no option reads such a sheet.

## Cell values

### Stored values, not displayed text

A cell of an `.xlsx`, `.xlsm`, `.xls` or `.ods` workbook converts as the value that the workbook stores, not as the text that a spreadsheet displays. `.xlsb` follows the same reader.

A percentage, currency, fraction, scientific or text (`@`) format changes nothing: a cell shown as `25.6%` converts as `0.256`, `$1,234.50` as `1234.5`, and `3/4` as `0.75`. Two kinds of format change the type: date, time and duration formats, described under [Dates and times](#dates-and-times), and [zero-padding formats](#numbers-shown-with-leading-zeros).

The layout of the sheet does not change the values:

- Hidden rows and columns, and rows hidden by a filter, are converted like any other.
- Only the top-left cell of a merged range holds its value, and the covered cells read as empty. A value that a writer left in a covered cell is kept. The merge itself is not represented.
- A hyperlink cell keeps its display text and drops its target.
- Cell comments (notes) are not read.

### Text

A text cell keeps its white space, so one that holds only spaces or a tab, such as `" "`, reads as that text, not as null. Such a cell still counts as blank when the type of a column is inferred. A numeric column with a stray space therefore reads as numbers, with a null in that row.

#### Character escapes in `.xlsx` and `.xlsm`

Excel writes `_xHHHH_` for one UTF-16 code unit. In a string cell, a formula string result or a header, the escape reads as that character, so `_x000D_` is a carriage return and `_x005F_x0041_` is the literal text `_x0041_`.

- Two adjacent escapes that form a high surrogate (`_xD800_` to `_xDBFF_`) followed by a low surrogate (`_xDC00_` to `_xDFFF_`), in either letter case, read as the one character that they encode. `_xD83D__xDE00_` is `😀`.
- A surrogate escape that is not half of such a pair, such as a lone `_xD83D_` or a reversed `_xDE00__xD83D_`, has no character to decode to and stays as its literal text. So does a pair that a rich-text run boundary splits.
- Sheet names follow the same rules in the listing, `--sheet`, output file names and messages, so a sheet stored as `_x005F_x000D_` is named `_x000D_`.

#### Empty shared strings in `.xlsx` and `.xlsm`

Excel exports write some blank cells as `t="s"` with an empty value: `<v/>`, `<v></v>`, white space or no `<v>` element. Such a cell reads as an empty cell, as in openpyxl and LibreOffice.

- A value that is not a number, or an index past the shared-string table, is refused, and the message names the sheet and the cell.
- An empty value in `t="n"`, `t="e"`, `t="d"`, `t="str"` and `t="inlineStr"` cells, and in cells with no type, reads as empty.
- An empty value in a `t="b"` cell is refused as an [invalid boolean](#booleans), except in an `.xlsx` that `calamine` reads.

#### `.ods` text

- `<text:tab/>` reads as a tab. `<text:line-break/>` reads as a newline, and so does the start of each further `<text:p>` paragraph.
- The text of a picture or shape anchored to the cell, such as the title and description of a picture, is not part of the value of the cell.
- An XML CDATA section in a paragraph is character data kept literally, with no entity unescaping. It joins the surrounding text in document order, so `a<![CDATA[<b>]]>c` reads as `a<b>c`, and a paragraph of CDATA alone reads as its content.

#### `.ods` cells with no value type

An `.ods` cell with no value type and no value attribute is null when it is empty. It reads as text when one of its own `text:p` paragraphs holds text, as in LibreOffice: `42` in such a cell is the text `42`.

- `<text:s/>`, `<text:tab/>` and `<text:line-break/>` count as text.
- A paragraph that is empty or holds only literal white space, a cell note and the text of a shape do not count.
- A cell marked as an error (`calcext:value-type="error"`) stays null.
- A cell whose content passes 1 MiB before any text is taken as empty text. It prints as null but counts as a used cell, so the scan holds little of it in memory.

A file with such a text cell is read through the same temporary copy as one with indentation white space, which [Workbook limits](workbook-limits.md) describes. A part with more than 256 namespace declarations in scope is not rewritten in that copy, so the rule does not apply to it and these cells stay null.

### Superscript text

Part of a text cell formatted as superscript converts with Unicode superscript characters in `.xlsx`, `.xlsm` and `.ods`, so `10` with a raised `3` reads `10³`, not `103`. Header cells follow the same rule, so a header shown as `Area (m²)` is named `Area (m²)`.

The rule covers digits, `+`, `-` (and the minus sign U+2212), `=`, `(`, `)`, `n` and `i`. A raised part is converted only when all of these hold:

- all its characters are among those or spaces;
- it has at most 64 characters;
- the cell also holds text that is not raised.

All other formatting inside a cell is dropped without a note. A raised part such as the `st` of `1st` or `a+b` reads as plain text. So does subscript, such as `H2O`, and a subscript base such as `10` with a lowered `2` reads `102`.

A cell raised as a whole by its cell style, superscript that an `.ods` text style takes from `styles.xml` or from a parent style, an `.xlsx` read by `calamine` because Iqleb [cannot stream](#workbooks-that-cannot-be-streamed) it, and every `.xls` and `.xlsb` cell read as plain text too.

### Numbers shown with leading zeros

In `.xlsx`, `.xlsm` and `.ods`, a whole number that a zero-padding format shows with leading zeros converts as that text. A ZIP code stored as `123` with the format `00000` reads `00123`, not `123`.

As in [delimited text](delimited.md), one such cell makes its whole column text. A neighbor that needs no padding keeps its digits (`90210`), a fraction keeps its value (`12.5`), and a month column formatted `00` is text too. A column in which no cell gains a zero stays numeric. A header cell follows the same rule (`01`).

What counts as zero-padded depends on the format:

- In `.xlsx`, the first section of the number format must be two to 32 `0`s, with any `#`s before them and an optional `[$-...]` locale or named color (such as `[Red]`) prefix. A negative number is padded only when the format has no section of its own for it, and the same applies to zero.
- In `.ods`, the text saved in a plain number cell decides. It must be the value of the cell with leading zeros, and at most 32 digits.

Everything else stays the stored number, so its zeros are lost without a note: formats that add other characters, such as `000-00-0000`, `00000-0000`, `000.00` and `0,000`, a fraction shown rounded, a number beyond 2^53, an `.ods` currency or percentage cell, and every `.xls` and `.xlsb` cell. An `.xlsx` whose sheets Iqleb [cannot stream](#workbooks-that-cannot-be-streamed) is read by `calamine` and keeps the number as well.

### Booleans

| Stored value | `.xlsx` cell typed `b` | `.ods` cell of value type `boolean` |
|---|---|---|
| `1` | true | true |
| `0` | false | false |
| `true` | refused | true |
| `false` | refused | false |
| `TRUE` | refused | true |
| `FALSE` | refused | false |
| No value | null | null |
| Any other value, such as `True`, `False`, `yes`, `2`, an empty value or white space | refused | refused |

A refused value fails inspection and conversion instead of silently becoming false, and an existing destination is preserved. The error kind is `invalid-data` in `.xlsx`, with the detail tag `workbook-damaged`, and `read-failed` in `.ods`. An `.xlsx` that `calamine` reads, because Iqleb [cannot stream](#workbooks-that-cannot-be-streamed) it, also accepts `true` and `false` in any letter case and white space around a value, and reads an empty or blank value as null. A value that it refuses has the detail tag `excel-undecodable`.

The `.xlsx` rule follows the [Office cell-value contract](https://learn.microsoft.com/en-us/openspecs/office_standards/ms-oe376/053027c9-6036-4155-a16a-ba3a10e4ecc0).

The `.ods` rule follows the XML Schema boolean that ODF gives `office:boolean-value`, as LibreOffice does, which writes `true` and `false`. `TRUE` and `FALSE` are accepted in addition, because the pinned `calamine` reader accepts them: it reads `TRUE` as true, and `FALSE` as false by its rule that every other value is false. The message of a refusal names the value and the sheet. The rule covers formula results, repeated cells, covered cells and a boolean in the first row, but only for the sheet being converted. An unsupported value on another sheet does not block it.

### Formula cells

Iqleb does not calculate formulas. A formula cell in an `.xlsx` or `.xlsm` workbook converts as the result stored beside it.

A workbook saved by Excel stores calculated results. openpyxl, XlsxWriter and rust_xlsxwriter store an empty result or `0` instead and set `fullCalcOnLoad`, which tells a spreadsheet application to recalculate on open.

When a formula cell has no stored result, or the workbook sets `fullCalcOnLoad` and has formula cells, the conversion succeeds and a note names the affected columns and how many formula cells they hold. To get the results, open and save the workbook in a spreadsheet application, then convert it again.

`.xls`, `.xlsb` and `.ods` read their stored results without a note.

### Error cells

A formula error such as `#DIV/0!` or `#N/A`, or a typed error value, reads as null from `.xlsx`, `.xls`, `.xlsb` and `.ods`, and the column keeps the type of its other values. Text that only looks like an error, such as `'#N/A`, stays text. Conversions do not report how many error cells became null.

A header cell that holds an error is named `column_N` and keeps its column. In `.xlsx`, a header row of `#N/A`, `b`, `#DIV/0!` gives `column_1`, `b`, `column_3` whether or not data rows follow.

An `.xlsx` sheet whose only cells are error cells is refused as `empty-input` with the detail tag `sheet-is-empty`, and the message says `sheet 'S' holds only error values` in place of `sheet 'S' is empty`. `--sheet all` skips it as a blank sheet.

How an `.ods` file stores the error decides how the cell reads:

| Writer | How the cell is stored | Reads as |
|---|---|---|
| Excel, ODF 1.4 | `office:value-type="error"` | null |
| LibreOffice | Empty text marked `calcext:value-type="error"`, with the error code in the paragraph | null |
| Excel, ODF 1.3 | The number 0, with the error only in the displayed text of the cell | 0 |

## Dates and times

A date or time reads the same however the workbook stores it.

| Stored value | Column type | Written as |
|---|---|---|
| A date with no time of day | `date` | `2024-01-15` |
| A date and a time of day | `timestamp` | `2024-01-15T12:00:00` |
| A time of day alone | `string` | `08:30:00`, with no date |
| A duration in an `.xlsx`, `.xls` or `.xlsb` cell, which is a number in a format such as `[h]:mm:ss` | `string` | `30:00:00`: hours, minutes and seconds, whatever the format shows. A negative duration starts with `-`, and a fraction of a second is kept to the millisecond (`25:00:00.250`) |

A column that mixes dates and timestamps is a `timestamp` column.

A date with no time of day is a `date` in each of these forms:

- an Excel serial at midnight;
- an ISO 8601 text cell (`t="d"`, as `openpyxl` writes with `iso_dates`, or Strict Open XML);
- an ODS `date-value`.

So are `2024-01-15T00:00:00` and an `xsd:date` with a zone, such as `2024-01-15Z` or `2024-01-15+02:00`. The zone is dropped.

A date or time value that none of the rules in this section covers is refused with `read-failed`, and the message names the workbook.

### Times of day

These cells hold only a time of day:

- a serial between 0 and 1 in an `.xls`, `.xlsx` or `.xlsb` workbook, in either the 1900 or the 1904 date system;
- an ISO text cell such as `06:00`, `06:00:00` or `06:00:00Z`. The zone is dropped;
- an ODS `time-value` such as `PT06H00M00S`.

A time of day is written as text, and its column is `string`, as a time column from Parquet, Arrow IPC or Avro is. Every output gets that text, so a Parquet or Arrow IPC file has a text column, not a time type, and an `.xlsx` output has text cells.

- The seconds are always written, and a fraction of a second is kept (`22:30:00.250`).
- An ODS `time-value` keeps up to nine digits. `PT08H46M17.142857143S`, as LibreOffice stores an average of times, reads `08:46:17.142857143`. One with non-zero digits past the ninth keeps its ISO 8601 duration text.
- A serial closer to 1 than half a microsecond is `00:00:00`.

An ODS time of 24 hours or more, or a negative one, cannot be a time of day. It stays its ISO 8601 duration text (`PT30H00M00S`), and its column is `string`. Every other `time-value` in that column keeps its ISO 8601 duration text too (`PT01H30M00S`, not `01:30:00`).

### Times mixed with dates

A column that mixes times with dates or timestamps is `string`, so no cell gets a date that the workbook does not hold.

- Each time is written alone, and each date as `2024-01-15`.
- Each date-time is written as `2024-01-15T12:00:00`, or as `2024-01-15` at midnight.
- A date-time with an offset in such a column, or beside a duration, is still [normalized to UTC](#date-times-with-an-offset).
- An ISO value that is no date or time (`10:30:60`), or that has a non-zero digit past the ninth of its fraction, is kept as written there instead of being refused or cut.

### Serial 0

A serial of exactly 0 can be midnight or an empty date, and the reader does not go by the format of the cell:

- It is `00:00:00` when its column holds another time-only cell or a duration (`[h]:mm:ss`).
- Otherwise it is the date 1899-12-31, so a column that holds only midnight serials is a `date` column.

An ISO `00:00:00` or an ODS `PT0S` is always a time. A zero in a date-only format of a 1904 workbook follows the [1904 date system](#the-1904-date-system) instead.

A header row of times follows the rules for [times of day](#times-of-day), [times mixed with dates](#times-mixed-with-dates) and serial 0 across its cells.

### Date-times with an offset

A date-time with an offset in an `.xlsx` `t="d"` cell or an ODS `date-value` does not keep its wall-clock time. The offset is applied and the value is normalized to UTC, so `2024-01-15T10:30:00+05:30` reads `2024-01-15T05:00:00`. A CSV or JSONL column of the same text stays text, and `openpyxl` keeps the wall clock. The conversion adds no note when an offset was applied. A value without an offset is kept as written.

- The offset can be `Z` or `±HH:MM`, `+14:00` and `-12:00` included.
- The separator can be `T` or a space.
- A fraction is kept: `10:30:00.123456+05:30` reads `05:00:00.123456`.
- The shift can cross a day, month or year: `2024-01-01T01:00:00+05:30` reads `2023-12-31T19:30:00`.
- A result before 1900-01-01 is still a timestamp in the `.csv`, `.json` and Parquet outputs.
- A result outside years 0001 to 9999, such as `9999-12-31T20:00:00-05:00`, fails a conversion to a text format with `temporal-out-of-range`.

Offsets on dates and on midnight:

| Value | Reads as |
|---|---|
| `2024-01-15+05:30`, `2024-01-15Z` | The date `2024-01-15`. The offset is dropped |
| `2024-01-15T00:00:00Z`, or midnight with `+00:00` | The date `2024-01-15` |
| `2024-01-15T00:00:00+05:30` | The shifted date-time `2024-01-14T18:30:00` |

A date-time with an offset but no seconds (`2024-01-15T10:30+05:30`), a numeric offset without a colon (`+0530`) and an hour-only offset (`+05`) are refused with `read-failed`.

### Leap seconds and long fractions

In a `date` or `timestamp` column, a seconds field of 60 or more (`2024-01-15T10:30:60`, `2016-12-31T23:59:60`) is refused like `61`, with or without a fraction or an offset. The cell is not a time of day, and an Arrow timestamp cannot hold a leap second. Iqleb does not support leap seconds.

In a `timestamp` column, a fraction of more than six digits is read to the microsecond. The conversion adds a `valueDetailLost` note for the column that counts the cells whose digits were dropped, `ts ns -> us (truncated; 3 cells)`, so `--fail-on-loss` refuses it. A fraction of at most six digits, or one whose digits beyond the sixth are all zero (`.1234560`), adds no note.

### The 1900 date system

Serial 0 and serials 1 and above follow the counting of Excel itself, with its skip over the non-existent 1900-02-29.

A negative serial is a plain day count from 1899-12-30, the reading that openpyxl and LibreOffice write. `-1` is 1899-12-29, `-5886` is 1883-11-18 and `-0.5` is 1899-12-29T12:00:00.

### The 1904 date system

A serial is a plain day count from 1904-01-01 for every serial, negative ones included, so `-1403` reads as 1900-02-27. The skip over 1900-02-29 belongs to the 1900 system alone.

A serial of exactly 0 depends on the number format of the cell:

- In a format with no time-of-day part (built-in ids 14-17, `yyyy-mm-dd`, `d-mmm-yy` or another custom format without `h` or `s`), it is the epoch day 1904-01-01, a `date`. This holds in `.xlsx`, `.xls` and `.xlsb`.
- In a time format (`h:mm:ss`, `hh:mm AM/PM`, `yyyy-mm-dd hh:mm`), it is read as in the 1900 system, where serial 0 has no calendar date, and follows the rule for [serial 0](#serial-0).
- In a cell without a format (General), 0 is a number.

A fractional serial such as 0.25 is also read as in the 1900 system, so it is a time of day. LibreOffice reads the fractional date-time case as 1904-01-01T06:00:00.

### East Asian and Thai formats

In an `.xlsx` or `.xlsm` workbook, a cell in a built-in East Asian or Thai format (27-36, 50-58, 71-81) reads like its Latin counterpart:

| Built-in format id | Reads as |
|---|---|
| 71-74, 81 | Date |
| 77 | Timestamp |
| 75-76, 78, 80 | Time of day |
| 79 | Duration |

A custom format whose only date tokens are the weekday and era tokens `aaa`, `aaaa`, `e`, `ee`, `gg`, `ggg` or `A/P` is a date format.

`.xls`, `.xlsb` and an `.xlsx` that `calamine` reads, because Iqleb [cannot stream](#workbooks-that-cannot-be-streamed) it, read the built-in ids 27-36 and 50-58 and these tokens as dates too. They read the Thai ids 71-81 as numbers.

### Serials outside the Excel date range

A date-formatted number before 0001-01-01 or from 10000-01-01 onward, measured in the date system of the workbook, is not a date or time value at all. It is neither refused nor read as null. This applies to `.xlsx`, `.xlsb`, `.xls` and `.ods`.

| Date system | First serial in range | Last day in range | Out of range |
|---|---|---|---|
| 1900 | -693,593 (0001-01-01) | 2,958,465 (9999-12-31) | Below -693,593 or from 2,958,466 |
| 1904 | -695,055 (0001-01-01) | 2,957,003 (9999-12-31) | Below -695,055 or from 2,957,004 |

A duration has the lower bound -693,594 in both systems.

The whole column becomes `string`. Every valid date in it is written as ISO text, and the out-of-range cell keeps its serial digits (`2958466`). A column without such a cell keeps its type and adds no note.

The conversion adds one note per workbook, in the style of the other type-change notes, that names each such column and counts its cells, for example `Changed column types: d -> text (2 date cells outside the Excel date range kept as serial numbers)`. The command line and the `--json` `notes` give that text. The structured details have the kind `serialDatesKept`, one per affected column. Its `columns` holds that column and its `count` holds the cell count, so the desktop app states the count and the reason instead of the close-type wording of `typeNormalized`.

When the same `.xlsx` sheet also has the note about [uncalculated formulas](#formula-cells), the two texts are joined in one note, and both structured details reach `note_details`. The joined note keeps the first detail in its place and appends the others after the details of all notes.

## Precision of Excel timestamps

An `.xlsx`, `.xls` or `.xlsb` timestamp is read to the microsecond that its stored serial resolves. Writers store serials with different precision:

| Writer | Significant digits | Resolution at current dates |
|---|---|---|
| pandas, openpyxl, XlsxWriter | 16 | About 0.86 µs |
| LibreOffice | 15 | About 8.6 µs |
| Excel and other writers | Up to 17, the shortest text that reads back as the same double | That of the stored double |

### Columns read to the millisecond

A column in which every timestamp is what the writers of 15 or 16 digits store for a whole millisecond is read to the millisecond. `01:00:00` reads as `01:00:00`, not `00:59:59.999999`, and a LibreOffice serial `45292.5210069444` reads as `12:30:15`, not `12:30:14.999996`. Each cell takes its nearest whole millisecond, which near the year 9999 is the only precision that 15 digits keep.

A serial counts as a stored whole millisecond in any of these cases:

- It equals that millisecond rounded to 16 or to 15 significant digits. The rounding is either done once from the exact value, or done half-up from the shortest decimal text one digit at a time, which is how LibreOffice writes it. So a tie such as `44280.9853819445` for `23:38:57` counts.
- It is below 65,536 and already reads as a whole millisecond. A double there resolves a microsecond. The cell reads the same whether or not it snaps, and it does not hold its column at microseconds: beside a 17-digit `12:30:00`, a 16-digit `01:00:00` reads as `01:00:00` instead of `00:59:59.999999`.
- It is 65,536 (2079-06-05) or above and lies within one double of that millisecond, whatever the number of digits. Neighboring doubles there are more than a microsecond apart, so the microseconds of such a cell carry no information. `2188-09-03 09:20:56` stored as `105438.38953703703` reads as `09:20:56`, not `09:20:55.999999`.

The rule is the same in the 1900 and 1904 date systems and for every year up to 9999.

### Columns read to the microsecond

Every column that does not meet the rule for [columns read to the millisecond](#columns-read-to-the-millisecond) reads to the microsecond. One example is a column that holds a real microsecond, which is a cell that is neither a whole millisecond nor within one double of one. A 16-digit value between whole milliseconds can read 1 µs off.

`.ods` stores ISO text and keeps its microseconds.

### Effects of the rule

- The rule applies per data column. A column of timestamps that all lie within about a microsecond of a whole millisecond, and match, reads to that millisecond even when Iqleb wrote it: a lone `00:59:59.999999` comes back as `01:00:00`.
- The header row follows the rule as one group. When every timestamp cell in it is a stored whole millisecond, each header is named to the millisecond (`2024-01-15T12:30:00`, not `2024-01-15T12:30:00.000001`). One header with a real microsecond keeps microseconds for all of them, so a header that Iqleb wrote with real microseconds reads back exactly.
- Two headers that name the same millisecond are a duplicate column.

## Blank rows

Blank rows between values are read as all-null rows.

Trailing blank rows are not records. OpenDocument (`.ods`) readers trim them. An `.xlsx` or `.xlsm` sheet ends at its last row that holds a value, a formula, an inline string or a typed cell such as an error or a boolean. These rows after it are left out:

- rows that hold no cell;
- rows with only cells without content (`<c r="A5" s="1"/>`, as Excel, XlsxWriter and openpyxl write for formatted empty cells);
- rows with only a custom height.

The row count therefore matches the same sheet saved as `.xls` or `.ods`, in pandas, and in LibreOffice.

### All-null rows that Iqleb writes to `.xlsx`

An `.xlsx` row in which every cell is null, an empty string or a non-finite float is the one place where Iqleb writes a formula into a value-only sheet. Its first cell holds `<c r="A3" s="2" t="str"><f>""</f><v></v></c>`, and no other cell of that row is written, wherever the row sits. A formula is content, so Iqleb keeps the row when it reads the file back, even when it is the last row.

Readers see the row differently:

| Reader | Cell A of the row |
|---|---|
| Iqleb, `openpyxl` with `data_only=True` | null |
| `openpyxl.load_workbook(path)` (default mode) | the string `=""` |
| Excel | a formula cell: `ISBLANK` is FALSE and `COUNTA` counts it |
| LibreOffice, fastexcel | an empty row, kept even at the end of the sheet |
| pandas `read_excel` | null; the row is dropped when it is the last row |

No cell without a formula keeps the row in every reader:

- A styled blank cell (`<c r="A3" s="2"/>`), a row with only a height and the `<dimension>` element are not content, so Iqleb, LibreOffice, fastexcel and pandas drop a trailing all-null row that has only these.
- A cell with an empty `<v></v>` keeps the row in Iqleb and `openpyxl` and reads as null there. LibreOffice and fastexcel drop the row, and the library that writes XLSX cannot write such a cell.
- An empty inline string reads as a string.

Iqleb therefore keeps the formula, so every reader in the table except pandas `read_excel` keeps a trailing all-null row. In those rows, the `openpyxl` default-mode values of a numeric column can hold `=""`.

## Implementation

### Parts of an `.xlsx` package

An `.xlsx` package is read through its relationships, not through fixed names:

| Part | Found through | Conventional name |
|---|---|---|
| Workbook | The `officeDocument` relationship in `_rels/.rels` | `xl/workbook.xml` |
| Shared strings | The `sharedStrings` relationship of the workbook part | `xl/sharedStrings.xml` |
| Styles | The `styles` relationship of the workbook part | `xl/styles.xml` |
| Worksheet | The target of its workbook relationship | None |

- A target is resolved against the directory of the part that holds the relationship, or from the package root when it starts with `/`.
- `.` and `..` segments are removed, so `./worksheets/sheet1.xml` and `../xl/worksheets/sheet1.xml` name `xl/worksheets/sheet1.xml`.
- Part names match without regard to case.
- For the workbook, shared strings and styles, a relationship that is missing, or that names a part that is not in the archive, falls back to the conventional name. When a shared-strings or styles relationship names a part that is not in the archive in any spelling and the conventional part is missing too, the workbook is refused as damaged, with `invalid-data`.
- A target that climbs above the package root, such as `../../etc/x`, is refused with `read-failed`. The message names the relationship and the target, and the target is never read.
- A worksheet target that names a part missing from the archive is a [sheet entry without a part](#sheet-entries-without-a-part-xlsx).

The sheet listing and the dimension pre-flight use the same workbook part, and the pre-flight resolves worksheet targets by the same rules.

### Workbooks that cannot be streamed

Iqleb's own reader streams the sheets of an `.xlsx`. It declines the workbook when it cannot find the sheet to read:

- the relationship id of the sheet is declared twice in `xl/_rels/workbook.xml.rels`;
- the relationship of the sheet has no target, or a target that is a URL such as `https://...`;
- the relationships part cannot be parsed in full;
- the workbook part is missing or lists no sheet.

When the streaming reader declines an `.xlsx`, `calamine` opens it, and converts it or refuses it. That fallback looks for the shared-strings and styles parts next to the workbook part, under their conventional names. No note says that the workbook was read this way.

### Corrections to `.ods` text

calamine 0.40.0 reads `<text:tab/>` and `<text:line-break/>`, but it drops CDATA and includes the text of shapes. After it loads a sheet, Iqleb reads the `content.xml` of the workbook again for that sheet and replaces the value of each such cell, but only where the value from calamine matches what calamine would have read from that cell.

The pinned `calamine` reads an `.ods` error cell, in either form that reads as null under [Error cells](#error-cells), as an error value.

### Zero dates in 1904 `.xlsb` workbooks

In an `.xlsb`, a normalization pass marks a zero in a date-only format of a 1904-system workbook with the smallest subnormal value, 5e-324. The reader hands it back as a date, and Iqleb turns it into 1904-01-01.

Only such a zero gets the mark. A stored negative zero, a zero in a time or date-time format and a formula result are not marked. The one exception is a cell that itself stores exactly 5e-324 in a 1904-system workbook that was normalized: it is taken for a marked zero.

### Tests and fixtures

- `core/tests/xlsx_duplicate_header.rs` pins the refusal of a repeated header name, for a sheet built in code.
- The calamine corpus file `ptgexp-truncated-operand.xls` is refused for its header too: its first non-empty row repeats `Donee`. The formula string literal that it carries is handled, but the file does not convert.
- `.xlsb` macro sheets are identified by the sheet type of calamine, and no fixture exercises this.
- The tests for [stored cell values](#stored-values-not-displayed-text) do not cover `.xlsb`.
