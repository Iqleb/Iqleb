# Fuzz evidence for the release candidate

This page records the parser evidence for v0.1.0: which fuzz runs and replays it consists of, what they cover and what they do not test. It is part of the [fuzz runs log](../fuzz-runs.md).

## Parser evidence for v0.1.0

The parser evidence is sufficient for v0.1.0. As of 2026-12-23, it consists of:

- The run of 2026-11-24 of all 99 fuzz targets that existed then, seven of them for 600 s and 92 for 120 s. It is recorded [below](#candidate-run-of-2026-11-24).
- The 600 s campaigns of `image_pdf`, `jsonl_read`, `pdf_tables`, `slide_render` and `text_document`, five of the six targets added between the two dates. They are in the [run log](run-log-and-targets.md#run-log). The sixth, `svg_pdf`, is covered by the replay of its committed seeds. Its first recorded campaign, of 2026-12-29, is also in the run log.
- The malformed-input tests, the replay of every committed seed, and the replay of the conformance corpus.

Two of the replays were repeated on 2026-12-23 (Linux x86-64, rustc 1.100.1). `fuzz_conversions` had 19 passed and `malformed_inputs` 32 passed, and none failed or was ignored. The conformance corpus was not replayed that day.

### Replays on the release candidate

The evidence is not a 600 s run of every target, and it was made on earlier sources than the release. The candidate is not chosen yet: the project owner chooses it and signs this record. The three replays are then repeated on the chosen candidate. They need no nightly toolchain:

```sh
cargo xtask test --test integration -- malformed_inputs
cargo xtask test --features iqleb-core/fuzzing --test fuzz_conversions
node scripts/corpus/fetch.mjs
node scripts/corpus/run.mjs --single <candidate iqleb binary> --out <file outside the repository>
```

### Full sweep

The 600 s sweep of all targets is not part of this evidence. It is still to be run, on a local Linux machine, with `cargo xtask fuzz-smoke`. All 110 targets need about 18.3 hours of fuzzing, and the `--targets` option splits the sweep.

The sweep does not block v0.1.0. A crash that it finds is handled as [`SECURITY.md`](../../../SECURITY.md) says.

### What the evidence does not test

These checks are part of the release checklist. They need a Windows 11 machine and the files of the candidate, and none has a passing result on a candidate:

| Check | Status |
|---|---|
| The signed package installs, upgrades and uninstalls | Open |
| Explorer menu, notifications, SmartScreen, installer language, removal after restart | Passed on an unsigned build on 2026-12-26 (Windows 11). The compact top-level menu still needs a certificate. |
| The installer with the network unplugged | Open |
| The message shown when the WebView2 runtime is missing | Open |
| Damaged files opened through the desktop window and the Explorer menu give a refusal, not a crash | Open |

Some of these checks have steps in [Windows 11 lifecycle testing](../../platform/win11-lifecycle-testing.md#manual-checks).

Fuzz campaigns ran on Linux only. This is a stated limitation of v0.1.0.

## Candidate run of 2026-11-24

This run is bounded evidence for a candidate. It shows neither that fuzzing is complete nor that the operating system isolates the parsers. The source it ran on is not the final candidate, so the three [replays](#replays-on-the-release-candidate) are repeated on the selected one. The fuzz run is not.

Before this run, `model_decode` was the only one of the 99 targets in `core/fuzz/fuzz_targets/` with no recorded run. `ttml_read`, `sbv_read` and `microdvd_read` had 1200 s runs in [`fuzz-campaigns.md`](../fuzz-campaigns.md) (Campaign C), but none on a candidate source.

### Host and tools

| Item | Value |
|---|---|
| Host | Linux 6.18 x86_64 container, 4 CPUs, 15 GiB RAM, a fixed disk allowance with about 50 GB free during the run |
| Stable toolchain | `rustc 1.97.0 (2d8144b78 2026-07-07)` from `rust-toolchain.toml` |
| Nightly toolchain | `rustc 1.102.0-nightly (137d1d494 2026-11-22)` from `rustup toolchain install nightly --profile minimal` |
| cargo-fuzz | `cargo-fuzz 0.13.2` from `cargo install cargo-fuzz --locked` |
| Sanitizer | The cargo-fuzz default, AddressSanitizer (ASan) with libFuzzer coverage |

Each target was built and run on its own, and its binary was deleted after the run. Each linked ASan binary is about 600 MB, so building all 99 at once needs more disk space than the allowance. Beside a workspace test build it also needs more than 15 GiB of RAM. Both attempts to build them at once were killed.

### Commands

```sh
node scripts/corpus/fetch.mjs
cargo xtask test --test integration -- malformed_inputs
cargo xtask test --features iqleb-core/fuzzing --test fuzz_conversions -- --skip zzz_none
node scripts/corpus/run.mjs --single target/debug/iqleb --jobs 1 --out <scratch>/corpus-single.json
IQLEB_FUZZ_ARTIFACTS=<dir outside the repository> cargo xtask fuzz-smoke --per-target-seconds <600|120> --targets <one target>
```

Each `fuzz-smoke` call ran one target:

- The input was a temporary copy of the corpus: the committed seeds plus the fetched conformance files of the target's format. The Seeds column gives the count that the command reported.
- The limits were 2048 for `-rss_limit_mb` and `-malloc_limit_mb`, 20 s for `-timeout`, and the `-max_len` of the target.
- Up to four targets ran at once, with one libFuzzer job each, so exec/s is lower than on an idle host.
- Nothing was written to `core/fuzz/corpus/`, and no workflow was started.

A container restart stopped the run after 60 targets. The 39 unfinished targets were rerun from the start, and only complete runs are recorded.

### Replays

| Check | Result |
| --- | --- |
| `malformed_inputs` | PASS: 32 passed, 0 failed, 0 ignored |
| `fuzz_conversions` | PASS: 6 passed, 0 failed |
| Conformance corpus, `run.mjs --single` against `scripts/corpus/expected.json` | PASS: 13,610 cases, 0 differ from the expected records, 0 crashes, signals, timeouts or panics; 8,940 converted, the rest refused with a named error kind |

`malformed_inputs` covers refusals for declared image dimensions, text bombs, the zstd window, zip expansion, workbook cell counts, and Parquet footers, page counts and nesting. Beside them it runs these valid controls:

- `the_well_formed_seeds_still_read`
- `the_well_formed_image_seeds_are_inspected_as_images`
- `a_parquet_sourced_nesting_at_the_ceiling_still_converts`
- `a_trailing_repeat_run_is_not_a_bomb`
- `a_sheet_with_no_dimension_and_a_modest_span_still_reads`

`fuzz_conversions` runs every committed seed of every target through its `iqleb_core::fuzz` entry on the stable toolchain. Each seed must return a value or a classified refusal, and a hostile input must be a refusal and not a panic.

The conformance corpus had 1032 fetched files, with the manifest sha256 `795ac2fa8808205b69889a49689bcd0545a2928da5a0e5e5a0aefb56d64512bd`. The replay ran one debug binary against the expected records. The comparison of a base and a candidate that [`conformance-corpus.md`](../conformance-corpus.md) describes for a release needs the previous release binary and the selected candidate, so it is not part of this record.

### Bounded campaign

Seven targets ran for 600 s:

- `model_decode`, which had never been run
- `ttml_read`, `sbv_read` and `microdvd_read`
- `comic_pdf`, the target nearest to the image-to-PDF writer
- the guard targets `image_header` and `excel_dimensions`

The other 92 targets ran for 120 s. These rows are a breadth replay of every target on one source, not a 600 s campaign. 600 s on all 99 targets is about 16.5 hours of single-job time on this host. Runs of 600 s to 1800 s of most targets on older sources are in [`fuzz-campaigns.md`](../fuzz-campaigns.md).

| Target | Budget | Seeds | Runs | Exec/s | Coverage | Result |
| --- | --- | ---: | ---: | ---: | ---: | --- |
| `comic_pdf` | 600 s | 17 | 399,823 | 665 | 8,202 | PASS |
| `excel_dimensions` | 600 s | 173 | 121,660 | 202 | 5,806 | PASS |
| `image_header` | 600 s | 269 | 530,654 | 882 | 7,128 | PASS |
| `microdvd_read` | 600 s | 13 | 171,496 | 285 | 2,245 | PASS |
| `model_decode` | 600 s | 23 | 385,738 | 641 | 3,795 | PASS |
| `sbv_read` | 600 s | 10 | 421,546 | 701 | 2,170 | PASS |
| `ttml_read` | 600 s | 10 | 382,385 | 636 | 3,631 | PASS |
| `aiff_decode` | 120 s | 15 | 71,632 | 592 | 1,947 | PASS |
| `alac_encode` | 120 s | 11 | 83,107 | 686 | 1,418 | PASS |
| `archive_bzip2` | 120 s | 13 | 4,308 | 35 | 2,904 | PASS |
| `archive_gzip` | 120 s | 19 | 6,354 | 52 | 4,120 | PASS |
| `archive_lz4` | 120 s | 15 | 6,199 | 51 | 3,209 | PASS |
| `archive_sevenz` | 120 s | 12 | 124,927 | 1,032 | 4,157 | PASS |
| `archive_tar` | 120 s | 33 | 9,095 | 75 | 4,517 | PASS |
| `archive_tarbz2` | 120 s | 18 | 1,930 | 15 | 4,092 | PASS |
| `archive_targz` | 120 s | 20 | 16,142 | 133 | 5,096 | PASS |
| `archive_tarxz` | 120 s | 18 | 1,029 | 8 | 4,181 | PASS |
| `archive_tarzst` | 120 s | 18 | 2,305 | 18 | 4,287 | PASS |
| `archive_xz` | 120 s | 17 | 7,099 | 58 | 2,963 | PASS |
| `archive_zip` | 120 s | 36 | 8,632 | 71 | 4,479 | PASS |
| `archive_zstd` | 120 s | 20 | 16,440 | 135 | 3,087 | PASS |
| `arrow_ipc_read` | 120 s | 87 | 138,765 | 1,146 | 12,227 | PASS |
| `asciidoc_import` | 120 s | 14 | 8,560 | 70 | 11,745 | PASS |
| `ass_read` | 120 s | 13 | 31,496 | 260 | 2,811 | PASS |
| `au_decode` | 120 s | 28 | 55,113 | 455 | 2,015 | PASS |
| `avro_read` | 120 s | 59 | 39,633 | 327 | 12,858 | PASS |
| `bmff_remux` | 120 s | 29 | 41,001 | 338 | 5,686 | PASS |
| `bson_read` | 120 s | 11 | 212,112 | 1,752 | 2,326 | PASS |
| `cab_read` | 120 s | 15 | 42,590 | 351 | 5,197 | PASS |
| `caf_decode` | 120 s | 63 | 35,578 | 294 | 4,123 | PASS |
| `cbor_read` | 120 s | 13 | 144,419 | 1,193 | 3,061 | PASS |
| `csv_infer` | 120 s | 10 | 36,177 | 298 | 8,513 | PASS |
| `dbf_read` | 120 s | 13 | 237,632 | 1,963 | 1,764 | PASS |
| `detect_format` | 120 s | 16 | 23,889,163 | 197,431 | 449 | PASS |
| `document_security` | 120 s | 107 | 164,323 | 1,358 | 4,272 | PASS |
| `docx_import` | 120 s | 60 | 27,048 | 223 | 10,359 | PASS |
| `eml_import` | 120 s | 24 | 5,732 | 47 | 6,667 | PASS |
| `epub_import` | 120 s | 8 | 6,643 | 54 | 4,842 | PASS |
| `fb2_import` | 120 s | 5 | 5,831 | 48 | 4,113 | PASS |
| `flac_decode` | 120 s | 15 | 31,700 | 261 | 2,578 | PASS |
| `font_decode` | 120 s | 38 | 3,029 | 25 | 9,751 | PASS |
| `fwf_read` | 120 s | 6 | 58,976 | 487 | 6,156 | PASS |
| `geojson_read` | 120 s | 11 | 45,483 | 375 | 4,668 | PASS |
| `geopackage_read` | 120 s | 17 | 21,054 | 174 | 4,941 | PASS |
| `gpx_read` | 120 s | 11 | 61,285 | 506 | 4,425 | PASS |
| `html_import` | 120 s | 17 | 3,534 | 29 | 14,863 | PASS |
| `html_tables_read` | 120 s | 10 | 11,976 | 98 | 7,050 | PASS |
| `icalendar_read` | 120 s | 7 | 138,008 | 1,140 | 2,414 | PASS |
| `icns_decode` | 120 s | 14 | 37,614 | 310 | 4,112 | PASS |
| `ico_decode` | 120 s | 15 | 42,107 | 347 | 4,401 | PASS |
| `image_decode` | 120 s | 275 | 14,834 | 122 | 20,634 | PASS |
| `ipynb_import` | 120 s | 11 | 66,295 | 547 | 5,028 | PASS |
| `iso_read` | 120 s | 14 | 36,528 | 301 | 4,423 | PASS |
| `json_read` | 120 s | 8 | 212,733 | 1,758 | 6,152 | PASS |
| `kml_read` | 120 s | 10 | 78,493 | 648 | 4,705 | PASS |
| `kmz_read` | 120 s | 10 | 76,586 | 632 | 5,272 | PASS |
| `lrc_read` | 120 s | 14 | 75,840 | 626 | 2,432 | PASS |
| `m4a_decode` | 120 s | 10 | 71,892 | 594 | 2,992 | PASS |
| `markdown_import` | 120 s | 20 | 10,796 | 89 | 13,627 | PASS |
| `matroska_remux` | 120 s | 18 | 104,811 | 866 | 4,844 | PASS |
| `mbox_import` | 120 s | 13 | 41,161 | 340 | 5,601 | PASS |
| `mp3_decode` | 120 s | 10 | 20,871 | 172 | 3,558 | PASS |
| `msgpack_read` | 120 s | 11 | 89,632 | 740 | 2,804 | PASS |
| `nested_json` | 120 s | 28 | 1,572,322 | 12,994 | 3,938 | PASS |
| `odp_import` | 120 s | 10 | 42,719 | 353 | 12,009 | PASS |
| `ods_read` | 120 s | 25 | 20,300 | 167 | 10,686 | PASS |
| `odt_import` | 120 s | 6 | 94,483 | 780 | 6,920 | PASS |
| `ogg_vorbis_decode` | 120 s | 12 | 91,359 | 755 | 4,304 | PASS |
| `orc_read` | 120 s | 44 | 3,296 | 25 | 10,505 | PASS, with one slow-unit artifact; see [Findings](#findings) |
| `parquet_page_header` | 120 s | 159 | 3,394,018 | 28,049 | 431 | PASS |
| `parquet_read` | 120 s | 183 | 84,191 | 695 | 20,791 | PASS |
| `pdf_to_docx` | 120 s | 104 | 4,668 | 38 | 20,544 | PASS |
| `pdf_to_pptx` | 120 s | 103 | 3,562 | 29 | 18,904 | PASS |
| `pnm_decode` | 120 s | 15 | 52,373 | 432 | 3,477 | PASS |
| `pptx_inspect` | 120 s | 11 | 127,125 | 1,050 | 7,352 | PASS |
| `ps_remux` | 120 s | 15 | 36,428 | 301 | 3,114 | PASS |
| `psd_decode` | 120 s | 17 | 53,378 | 441 | 4,175 | PASS |
| `qoi_decode` | 120 s | 14 | 53,937 | 445 | 2,560 | PASS |
| `raw_preview_decode` | 120 s | 21 | 34,263 | 283 | 5,124 | PASS |
| `rst_import` | 120 s | 14 | 6,590 | 54 | 11,681 | PASS |
| `rtf_import` | 120 s | 16 | 5,391 | 44 | 12,452 | PASS |
| `shapefile_read` | 120 s | 20 | 62,162 | 513 | 3,812 | PASS |
| `sniff_delimiter` | 120 s | 22 | 12,918,225 | 106,762 | 152 | PASS |
| `sqlite_read` | 120 s | 3 | 132,118 | 1,091 | 1,916 | PASS |
| `srt_read` | 120 s | 19 | 58,012 | 479 | 2,520 | PASS |
| `stata_read` | 120 s | 14 | 53,965 | 445 | 5,003 | PASS |
| `svg_decode` | 120 s | 32 | 11,292 | 91 | 16,539 | PASS under `ulimit -s 65536`; see [Findings](#findings) |
| `tga_decode` | 120 s | 15 | 61,859 | 511 | 2,923 | PASS |
| `ts_remux` | 120 s | 23 | 20,525 | 169 | 5,703 | PASS |
| `vcard_read` | 120 s | 30 | 134,553 | 1,112 | 2,632 | PASS |
| `vtt_read` | 120 s | 29 | 62,988 | 520 | 2,563 | PASS |
| `wav_decode` | 120 s | 17 | 29,304 | 242 | 2,752 | PASS |
| `xls_read` | 120 s | 101 | 7,970 | 65 | 11,150 | PASS |
| `xlsb_read` | 120 s | 38 | 21,639 | 178 | 11,539 | PASS |
| `xlsx_read` | 120 s | 150 | 10,885 | 89 | 15,584 | PASS |
| `xml_read` | 120 s | 10 | 54,129 | 447 | 5,237 | PASS |
| `xpt_read` | 120 s | 11 | 61,356 | 507 | 3,962 | PASS |
| `zip_expansion` | 120 s | 192 | 59,267 | 489 | 1,845 | PASS |
| `parquet_walk_diff` | 120 s | — | — | — | — | Not counted as a pass; see [Findings](#findings) |

### Route map

The shipped routes are those that `iqleb formats --json` listed in the tested source (112 input formats). The targets call `iqleb_core::fuzz::*` (`core/src/fuzz.rs`, `core/src/fuzz/conversions.rs`, `core/src/fuzz/archives.rs`). A full-read target goes through `convert_with_resources`, the entry that the command line uses, so admission, parsing, decoding and the named writer all run.

A route is PASS only when a target drives its own reader. A writer that the target does not name is not claimed. The table shows the state of 2026-11-24. Where a route was not verified then, the Result column names the target that covers it since and the date of the first recorded campaign that drives the route. These campaigns are in the [run log](run-log-and-targets.md#run-log).

| Shipped route (input, the output the target drives) | Target | Reached stage | Result |
| --- | --- | --- | --- |
| CSV, TSV, PSV to any table output | `csv_infer`, `sniff_delimiter` | reader and schema inference; delimiter sniff | PASS (reader only) |
| JSON | `json_read`, `nested_json` | reader; nested shape inference and JSON render | PASS (reader only) |
| JSONL | none | `read_json` opens `.json` only | not verified; `jsonl_read` since 2026-11-27 |
| Fixed-width text | `fwf_read` | reader with one fixed layout | PASS (reader only) |
| Parquet | `parquet_read`, `parquet_page_header`; differential `parquet_walk_diff` | full reader drain; page-header walk; footer walk against the bare decoder | `parquet_read` and `parquet_page_header` PASS; `parquet_walk_diff` not counted as a pass |
| ORC, Arrow IPC, Avro, SQLite, MessagePack, BSON, CBOR, dBase | `orc_read`, `arrow_ipc_read`, `avro_read` (to CSV), `sqlite_read`, `msgpack_read`, `bson_read`, `cbor_read`, `dbf_read` | full reader drain; Avro also the CSV writer | PASS |
| xlsx, xls, xlsb, ods to CSV | `xlsx_read`, `xls_read`, `xlsb_read`, `ods_read`; guard `excel_dimensions` | full read and CSV write; sheet-size pre-flight | PASS |
| Stata, SAS transport, XML, HTML tables, vCard, iCalendar to CSV | `stata_read`, `xpt_read`, `xml_read`, `html_tables_read`, `vcard_read`, `icalendar_read` | full read (vCard and iCalendar: reader drain) | PASS |
| GeoJSON, GPX, KML, KMZ, Shapefile, GeoPackage to CSV | `geojson_read`, `gpx_read`, `kml_read`, `kmz_read`, `shapefile_read`, `geopackage_read` | full read and CSV write | PASS |
| PDF to DOCX, PPTX | `pdf_to_docx`, `pdf_to_pptx` | PDF reader (`preflight_pdf`, budget, content) and both writers | PASS |
| PDF to Markdown, plain text, HTML, EPUB | same PDF reader | reader only; these writers are not fuzzed | PASS (reader only) |
| PDF to table outputs (XLSX, CSV, Parquet and the rest) | none | `extract_pdf_tables` is not reached | not verified; `pdf_tables` since 2026-11-27 |
| DOCX, ODT, EPUB, FB2, EML to Markdown; ipynb, MBOX to HTML; Markdown, HTML, AsciiDoc, reStructuredText, RTF to DOCX | `docx_import`, `odt_import`, `epub_import`, `fb2_import`, `eml_import`, `ipynb_import`, `mbox_import`, `markdown_import`, `html_import`, `asciidoc_import`, `rst_import`, `rtf_import` | full read and the named writer | PASS (other writers not claimed) |
| Plain-text document (`.txt` to DOCX, Markdown, HTML, EPUB, ODT) | none | — | not verified; `text_document` since 2026-11-27 |
| OOXML package, XML part and PDF envelope security seams | `document_security` | `validate_ooxml`, `validate_xml_bytes`, `preflight_pdf` and `PdfBudget`, called directly; see the note below | PASS (seams, not a format route) |
| ODP to PPTX; PPTX inspection | `odp_import`, `pptx_inspect` | ODP read and PPTX write; `inspect` of a deck | PASS |
| PPTX and ODP to PNG, JPG, PDF (slide rendering) | none | — | not verified; `slide_render` since 2026-11-27 |
| Images (PNG, JPEG, BMP, GIF, TIFF, WebP) to raster outputs | `image_decode`; guard `image_header` | full decode and BMP or PNG write; header pre-flight only | PASS |
| TGA, PNM, QOI, ICO, ICNS, PSD, camera RAW previews, SVG to PNG | `tga_decode`, `pnm_decode`, `qoi_decode`, `ico_decode`, `icns_decode`, `psd_decode`, `raw_preview_decode`, `svg_decode` | full decode and PNG write | PASS (`svg_decode` with a larger stack) |
| Image to PDF | `comic_pdf` reaches the shared writer `image_pdf::write_pdf_with` (JPEG stream copy, raster path) only through `.cbz` pages | direct single-image admission, page options and multipage TIFF order are not reached | not verified; `image_pdf` since 2026-11-25 |
| SVG to PDF | none | `svg_decode` converts to PNG | not verified; `svg_pdf` since 2026-12-29 |
| CBZ to PDF; CB7 to PDF | `comic_pdf` | CBZ full route; CB7 not reached | CBZ PASS; CB7 not verified; `comic_pdf` reads CB7 since 2026-11-27 |
| Archives: ZIP, 7z, TAR (plain, gz, bz2, xz, zst), gzip, bzip2, xz, LZ4, zstd, CAB, ISO | `archive_zip`, `archive_sevenz`, `archive_tar`, `archive_targz`, `archive_tarbz2`, `archive_tarxz`, `archive_tarzst`, `archive_gzip`, `archive_bzip2`, `archive_xz`, `archive_lz4`, `archive_zstd`, `cab_read`, `iso_read`; guard `zip_expansion` | full read and repack | PASS |
| Audio: WAV, AIFF, FLAC, MP3, Ogg Vorbis, M4A, CAF, AU; ALAC encoder | `wav_decode`, `aiff_decode`, `flac_decode`, `mp3_decode`, `ogg_vorbis_decode`, `m4a_decode`, `caf_decode`, `au_decode`, `alac_encode` | decode and one writer each | PASS |
| Video remux: MP4, MOV, M4V, 3GP, MKV, WebM, MPEG-TS, MPEG-PS | `bmff_remux`, `matroska_remux`, `ts_remux`, `ps_remux` | demux and remux | PASS |
| Fonts (TTF, OTF, WOFF, WOFF2, EOT, collections) | `font_decode` | decode and one writer per container | PASS |
| 3D models (STL, OBJ, PLY) | `model_decode` | read and write | PASS |
| Captions (SRT, VTT, ASS, SSA, LRC, TTML, SBV, MicroDVD) | `srt_read`, `vtt_read`, `ass_read`, `lrc_read`, `ttml_read`, `sbv_read`, `microdvd_read` | full read and one writer each | PASS |
| Format detection | `detect_format` | extension detection | PASS |
| Command-line, desktop and Explorer launch and admission paths; other systems | none | the targets drive the core entry the CLI uses; no launch path or other OS ran | SKIP |

The `document_security` target calls the same functions as the production ODT, ODP and PDF readers. The DOCX reader (`core/src/rich_content/docx.rs`) calls `validate_docx_ooxml` (`core/src/document_security/package.rs`), which is the same package validation with a relationship policy for inline hyperlinks.

The guard-only targets `image_header`, `excel_dimensions`, `zip_expansion`, `parquet_page_header` and `parquet_walk_diff` decide admission. Their result says nothing about decoding, which the full-read rows cover.

### Findings

- `parquet_walk_diff`: one finding in the differential harness, not in the footer walk. The production conversion path refuses the same input with a classified refusal and no panic. The harness is corrected: its decoder now reads pages only when the reader's page-header check admits them. No run of the target after the correction is recorded.
- `svg_decode`: a stack overflow at seed load on the committed seed `svg_deep_nesting`, under the default main-thread stack of the ASan build. It is an artifact of the harness, described in note 4 of Campaign B in [`fuzz-campaigns.md`](../fuzz-campaigns.md). The debug command line converts the seed, and the row above is the rerun under `ulimit -s 65536`. The target now [converts on a larger stack](run-log-and-targets.md#svg_decode).
- `orc_read`: one slow-unit artifact, which is not a crash. The input is an unmodified public conformance file that the debug command line converts normally, so it is not a defect.

### Limitations

- 120 s is a breadth budget, not saturation. Only seven targets had the 600 s budget.
- The run covers Linux only.
- Exec/s is lower than on an idle host, because up to four targets shared four CPUs.
- The tested source is not the final candidate. Only the three [replays](#replays-on-the-release-candidate) are repeated on the selected one.
