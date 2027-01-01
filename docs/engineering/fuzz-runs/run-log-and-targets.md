# Fuzz run log and target notes

This page records the fuzz runs, explains how to read them, and describes what each target drives. It is part of the [fuzz runs log](../fuzz-runs.md).

## Run log

Each row records one run. It covers one target, except in two rows whose Target column names several. The columns:

- Date: when the run started (YYYY-MM-DD).
- Tier: `local`, weekly, campaign, ad hoc or PR, with the time budget. PR rows are 60 s runs on a proposed change.
- Execs: total executions (from `-print_final_stats`).
- Exec/s: executions per second.
- Cov: libFuzzer's edge-coverage count (the `cov:` value).
- Near-miss: recovered panics that the run reported, with their source locations in the notes. An entry means that a guard is load-bearing. A new location means that the upstream crate changed.
- Crash/OOM: any new crash or OOM. A dash means none.

A dash in another column means that the value was not recorded. Details of a run are in the [notes](#notes-on-the-runs) under its date.

| Date | Target | Tier | Execs | Exec/s | Cov | Near-miss | Crash/OOM |
|---|---|---|---:|---:|---:|---|---|
| 2026-08-05 | `parquet_page_header` | PR (60 s) | 3,855,125 | 70,093 | — | — | Crash: integer overflow |
| 2026-08-05 | `parquet_read` | PR (60 s) | 249,924 | 5,680 | — | — | OOM |
| 2026-08-05 | All nine targets of that date | PR (60 s) | — | — | — | — | — |
| 2026-08-14 | `nested_json` and three others | Ad hoc (90 s, local Windows) | 10,294 | 113 | — | — | Stack overflow in `nested_json` |
| 2026-08-18 | `sqlite_read` | Ad hoc (Linux Docker) | 1,000 | — | 1,115 | — | Panic |
| 2026-08-19 | `sqlite_read` | PR (60 s, Linux Docker) | 85,017 | 1,393 | 1,222 | — | — |
| 2026-10-19 | `xlsx_read` | Local (180 s) | 14,079 | 77 | 14,561 | — | — |
| 2026-10-19 | `xls_read` | Local (180 s) | 7,613 | 41 | 9,842 | — | — |
| 2026-10-19 | `xlsb_read` | Local (180 s) | 27,711 | 153 | 10,183 | — | — |
| 2026-10-19 | `ods_read` | Local (180 s) | 33,066 | 182 | 9,725 | — | — |
| 2026-10-19 | `avro_read` | Local (180 s) | 44,636 | 246 | 12,393 | — | — |
| 2026-10-19 | `pdf_to_docx` | Local (180 s) | 15,756 | 87 | 13,114 | — | — |
| 2026-10-19 | `docx_import` | Local (180 s) | 65,845 | 363 | 10,115 | — | — |
| 2026-10-19 | `markdown_import` | Local (180 s) | 10,645 | 58 | 12,329 | — | — |
| 2026-10-19 | `image_decode` | Local (180 s) | 23,162 | 127 | 19,899 | — | — |
| 2026-10-27 | `srt_read` | Local (300 s) | 79,581 | — | 2,462 | — | — |
| 2026-10-27 | `vtt_read` | Local (300 s) | 123,190 | — | 2,538 | — | — |
| 2026-11-25 | `image_pdf`, first run | Campaign (600 s, local Linux) | 271,056 | 451 | 17,329 | One in the JPEG decoder | — |
| 2026-11-25 | `image_pdf`, second run | Campaign (600 s, local Linux) | 215,149 | 357 | 16,578 | The same one and two new ones | — |
| 2026-11-27 | `image_decode`, stable mutation loop | Ad hoc (local Linux, AVX2) | — | — | — | The two of the second `image_pdf` run | — |
| 2026-11-27 | `jsonl_read` | Campaign (600 s, local Linux) | 411,851 | 685 | 8,104 | — | — |
| 2026-11-27 | `text_document` | Campaign (600 s, local Linux) | 165,215 | 274 | 11,147 | — | — |
| 2026-11-27 | `slide_render` | Campaign (600 s, local Linux) | 421,518 | 701 | 26,355 | — | — |
| 2026-11-27 | `pdf_tables` | Campaign (600 s, local Linux) | 405,456 | 674 | 14,739 | — | — |
| 2026-11-27 | `comic_pdf` | Campaign (600 s, local Linux) | 591,101 | 983 | 8,446 | — | — |
| 2026-12-24 | `addon_protocol` | Campaign (1800 s, local Linux) | 20,961,006 | 11,638 | 1,892 | — | — |
| 2026-12-24 | `addon_manifest` | Campaign (1800 s, local Linux) | 24,775,861 | 13,756 | 2,731 | — | — |
| 2026-12-24 | `addon_output` | Campaign (1800 s, local Linux) | 4,133,073 | 2,294 | 16,416 | — | — |
| 2026-12-29 | `svg_pdf` | Campaign (600 s, local Linux) | 92,366 | 153 | 20,313 | — | — |

Runs of `svg_decode` are in its [target note](#svg_decode). Campaigns on other targets are in [`fuzz-campaigns.md`](../fuzz-campaigns.md), and the run of all 99 targets on 2026-11-24 is in the [release-candidate evidence](release-candidate-evidence.md#candidate-run-of-2026-11-24).

### Notes on the runs

#### 2026-08-05: Parquet targets

`parquet_page_header` found a crash (`f03848…`) in 60 s. The sum of the v2 level lengths, `def + rep`, overflowed an i32 when `rep` was `i32::MIN`. The sum is computed in i64. The minimized input is the committed seed `v2_levels_sum_overflow` and is refused cleanly.

`parquet_read` ran out of memory (`5f1be81d…`) on a footer in which field 4 of `FileMetaData` (`row_groups`) is declared as `i08` on the wire:

- The generated decoder reads a list as soon as it sees field id 4, whatever the wire type. The header byte became a count of 37.6 million `RowGroup` entries, which led to a `Vec::with_capacity` of several gigabytes and an allocator abort.
- A walk that follows only the wire types skips the `i08` value, and the desync nets to zero. A check that the footer is consumed exactly therefore passes it.
- For this reason the footer walk is driven by the IDL (the `Idl` tables of `parquet_guard`). The input is the committed seed `footer_field4_i08_oom`.
- The Parquet dictionary made this class reachable in 60 s.

With the IDL-driven walk in place, all nine targets, including `parquet_read`, completed their 60 s runs cleanly in a job of 18 min 56 s.

#### 2026-08-14: `nested_json` and three others

`zip_expansion`, `excel_dimensions`, `nested_json` and `parquet_read` ran for 90 s each on Windows.

- `zip_expansion` and `excel_dimensions` were clean.
- `parquet_read` reported a "deadly signal" in the Thrift decoder. It is a harness artifact and not a product defect. ASan and libFuzzer on Windows intercept a recovered panic as a crash, even though `guarded()` converts it to a clean `IqlebError` outside the fuzz binary. A test on the stable toolchain confirmed this.
- `nested_json` found a real defect. Mutations of the `deep_arrays` and `deep_objects` seeds past about 124 nesting levels overflowed the stack inside `infer_value_type` and `merge_types` (`read/json/infer.rs`).

`catch_unwind` cannot recover from a stack overflow as it can from a panic, so an overflow ends the process. `MAX_INFERENCE_DEPTH` prevents it. The limit is 32. A limit of 64, which matches `parquet_guard::MAX_SKIP_DEPTH`, is too high: Arrow's own JSON decoder has no depth guard and was measured to overflow the stack at 59 levels. Past the limit, inference reports `None` or `Unrepresentable`, which gives the same text fallback as a genuine conflict of shapes.

The case is not a corpus seed. The test `a_deeply_nested_json_value_past_the_crash_floor_converts_instead_of_overflowing_the_stack` (`core/tests/malformed_inputs/nesting_depth.rs`) builds the minimized input inline. With the limit removed, the test reproduces `STATUS_STACK_OVERFLOW`.

#### 2026-08-18 and 2026-08-19: `sqlite_read`

A valid database mutated to carry a column name that is not UTF-8 reached `rusqlite::Statement::column_names`, whose UTF-8 conversion panics. `read::sqlite` therefore gets the visible columns of `SELECT *` through `pragma_table_xinfo(?)`, where `row.get::<_, String>` returns a normal conversion error and does not unwind. A regression test on the stable toolchain constructs the same hostile schema, and `invalid_utf8_column_name` is a committed seed.

The run of 2026-08-19 started from the three committed seeds, with the cleanup of sidecar files for each input enabled. Peak RSS was 449 MiB. It added 213 new units to the temporary corpus, with no crash, OOM or recovered panic.

#### 2026-10-19: nine full-read targets

This was the first run of these targets, with `cargo xtask fuzz-smoke`. The input was the committed seeds plus the cached conformance files. The conversion budget was 256 MiB and the RSS limit 2048 MiB. There was no crash, OOM, timeout or stack overflow. At 180 s per target it is not a 600 s campaign.

#### 2026-10-27: `srt_read` and `vtt_read`

This was the first run of both targets, with `cargo xtask fuzz-smoke --per-target-seconds 300 --targets srt_read,vtt_read`, nightly 1.101 and cargo-fuzz 0.13.2.

#### 2026-11-25: `image_pdf`

Both campaigns used this command from `core/`, with `rustc 1.102.0-nightly (739adecd4 2026-11-24)`, `cargo-fuzz 0.13.2`, the default AddressSanitizer of cargo-fuzz and 4 CPUs:

```sh
cargo +nightly fuzz run image_pdf <temp corpus> -- -max_total_time=600 -rss_limit_mb=2048 -timeout=20 -max_len=262144 -print_final_stats=1
```

Each started from a fresh temporary copy of the 20 `core/fuzz/corpus/image_decode` seeds, which are built from the repository image fixtures. Nothing was written to `core/fuzz/corpus`. Both ran their full 600 s with no crash, OOM, timeout or stack overflow.

| Run | New units | Peak RSS | Coverage at start |
|---|---:|---:|---:|
| First | 6,306 | 606 MiB | 9,355 |
| Second | 5,324 | 754 MiB | 9,343 |

The target picks an image format by its magic bytes and converts the file to PDF through `convert_with_resources`. In the second campaign it also asserted that every successful conversion wrote a file that starts with `%PDF-`. The first campaign ran without that assertion.

The near-misses are in zune-jpeg 0.5.15, and each was recovered as a refusal of a damaged file:

- Both campaigns reached a slice index in the scalar IDCT during start-up, from the committed seed `hostile_jpeg_decoder_panic`. `core/tests/image_decoder_panic.rs` pins it.
- The second campaign also reached two locations in the AVX2 IDCT (`Option::unwrap` on `None`).

#### 2026-11-27: reproduction of the AVX2 near-misses

The two AVX2 locations were reproduced without a nightly toolchain. A temporary stable binary fed random byte mutations of the committed JPEG `image_decode` seeds to `iqleb_core::fuzz::image_decode` and recorded each new location of a recovered panic. The locations are in the file `avx2.rs` of the `idct` module:

- line 156, the store of the shortcut for all-zero AC entries
- line 246, the `permute_store` of the full transform

`core/tests/image_decoder_panic.rs` pins both inputs. On a host with AVX2 it requires the refusal as a damaged file. Elsewhere it accepts a conversion or that refusal, because the result depends on the IDCT:

- With the SIMD code of zune-jpeg compiled out, the full-transform input decodes, and the shortcut input panics in the scalar IDCT.
- The NEON IDCT writes an out-of-range row to a scratch buffer and does not panic.

No seed was added to `core/fuzz/corpus`.

#### 2026-11-27: five conversion targets

`jsonl_read`, `text_document`, `slide_render`, `pdf_tables` and `comic_pdf` used the same command and limits as `image_pdf`, with `rustc 1.102.0-nightly (6c709eb42 2026-11-25)`, `cargo-fuzz 0.13.2`, the default AddressSanitizer of cargo-fuzz and 4 CPUs, three targets at a time. Each started from a temporary copy of its committed seeds, and nothing was written to `core/fuzz/corpus`. Each ran its full 600 s with no crash, OOM, timeout or stack overflow.

| Target | Conversion | New units | Peak RSS |
|---|---|---:|---:|
| `jsonl_read` | JSONL to CSV through `convert_with_resources` | 6,778 | 438 MiB |
| `text_document` | `.txt` to DOCX, Markdown, HTML, EPUB or ODT, picked by the last byte of the input | 3,728 | 529 MiB |
| `slide_render` | PPTX or ODP to PNG, JPG or PDF, picked by the length of the input | 1,491 | 649 MiB |
| `pdf_tables` | Tables of a PDF to XLSX, CSV, TSV, PSV, JSON, JSONL, Parquet, Arrow or ODS, picked by the last byte of the input | 7,348 | 495 MiB |
| `comic_pdf` | Comic archive to PDF, read as `.cb7` when the input starts with the 7z signature | 2,037 | 546 MiB |

The seeds of `comic_pdf` include three CB7 archives of page images. For the other four targets this was the first campaign.

#### 2026-12-24: add-on targets

This was the first campaign of the three targets, each for its full 1,800 s, with no crash, OOM, timeout or stack overflow:

```sh
cargo xtask fuzz-smoke --per-target-seconds 1800 --targets addon_protocol,addon_manifest,addon_output
```

| Target | What it drives | Committed seeds | New units |
|---|---|---:|---:|
| `addon_protocol` | The message reader and the order of messages | 43 | 26,158 |
| `addon_manifest` | The reader of `addon.json` | 35 | 27,649 |
| `addon_output` | The checks on a finished output file | 19 | 11,597 |

#### 2026-12-29: `svg_pdf`

The run started from the 32 committed seeds and ran its full 600 s with 0 crashes and 2,191 new units. It is a run on fixed code: an earlier campaign of this target, which is not in the table, led to a fix.

```sh
cargo xtask fuzz-smoke --per-target-seconds 600 --targets svg_pdf --seeds fixtures
```

### A note on overflow-checks

cargo-fuzz builds with overflow checks on. An overflow in the Parquet page-header walk therefore panics in the fuzz binary ("attempt to add with overflow", then a deadly signal), while the same code in a plain release build would wrap silently.

The walk is meant to be free of panics by construction. An overflow crash in `parquet_page_header` is therefore a defect in Iqleb's own walk, not an upstream near-miss. Fix the arithmetic and do not guard the shim. The seed `v2_levels_sum_overflow` comes from such a defect.

### Plateau detection

After two consecutive runs at the same tier, the near-miss set and the coverage should be stable: coverage within 1%, and no new locations.

- If they are stable, the budget of the tier is sufficient for its signal class.
- If coverage climbs or new near-miss locations appear, extend the budget or add a corpus seed that the fuzzer can build from.

### Seed refreshes

When a new guard lands or a crash class is closed, the committed seeds that pinned the old class may no longer be useful. They reproduce a clean error that the walk catches, and the fuzzer spends time on discovering it again.

To refresh the corpus, run a long campaign, pick the seeds that reach new coverage, and commit only those. Never commit a seed whose panic escapes the guards. A seed whose panic a guard recovers may be committed, because it pins that guard; see [Which crash inputs belong in the corpus](../../../core/fuzz/README.md#which-crash-inputs-belong-in-the-corpus).

## Target notes

### `sqlite_read`

Drives one arbitrary file through the production SQLite path: Iqleb's magic check, SQLite's read-only open, the listing of ordinary tables, identifier quoting, the storage-class probe of the whole table and the row drain on a worker thread.

A small valid seed with quoted identifiers keeps the target past the header and schema checks. Malformed seeds keep the refusal paths covered. Live WAL behavior is a stateful scenario with several files, so `core/tests/sqlite_database_files.rs` covers it.

### `msgpack_read`, `bson_read` and `cbor_read`

Each drives one arbitrary file through the production reader of its format, with a complete schema scan and a full drain of every batch. The corpus holds well-formed files in every accepted shape and type, and one seed for each refusal:

- a length prefix of four billion
- a string or binary value declared past the end of the file
- recursion thousands of levels deep
- a key that is not a string, and a repeated key
- an unsupported extension, tag or element type
- a nested BSON document that overruns its parent
- truncated files

Campaign results are in [`fuzz-campaigns.md`](../fuzz-campaigns.md). The seeds replay on the stable toolchain in `core/tests/malformed_inputs`.

### `arrow_ipc_read`

Drives one arbitrary file through the Arrow IPC route: the pre-flight of the footer and messages, the construction of `FileReader` and the complete batch drain.

The seeds are a valid file and crafted headers: an oversized block body, an oversized compressed length, billions of null rows and an out-of-range schema enum. The stable replay in `core/tests/malformed_inputs/fuzz_seeds.rs` checks that each malformed seed returns a clean error. Campaign results are in [`fuzz-campaigns.md`](../fuzz-campaigns.md).

### `orc_read`

Drives one arbitrary file through Iqleb's read-only ORC route: tail and postscript parsing, metadata and schema validation, decoding of the selected stripes, and the complete path that drains and renders the batches.

The target starts from a small Apache ORC example, imported through the pinned `orc-rust` integration fixtures. Mutations therefore reach the compressed metadata and the nested-value paths, and not only the refusal of a wrong file signature. A seed that holds only the magic bytes covers the shortest malformed tail. The stable replay in `core/tests/malformed_inputs/fuzz_seeds.rs` checks both the valid read and the clean errors on malformed input, outside the nightly ASan harness.

### `parquet_read`

This is the densest binary attack surface: every type, row count, page offset and dictionary size comes from the metadata of the file itself. No workflow starts the fuzzer. The normal test run replays the committed seeds, and the longer tiers find coordinated mutations that a short run cannot.

The pre-flight (`check_page_headers`) refuses page headers whose declared sizes, types, value counts or level lengths are physically impossible within the column chunk. The target also runs what follows the pre-flight: page decompression, level decoding, the value encodings and the footer walk.

The committed dictionary `core/fuzz/dict/parquet.dict` holds Parquet field ids and types, and is passed to libFuzzer with `-dict`. It contains the compact-protocol header bytes of the hazardous `PageHeader` and `DataPageHeaderV2` fields. Mutations are therefore more likely to land on field boundaries than in the middle of a varint.

### `parquet_page_header`

Feeds arbitrary bytes directly to the page-header walk (`read_page_header` and `validate_page`), without building a full `.parquet` file. It finds parse panics and errors at the validation boundaries within seconds, before `parquet_read` would reach the same paths through a mutation of a whole file. `excel_dimensions` complements the full `.xlsx` target `xlsx_read` in the same way.

### `image_header`

Covers the guard against decompression bombs in images. Like `parquet_page_header`, it reads the header only. The pre-flight is the code that decides, and decoding the pixels would spend the iteration budget on work that the pre-flight has already approved.

Before you read a failed run of this target, note two things:

- A `needs-memory` result is not a finding. Refusing a bomb is the success case of the target, and the corpus deliberately contains three PNG files that must always be refused. A finding is a panic, a hang, or an allocation that escapes the 512 MiB `max_alloc` ceiling.
- The EXIF path is the likeliest source of a crash. The dimension check is a multiplication, while `orientation()` walks a TIFF-in-JPEG structure with its own endianness marker, entry count and offsets.

### `srt_read` and `vtt_read`

Drive the caption readers through `convert_with_resources`, SRT to WebVTT and WebVTT to SRT. The reader, the markup parser, both writers and the fidelity report therefore all run.

The seeds are 19 files for `srt_read` and 18 for `vtt_read`: right-to-left text, CJK, byte order marks, mixed line endings, odd timings, unterminated markup, UTF-16 and invalid UTF-8. `vtt_read` also takes the 11 pinned WebVTT signature files of the conformance corpus. The first run is in the [run log](#run-log).

### `ass_read`, `lrc_read`, `ttml_read`, `sbv_read` and `microdvd_read`

These targets drive the other caption readers:

| Target | Conversion | Committed seeds |
|---|---|---:|
| `ass_read` | ASS to SRT, and the same input as SSA to ASS | 13 |
| `lrc_read` | LRC to SRT | 14 |
| `ttml_read` | TTML to SRT | 10 |
| `sbv_read` | SBV to TTML | 10 |
| `microdvd_read` | MicroDVD (25 fps) to SRT | 13 |

Each reader has its own target, seed directory and budget, because a coverage-guided fuzzer works best with inputs of one grammar. A combined target can also hide a reader that never runs behind the success of the others. `microdvd_read` converts to SRT because the engine refuses MicroDVD to MicroDVD, so that route would never run the reader.

The seeds replay in the normal test run. Runs of all five targets for 1200 s (two jobs each, nightly with AddressSanitizer) are recorded in [`fuzz-campaigns.md`](../fuzz-campaigns.md) with their runs, coverage and outcome. All are clean.

### `svg_decode`

The target converts each input on a scoped thread with a 64 MiB stack, as described in [`core/fuzz/README.md`](../../../core/fuzz/README.md#full-read-targets). The recursive group conversion of `usvg` needs more than the 8 MiB main-thread stack of libFuzzer in an ASan build: the committed seed `svg_deep_nesting` overflows it at seed load.

The product is not affected. Without ASan the seed converts on a default 2 MiB libtest thread:

```sh
cargo test -p iqleb-core --features fuzzing --test fuzz_conversions every_committed_seed
```

Runs of 2026-11-25, with nightly cargo 1.102.0 (2026-11-21) and cargo-fuzz 0.13.2:

| Stack | Command | Result |
| --- | --- | --- |
| 8 MiB main thread | `cargo xtask fuzz-smoke --per-target-seconds 60 --targets svg_decode` | 32 seeds, runs 44, crashes 1 (stack-overflow); the saved input is the committed seed |
| 64 MiB thread | The same command | 32 seeds, runs 15,145, exec/s 248, new units 673, coverage 17,229, crashes 0 |
| 64 MiB thread | `cargo +nightly fuzz run svg_decode <copy of the seeds> -- -max_total_time=60 -rss_limit_mb=2048 -timeout=20` | `INITED` from 32 seeds, 12,705 executed units, 208 exec/s, 598 new units, peak RSS 656 MB, no crash |
