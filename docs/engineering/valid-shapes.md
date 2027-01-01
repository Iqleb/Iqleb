# Valid-shape corpus

The `valid_shapes` family of `tools/mockdata` writes files that sit at a format's
limits. All but one are shapes the format specification allows. The exception,
`xls_no_eof_globals`, is a shape the reader has always converted.

A guard that refuses such a file is a false refusal: the old build converts it
and the new one does not. The corpus holds valid shapes that no repository
fixture and no producer replay contains.

## Generate and compare

```sh
uv run --project tools/mockdata python -m mockdata corpus valid_shapes --seed 1 --count 36 --scale ci --out DIR
node scripts/diff-fixtures.mjs --base-ref origin/main --damaged 1 --corpus DIR --fail-on-new-refusal
```

A pull request that changes a reader runs both commands. The second is the
differential of [resolver-brief](../contributing/resolver-brief.md) rule 3 with
`--corpus DIR` added, so the corpus costs no build of its own. A reviewer can run
the same two lines with `--seed 2`. `DIR` is empty or missing, and outside any
git checkout.

The command prints `corpus valid_shapes seed S count N scale ci digest <sha256>`.
The family uses only the standard library, writes only into `DIR`, and a
smaller `--count` is a prefix of a larger one for the same seed.

## Tiers

`--scale ci` is the tier for a pull request. Its files stay sparse or highly
compressible, so 300 files take well under 1 GiB.

`--scale nightly` is reserved for larger files: 1 GB CSV and JSONL, multi-GB
Parquet, a 5-million-cell workbook and a 5,000-page PDF. It has no shapes, and is
refused with `not generated yet`.

## Cases of the `ci` tier

Case `i` of a corpus is `CASES[i % len(CASES)]` in
`tools/mockdata/mockdata/corpus/valid_shapes.py`; the file name starts with the
case name.

| case | shape |
| --- | --- |
| `xlsx_max_columns` | a cell in column `XFD` (16,384) of a sparse row |
| `xlsx_max_rows` | a cell in row 1,048,576 of a sparse sheet |
| `xlsx_many_sheets` | 500 sheets |
| `xlsx_prefixed_names` | every SpreadsheetML element carries the prefix `x:` |
| `ods_repeated` | a trailing `number-columns-repeated="16383"` cell and a `number-rows-repeated="1048575"` empty row |
| `ods_default_namespace` | `table-row` and `table-cell` unprefixed in a default namespace |
| `xls_padded` | zero padding between the globals substream and the sheet substream |
| `xls_no_eof_globals` | no `EOF` record closes the globals substream; the sheet's `BOF` follows the `BOUNDSHEET` record. MS-XLS ends the globals with `EOF`, so this case is not a shape the specification allows. It is in the family because the reader converts it, so a guard that refuses it is a regression |
| `xls_nested_substream` | one to three chart substreams nested inside the sheet, each holding a cell record shorter than its fixed fields, between two cells |

Every file converts to CSV with the build that introduced the family, so a
refusal on a case is a regression. The family has no list of expected refusals.

## Adding a shape

When a review finds a valid file the new build refuses, the fix adds that file
class to the family:

- a function that returns the bytes from a seeded `random.Random`;
- one entry in `CASES`;
- a line in the table above.

Shapes of a withheld issue are specified in the private report and added with
the fix, not listed here.

## Cost

Measured on a 4-core Linux container with a debug `iqleb`, `diff-fixtures` at its
default 4 jobs and the corpus as the only input (base and head the same binary):

| `--count` | size | generation | cases | differential |
| --- | --- | --- | --- | --- |
| 36 | 0.8 MiB | 0.3 s | 516 | 26 s |
| 300 | 6.8 MiB | 0.6 s | 4,299 | 204 s |

In this table, a case is one run that `diff-fixtures` compares: one file
converted to one target, or one file read by `inspect --json`. A file of the
corpus gives 14 or 15 of them. Damaged copies are not counted here.

These figures are the corpus alone. At 36 files it adds about 26 s to the
differential that a reader change runs over the repository fixtures, the fuzz
corpus and their damaged copies. That whole run, corpus included, took 2 min
45 s wall under the same conditions (debug binary, the same binary on both
sides, 4 cores).

The files of one case differ only in their seeded text, padding and nesting
depth, so 36 files (four per case) is the size the contributor instructions use.

## Proof that a refusal is caught

Two over-charges of the per-cell memory cost in
`core/src/read/dimensions/limits.rs`, each applied by
`node scripts/mutation-sweep.mjs` with the command
`cargo build -q --locked -p iqleb-cli --bin iqleb && node scripts/diff-fixtures.mjs --base-bin <main binary> --head-bin target/debug/iqleb --corpus DIR --fail-on-new-refusal`
over the 36-file corpus of seed 1, made the command exit 1:

| mutation | new refusals | cases refused |
| --- | --- | --- |
| `BYTES_PER_CELL` 32 to `32 << 20` | 88 | `xlsx_max_columns`, `xlsx_max_rows` |
| `XLS_BYTES_PER_CELL` 128 to `128 << 30` | 180 | `xls_padded`, `xls_no_eof_globals`, `xls_nested_substream` |

The same change to `ODS_CELL_BYTES` and to `LEGACY_BYTES_PER_CELL` survived:
no case of the family reaches those two charges.

The build runs with `-q` because the sweep reads a log with `Compiling` lines and
no `Running` line as a compile error.

## Not built

These parts are left out on purpose:

- `cargo xtask merge-check --false-refusal`, the `nightly` tier and an
  `IQLEB_MEMORY_BUDGET_MB` matrix of `diff-fixtures`. Each adds a long run for
  every pull request or every night.
- An `Intended new refusals` check in `pr-body-check`. Rule 3 of
  [resolver-brief](../contributing/resolver-brief.md) already requires every new
  refusal to be removed or named in the pull request.
- Parquet, Arrow IPC, image and PDF shapes. A Parquet file with a very wide
  schema (131,072 columns) is refused on purpose when the computer has too little
  memory for its columns, so its result depends on the machine.
