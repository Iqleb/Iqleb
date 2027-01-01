# Splitting a table for Excel

This page describes how Iqleb writes one table to several Excel sheets with `iqleb convert --split-rows` and `--split-by`, how the sheets are named and ordered, and which splits it refuses. It is for users of the command line and of the desktop app.

Every source row is written exactly once, unchanged, in source order within its part, and every column is kept. The reasons for these limits are in the [table splitting decision](../../../architecture/decisions/table-splitting.md).

These words have a fixed meaning on this page:

- A part is the rows of one sheet.
- A group is the rows that share one value of the split column.
- A follow-on is a part that continues a group whose sheet is full.

A split writes the sheets of one workbook, from the command line and from the desktop app. Iqleb cannot write each part to a workbook of its own.

## Options

| Option | Meaning |
|---|---|
| `--split-rows` | Fills a sheet to 1,048,575 data rows, then continues on the next |
| `--split-rows=<N>` | The same with at most `N` data rows per sheet, from 1 to 1,048,575 |
| `--split-by <COLUMN>` | One group for each distinct value of the column |

- `--split-rows` and `--split-by` cannot be combined, because a full group already continues by itself.
- The target is `.xlsx`. Every other target, `.ods` included, refuses a split before anything is converted. For `.ods`, the ceiling on `content.xml` can be reached before a sheet is full; see [ODS content size limit](spreadsheet-output.md#ods-content-size-limit). Text and columnar formats have no row limit.
- Without a split option, a table that is too long is refused with `excel-row-limit`, and the message names `--split-rows`.

## Choosing the column

`--split-by` is matched against the column names first, exactly and with letter case. Only when no name matches is a value of digits a zero-based column index, as for `--sheet`. A file read with `--no-header` has the names `column_1`, `column_2` and so on, and both forms work there.

A column that does not exist is refused. The message lists the first three names, followed by `…` when the table has more, and suggests a close name. A name is close when it differs only in letter case, in surrounding spaces or by one or two characters, and the differing characters are at most half as many as the characters typed. The suggestion is never taken by itself.

## Which rows share a group

Two rows share a group when the split column has the same text in both, as the CSV writer would write the value.

- Nothing is trimmed and letter case counts, so `Paris`, `paris` and `Paris ` are three groups.
- A null and an empty string share one group, because an `.xlsx` cell cannot tell them apart.
- A value of white space only is a value like any other.

## Sheet names

### Names of a row-count split

A split with `--split-rows` names its sheets `Sheet1`, `Sheet2` and so on. A table that fits one sheet gives the same bytes as a conversion without the option.

### Names of a column split

A split with `--split-by` names a sheet after its value, in these steps:

1. Null or empty text is `(blank)`. White space only is `(spaces)`.
2. Numbers, dates, timestamps and booleans use the text that the CSV writer gives them: `42`, `2024-01-31`, `true`.
3. Each of `* ? : [ ] \ /`, each control character, U+FFFE and U+FFFF becomes `_`.
4. The name is cut to 31 UTF-16 code units, the unit that Excel counts, never inside a character.
5. An apostrophe at either end becomes `_`.
6. `History`, in any letter case, gets a trailing `_`, because Excel reserves it.
7. A name already taken gets ` (2)`, ` (3)` and so on, the lowest number that is free. The name is cut further so that the whole fits 31 units.

Names are compared without letter case, as Excel compares them, so the groups `Paris` and `paris` become `Paris` and `paris (2)`. Two long values with the same first 31 units are told apart by a number too.

Every group is named first, in sheet order, and the follow-ons after that, in the same order. A follow-on applies step 7 to the name of its group, so the second sheet of `Paris` is `Paris (2)`, or the next free number when another value has that name.

Right-to-left text is kept as it is. The number follows it in logical order.

The sheet name is a label. The cell in the split column holds the full, unchanged value.

## Order, header and column widths

- Sheets are in order of the first appearance of their value in the source. Nothing is sorted. The follow-ons of a group come directly after it.
- Every sheet starts with the same header row, the one that a conversion without a split writes, so that each sheet can be read, filtered or sent by itself. That includes a file read with `--no-header`, whose header row holds `column_1`, `column_2` and so on.
- Column widths are worked out once, from the first batch of the table, and are the same on every sheet.
- A table with no data rows gives one sheet, `Sheet1`, with the header row.

## Limits

### Sheets in one workbook

One workbook holds at most 200 sheets, follow-ons included. The next sheet refuses the conversion before the destination is replaced, with the message `the split needs more than 200 sheets, the most Iqleb writes to one workbook. Split the table into fewer, larger sheets`. For a row-count split that means a larger `N`, and for a column split a different column. No value is dropped or gathered into a sheet for the rest.

Excel sets no fixed number. The limit of 200 keeps the temporary files of one split below the 256 open files that macOS gives a program by default.

### One split at a time

One split runs at a time in a process, whatever `--jobs` says, so a batch never adds up the open files of several splits. Other conversions of the batch carry on beside it.

### Rows, columns and cells

- A group with more rows than a sheet holds continues on a follow-on, also without `--split-rows`.
- The limits of 16,384 columns and 32,767 characters per cell apply to a split too. A refusal for a cell names its row in the source table, not in the part.

## Memory and temporary disk

The input is read once and not sorted, so the rows of all groups arrive mixed.

- Each open sheet streams its rows to its own temporary file, as the single-sheet writer does, and holds only its latest row in memory. The files are joined into one workbook at the end. Memory follows the number of sheets and the width of the table, never the number of rows.
- The latest rows of all open sheets together are held to 256 MiB. A table that passes this limit is refused with `needs-memory`. The limit does not apply while the table has only one sheet.
- Temporary disk holds the uncompressed XML of every sheet in the system temporary folder, then the compressed workbook twice beside the destination.
- When the temporary folder fills up, the refusal gives the least space that the sheets written so far need. The budget is the free space of that folder, as for a single sheet, because a fixed ceiling would refuse tables that the disk can hold.
- A cancellation, a refusal or a failure before the workbook is published leaves the destination untouched and removes every temporary file. The workbook is published once, at the end.

## Previewing a split

`iqleb inspect` with a split option lists the sheets and their row counts, and writes nothing. Above 200 sheets it stops, says so and lists no parts.

One function gives the names, and the writer, `inspect` and the desktop preview all call it, so the preview equals the workbook.

## In the desktop app

The setting "Split into sheets" (level All) offers one sheet, a new sheet when one is full, and one sheet for each value of a column chosen from the header names. It writes the sheets of one workbook. The preview has the names and counts of the workbook.

### Tables that are too long for one sheet

The app asks about a table that is too long for one sheet before the conversion starts:

- When the reader gives the row count, the question comes at once.
- Otherwise the rows are counted first, unless the file is an uncompressed CSV, TSV, PSV, fixed-width or JSON Lines file of at most 1,048,575 bytes, which cannot hold more rows than that. A table that is counted is read twice: once to count it, and once to convert it.
- A dropped file that would convert by itself is also counted and asked about. One whose known row count is too long does not start: it shows the notice and waits for Convert, which then asks.
- A folder run does not ask and sends no split.

### How the app sends the column

A column is always sent by its name. When another sheet or a text option leaves the table without the chosen column, the app waits for a new choice, so a name of digits is never taken as an index.

## With other options

| Option | Rule |
|---|---|
| `--sheet`, `--table` with one name or index | Picks the table to split |
| `--sheet all`, `--table all` | Refused with a split: two fan-outs in one run would mix their names |
| `--combine` | Refused with a split, because it joins images into one file |
| `--verify`, `--verify=counts` | The row counts of the parts add up to the source row count, and every part has the columns of the source |
| `--verify=values` | Accepted for a split, although a plain `.xlsx` conversion refuses it. Each part, read back, holds exactly the source rows of that part in source order, compared as the values an `.xlsx` cell can hold |
| `--skip-existing` | A workbook of sheets is one output, because its sheets are published together |
| Several inputs, folders | Each input is split by itself. A missing column fails that input only |
| Standard input | Accepted with `-o` |
| Standard output | Refused, as every `.xlsx` output is |
| `--dry-run` | Plans the output without reading rows, so it lists no sheets and does not name the split. `inspect` gives the preview |
| `--json` | Each converted workbook lists `sheets`, an array of `name` and `rows` in sheet order |

## Refusals

| Case | Kind | Detail tag |
|---|---|---|
| The column does not exist | `read-failed` | `split-column-not-found` |
| More than 200 sheets | `write-failed` | `split-too-many-sheets` |
| Latest rows of the open sheets above 256 MiB | `needs-memory` | `split-pending-rows` |
| Temporary folder full | `write-failed` | The tag that the single-sheet writer gives |
| Too many rows without a split | `excel-row-limit` | None |

A split has no error kind of its own. A detail tag is enough for the desktop app to put its own words beside the control that fixes the problem.

Options that do not fit together are refused before any input is read:

| Conflict | Exit code |
|---|---|
| `--split-rows` with `--split-by`, or `--combine` with a split | 2, as a command-line error |
| A split with `--sheet all`, with another target or with standard output | 1, because it depends on the value of the other option |

## Implementation

This page is the specification that the writer, the command line, `--verify`, `inspect` and the desktop app follow. A change to a rule changes this page and its test.

The preview of `inspect` and of the desktop app is `iqleb_core::plan_split`.

### Tests

| Rule | Test |
|---|---|
| A full sheet continues on the next | `a_full_sheet_continues_on_the_next` |
| A chosen row count sets every boundary, and every sheet repeats the header row | `a_chosen_row_count_sets_every_boundary` |
| Every value gets its own sheet | `every_value_gets_its_own_sheet` |
| The two splits are refused together | `the_two_splits_are_refused_together` |
| Other targets refuse a split | `other_targets_refuse_a_split` |
| The `excel-row-limit` message names `--split-rows` | `a_table_one_row_too_long_needs_the_option_and_then_fills_two_sheets` |
| A column is a name first and an index second | `a_column_is_a_name_first_and_an_index_second` |
| A missing column suggests a close name | `a_missing_column_suggests_a_close_name` |
| Values are compared exactly | `values_are_compared_exactly` |
| Null and empty text share a group | `null_and_empty_text_share_one_sheet` |
| A table that fits one sheet gives the same bytes | `a_table_that_fits_is_byte_identical` |
| Sheet names, step 1 | `blank_and_space_values_are_named` |
| Sheet names, step 2 | `typed_values_are_named_by_their_text` |
| Sheet names, step 3 | `forbidden_characters_become_underscores` |
| Sheet names, step 4 | `long_values_are_cut_to_31_units` |
| Sheet names, step 5 | `an_edge_apostrophe_becomes_an_underscore` |
| Sheet names, step 6 | `history_is_not_used_as_a_name` |
| Sheet names, step 7 | `equal_names_are_numbered` |
| Right-to-left names | `arabic_values_keep_their_text` |
| Names of follow-ons | `follow_ons_never_take_a_value_name` |
| The preview equals the workbook | `the_preview_equals_the_workbook` |
| Order of the sheets | `sheets_follow_first_appearance` |
| Column widths | `every_sheet_has_the_same_widths` |
| A table with no data rows | `an_empty_table_gives_one_sheet` |
| The 200-sheet limit | `one_sheet_past_the_ceiling_is_refused` |
| The preview past the limit | `the_preview_stops_at_the_ceiling` |
| One split at a time | `one_split_runs_at_a_time` |
| A group longer than a sheet | `a_large_group_continues` |
| The source row of a long cell | `a_long_cell_names_its_source_row` |
| Memory does not follow the rows | `peak_memory_does_not_follow_the_rows` |
| The 256 MiB limit on latest rows | `wide_pending_rows_are_refused` |
| A full temporary folder | `a_full_temporary_disk_names_the_space` |
| A stopped split | `a_stopped_split_leaves_nothing_behind` |
| One selected table is split, and `all` is refused | `all_and_a_split_are_refused` |
| Option conflicts, `--combine` with `--split-rows` included | `option_conflicts_exit_before_reading` |
| `--verify=counts` | `the_count_check_reads_every_sheet` |
| `--verify=values` | `a_misplaced_row_is_caught` |
| Several inputs | `a_batch_splits_each_input` |
| Standard input | `standard_input_splits_into_sheets` |
| `--json` | `json_lists_every_sheet` |
