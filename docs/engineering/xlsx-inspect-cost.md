# What `inspect` of a large `.xlsx` costs, and why it stays exact

This page records what `iqleb inspect` of a 1,000,000-row `.xlsx` costs, and why
it reads the whole sheet instead of a sample.

## Exact types and row count

`inspect` prints the exact types and the exact row count. The types it prints
are the types `convert` will use. A sampled `inspect` could disagree with
`convert`, which [`reference/cli.md`](../reference/cli.md) rules out.

A target of at most 0.5 s for 1,000,000 rows is therefore not pursued: it needs
sampling. The stats line says that the column types and the row count come from
reading the whole sheet.

## Measurement

Release build on a machine with 4 logical CPUs. The workbook was written by `xlsxwriter`. It
has 1,000,000 rows, 28.8 MB stored and 232.9 MB of sheet XML, in five columns:
`id` integer, `name` string, `amount` float, `flag` boolean and `note` string.

| Step | Wall time |
| --- | --- |
| `inspect`, 125,000 rows, 5 runs | 0.49 s median (0.49 to 0.58) |
| `inspect`, 1,000,000 rows, 5 runs | 3.67 s median (3.52 to 3.73) |
| `inspect --list-sheets`, 1,000,000 rows (package checks only) | 0.09 s |
| Inflating the sheet part alone (`unzip -p … \| wc -c`) | 0.97 s |
| `convert` to CSV, 1,000,000 rows, one run | 7.19 s |

Growth from 125,000 to 1,000,000 rows is 7.5 times for 8 times the rows, so the
cost is linear in the cells, not in some larger term.

## Where the time goes

`inspect` runs one walk of the sheet part: the same first pass that `convert`
runs before it starts writing (`open_resolved`, `core/src/read/excel/xlsx_stream.rs`).
`convert` pays that pass plus a second one that builds the batches, which is
why `convert` takes about twice as long as `inspect`.

The 3.67 s divide as follows:

- about 0.09 s for the package checks;
- about 1 s for inflating the sheet XML, a floor no reader of this file avoids;
- about 2.6 s for the XML events, cell decoding and per-column type merge,
  roughly 0.5 µs per cell.

A call-count profile of a 20,000-row file was flat: no function accounted for
more than about 10 % of the instructions. The release binary is stripped, so
the profile has addresses and no names, and it does not say which of those
costs a rewrite would remove.

## What would help without changing the result

Inflating alone is 1 s, so 0.5 s cannot be met with exact types. A pipeline that
inflates the sheet on a second thread while the first thread parses could save
part of that second for `inspect` and `convert` alike.

Such a pipeline would change the shared sheet reader and its memory bounds. It
needs a test that `inspect` and `convert` agree on types for a generated file,
and the timings above taken before and after the change.
