# Engineering and quality guides

This page is the index of the engineering documentation: memory use, benchmarks, fuzzing, hardening, interoperability checks, dependencies and releases. A page that is split into several parts links to them itself.

## Memory, performance and benchmarks

| Document | Description |
|---|---|
| [`large-files.md`](large-files.md) | Which formats stream and which are held in memory, the size limits, and what to do when a file needs too much memory. |
| [`resource-pools.md`](resource-pools.md) | How a batch shares CPU and memory between conversions, how to measure it, and the measured results. |
| [`alloc-lint.md`](alloc-lint.md) | The allowlist of raw allocations that `cargo xtask alloc-lint` checks, with counts per family. |
| [`benchmark-methodology.md`](benchmark-methodology.md) | The method of `cargo xtask bench`: corpora, workloads, metrics, fairness rules, result schema and regression gate. |
| [`conversion-baselines.md`](conversion-baselines.md) | Baselines of phase time, allocations and first progress for JSON, XLSX, SQLite, Parquet and concurrent files. |
| [`compare-bench`](../../tools/compare-bench/README.md) | How to time Iqleb beside other converters on several format families. |
| [`text-to-excel-measurements.md`](text-to-excel-measurements.md) | Time, peak memory and disk use of splitting a large CSV file into the sheets of a workbook. |
| [`json-schema-discovery.md`](json-schema-discovery.md) | How the JSON and JSONL readers find the columns, what that costs, and how the output is verified. |
| [`json-adapter-paths.md`](json-adapter-paths.md) | The array reader and the JSONL reader: element scan, batch build, nested lists, number literals and error messages. |
| [`nested-fallback-rendering.md`](nested-fallback-rendering.md) | How nested columns become JSON text in flat outputs, and what bounds that work. |
| [`shared-string-caching.md`](shared-string-caching.md) | The bounded cache for XLSX shared strings, its memory budget, and the reuse of the read buffer. |
| [`xlsx-inspect-cost.md`](xlsx-inspect-cost.md) | What `iqleb inspect` of a large XLSX file costs, and why its types and row count stay exact. |
| [`sqlite-type-discovery.md`](sqlite-type-discovery.md) | How SQLite column types are found from the stored values, and how one snapshot of the database is read. |
| [`parquet-flat-encoder.md`](parquet-flat-encoder.md) | Which Parquet columns Iqleb encodes itself, why the files match those of the `parquet` crate, and how threads are used. |
| [`parquet-delta-walk-cost.md`](parquet-delta-walk-cost.md) | The cost of checking delta-encoded Parquet pages before decoding, and the page-size rule. |
| [`pdf-path-collector.md`](pdf-path-collector.md) | How the PDF reader collects ruling lines and uses them to find tables. |
| [`new-output-mode.md`](new-output-mode.md) | How a new output file gets the permissions of its folder, and what learning them costs. |

## Stability, fuzzing and test data

| Document | Description |
|---|---|
| [`stability.md`](stability.md) | The criteria for stable readers, with hostile, damage and producer replay and the current status. |
| [`fuzz-runs.md`](fuzz-runs.md) | Time budgets for the fuzz targets, the local routine, how to handle a finding, and the run log. |
| [`fuzz-campaigns.md`](fuzz-campaigns.md) | Results of four longer fuzz campaigns over the parsers and writers. |
| [`audio-hardening.md`](audio-hardening.md) | Hostile-input tests, resource bounds and mutation sweeps of the audio readers and writers. |
| [`video-hardening.md`](video-hardening.md) | Hostile-input tests, resource results, fuzzing and comparisons for the video readers and writers. |
| [`damage-replay-value-changes.md`](damage-replay-value-changes.md) | Which single-bit changes in a file may change a converted value, and how the replay classifies them. |
| [`foreign-detail-sites.md`](foreign-detail-sites.md) | The places that keep the `foreign` detail tag because they pass on text of the operating system or a library. |
| [`matrix-route-coverage.md`](matrix-route-coverage.md) | How the test coverage of the conversion routes was measured, and how tabular round trips are compared. |
| [`conformance-corpus.md`](conformance-corpus.md) | The pinned public test files: sources, fetch and replay commands, fixture generators and recorded results. |
| [`mock-data.md`](mock-data.md) | The test files that `tools/mockdata` generates: sample data, larger corpora and seeded corpora. |
| [`valid-shapes.md`](valid-shapes.md) | Generated files at the limits of their format, which a reader must not refuse. |
| [`marker-sheets.md`](marker-sheets.md) | One small file per table format that uses each construct once, to find losses without a note. |
| [`people-charsets.md`](people-charsets.md) | The character sets that the vCard and iCalendar reader decodes, and why three others are refused. |
| [`tagged-pdf-fixture.md`](tagged-pdf-fixture.md) | The two tagged PDF fixtures from LibreOffice, and how to produce equivalent files. |
| [`real-app-tests.md`](real-app-tests.md) | The harness that drives the built desktop app on Windows and Linux. |

