# mockdata

`mockdata` generates datasets for testing Iqleb's readers and writers in CSV, TSV, TXT, JSON, JSONL, Parquet and XLSX at any scale, with a `MANIFEST.md` that describes every file. It also writes seeded corpora of small files for differential tests.

This page covers how to run the tool, how it is built and how to extend it. For the committed corpus, the corpus families, measured sizes and timings, and the checks on the output, see [Mock data for format testing](../../docs/engineering/mock-data.md).

`mockdata` is test tooling. It does not ship with Iqleb, is not part of the product, and changes nothing under `core/`, `cli/` or `src-tauri/`.

## Run it

The package needs Python 3.11 or later and `uv`, which resolves it from this directory. It is not installed globally. The examples run from the repository root:

```sh
uv run --project tools/mockdata python -m mockdata list          # schemas, formats, profiles and column types
uv run --project tools/mockdata python -m mockdata samples       # the committed 10-row corpus
uv run --project tools/mockdata python -m mockdata generate --profile small
uv run --project tools/mockdata python -m mockdata generate --profile large --dry-run
uv run --project tools/mockdata python -m mockdata manifest      # render MANIFEST.md again from manifest.json
uv run --project tools/mockdata pytest                           # the test suite, about two minutes
```

### Datasets

`generate` and `samples` write under `data/test_datasets/`:

```
data/test_datasets/
  sample/     10 rows      committed        csv/ excel/ json/ jsonl/ parquet/ tsv/ txt/
  small/      10,000       generated        …
  medium/     1,000,000    generated        …
  large/      10,000,000   generated        …
```

Only `sample/` is committed: 10 rows per file, about 290 KB in total. Git ignores every other profile, because `large` alone is several gigabytes.

A run without `--profile` needs `--rows` and writes to `custom/`. `--profile-dir NAME` chooses another directory name for any `generate` run, and `--out DIR` replaces `data/test_datasets/`.

`generate --help` lists every option. These need more explanation:

- `--seed` sets the seed of `generate` and `samples`. The default is 20260801.
- `--codec` sets the Parquet compression and affects no other format: `snappy` (the default), `zstd`, `gzip`, `lz4`, `brotli` or `none`. `--compress gzip` or `--compress zstd` compresses the text formats as a whole (`.csv.gz`, `.jsonl.zst`).
- `--dry-run` measures a sample of up to 2,000 rows of each file and extrapolates, so you can see what a run costs before it uses the disk.
- `--excel-overflow` chooses what happens past the Excel limit of 1,048,576 rows including the header: `cap` (the default) writes the limit and records the truncation in the manifest, `shard` writes `.part01.xlsx`, `.part02.xlsx` and so on, and `skip` writes no workbook.

