# Tables as Markdown (beta)

This page describes how Iqleb writes a table as a Markdown pipe table, which a person or an AI tool can read as plain text.

Every tabular input except `.txt` converts with `--to markdown` or `--to md`. `-o -` writes the table to standard output. A `.txt` file converted to Markdown is read as a [prose document](../documents/word-markdown-and-markup.md#plain-text-document-ingestion-txt) instead.

## What a cell holds

A cell holds the text that a CSV export of the same input carries:

- CSV, TSV and PSV input is read as text, without type inference, so `1E5`, `-0.10` and `00123` are written as they are. `--column-type` still applies.
- Typed inputs, such as Parquet or a workbook, are written as the CSV export renders their values, never with Excel display formatting.

Characters that Markdown would change are written as follows:

| In the value | In the cell |
|---|---|
| A character that Markdown reads as syntax | Escaped with a backslash |
| Only an `http` or `https` address | Unchanged, so that the link stays correct |
| A line break | `<br>` |
| A space or tab at either end | `&#32;` or `&#9;` |
| A null or an empty string | An empty cell |

## Sheets and tables

One table is written per file: the first sheet or table, or the one chosen with `--sheet`. `--sheet all` writes one file per sheet and cannot be combined with standard output.

## Limits

- The first row holds the column names. With `--no-header` on delimited input they are `column_1` and so on.
- There is no row limit, and rows are written one at a time. A wide or very long table is written in full; Iqleb does not shorten it to fit the context of an AI tool.
- The values are first written to a temporary file. The temporary folder needs about the room of a CSV export, also for standard output.
- `--verify` is refused, because there is no check that reads this output back.
