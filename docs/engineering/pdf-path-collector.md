# PDF path collector and its layout use

This page describes how Iqleb collects the ruling lines a PDF page draws, and how it turns them into tables.

The content interpreter in `core/src/rich_content/pdf/content/paths.rs` collects the lines of each page into `Operations::paths`. `core/src/rich_content/pdf/ruled_tables.rs` reads them (see [Layout use](#layout-use)).

## What is collected

A `Rule` is a horizontal or vertical segment in page space, in EMU from the top-left of the page. The `y_emu` of a vertical rule is its top, and `length_emu` is its extent.

| Path | Painted with | Rules |
| --- | --- | --- |
| `m`/`l`/`h` subpaths | `S`, `s`, `B`, `B*`, `b` or `b*` | Each straight edge that is horizontal or vertical within 0.01 pt. `s`, `b` and `b*` close the subpath first. |
| `re` | A stroke operator | The four edges |
| `re` | `f`, `F` or `f*` | One rule along the center line when the short side is at most 2 pt and shorter than the long side. Wider filled rectangles (cell backgrounds) are not rules. |

These are not collected:

- slanted segments, curves and filled non-rectangular paths;
- dashes, stroke width and color, so a white stroke is collected like a black one;
- shading (`sh`) and text clipping;
- anything drawn under a skewed or rotated matrix;
- paths in hidden optional content.

Operators that are not collected are skipped. They never cause a refusal.

### Position and clipping

The current transformation matrix is applied at construction. The interpreter's matrices are axis-aligned, so a rule stays a rule.

A rectangular clip (`re W n` or `re W* n`, with no other segment in the path) trims later rules until the `Q` that restores it. A form restores the clip it was called with. A clip from any other path is not resolved, so rules under it are over-collected.

Every rule is also trimmed to the page. A rule wholly outside the page is dropped.

## Bound

At most `MAX_PAGE_RULES` (4,096) rules are kept for each page, and at most as many segments and rectangles are pending in one path. The surplus is dropped without an error, and `Paths::dropped` counts it. A page with a dense vector drawing must still convert, so the cap is not a refusal. Because it never refuses, it has no row among the hostile-input replays.

Two other limits apply:

- Each kept rule is charged `RULE_BYTES` (32) to the PDF retained-bytes budget, so the `max_retained_bytes` limit covers it.
- The limit of 200,000 content tokens bounds the work for each page before either cap. A page with more is refused, and the message names the page.

Work is one counted step for each path operator, pending item and emitted edge (`RULE_STEPS` in tests).

## Layout use

`ruled_runs` runs from `semantic_page_content`, after the detection that uses text alone.

### Order of precedence

1. A table found by text alone is kept unchanged, with one exception. When at least one such table spans two or more ruled grids, and every row of every such table on the page lies inside a grid, the ruled grids replace the tables, so the spanning table is split. A table that the text rule finds only after it splits joined cells is never replaced.
2. Ruled grids are used when the page has no table found by text.
3. A page that still has no table, and whose text sits side by side, gets a second try, described in [Second try](#second-try).

### Building a grid

1. Rules are merged for each axis: clustered within 2 pt, with overlapping or touching intervals joined.
2. Vertical lines are grouped by extent. A group needs at least three lines.
3. Each group picks the horizontal lines that span it within 4 pt, and needs at least three of them. A horizontal line of another length inside the group's extent declines the group.
4. Groups whose boxes overlap decline each other.
5. Text is assigned by the center of the item to a cell, found by binary search.

A grid is declined when one of these holds:

- fewer than four cells hold text;
- two items share a line in a cell;
- an item crosses a column line;
- other text lies within one line height of the grid.

The bounds are:

- 16 groups of vertical lines for each page, counted from the top of the page and then from the left. Later groups are ignored, and the first 16 are still used.
- 16,384 cells for each grid. A larger grid is declined, and the other grids of the page are kept.
- 4,096 rules, as described in [Bound](#bound).

Work is sorting plus linear scans, counted by `RULED_STEPS`.

### Second try

The second try changes two of the rules above. It does not run for a positioned import (PPTX).

- An item that crosses a column line of a grid is cut at its word gaps into one piece for each column.
- Other text declines the grid only when the vertical center of the text lies strictly between the top and the bottom line of the grid.

The result is kept only when the text outside the grids no longer sits side by side. See [Detection limits](../reference/formats/documents/pdf-conversion.md#detection-limits) for the effect on a conversion.

## Cost

On a synthetic file with 9,000 painted ruling paths on each of 40 pages, collecting them made the conversion 6.7% slower. The cost of a ruled page is not measured on the PDFs in the repository. The step-counter tests bound it.

## Tests

- `pdf_reader_path_work_tests.rs` compares the `RULE_STEPS` counter at 64 and 512 rectangles, at 64 and 512 segments, and at 2,048 and 16,384 segments (past the cap). Each stays within `8 * few + 16`.
- `pdf_reader_ruled_work_tests.rs` compares `RULED_STEPS` at N and 8N.
- `core/tests/pdf_tables_xlsx/ruled.rs` uses hand-built content streams. It covers ragged text with an empty cell, a ragged row and two adjacent ruled tables. Its negative cases are underlines, a box around a paragraph, a page border, a single rectangle, a rule under a title and a border with a title rule.
- `core/tests/pdf_tables_xlsx/table_note.rs` reads a ruled table from a PDF exported by LibreOffice, `interop-libreoffice-table-beside-text.pdf`.
- The ruled merged-header and nested-table pages of the corpus in `core/tests/pdf_tables_xlsx/corpus.rs` are refused, because their grid is declined: text near its edge in one, two items on one line of a cell in the other.