## Interoperability with other programs

| Document | Description |
|---|---|
| [`independent-readers.md`](independent-readers.md) | `cargo xtask independent-readers`, which checks outputs with LibreOffice, pandoc, EPUBCheck, Pillow and `pdftoppm`. |
| [`tabular-interop.md`](tabular-interop.md) | Tabular routes checked against LibreOffice, pyarrow, openpyxl, Python and other libraries. |
| [`document-interop.md`](document-interop.md) | Document routes checked with files from LibreOffice, Chromium and pandoc, with the output read back by other programs. |
| [`deck-interop.md`](deck-interop.md) | PPTX and ODP routes checked against python-pptx, LibreOffice and poppler. |
| [`ebook-interop.md`](ebook-interop.md) | EPUB, FictionBook and comic archive routes checked against pandoc, calibre, LibreOffice and EPUBCheck. |
| [`mail-contacts-interop.md`](mail-contacts-interop.md) | EML, MBOX, vCard and iCalendar routes checked against Python `email`, mutt, vobject and icalendar. |
| [`caption-interop.md`](caption-interop.md) | Caption routes checked with files from ffmpeg and read back by ffmpeg or ElementTree. |
| [`geodata-interop.md`](geodata-interop.md) | GeoJSON, GPX, KML, KMZ, Shapefile and GeoPackage routes checked against GDAL and xmllint. |
| [`archive-interop.md`](archive-interop.md) | Archive and compression routes checked against 7-Zip, libarchive, GNU tar and other programs. |
| [`image-interop.md`](image-interop.md) | Image routes checked against Pillow, ImageMagick, librsvg and poppler. |
| [`audio-interop.md`](audio-interop.md) | Audio routes checked against ffmpeg, SoX, flac, oggenc and LAME. |
| [`video-interop.md`](video-interop.md) | Video container routes checked against ffmpeg, mkvmerge and MP4Box. |
| [`model-interop.md`](model-interop.md) | STL, PLY and OBJ routes checked against trimesh. |
| [`font-interop.md`](font-interop.md) | Font routes checked against Google woff2, woff-tools, the OpenType sanitizer and HarfBuzz. |
| [`camera-raw-preview-measurement.md`](camera-raw-preview-measurement.md) | Sizes of the embedded previews in the Sony ARW, Panasonic RW2 and Fujifilm RAF files on raw.pixls.us. |

## Dependencies, releases and workflow

| Document | Description |
|---|---|
| [`dependency-policy.md`](dependency-policy.md) | When Iqleb may use a library, the checks that enforce it, and the current version floors, bans and exceptions. |
| [`asset-provenance.md`](asset-provenance.md) | Where the color profile, web fonts, icons and camera RAW fuzz seeds come from. |
| [`windows-imports.md`](windows-imports.md) | The Windows libraries that `cargo xtask check-pe-imports` refuses, and what the check cannot see. |
| [`releases.md`](releases.md) | What a release contains, its signatures, checksums, SBOM and provenance, and how to build and publish one. |
| [`critical-patch-runbook.md`](critical-patch-runbook.md) | How to triage a serious report, ship a fix, and update an installation by hand. |
| [`website.md`](website.md) | The static website and its update page: files, data, privacy and publishing. |
| [`workflow-throughput-design.md`](workflow-throughput-design.md) | How the throughput of the contribution workflow is measured, and which ideas are not adopted. |
