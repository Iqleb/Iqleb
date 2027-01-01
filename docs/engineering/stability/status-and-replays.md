# Status, damage replay and producer replay

Part of [When the readers are stable](../stability.md). This page records the current value of each exit criterion. It also describes the damage replay, which looks for damaged files that convert with different values, and the producer replay, which checks that files from real writers still convert.

## Status

`n/a` means not measured.

| # | Criterion | Value | Recorded on | Source |
|---|---|---|---|---|
| 1 | merged reader pull requests in 30 days / days since the last reader-format P0, P1 or P2 | n/a / 12 (the criterion needs 30; not met) | 2026-11-04 | [Issue counts](#issue-counts) |
| 2 | hostile replay Linux | n/a | n/a | n/a |
| 2 | hostile replay Windows | 59 of 59 passed (met for the cases of that date; the table now has 95) | 2026-11-23 | `cargo xtask hostile-replay`, Windows 11 Home 10.0.26300; see [Windows run](hostile-replay.md#windows-run) |
| 3 | conformance corpus files same as baseline | n/a of 1,032 | n/a | n/a |
| 4 | fuzz smoke 60 min per target / 8 h run per target | n/a | n/a | n/a |
| 5 | mutation sweep survivors unexplained | n/a | n/a | n/a |
| 6 | allocation-lint allowlist count | 163 (core 133, iqleb-image 30); ceiling 160, not met | 2026-12-30 | `cargo xtask alloc-lint --summary` |
| 7 | open P3 / open P2 reader bugs | 126 / 26 (all open issues, not filtered to readers, so an upper bound; not shown as met) | 2026-11-04 | [Issue counts](#issue-counts) |
| 8 | damage replay value changes at seed S | 196 at seed 1, budget 300; all classified; not met | 2026-11-10 | [Damage replay status](#damage-replay-status) |
| 9 | producer replay failures / known refusals / skipped | n/a | n/a | n/a |

### Issue counts

The values of criteria 1 and 7 come from one run of `node scripts/ci/issue-yield.mjs --issues <export> --now 2026-11-04T06:00:00Z`. The export held 1,722 issues: all those created from 2026-10-05 to 2026-11-04, and every open issue with a `[P2]` or `[P3]` title.

The run printed `open now: P1 0, P2 26, P3 126, P4 107, none 144`. The P4 and none counts are partial, because the export holds such an issue only when it was created in the 30 days. The 12 days of criterion 1 were counted from P1 and P2 issues only; the script also counts P0. The number of merged reader pull requests was not measured.

## Damage replay

```text
cargo xtask damage-replay [--format <name>] [--budget <N>] [--seed <S>] [--exe <path>]
                          [--fixtures <dir>] [--accepted <file>] [--emit-accepted]
```

This command checks the one outcome that the other gates do not: a damaged file that converts with different values.

### How files are damaged

The replay uses every valid fixture of at most 64 KiB under `core/tests/fixtures`, or under the folder given by `--fixtures`, with the extension `orc`, `parquet`, `arrow`, `dta`, `xpt`, `xlsx`, `xlsb`, `xls` or `ods`. `--format` limits it to one of them.

1. It converts each fixture to CSV with the built CLI. The result is the baseline. A file whose baseline does not convert is skipped and counted.
2. It flips one bit at a time, at offsets drawn from the first 4 KiB, the last 4 KiB and the structure region of the format. That region is the footer of ORC, Parquet and Arrow, and the central directory of the ZIP formats (`xlsx`, `xlsb` and `ods`). The other formats have none.
3. It converts each damaged copy and compares the result with the baseline.

At most `--budget` flips (default 2000) are made per file. A shuffle seeded from `--seed` and the fixture path chooses them with a private generator, so the plan for a file does not change when another fixture is added. Without `--seed`, the seed comes from the clock.

### Results

Each mutation has one of these results:

| Result | Meaning | Fails the command |
|---|---|---|
| refused | exit 1 with an `errorKind` in the `--json` summary that the CLI prints | no |
| identical | the output equals the baseline | no |
| allowed | the output differs, and the offset lies in a derived value range | no |
| timeout | the conversion took longer than 5 s; counted without offsets, because resource defects belong to the hostile replay and the fuzz targets | no |
| value change | the output differs outside every value range | yes |
| failed | any other exit: a code other than 0 and 1, a signal, or exit 1 without an `errorKind`; also a damaged copy that could not be written | yes |

The CLI catches a panic at its entry point and exits 1 with no `errorKind`, so a reader panic shows as failed.

A value change prints `VALUE CHANGE <file> offset <n> bit <b>` and the first differing row. A failure prints `FAILED <file> offset <n> bit <b>`. A value change is a correctness finding and is reported neutrally as an issue with the file and offset.

The last lines give the plan digest (the offsets chosen), the verdict digest and the number of value changes at the seed. The same seed gives the same plan digest for the same fixtures and budget. Exit criterion 8 is "0 value changes per format at seed S", with S recorded.

### Value ranges

A flipped bit inside free text or an uncompressed value changes that value by definition. The replay therefore derives the value ranges of each fixture from the structure of the file at run time. `--emit-accepted` prints them without running the replay.

`--accepted <file>` replaces the derived ranges with a list, one entry per line:

```text
<fixture path under core/tests/fixtures> <first>-<last> <reason>
```

The offsets are inclusive and decimal. The reason is an issue number or proof that the range lies inside a data value. An empty file reports every value change. [Damage replay value changes](../damage-replay-value-changes.md) describes the ranges of each format.

### Damage replay status

Criterion 8 is not met. `cargo xtask damage-replay --seed 1 --budget 300` gave 196 value changes, recorded on 2026-11-10 with the formats measured on different builds, so no single digest covers the total. A budget of 300 is a smaller sample than the default of 2,000 that the criterion uses, but one value change is enough to fail it:

| Format | Value changes at seed 1 |
|---|---|
| orc | 95 |
| xls | 74 |
| arrow | 8 |
| dta | 8 |
| xpt | 6 |
| parquet | 5 |
| xlsx, xlsb, ods | 0 |

Every value change of seeds 1 to 12 (budget 300) is classified, but classified is not zero changes. A further seed finds more offsets of the same classes, so "0 at seed S" cannot be met by classification alone. The formats xlsx, xlsb and ods report 0 at every one of these seeds. No mutation of seeds 5 to 12 failed.

The classes, the counts per seed and the reason for each inherent class are in [Damage replay value changes](../damage-replay-value-changes.md#seeds-2-to-12-budget-300).

## Producer replay

```text
cargo xtask producer-replay [--producer <name>] [--require-all] [--exe <path>]
                            [--python <path>] [--expected <file>]
```

This command checks that Iqleb still converts what real writers produce. The hostile and damage replays measure refusals of bad input. This one measures refusals of good input: a fix that tightens a guard can refuse a valid class of files that converted before.

It runs on Linux and macOS. On other platforms it prints `SKIP` with the reason.

### Generated files

`tools/mockdata/mockdata/corpus/producers.py`, the `producers` family of `python -m mockdata corpus`, writes the files at run time from a seed. Each (producer, format) combination has a small file, and many also have a large but ordinary one. Only installed producers write files. Nothing is committed: the files go to a scratch folder and are deleted.

| Producer | Files |
|---|---|
| LibreOffice headless | `ods`, `xlsx` and `docx`; `csv` and plain-text `txt` in Windows-1252 and Windows-1256; tagged, untagged and Calc `pdf` |
| pyarrow | Arrow IPC with zstd, LZ4 and no compression, where a large file is one batch of 40 million rows; Parquet with snappy and zstd |
| reportlab, fpdf2 and WeasyPrint | `pdf` text, and a `pdf` table beside a text line |
| headless Chromium, print to PDF | `pdf` prose with the kerned word `AVATAR` and a bordered table of short cells: 8 rows in the small file, 200 rows beside 400 paragraphs in the large one |
| Pillow | `png`, `jpg`, `gif`, `tif` and a 48 MP `gif` |
| tifffile | TIFF with one strip (30 MP 16-bit and 64 MP 8-bit) or 16-row strips (36 MP 16-bit), and lossless JPEG pages |

The lossless JPEG pages are written with `compression='jpeg', compressionargs={'lossless': True}`: gray 8-bit, RGB 8-bit in strips and in tiles, and RGB 12-bit. The RGB pages are tagged YCbCr with 2x2 subsampling, as tifffile writes them.

### Installing the producers

```sh
pip install pyarrow numpy pillow pyorc reportlab fpdf2 weasyprint tifffile imagecodecs
```

- `--python` names the interpreter (default `python3`).
- pyorc writes no file here, but `python -m mockdata corpus` loads every corpus family at start and the ORC families import it.
- tifffile counts as installed only with `imagecodecs`.
- LibreOffice is the `soffice` on `PATH`.
- Chromium is the first of `chromium`, `chromium-browser` and `google-chrome` on `PATH`, for example Chrome for Testing from `npx playwright install chromium`.

Chromium runs as `--headless --print-to-pdf` under `TZ=UTC`. Its two dates (`/CreationDate` and `/ModDate`) are the only bytes that change between runs. They are replaced in place with 2000-01-01 at the same length, so the offsets in the file stay valid.

### The list of pairs

`scripts/corpus/producers.expected.json` is the single list of pairs. Each pair has these fields:

| Field | Meaning |
|---|---|
| `producer`, `version` | the producer and the version the pair was recorded with |
| `format`, `size` | the file extension and the size class |
| `to` | the output formats to convert to |
| `expect` | `converts`, or `refused` with the number of the tracking issue in `issue` |
| `budget_mb` | optional value of `IQLEB_MEMORY_BUDGET_MB`, default 4096 |
| `max_rss_mb` | optional bound on the peak resident size, default 128 MiB |
| `max_ms` | optional bound on the time, default 20,000 |
| `values` | `true` when the cell values are compared |

The seed is in the same file, so the files of every producer except LibreOffice do not change between runs on one producer version. A test in `tools/mockdata/tests/test_corpus_producers.py` fails when the Python pair list and the JSON file differ.

### Verdicts

Each file is converted to every listed output with the built release CLI under an address-space cap of 8 GiB, measured as the hostile replay measures it. The table prints `producer / format / size / to / result / rss MiB / ms / verdict`:

| Verdict | Meaning |
|---|---|
| `PASS` | the file converts within its bounds |
| `FAIL refused: <outcome>` | a file expected to convert is refused, or ends with a signal or without an `errorKind` |
| `FAIL peak RSS ...` or `FAIL ... ms over ... ms` | a file expected to convert is over its bound for the peak resident size or the time |
| `KNOWN REFUSAL #<n>` | a pair recorded as refused is refused |
| `FAIL now converts` | a pair recorded as refused converts; the fix marks the pair as `converts` and drops its issue number |
| `FAIL crashed: <outcome>` | a pair recorded as refused ends with a signal or without an `errorKind` |
| `SKIPPED (not installed)` | the producer is missing; the command fails only under `--require-all` |

A generated file that the JSON file does not list is a failure too.

Every file from a producer that Iqleb refuses is a finding. Each distinct cause, not each file, gets one neutral issue, and the pair is recorded in the JSON file with `refused` and the issue number.

### Cell values of the Calc workbooks

Four pairs have `"values": true`: the small and large `ods` and `xlsx` workbooks of LibreOffice Calc. For them the generator also writes `<pair>.values.csv`, the text LibreOffice was given, and the replay compares every cell of the converted CSV with it. A changed, missing or extra cell is a `FAIL` that names the producer, the format and the cell. The CSV and text files LibreOffice saves are not compared.

A difference that the producer itself causes is accepted by a rule under `cell_rules` in the JSON file, listed per producer with its reason. The only rule is `number-by-value`: Calc stores a typed number, so `1.370` is written back as `1.37`.

### Digest and duration

The first line prints the seed and the family digest of the generated bytes. The final line counts passes, failures, known refusals and skipped pairs.

The digest repeats for one seed and one set of producer versions, except for the LibreOffice files. The ten `ods`, `xlsx`, `docx` and `pdf` files of LibreOffice embed their creation date, and two runs of one seed differ in them and in nothing else. The digest therefore repeats only for a run of another producer, chosen with `--producer` or `IQLEB_PRODUCERS`.

A run took 52 s on a 4-CPU machine: 33 s to generate and 19 s to convert, with disk space for about 900 MB of files. The release build comes on top. The replay is a local check; see [Current Actions status](../../ci.md#current-actions-status).