`MANIFEST.md` is generated; never edit it. `manifest.json` is the record, and the Markdown is rendered from it. See [Reading the manifest instead of the data](../../docs/engineering/mock-data.md#reading-the-manifest-instead-of-the-data).

### Seeded corpora

`corpus` writes to its `--out` directory, which must be empty or missing and outside any git checkout:

```sh
uv run --project tools/mockdata python -m mockdata corpus parquet_large --seed 1 --count 16 --out DIR
uv run --project tools/mockdata --extra corpus python -m mockdata corpus docx --seed 1 --count 12 --out DIR
```

[Seeded defect corpora](../../docs/engineering/mock-data.md#seeded-defect-corpora) lists every family and what it needs. Most use only the standard library or the locked packages. Two need more:

- `docx` needs the optional `corpus` extra (`python-docx`). It pins every ZIP time and document date, so one seed gives one digest.
- `producers` runs the real writers that are installed: LibreOffice `soffice`, pyarrow, reportlab, fpdf2, WeasyPrint, Chromium, Pillow, and tifffile with imagecodecs. A missing one writes nothing. `IQLEB_PRODUCERS=<name>` limits the family to one producer. `cargo xtask producer-replay` drives it; see [Producer replay](../../docs/engineering/stability/status-and-replays.md#producer-replay).

### Optional extras

| Extra | Installs | Used for |
|---|---|---|
| `fast` | `orjson` | JSON and JSONL writers that are 3 to 5 times faster, with the same bytes as the standard library fallback |
| `yaml` | `pyyaml` | `.yaml` schema files |
| `corpus` | `python-docx` | the `docx` corpus family |

Install one with `--extra <name>` after `uv run --project tools/mockdata`. `test_stdlib_json_fallback_matches_orjson` compares the two JSON paths, non-ASCII text included, and runs only where the `fast` extra is installed.

## The shape of it

```
mockdata/
  registry.py       Registry behind COLUMNS, DISTRIBUTIONS, SCHEMAS, WRITERS and FAMILIES
  columns.py        ColumnSpec + the twelve built-in types   <- extension point
  distributions.py  uniform, normal, lognormal, exponential, zipf, poisson
  schemas.py        DatasetSpec + the seven built-in schemas <- extension point
  generator.py      schema + row count -> stream of pyarrow.RecordBatch
  writers.py        Writer + the seven format writers        <- extension point
  paths.py          repo root -> data/test_datasets/, plus human_size
  manifest.py       manifest.json (the record) -> MANIFEST.md (the render)
  runner.py         schema × format × scale -> files + manifest entries
  profiles.py       sample / small / medium / large
  parquet_footer.py footer-statistics rewrites used by corpus parquet_large
  corpus/           seeded corpora written by mockdata corpus <family>
  cli.py            python -m mockdata
```

Two rules carry the design.

### Everything streams as Arrow record batches

Generators yield batches and writers consume them one at a time. Memory is bounded by the batch and does not grow with the row count.

The batch is sized in cells, about 2,000,000, and not in rows. Otherwise a 200-column schema would take twenty-five times the memory of an 8-column one at the same row count.

### Values depend on the seed, the schema and the column name

Each column draws from its own random generator, keyed by name and not by position. Adding, removing or reordering a column leaves the values of every other column unchanged, except in a file of more than one batch, where a new column count can change the batch size. The same request gives the same bytes. `tests/test_samples.py` relies on this to check the committed corpus against its own generator on any machine. See [Determinism](../../docs/engineering/mock-data.md#determinism) for the conditions.

## Adding things

### A column type

```python
from dataclasses import dataclass
from typing import ClassVar

import pyarrow as pa
from mockdata.columns import COLUMNS, ColumnSpec

@COLUMNS.register("ipv4")
@dataclass(frozen=True)
class IPv4Column(ColumnSpec):
    private: bool = False

    kind: ClassVar[str] = "ipv4"

    def arrow_type(self):
        return pa.string()

    def values(self, rng, n, offset):
        first = rng.integers(0, 256, n) if not self.private else 10
        rest = rng.integers(0, 256, size=(n, 3))
        return [f"{first if self.private else first[i]}." + ".".join(map(str, rest[i]))
                for i in range(n)]
```

`kind` repeats the registered name; the manifest and the JSON form of the schema use it. The base class supplies null masking, casting, batching, the manifest description and the JSON form of the column. `values()` is called once per batch with `n` rows and the absolute row index of the batch, which a sequential or monotonic column needs.

Draw with NumPy over the whole batch. At ten million rows a per-row Python loop takes minutes instead of seconds.

- A column's `null_pct` is applied after the draw, so it does not change the distribution.
- `low` and `high` clamp a draw that is not uniform.

### A schema

```python
from mockdata.columns import FloatColumn, SequentialColumn
from mockdata.schemas import SCHEMAS, DatasetSpec

@SCHEMAS.register("invoices")
def invoices() -> DatasetSpec:
    return DatasetSpec(
        name="invoices",
        description="One row per invoice line. Shown in MANIFEST.md verbatim.",
        columns=(SequentialColumn("line_id", start=1), FloatColumn("amount", low=0, high=1e4)),
        formats=None,   # or frozenset({"json", "jsonl", "parquet"}) to restrict
    )
```

`formats` restricts a schema to the formats that can hold it. The `nested` schema uses it, because a flattened CSV would not match its own manifest entry. A format outside the list is reported as a skip, with the reason.

After changing a schema or a column type, run `mockdata samples` and commit the result. `tests/test_samples.py` fails until the committed corpus matches.

A schema can also come from a `.json` or `.yaml` file, without any Python. A `.yaml` file needs the `yaml` extra:

```sh
uv run --project tools/mockdata python -m mockdata generate --spec my_schema.json --rows 5000
```

`mockdata list --json` prints every built-in schema in exactly that format, so the quickest way to write one is to copy one.

A schema name and the value of `--profile-dir` become parts of file paths, so each must be one path component. It must not be `.` or `..`, and must not contain `/`, `\`, `:` or a NUL character. A schema name must not be empty; an empty `--profile-dir` selects the default directory, which is the profile name or `custom`.

### A format

Subclass `Writer` and register it with `WRITERS.register`. Declare `extension`, `supports_nested`, `supports_compression` and any `max_rows` the format imposes, and consume the batch iterator. The runner takes care of paths, directories, skipping and the manifest.

A writer that works row by row converts a small window of rows at a time. A whole batch of Python objects would break the memory bound.

### A corpus family

See [Adding a family](../../docs/engineering/mock-data.md#adding-a-family).

## Output details

### Reproducible bytes

These choices keep the output reproducible:

- Column seeds use CRC32, not Python's randomized `hash()`.
- UUIDs come from the seeded generator, not from `uuid.uuid4()`.
- The batch size comes from the schema width, and no option changes it.
- Each workbook has a fixed creation date.
- The standard library JSON path writes raw UTF-8, as `orjson` does.

The committed Parquet and XLSX samples are compared by content, because their bytes depend on the library version and, for XLSX, on the platform.

### Decimals

A `decimal128` value is stored as follows:

| Format | Stored as | Reason |
|---|---|---|
| JSON, JSONL | a string | The type exists for values that no binary float holds, and common JSON readers take an unquoted `0.2500` as a float64 |
| CSV, TSV, TXT | the digits, unquoted | |
| Parquet | a native decimal | `store_decimal_as_integer` gives precision 5, 18 and 38 the INT32, INT64 and byte-array encodings |
| XLSX | a float | Excel has no exact type to store it in |

Decimals are drawn as int64 and widened to little-endian decimal128, with no per-row loop. A non-uniform draw is clipped twice: first to the int64 range that a float64 can hold, so that the cast cannot wrap, then exactly to the declared bounds as integers.
