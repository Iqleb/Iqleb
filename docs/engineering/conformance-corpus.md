# Public conformance corpus

This page describes the public test files that the readers of Iqleb are tested against: where the files come from, how to fetch and replay them, and the recorded results. It also describes the generators of several committed fixtures.

Generated files alone do not show how a reader handles the output of other programs, so reader changes are also tested with files from public test suites. The corpus is pinned and fetched, never committed. No file in it is part of the product, and the product stays offline: the fetch script is a development tool that uses GitHub.

## Sources

`scripts/corpus/manifest.json` pins the corpus. Each source names a repository, a full 40-digit commit and the selected files, each with its size and SHA-256.

A file also has an `ext` field when Iqleb must see another extension than the file has. Arrow IPC `.stream` and `.arrow_file` files and fuzz test cases without an extension are staged as `.arrow` or `.parquet`.

The selection is 1,032 files, 39.6 MiB.

| id | repository | commit | license | files | size |
| --- | --- | --- | --- | ---: | ---: |
| `parquet-testing` | [apache/parquet-testing](https://github.com/apache/parquet-testing) | `3acde70509f990c4ddfe34bf3ab05890657e766c` | [Apache-2.0](https://github.com/apache/parquet-testing/blob/3acde70509f990c4ddfe34bf3ab05890657e766c/LICENSE.txt) | 134 | 3.6 MiB |
| `arrow-testing` | [apache/arrow-testing](https://github.com/apache/arrow-testing) | `9ff285c88565f0f6abc855918c6a342e70e4909c` | [Apache-2.0](https://github.com/apache/arrow-testing/blob/9ff285c88565f0f6abc855918c6a342e70e4909c/LICENSE.txt) | 142 | 2.6 MiB |
| `orc` | [apache/orc](https://github.com/apache/orc) | `2069271e06c92197c66def9d4a0214753ac9a3b8` | [Apache-2.0](https://github.com/apache/orc/blob/2069271e06c92197c66def9d4a0214753ac9a3b8/LICENSE) | 48 | 9.8 MiB |
| `avro` | [apache/avro](https://github.com/apache/avro) | `3a207fa6e87c535b95eafca4cf5a6ef524d77df2` | [Apache-2.0](https://github.com/apache/avro/blob/3a207fa6e87c535b95eafca4cf5a6ef524d77df2/LICENSE.txt) | 14 | 0.0 MiB |
| `calamine` | [tafia/calamine](https://github.com/tafia/calamine) | `39ebf5d851543e4f3dc5964baeadd383eb17a3ae` | [MIT](https://github.com/tafia/calamine/blob/39ebf5d851543e4f3dc5964baeadd383eb17a3ae/LICENSE.md) | 140 | 3.1 MiB |
| `poi` | [apache/poi](https://github.com/apache/poi) | `bf7c9b6a1490046517cbd8e1504e702a89be4bc9` | [Apache-2.0](https://github.com/apache/poi/blob/bf7c9b6a1490046517cbd8e1504e702a89be4bc9/LICENSE) | 152 | 7.3 MiB |
| `pngsuite` | [pnggroup/libpng](https://github.com/pnggroup/libpng) | `18ea3e9404a09f42d92f952a4c0d1dd3d688182a` | [PngSuite permissive license (Willem van Schaik) and libpng-2.0](https://github.com/pnggroup/libpng/blob/18ea3e9404a09f42d92f952a4c0d1dd3d688182a/LICENSE) | 122 | 0.1 MiB |
| `pillow` | [python-pillow/Pillow](https://github.com/python-pillow/Pillow) | `6085656229c7babd093b2b065141e9936fd3c261` | [MIT-CMU (HPND)](https://github.com/python-pillow/Pillow/blob/6085656229c7babd093b2b065141e9936fd3c261/LICENSE) | 114 | 2.0 MiB |
| `libjpeg-turbo` | [libjpeg-turbo/libjpeg-turbo](https://github.com/libjpeg-turbo/libjpeg-turbo) | `2fa570c514a4b0e70342ef8b32ce1cda21b85710` | [IJG, BSD-3-Clause and Zlib](https://github.com/libjpeg-turbo/libjpeg-turbo/blob/2fa570c514a4b0e70342ef8b32ce1cda21b85710/LICENSE.md) | 7 | 0.2 MiB |
| `libtiff` | [vadz/libtiff](https://github.com/vadz/libtiff) | `cda4b06914040aae5302b4da511ea266dad8a104` | [libtiff license (BSD-like)](https://github.com/vadz/libtiff/blob/cda4b06914040aae5302b4da511ea266dad8a104/COPYRIGHT) | 12 | 0.5 MiB |
| `pypdf-samples` | [py-pdf/sample-files](https://github.com/py-pdf/sample-files) | `02b8203bf416db3dbdb03438bc8278dfcb0555f3` | [MIT (repository); each sample's license is in its README](https://github.com/py-pdf/sample-files/blob/02b8203bf416db3dbdb03438bc8278dfcb0555f3/LICENSE) | 34 | 8.3 MiB |
| `pdfjs` | [mozilla/pdf.js](https://github.com/mozilla/pdf.js) | `d14111a91c7eedf52e3d6793c56cbe74a41462f3` | [Apache-2.0](https://github.com/mozilla/pdf.js/blob/d14111a91c7eedf52e3d6793c56cbe74a41462f3/LICENSE) | 55 | 1.5 MiB |
| `natural-earth-dbf` | [nvkelso/natural-earth-vector](https://github.com/nvkelso/natural-earth-vector) | `ca96624a56bd078437bca8184e78163e5039ad19` | [Public domain (Natural Earth terms of use)](https://github.com/nvkelso/natural-earth-vector/blob/ca96624a56bd078437bca8184e78163e5039ad19/LICENSE.md) | 4 | 0.4 MiB |
| `wpt-webvtt` | [web-platform-tests/wpt](https://github.com/web-platform-tests/wpt) | `ae3a0d80b8e627c70eb11390696b72787b8cbac5` | [BSD-3-Clause](https://github.com/web-platform-tests/wpt/blob/ae3a0d80b8e627c70eb11390696b72787b8cbac5/LICENSE.md) | 49 | 0.0 MiB |
| `google-fonts-ofl` | [google/fonts](https://github.com/google/fonts) | `6c1dbe27dcf7d817d4b62cec033ba77fa8e2a5ec` | [OFL-1.1](https://github.com/google/fonts/blob/6c1dbe27dcf7d817d4b62cec033ba77fa8e2a5ec/ofl/pressstart2p/OFL.txt) | 1 | 0.1 MiB |
| `fastavro` | [fastavro/fastavro](https://github.com/fastavro/fastavro) | `7abc3f8bb67439b325c0d7453ba2ea0ad18883ae` | [MIT (repository); Apache-2.0 (files copied from Apache Avro's tests)](https://github.com/fastavro/fastavro/blob/7abc3f8bb67439b325c0d7453ba2ea0ad18883ae/LICENSE) | 4 | 0.0 MiB |

### Licenses of the sources

- The suites of the Apache projects are under Apache-2.0, and the calamine suite is under MIT.
- `pngsuite` is the PngSuite of Willem van Schaik (free use for any purpose, see `contrib/pngsuite/PngSuite.LICENSE`) and the test PNGs of libpng.
- `pdfjs` and `pypdf-samples` collect third-party PDFs under the repository license shown. `py-pdf/sample-files` records the license of each sample in its README.
- The Apache POI and pdf.js test data may contain files donated under their own terms.

Files are downloaded to a contributor's machine for local testing only. This repository never redistributes them.

### Test sets that are not pinned

The manifest accepts only a commit of a GitHub repository, and the development tools download only from `github.com`, `raw.githubusercontent.com` and package registries. No hash of the following official test sets can therefore be fetched and verified. Substitutes cover their formats:

| Test set | Published at | Substitute |
| --- | --- | --- |
| The official libtiff pictures | GitLab and `download.osgeo.org` | 12 images of the GitHub mirror `vadz/libtiff` for TIFF |
| The test images of giflib | SourceForge | The 25 GIF images of Pillow |
| The ITU T.83 and IJG JPEG conformance streams | ITU (T.83) | The 7 test images of `libjpeg-turbo` for JPEG |

A GitHub mirror of any of these sets is a redistribution of files whose license this repository has not checked. Pinning a mirror needs a license decision by the maintainers. The T.83 streams are an ITU publication with no recorded redistribution license. The IJG test images shipped in `libjpeg-turbo` are the only conformance-grade JPEG streams in the corpus. The official libtiff repository is not on GitHub, and giflib has no GitHub mirror with test images.

## Fetch and replay the corpus

```sh
node scripts/corpus/fetch.mjs                 # default cache: $IQLEB_CORPUS_CACHE or the user cache dir
node scripts/corpus/fetch.mjs --verify        # hash the cache, no network
node scripts/corpus/fetch.mjs --list          # sources, commits, licenses, counts
node scripts/corpus/run.mjs --base-bin base/iqleb --head-bin head/iqleb --out corpus.md
node scripts/corpus/run.mjs --single head/iqleb
```

### How files are fetched

`fetch.mjs` downloads `https://raw.githubusercontent.com/<repo>/<commit>/<path>` with `curl`, writes to `<file>.part`, verifies the SHA-256 and renames the file.

- A file whose hash differs is refused and removed, and the script exits with code 1.
- An existing cache file with a wrong hash is replaced.
- A cache directory inside the repository is refused.

### How files are replayed

`run.mjs` copies each cached file to a fresh temporary directory. It runs `convert <file> --to <target> --output-dir <out> --json` for every target that `formats --json` allows for the file, and also `inspect <file> --json`. A file whose extension the binary does not read, such as a `.test` file, gives no case. Every run has standard input closed, a minimal environment and a time limit, 60 seconds by default. A run that exceeds the limit is stopped together with its process group.

### Compare two binaries

With `--base-bin` and `--head-bin`, both binaries run every case, and each case gets one class:

| class | meaning |
| --- | --- |
| `same` | same exit code, error kind, message, standard output and output-file hashes |
| `output changed` | same exit code and message, different standard output or output bytes |
| `exit code changed` | the exit codes differ |
| `message changed` | same exit code, different error kind or first error line |
| `crash or timeout` | either side ended on a signal, timed out, exited 101 or printed a panic |

Messages are normalized before the comparison:

- Temporary paths, figures derived from the memory of the machine, and line endings are replaced by fixed text.
- Each path is masked both as written and in its JSON-escaped form, so the backslashes of a Windows path in `--json` output do not leave the temporary folder of the run in the compared output. `scripts/diff-run.mjs` does not do this.
- In the compared and recorded error message, the separators of a path that starts with the staged `{in}` or `{out}` folder are written as `/` on every platform, up to the next quote, colon or line end. `expected.json` therefore holds for Windows and Unix. Every other backslash stays.

The report ends its summary with a `digest:` over the two outcomes of every case. The digest is the same for any `--jobs` value and does not depend on the memory of the machine, because memory-derived figures, including the JSON `sizeLimit` value, are normalized before hashing. Two runs with equal counts but different digests therefore have different outcomes, and the difference needs an explanation.

A comparison of a binary with itself must report every case as `same`, which shows that the outputs are deterministic. With a manifest of 974 files, it reported 8,716 of 8,716 cases.

### Replay damaged copies

`scripts/diff-fixtures.mjs --corpus <cache>`, or one `<cache>/<source>` folder, replays the same cache. With `--damaged <seed>` it adds mutated copies. It prints a `digest:` line.

The script reads the `ext` field from `scripts/corpus/manifest.json` of `--repo-root`. Files with a staged extension, and their damaged copies, therefore run under their staged name.

### Compare one binary with the expected records

`--single` writes one record for each case: the exit code, the error kind and the first line of the message. `scripts/corpus/expected.json` holds a subset of these records, chosen for what they protect: accepted and refused Parquet, Arrow IPC, Avro, ORC, `.xls`, `.xlsx`, `.xlsb`, `.ods`, PNG, JPEG, TIFF, PDF and DOCX files, and dBase files that are refused without `--input-encoding`. `--single` compares its output with this file and exits with code 1 on any difference.

When an intended change alters a record, regenerate it with `--write-expected scripts/corpus/expected.json --only <ids>` and review the diff.

### Windows

Both scripts run on Windows. The `run.mjs` tests that start a fake `/bin/sh` binary are skipped there, because Windows cannot start it. The usage checks of `run.mjs` and every `fetch.mjs` test still run.

### Add or move a source

`--pin` writes a complete manifest from the draft. It does not merge, and it overwrites the `--out` file, so pin into a separate file:

1. Write `draft.json` as `{"sources": [...]}` with only the new or moved source. A source has `id`, `repo`, `commit`, `license`, `licenseFile` (the path of the license file in the repository), an optional `maxBytes` (8 MiB by default) and `files`, a list of `{"path": ...}` objects, with `ext` where it is needed.
2. Run `node scripts/corpus/fetch.mjs --pin draft.json --out pinned.json`.
3. Copy the source object from `pinned.json` into the `sources` list of `scripts/corpus/manifest.json`. For a moved source, replace the object with the same `id`.

Every file is downloaded twice, and the two hashes must agree. A file that is larger than `maxBytes` or missing at that commit is dropped and listed. Keep the total under 300 MB.

### Release record

A release uses the same manifest. Fetch the corpus, then run `run.mjs` with the previous release binary as `--base-bin` and the release candidate as `--head-bin`. Keep the report and its `digest:` with the release record.

## Notes on single sources

The license file of each repository at the pinned commit and the `sha256` of each file are in the manifest.

### dBase files from GIS exporters

`natural-earth-dbf` pins four Natural Earth 110m dBase III tables that GIS exporters wrote. They are in the public domain.

| File | Rows |
| --- | ---: |
| `ne_110m_admin_0_pacific_groupings.dbf` | 62 |
| `ne_110m_admin_0_scale_rank.dbf` | 290 |
| `ne_110m_admin_1_states_provinces_scale_rank.dbf` | 51 |
| `ne_110m_populated_places_simple.dbf`, with UTF-8 place names | 243 |

Each file has the language-driver byte `0x00`. Iqleb refuses such a file and asks for the encoding, and `expected.json` records that refusal. The conversion needs `--input-encoding utf-8`, which is the encoding that the `.cpg` sidecars of the files declare.

`scripts/corpus/compare-dbf.py` converts each file to CSV and compares every cell with `dbfread` 2.0.7 (MIT), numbers by value. It needs Python with `dbfread` and runs with `-I`:

```sh
python3 -I scripts/corpus/compare-dbf.py target/debug/iqleb utf-8 <files>
```

On Windows, use `py -3 -I ... target\debug\iqleb.exe ...`. The result is 4 files, 646 rows and 0 differences.

The corpus has no file from a dBase, FoxPro or Visual FoxPro exporter, because none with a recorded permissive license could be fetched. Memo sidecars and the FoxPro types therefore have no third-party file.

### WebVTT parser tests (issue 4000)

`wpt-webvtt` pins the 38 `.test` sources and 11 `.vtt` signature files of `webvtt/parsing/file-parsing/support/` in the web platform test suite (BSD-3-Clause). A `.test` file holds a title, the assertions of the browser test and the WebVTT text with Python escapes. The 11 `.vtt` files are signature tests that a browser rejects.

`scripts/corpus/wpt-webvtt.mjs` decodes each `.test` file, runs `iqleb inspect --json` and compares the cue count with `assert_equals(cues.length, N)` of the test. It requires Iqleb to refuse every signature file. The cues that the tests expect of a browser are the independent reference. The script runs offline against the cache:

```sh
node scripts/corpus/fetch.mjs --source wpt-webvtt
node scripts/corpus/wpt-webvtt.mjs --bin target/debug/iqleb
```

On Windows, the binary is `target\debug\iqleb.exe`.

Of the 49 files, 41 agree. One of these, `stylesheets`, asserts no cue count. The other eight differ because Iqleb refuses a timing line with its line number, where a browser continues:

| Reason for the refusal | What a browser does | Tests |
| --- | --- | --- |
| The timing line does not parse | Drops that cue and reads on | `arrows`, `timings-60`, `timings-eof`, `timings-garbage`, `timings-too-long`, `timings-too-short`, `whitespace-chars` |
| A NUL is joined to the end time | Reads the NUL as an unknown setting | `nulls` |

The refusal is the documented policy for [reading WebVTT](../reference/formats/captions.md#reading-webvtt): Iqleb never drops a cue silently. `EXPLAINED` in the script lists each of the eight with its reason. The script exits with code 1 on a difference that is not listed, and on a listed one that no longer differs.

WebVTT whitespace is the five ASCII characters, and a WebVTT timing line accepts only those as padding. A vertical tab or a Unicode space, such as U+00A0, is not accepted.

SRT has no public conformance suite. The ignored test `core/tests/captions/srt_differential.rs` compares the SRT reader with ffmpeg instead.

### Avro files from Java reflect

`fastavro` pins four Avro files from `tests/avro-files/` of the `1.13.1` tag of fastavro. The repository is under MIT, and these files are copied from the tests of Apache Avro, under Apache-2.0.

The reflect writer of Java named the record namespaces of these files with a trailing dollar sign (`org.apache.avro.mapred.TestReflectJob$`), which Iqleb accepts. Each file converts to CSV and matches `fastavro.reader` 1.13.1 row for row:

| File | Rows |
| --- | ---: |
| `double_float.avro` | 1 |
| `lines.avro` | 3 |
| `part-00000.avro` | 17 |
| `test.avro` | 2 |

`double_float.avro` prints a note that `float_field` widens from float32 to float64. `expected.json` records the `csv` conversion and the inspection of each file.

## reStructuredText test cases from Docutils

Two scripts compare the reStructuredText reader with the parser test cases of Docutils 0.23.2, whose authors wrote both the input and the expected document tree.

The cases are not in `manifest.json`, because Docutils is not on GitHub. The scripts fetch the source archive from PyPI (`files.pythonhosted.org`) and refuse it unless its SHA-256 is `fec9e0c783ddf63dd47727924e28382f5ba2ceae089eb68f150781cd8c4a8bee`. They keep it in `--cache`, by default `~/.cache/iqleb-corpus/docutils`. Nothing from the archive is committed.

Docutils is dedicated to the public domain, with exceptions listed in its `COPYING.rst`: a few BSD and GPL files under `docutils/` and `tools/`. The parser tests are not among them.

Both scripts need Python 3.12 or later. They are not part of the preflight, and no workflow schedules them.

### How a case is judged

Each case converts to HTML, and the words and table cells are compared with those of the expected tree. System messages, comments, targets and substitution definitions are not text.

| State | Meaning |
| --- | --- |
| `same` | The words and the table cells agree |
| `noted` | They differ, and the conversion gave a note other than the general `document formatting` one |
| `accepted` | They differ, and the case is listed with its rule in the differences file of the script |
| `refused` | The reader refused the case, which is counted and is not a failure |
| `different` or `crashed` | The case is a failure: it differs and is not listed, or the run crashed |

A script also fails when a listed case stops differing. A rule that covers a defect of the reader states the defect in `reason` and has an `issue` number.

The comparison has these limits:

- A `noted` or `accepted` case is not examined further, so a note can hide a second difference.
- The words of a case are compared, not its structure, apart from table cells.
- The `undefined-name` rule accepts a reference that nothing in the case defines, because the parser test ends before Docutils reports it.
- The `malformed-markup` rule accepts every case where Docutils itself reports an error.

### Cases written as literals

`scripts/corpus/compare-rst.py` reads the cases from the test files as Python literals and runs no Docutils code. Its accepted differences are in `rst-differences.json`.

```sh
cargo build -p iqleb-cli --locked
python3 -I scripts/corpus/compare-rst.py target/debug/iqleb
```

Result on 2026-12-27: 709 cases, 399 same, 183 noted, 123 accepted. The other 4 are `refused`, the only remaining state that is not a failure. Another 102 cases are built by Python code, mostly `include` cases and table parser internals. `compare-rst-built.py` runs those.

### Cases built by Python code

`scripts/corpus/compare-rst-built.py` runs the 102 cases that `compare-rst.py` leaves out, with the same pinned archive, comparison and states. Its accepted differences are in `rst-built-differences.json`.

These cases exist only after the Python code of the test files has run. The script therefore imports the Docutils test modules from the checked archive in a separate process, and the Docutils of that archive builds the expected tree, instead of the tree written in the case. Unlike `compare-rst.py`, this script runs code from the archive. The installed Docutils is checked only for its version.

```sh
python3 -m pip install docutils==0.23.2
python3 -I scripts/corpus/compare-rst-built.py target/debug/iqleb
```

Result on 2026-12-27 (Linux, Python 3.13.18): 102 cases, 30 same, 62 noted, 8 accepted, and 2 that hold no reStructuredText source. `--show noted` prints the noted cases. Most of them are `include` cases: Iqleb follows no include and says so.

## ORC fixtures from other writers

`core/tests/fixtures/orc-generated/` holds small ORC files written by pyarrow 26.0.0 and pyorc 0.11.0 (ORC C++ 2.1.4). Each `ts_` and `dec_` file has a `.csv` file beside it with the values that pyarrow (timestamps) or pyorc (decimals) reads back, rendered the way Iqleb writes CSV.

`scripts/orc-fixtures/generate.py` writes these files. Run it with `-I` and with a Python that has `pyarrow` and `pyorc`. The first argument selects the kind, and the values are a pure function of the seed, the index and the row limit:

| Kind | Content |
| --- | --- |
| `timestamps` | pyarrow and pyorc, microsecond and nanosecond, whole-second and fractional values mixed, nulls, 1 to 20,000 rows, every compression Iqleb reads |
| `decimals` | pyorc, precision 1 to 18, or `--min-precision` and `--max-precision` |
| `fixed` | 20 fixed timestamps that mix whole seconds and microseconds, in every compression Iqleb reads. Ignores the seed and the count |

These commands write the committed files among others. The four digits at the end of a file name are its index:

```sh
python3 -I scripts/orc-fixtures/generate.py timestamps --seed pool --count 2456 --max-rows 400 --out <dir>
python3 -I scripts/orc-fixtures/generate.py decimals --seed sample --count 18 --max-rows 40 --out <dir>
python3 -I scripts/orc-fixtures/generate.py fixed --out <dir>
```

`core/tests/orc_generated_columns.rs` runs 300 timestamp and 300 decimal files from the generator on every `cargo test`. It prints `skipped` when `python3`, or the Python that `IQLEB_ORC_PYTHON` names, cannot import both libraries.

The `orc` family of `tools/mockdata` writes input-only files for a differential run: timestamps in both precisions, decimals of precision 1 to 38, every scalar and nested type, and empty tables. Its command is `corpus orc`, described in [seeded defect corpora](mock-data.md#seeded-defect-corpora).

pyorc cannot write Decimal64 v2. `core/tests/fixtures/orc-decimals/decimal64_v2.orc` is therefore a copy of `examples/decimal64_v2.orc` of Apache ORC (738 bytes, Apache-2.0, commit `2069271e06c92197c66def9d4a0214753ac9a3b8` of the `orc` source). The second file of this kind, `decimal64_v2_cplusplus.orc`, is read only through the corpus.

## ORC fixtures for the reader fork

`core/tests/fixtures/orc-hardening/` holds the small files that test the `orc-rust` fork at revision `0952fc3eadc4d37cddc73fc382d23813f8d8d422`. The `orc-rust` entry of `Cargo.toml` names the repository of the fork. Each file is smaller than 100 KB.

| Folder | Origin | Content |
| --- | --- | --- |
| `decimals-unspecified/` | `generate_hardening.py unspecified` | Decimals whose footer records no precision |
| `rle-v2/` | `generate_hardening.py rle-v2` | Patched-base runs and damaged width headers |
| `zones/` | `generate_hardening.py dst-zones` for `dst_*`, the fork for the other files | Timestamps in time zones |
| `java/` | `generate_hardening.py java` | Files written by ORC Java 2.1.1 |
| `decimal-layout/` | The fork | 34 files: a legacy and a Decimal64 decimal file, and copies with every stream, encoding, version, precision and scale damage that the fork refuses |
| `empty-struct/` | The fork | Structs with no fields |
| `rle-v1/` | The fork | pyarrow files in file versions 0.11 and 0.12, with the values that pyarrow reads |
| `null-root-union/` | `generate_null_root_union.py` | Null rows at the root, and a union column |
| `stream-sets/` | `generate_stream_sets.py` | One file with a column of each common type, its compressed copies, and files with all-null columns |

The generators are in `scripts/orc-fixtures/`. The files from the fork are copies of its fixtures in `tests/basic/data/` at the same revision (Apache-2.0), which its `scripts/generate_orc_*.py` write.

The Apache files `orc_split_elim.orc` (246 KB) and `orc-file-11-format.orc` (373 KB) are above the fixture limit. Both are in the `orc` source of the corpus.

### Files from the hardening generator

`scripts/orc-fixtures/generate_hardening.py` runs with `-I`, `TZ=UTC` and `--out`, and with a Python that has `pyarrow` and `pyorc`.

The `unspecified` kind writes pyorc decimals and rewrites the footer so that it records no precision:

- a file with nine scales from 0 to 38 that holds only digits that scale 10 keeps
- a file with scales up to 10, and one column with a recorded scale of 6
- one file for each of the scales 11, 19 and 38, which loses digits
- an overflow file

The `rle-v2` kind writes a pyorc `smallint` and a pyorc `int` column whose RLE v2 run is a patched-base run. It also writes copies whose header declares a value width beyond the column: 24, 32 or 64 bits for `smallint`, and 40 or 64 bits for `int`.

The `dst-zones` kind writes pyorc timestamps in `America/Los_Angeles`, `Europe/Berlin` and `Australia/Sydney`, each beside the wall clocks that `zoneinfo` gives. All are at 12:00 UTC: 1 July of 2037, 2099, 2100 and 2200, 1 January of 2100 and 2200, and 1 December 2200. The three zone files from the fork hold every wall clock that Python gives for the years 1799 to 2200.

The `java` kind also needs `javac` and the `orc-tools` 2.1.1 uber jar from Maven Central (`--jar`). It writes:

- a run that wraps the `bigint` range, in file versions 0.11 and 0.12
- five wall clocks from 1850 to 1907, in `Asia/Kolkata` and `America/Los_Angeles`
- the daylight-saving wall clocks in the three zones of `dst-zones`

Each timestamp file is beside the wall clocks that the Java reader prints.

### Null root rows and a union column

`scripts/orc-fixtures/generate_null_root_union.py` (`--out`, Python with `pyarrow` and `pyorc`) writes two pyorc files:

- `null_root_rows.orc` has six rows, of which two are null at the root.
- `union_int_string.orc` has a `uniontype<int,string>` column, which pyarrow reads and Iqleb refuses as a union.

### Stream sets

`scripts/orc-fixtures/generate_stream_sets.py` (`--out`, Python with `pyorc`) writes files that are byte-identical on every run:

- `all_kinds.orc` is 1,537 bytes, uncompressed, with 30 rows of `int`, `string`, `double`, `boolean`, `date`, `timestamp`, `decimal(9,2)` and `binary`. It has a zlib and a Snappy copy.
- Two files have numeric columns that are null in every row.
- One file is null at the root in every row.

`core/tests/orc_stream_set_edits.rs` applies eight one-byte edits to the stream table and the footer types of `all_kinds.orc`, and requires each to be refused. `scripts/orc-fixtures/footer_sweep.py` applies 12 mutations to every byte and compares the results with `pyarrow.orc` and `pyorc`.

### Tests of the fork

- `core/tests/orc_type_tree_shapes.rs` builds malformed type trees in memory.
- `core/tests/orc_hardening_generator.rs` regenerates the files of the `unspecified`, `rle-v2` and `dst-zones` kinds on every `cargo test`. It prints `skipped` when `python3`, or the Python that `IQLEB_ORC_PYTHON` names, cannot import both libraries.
- `core/tests/orc_fork_panics.rs` installs a panic hook that counts panics whose source is inside `orc-rust`. The guard around the reader hides those panics, so only the hook tells a refusal from a contained panic. The files of `decimal-layout/` and `rle-v2/` and the malformed type trees must produce none.

## Single-purpose fixture generators

Four scripts in `scripts/fixtures/` are the only record of how certain committed fixtures were made. No test runs them. Run one by hand only to change its files.

| Script | Needs | Writes |
| --- | --- | --- |
| `scripts/fixtures/gen_orc_decimals.py` | `pyarrow`, no arguments | `core/tests/fixtures/orc-decimals/prices.orc`, three `decimal(10,2)` prices |
| `scripts/fixtures/gen_orc_invalid_text.py <out>` | `pyorc` | The seven files of `core/tests/fixtures/orc-invalid-text/` |
| `scripts/fixtures/gen_orc_writer_zone.py` | `pyorc`, no arguments, reads `/usr/share/zoneinfo` | The 25 files of `core/tests/fixtures/orc-writer-zone/ids/` |
| `scripts/fixtures/gen_parquet_dictionary.py <out>` | `pyarrow` | The ten files of `core/tests/fixtures/parquet-dictionary/` |

- The invalid-text files hold a dictionary-encoded `string`, a `varchar(8)`, a `char(8)`, and a list, struct, map key and map value text. Each holds the marker `QQQQQQQQ`, which `core/tests/orc_text_not_utf8.rs` overwrites with bytes that are not UTF-8.
- The writer-zone files each hold three timestamps written in one of the three-letter zone IDs that ORC Java accepts, such as `PST` and `IST`. The script uses a temporary zone database that links each ID to its IANA zone.
- The dictionary files hold dictionary-encoded `boolean`, 16-byte UUID and `decimal(5,2)` columns, each also without the stored Arrow schema. The others hold a dictionary-encoded `boolean` inside a struct and inside a list, a `decimal256(40,2)` and a 4-byte fixed binary.

`scripts/fixtures/gen_orc_timestamps.py` writes `core/tests/fixtures/orc-timestamps/` (see the [architecture notes](../architecture/notes.md)).

## Replay of parquet 59.3.0 against 59.3.1

This comparison shows what an update of the `parquet` and `arrow` crates from 59.3.0 to 59.3.1 changes in the output. The head build also holds an update to tauri 2.12. Both binaries are `cargo build --release --locked -p iqleb-cli --bin iqleb` builds from separate worktrees and target directories, and both report `iqleb 0.1.0`.

Across 11,960 cases there was no regression, no changed message and no crash. The only difference is the version in the footer of a Parquet output.

### Pinned corpus

`node scripts/corpus/run.mjs --base-bin <base> --head-bin <head> --cache <dir> --out corpus.md` ran over the 1,032 cached files (`fetch.mjs`: 1,032 fetched, 0 refused) with 4 jobs in 97 seconds:

| class | cases |
| --- | ---: |
| same | 8,350 |
| output changed | 410 |
| exit code changed | 0 |
| message changed | 0 |
| crash or timeout | 0 |
| total | 8,760 |

The 58 files that the [baseline](#baseline) does not have add only 44 cases, 11 for each of the four `fastavro` files. Both binaries read no `.dbf`, `.vtt`, `.test` or `.ttf` file, so the other 54 files give no case.

The digest is `5f842bafd8b4d3a492ac08f19b524de6fe2f6034ff9f03b0868900dc47f9d76e`.

All 410 changed cases are conversions to Parquet: 122 from `parquet-testing`, 104 from `calamine`, 85 from `poi`, 56 from `arrow-testing`, 34 from `orc` and 9 from `avro`. Every changed output has the same length as its base output and differs in exactly one byte: the last digit of the `created_by` string in the footer, `parquet-rs version 59.3.0` against `parquet-rs version 59.3.1`. No exit code, error message, refusal, `inspect --json` output or non-Parquet output changed.

### Generated Parquet files

The second input is 200 files written by pyarrow 26.0.1, 4.7 MiB, seeded so that the set is reproducible:

| Property | Values |
| --- | --- |
| Kind | flat, strings, nulls, decimal 9/38, temporal, nested list/struct/map/list-of-list |
| Codec | none, snappy, gzip, brotli, zstd, lz4 |
| Data page version | v1, v2 |
| Dictionary | on, off |
| Format version | 1.0, 2.4, 2.6 |
| Row groups | 64 rows, 500 rows, the whole table |
| Rows | 1 to 5,000 |
| Data page size | 1 KiB, 1 MiB |

Both binaries ran these commands for each file, 3,200 cases in total:

- `inspect --json`
- `convert --to` with every output target of a Parquet input in this measurement: `parquet`, `arrow`, `csv`, `tsv`, `psv`, `delimited-text`, `json`, `jsonl`, `xlsx` and `ods`
- `convert --to parquet` with `--codec none`, `zstd`, `gzip` and `lz4`, and with `--row-group-size 1024`

The comparison covers the exit code, standard output, standard error and the SHA-256 of each output file.

2,000 cases are identical, including every `inspect --json`. The other 1,200 are the six Parquet outputs of the 200 files. Each differs in the same single `created_by` byte. Read back with pyarrow, the two outputs have equal tables, equal schemas with metadata, equal row counts, row groups and format versions, and equal compression and encodings for each column.

## Baseline

The baseline is one `--single` run of a release build with 4 logical CPUs over 974 files, 8,716 cases. No case panicked, hung, was ended by a signal or exited with a code other than 0 or 1.

### Files by input format

| input format | files | convert to every target | refused for every target | mixed |
| --- | ---: | ---: | ---: | ---: |
| arrow | 82 | 23 | 58 | 1 |
| avro | 45 | 38 | 7 | 0 |
| bmp | 13 | 12 | 1 | 0 |
| csv | 2 | 2 | 0 | 0 |
| docx | 25 | 20 | 5 | 0 |
| gif | 25 | 21 | 4 | 0 |
| jpg | 24 | 22 | 2 | 0 |
| ods | 15 | 10 | 4 | 1 |
| orc | 48 | 31 | 14 | 3 |
| parquet | 161 | 122 | 37 | 2 |
| pdf | 89 | 13 | 76 | 0 |
| png | 142 | 121 | 21 | 0 |
| tif | 37 | 22 | 15 | 0 |
| webp | 14 | 14 | 0 | 0 |
| xls | 96 | 61 | 34 | 1 |
| xlsb | 23 | 15 | 8 | 0 |
| xlsx | 133 | 101 | 32 | 0 |
| total | 974 | 648 | 318 | 8 |

### Reasons for refusal

318 files are refused for every target. By the sentence that `inspect` gives:

| reason | files |
| --- | ---: |
| `isn't valid` (damaged or malformed; most are the suites' own bad-data and fuzz cases) | 113 |
| PDF or DOCX outside the bounded subset, or refused by policy (object streams, hex strings, active content, DTDs) | 80 |
| sheet or file holds no data to convert | 44 |
| Arrow IPC stream (only the file format is read) | 26 |
| duplicate column names in the header row | 20 |
| unsupported codec, encoding or file variant (Avro bzip2 and xz, Parquet ALP, TIFF Lab, 12-bit and arithmetic JPEG) | 16 |
| password-protected workbook | 8 |
| Avro rows that are unions | 4 |
| memory or size limit | 3 |
| unsupported Arrow column type | 1 |
| other (`61300.xls`, `issue252.xlsx`, one POI fuzz `.xls`) | 3 |

The row `other` holds the files whose sentence fits no other row.

For two of the files refused as damaged, no second reader decodes the file either, so it is not known whether they are valid: POI `61300.xls` and POI `Simple.xlsb`, which pyxlsb does not read. `61300.xls` is refused as `the Excel reader could not decode this file; it is probably damaged`. calamine reports `End of stream 'record length'` for it, and xlrd fails too.

### Behavior that differs from the baseline

The tables above are a fixed record. These files have another result now:

- PDF files with object streams are read. A later comparison over the 89 PDFs of the corpus measured the effect. Without object streams, 16 PDFs converted for every target (13 in the baseline) and 23 were refused for object streams. With object streams, 9 of those 23 convert, so 25 PDFs convert for every target. The other 14 are refused for another named reason: hex strings, marked-content dictionaries, active content, columns or rotated text. No other case of the two PDF sources changed, and no other source holds a PDF.
- ORC files with Decimal64 decimals and ORC files of file version 0.11 are read.
- An ORC file with LZO compression, which is valid, is refused with a message that names the compression, not as damaged.
- `large_string_map.brotli.parquet` is a valid file that holds two 1 GiB strings in 4,325 bytes. It is refused as `needs-memory` for the 1 GiB page limit, not as `invalid page size`.
- A GIF with no global or local color table, and a GIF with an extension block of an unregistered type, are read.
