# Printing a table to PDF

This page describes how Iqleb prints a delimited file or a workbook to PDF: the values it prints, the page layout, the sheets, the fonts and the limits.

## Printing a table to PDF (beta)

`--to pdf` on a CSV, TSV, `.xlsx`, `.xlsm`, `.xltx`, `.xltm`, `.xlam`, `.xls`, `.xlsb` or `.ods` source writes the values of one sheet, or of every sheet, as a paginated PDF with selectable text. PSV, delimited `.txt`, Parquet, Arrow, Avro, ORC, SQLite and the other tabular inputs are not sources for this route.

This route is beta under the [product boundary decision](../../../architecture/decisions/product-boundary-families-and-routes.md). It is built on the [text layout decision](../../../architecture/decisions/text-layout-shaping-font-policy.md) and its [text layout contract](../../../architecture/text-layout-contract.md).

## Values

The route first runs the ordinary CSV export of the sheet into a temporary file, with the same reader, type inference, late-column recovery and notes. It then prints exactly the text of each exported cell.

- A value prints as a CSV export writes it, never as Excel would display it. `1.50` in a number column prints `1.5`, and `TRUE` prints `true`.
- Formulas print their stored result, as the export does.
- Charts, images, colors, borders, merged cells and source column widths are not reproduced.
- The notes of the export, such as a type fallback, are reported with the PDF and count for `--fail-on-loss`.

`--verify` is refused for PDF output.

## Page layout

These options are layout settings, not edits.

| Option | Values | Effect |
|---|---|---|
| `--page-size` | `a4`, `letter` or `original` (default) | `original` means A4 for a table |
| `--margin` | 0 to 50 mm, default 0 | The white space on every side |
| `--orientation` | `auto` (default), `portrait` or `landscape` | `auto` prints portrait, or landscape when the columns together are wider than the portrait page's width inside the margins. `portrait` and `landscape` fix the orientation of every page, whatever the columns |
| `--no-repeat-header` | off by default | Prints the header row on the first page of each band only, and the following pages hold rows alone |

Images ignore `--orientation` and `--no-repeat-header`.

### Text and grid

Text is 9 pt, with one line every 13 pt. A cell has 3 pt of padding left and right, and 2 pt above and below. The table has a light grid and a shaded header row.

### Columns and bands

Each column is as wide as its widest line plus padding, at least 18 pt and at most 216 pt (3 in).

- A longer value wraps at Unicode line-break opportunities (UAX 14).
- A word longer than the column breaks between grapheme clusters, so a base letter and its marks stay together.
- A line break inside a value starts a new line.

When the columns are wider than the page, they are split, in order, into bands that each fit the page width. Forced portrait on a wide table also splits the columns into bands. Pages are printed down, then over: every page of the first band, then every page of the next.

### Rows

The first row of the export is the header. It is repeated at the top of every page unless `--no-repeat-header` is given.

A row is never split across pages, and a row taller than a page is refused. A repeated header row and a sheet name line take their height from the page, so the row must fit in the room that is left.

### Text direction

The direction of each cell comes from its first strong letter (UAX 9). Right-to-left text is shaped and ordered inside its cell.

A workbook sheet marked right-to-left is also laid out right to left:

- Column 1 sits at the right edge, and the columns follow to its left.
- Bands are taken from column 1 in order, and each is placed against the right margin.
- Every line is right-aligned in its cell, left-to-right text included.

The flag is read from the sheet that is printed (`--sheet` or the default one) and from nowhere else:

| Source | Right-to-left flag |
|---|---|
| `.xlsx` | `<sheetView rightToLeft="1">` (or `true`) |
| `.ods` | A `table:style-name` that names a `table`-family style whose `style:table-properties` has `style:writing-mode` `rl-tb` (or `rl`) |
| `.xls` | The `fArabic` bit (`0x0040`) of the WINDOW2 record of the sheet |
| `.xlsb` | The right-to-left bit (`0x0020`) of the first flags word of the BrtBeginWsView record of the sheet |

Any other value, a view that comes after the sheet data, or a record that is too short to hold the flag means left to right. Only printing reads the flag. It has no effect on a conversion to any other format.

CSV and TSV have no sheet flag and always print left to right, even when the header row is Arabic or Hebrew. Their right-to-left cells are still ordered inside their cell.

## Sheets

A workbook prints the sheet chosen with `--sheet`, or, when none is chosen, the first visible worksheet. Chart, dialog and macro sheets hold no cells that Iqleb reads and are passed over. A blank worksheet still counts: when it is the one to print, the conversion is refused with `empty-input`, as under [An empty first sheet](spreadsheets.md#an-empty-first-sheet). When every sheet that holds cells is hidden, the first of them is printed. A single sheet carries no name line.

### All sheets in one PDF

`--sheet all` prints every sheet that holds cells, in workbook order, into one PDF. One PDF is the default, as `--page all` puts every frame of an image in one PDF.

- Each sheet starts on a new page.
- Every page of a sheet carries the name of the sheet on a line above the table, wrapped if it is wider than the page.
- A sheet that holds no values is left out, and the [`emptySheetsSkipped`](../../notes.md) note names it. `--fail-on-loss` accepts that note.
- A workbook that has only sheets without values is refused.
- Page size, margin, orientation and header repetition apply to every sheet alike.

### One PDF per sheet

`--sheet all --split-sheets` writes one PDF per sheet instead, through the same fan-out as `--sheet all` for any other output. Files are named `<input>-<sheet>.pdf`, with the numbered naming and collision rules of [Multi-Part Fan-Out](../../cli.md#multi-part-fan-out---sheet---table---page). An existing destination is never replaced without `--overwrite`. None of these PDF files carries a name line.

A sheet with no cells, such as a chart sheet, is not printed with or without `--split-sheets`.

## Desktop app

With PDF chosen for a table, the options panel offers the page size, margin, orientation and header repetition. With all sheets chosen, it also offers "All sheets in one PDF" (default) or "One PDF per sheet". Options persist between sessions and in presets.

Before the run, the panel shows a page estimate in a status region, for example "About 12 pages (a PDF holds up to 5,000 pages)". The estimate comes from the same layout that the conversion uses, and is counted again when an option changes. A table over one of the [limits](#limits) that the layout checks, such as the number of pages, shows the refusal there. The estimate is not shown for a file over 32 MiB, or when "One PDF per sheet" is chosen.

During the run, progress counts the pages written.

The controls are keyboard operable and labeled for screen readers. Their text is available in every interface language, including right-to-left Arabic.

## Fonts

The PDF uses Noto Sans, Noto Sans Arabic and Noto Sans Hebrew, embedded as subsets. No system font is ever read.

A character that none of them covers (CJK, Hangul, emoji, private use) prints as the font's empty box. It adds a `missingGlyphs` note with the count and the first 20 code points with their pages, and `--fail-on-loss` refuses it.

Chinese, Japanese and Korean are not bundled. The only measured face is 8.3 MB, has no Hangul and would print Japanese and Traditional Chinese in Simplified forms (see the [text layout decision](../../../architecture/decisions/text-layout-shaping-font-policy.md)). To keep such text, export to another format, or pass `--fail-on-loss` to refuse the conversion instead of printing boxes.

## Text selection and extraction

Every printed character can be selected and extracted:

- Each glyph maps to the exact text it shows.
- Right-to-left runs are marked as reversed in the page content, so extractors restore logical order.
- A glyph with no text of its own is drawn as an outline that carries no text. Noto Sans Arabic, for example, draws dots as separate glyphs.

Poppler's `pdftotext` extracts Hebrew points and Arabic marks in a changed order. It does this for PDF files from other producers too, Chromium included. MuPDF extracts them in logical order.

## Limits

Each limit refuses the conversion, leaves any existing destination in place and never truncates:

| Limit | Value | Refusal |
|---|---|---|
| Value text of the sheets, as exported | 16 MiB across all sheets of one PDF | `its values hold more than 16.0 MiB of text, the most Iqleb lays out in one PDF` |
| Characters in one cell | 1,000,000 | `the cell in row R, column C holds more than 1,000,000 characters, the most Iqleb lays out in one table cell` |
| Shaped glyphs | 8,000,000 across all sheets of one PDF | `its values shape to more than 8,000,000 glyphs, the most Iqleb lays out in one PDF` |
| Pages | 5,000 across all sheets of one PDF | `it would hold more than 5,000 pages, the most Iqleb puts in one PDF` |
| Row height | One page | `row R is taller than a page, and Iqleb never splits a row across pages` |
| Output | 9,999,999,999 bytes | The PDF writer's own limit |

Rows and columns are counted from 1, with the header as row 1.

## Cancellation and repeated runs

Cancellation is checked for every row while the table is measured, before every page and before every font is embedded.

Repeated runs write identical bytes. There are no dates or random identifiers, and subset names come from the glyphs used.
