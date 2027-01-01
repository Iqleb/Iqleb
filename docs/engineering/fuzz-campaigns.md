# Fuzz campaigns

This page records the results of four libFuzzer campaigns over the parsers and writers in `core/fuzz`. Each run had a time budget of 600 s or longer per job; a run that stopped at a finding ended earlier. The shorter local runs are in [Fuzz runs log](fuzz-runs.md), and the targets are described in [`core/fuzz/README.md`](../../core/fuzz/README.md).

| Campaign | Targets | Results recorded |
| --- | --- | --- |
| [A](#campaign-a-readers) | Readers of tabular and nested data | 2026-11-08 |
| [B](#campaign-b-media-images-and-fonts) | Audio, video, fonts, images, `comic_pdf`, `cbor_read` and `fwf_read` | 2026-11-08 and 2026-11-09 |
| [C](#campaign-c-documents-captions-and-text) | Documents, captions, geographic data, mail, calendars, contacts and detection | 2026-11-08 |
| [D](#campaign-d-archives) | Archives | 2026-11-09 |

All four ran on development code of version 0.1.0. A `clean` row describes the code of that date, not later changes. A run of all targets that existed on 2026-11-24 is in the [release candidate evidence](fuzz-runs/release-candidate-evidence.md#candidate-run-of-2026-11-24).

## Method

Every campaign used the nightly toolchain and an AddressSanitizer build, with `CARGO_INCREMENTAL=0` and `CARGO_BUILD_JOBS=2`. One target ran at a time, with two jobs in parallel.

Campaigns A and B ran from `core/`:

```sh
cargo +nightly fuzz run <target> -- -max_total_time=<s> -jobs=2 -print_final_stats=1 -rss_limit_mb=2048 -timeout=20
```

Without a corpus directory, as in campaign B, this command writes new units to `core/fuzz/corpus/<target>/`, among the committed seeds. Campaign A wrote them to a scratch directory instead. To do the same, name the scratch directory and then the committed one after `<target>`, as in the next command.

Campaigns C and D ran from `core/fuzz`. New units go to the scratch directory, so `core/fuzz/corpus/` is untouched:

```sh
cargo +nightly fuzz run <target> <scratch-corpus> <committed-corpus> -- -max_total_time=<s> -jobs=2 -workers=2 -rss_limit_mb=2048 -timeout=20 -max_len=65536
```

Some runs used other settings:

- The Parquet targets of campaign A also used `-dict`.
- In the second table of campaign B, `-rss_limit_mb` was 2048 for the first image runs and 6144 afterward. `svg_decode` ran under `ulimit -s 65536` from its second run.
- The rerun of `archive_zstd` in campaign D used a higher RSS limit.

### How to read the tables

| Column | Meaning |
| --- | --- |
| Budget | Wall-clock seconds per job |
| Executions | The sum over both jobs |
| Coverage | libFuzzer's `cov:` edge count: the value after the first corpus is loaded, then the highest value either job reached. Campaign A gives the final value only |
| Corpus | The number of committed seeds, then the number of files in the corpus after the run |
| New units kept | The number and size of the units libFuzzer kept in the scratch directory, redundant ones included |
| Outcome | `clean`, or the kind of artifact the run wrote to `core/fuzz/artifacts/` |

New units are never committed in bulk. A seed is committed only when it reproduces a finding or adds clear coverage.

This page never records an input, a trace or a recipe. A finding is handled under [Withheld issues](../contributing/withheld-issues.md).

## Campaign A: readers

The corpus after the run is the committed seeds plus the new units, kept in a scratch directory.

| Target | Budget | Executions | Coverage (final) | Corpus (committed → after run) | Outcome |
| --- | --- | --- | --- | --- | --- |
| `parquet_read` | 1,800 s (includes the ASan build) | about 2.66M | 10,433 | 28 → 2,310 | clean |
| `parquet_page_header` | 1,800 s | 234.3M | 431 | 4 → 4,316 | clean |
| `parquet_walk_diff` | 1,800 s | 6.78M | 324 | 0 → 1,134 | clean |
| `orc_read` | 1,800 s | 4.45M | 9,708 | 2 → 6,791 | clean |
| `arrow_ipc_read`, first run | stopped at the finding | not recorded | not recorded | 7 → 7 | finding; see the note on `arrow_ipc_read` |
| `arrow_ipc_read`, rerun after the fix | 1,800 s | 6.34M | 5,478 | 7 → 7,775 | clean |
| `avro_read` | 1,800 s | 2.45M | 10,919 | 10 → 6,739 | clean |
| `stata_read` | 600 s | 0.81M | 5,402 | 14 → 1,961 | clean |
| `xpt_read` | 600 s | 0.89M | 4,863 | 11 → 957 | clean |
| `dbf_read` | 600 s | 2.17M | 1,857 | 10 → 892 | clean |
| `sqlite_read` | 600 s | 1.17M | 2,300 | 3 → 946 | clean |
| `xlsx_read` | 600 s | 0.37M | 11,717 | 19 → 2,623 | clean |
| `xls_read` | 600 s | 0.09M | 10,526 | 10 → 1,705 | no crash, timeout or out-of-memory; see the note on `xls_read` |
| `xlsb_read` | 600 s | 0.31M | 11,422 | 15 → 2,418 | clean |
| `ods_read` | 600 s | 0.40M | 10,261 | 10 → 2,728 | clean |
| `excel_dimensions` | 600 s | 1.52M | 5,554 | 31 → 3,603 | clean |
| `json_read` | 600 s | 1.71M | 6,781 | 8 → 10,487 | clean |
| `csv_infer` | 600 s | 0.63M | 9,180 | 8 → 5,351 | clean |
| `nested_json` | 600 s | 9.97M | 4,098 | 28 → 12,294 | clean |
| `msgpack_read` | 600 s | 1.65M | 3,390 | 11 → 4,745 | clean |
| `bson_read` | 600 s | 2.14M | 2,659 | 11 → 1,139 | clean |

Notes:

- `parquet_read` shared its wall clock with the build of the target, so its fuzzing time was shorter than the budget.
- `arrow_ipc_read` wrote two artifacts of one defect in the first run: an allocation sized by a file-controlled length. The defect is fixed, and the rerun after the fix is clean.
- `xls_read` wrote two `slow-unit` artifacts. They are not crashes, and neither reached the 20 s timeout of the run.

## Campaign B: media, images and fonts

The corpus after the run is the local `core/fuzz/corpus/<target>/` directory. A second run of a target that starts from the local corpus of the first starts with higher coverage.

### Audio, video and fonts

| Target | Budget | Executions | Coverage | Corpus (committed → after run) | Outcome |
| --- | --- | --- | --- | --- | --- |
| `alac_encode` | 1,800 s | 3,277,828 | 1,294 → 1,418 | 11 → 1,201 | clean |
| `ts_remux` | 1,800 s | 980,721 | 4,872 → 6,377 | 23 → 9,236 | clean |
| `ps_remux` | 1,800 s | 464,188 | 2,540 → 3,199 | 14 → 4,181 | crash; see note 5 |
| `font_decode` | 1,800 s | 84,932 | 9,110 → 10,360 | 38 → 2,499 | clean |
| `aiff_decode` | 600 s | 727,096 | 1,611 → 2,070 | 15 → 1,611 | clean |
| `wav_decode` | 600 s | 804,988 | 3,056 → 3,107 | 17 → 2,890 | clean |
| `flac_decode` | 600 s | 957,706 | 2,605 → 2,748 | 15 → 3,537 | clean |
| `mp3_decode` | 600 s | 474,469 | 3,173 → 3,871 | 10 → 4,589 | clean |
| `ogg_vorbis_decode` | 600 s | 818,930 | 4,226 → 4,433 | 12 → 1,402 | clean |
| `m4a_decode` | 600 s | 828,333 | 2,455 → 3,281 | 10 → 732 | clean |
| `caf_decode` | 600 s | 812,039 | 3,673 → 4,452 | 63 → 2,785 | clean |
| `au_decode` | 600 s | 854,362 | 1,739 → 2,110 | 28 → 2,194 | clean |
| `bmff_remux` | 600 s | 203,939 | 4,469 → 6,033 | 29 → 1,999 | clean |

### Images and other targets

Each row is one run, in order. Rows after a finding ran on the fixed code. This table also holds `matroska_remux`, `comic_pdf`, `cbor_read` and `fwf_read`.

| Target | Budget | Executions | Coverage | Corpus (committed → after run) | Outcome |
| --- | --- | --- | --- | --- | --- |
| `matroska_remux` | 600 s | 555,059 | 3,938 → 5,634 | 18 → 4,079 | clean |
| `comic_pdf` | 600 s | 898,783 | 6,606 → 8,280 | 17 → 1,845 | clean |
| `image_header` | 600 s | 2,544,078 | 2,869 → 6,640 | 14 → 9,829 | clean |
| `image_decode` | 600 s | 242,932 | 8,718 → 14,086 | 20 → 4,518 | JPEG decoder panic (note 6); one slow unit (note 2) |
| `tga_decode` | 600 s | 821,064 | 2,209 → 3,016 | 15 → 3,081 | clean |
| `pnm_decode` | 600 s | 628,118 | 2,608 → 3,698 | 15 → 3,892 | clean |
| `qoi_decode` | 600 s | 539,450 | 2,211 → 2,637 | 14 → 2,277 | clean |
| `ico_decode` | 600 s | 452,265 | 3,443 → 4,755 | 15 → 2,314 | clean |
| `icns_decode` | 600 s | 577,947 | 3,396 → 4,521 | 14 → 1,765 | clean |
| `svg_decode` | 600 s | 88 | not recorded | 32 → 32 | stack overflow of a committed seed under the 8 MiB stack of the AddressSanitizer build (note 4) |
| `psd_decode` | 600 s | 677,100 | 3,484 → 4,592 | 17 → 3,143 | clean |
| `raw_preview_decode` | 600 s | 457,960 | 4,059 → 5,892 | 21 → 1,345 | CR3 box length overflow (note 7) |
| `svg_decode` | 600 s | 184,430 | 15,160 → 19,647 | 32 → 2,780 | clean with a 64 MiB stack |
| `image_decode` | 600 s | 197,244 | 14,095 → 14,676 | 20 → 6,906 | no crash after the fix; two more slow units of the same class (note 2) |
| `raw_preview_decode` | 600 s | 154,045 | 5,854 → 5,994 | 21 → 1,528 | clean after the fix |
| `cbor_read` | 600 s | 1,180,314 | 2,176 → 3,494 | 13 → 5,956 | clean |
| `fwf_read` | 600 s | 536,409 | 5,222 → 6,554 | 6 → 3,381 | clean |
| `image_decode` | 1,200 s | 491,664 | 8,906 → 14,998 | 20 → 6,586 | no crash; three slow units of the same class (note 2) |
| `raw_preview_decode` | 1,200 s | 791,989 | 4,081 → 6,312 | 21 → 1,928 | no crash; one slow unit (note 3) |

### Campaign B notes

1. The 1,200 s reruns of `image_decode` and `raw_preview_decode` started from the committed seeds, on the code with both fixes. Their coverage therefore starts below that of the earlier runs, which had grown the local corpus.
2. The `image_decode` slow units are small GIF inputs (under 200 bytes) that take about 10 to 20 s in the AddressSanitizer build and about 0.6 s in the release command line. The cost stays within the [animation cost ceiling](../reference/formats/images/decoders-and-beta-formats.md), so it is not a defect.
3. The `raw_preview_decode` slow unit converts within the documented decode ceilings in the release command line. The same preview converted as a plain JPEG costs about half as much, so the extra work is the orientation transform and not a path specific to RAW files. It is not a defect.
4. The committed seed `svg_deep_nesting` of `svg_decode` has 1,000 nested groups, below the limit of 1,024. In the AddressSanitizer build it overflowed the 8 MiB main-thread stack in the `usvg` tree conversion. A 2 MiB thread in the unoptimized build without AddressSanitizer converts it, so the product is not affected. The rerun with a 64 MiB stack was clean, and the target now converts each input on a thread with a 64 MiB stack.
5. The first run of `ps_remux` stopped after about 8 minutes with the panic "attempt to multiply with overflow" in the MPEG-2 sequence frame rate, on a program stream with repeated sequence extensions. It is a plain panic or wrong-result defect. It is fixed with a regression test, and the minimized input is the seed `hostile_repeated_sequence_extensions`. The run did not use its full 1,800 s budget. A 600 s rerun after the fix, with 554,163 executions, was clean.
6. The JPEG decoder panic that `image_decode` found is fixed.
7. The CR3 box length overflow that `raw_preview_decode` found is fixed.
8. The `wav_decode` row is a repeated run. The first run is not counted: both of its "crashes" were `No space left on device` in the temporary directory of the harness.

## Campaign C: documents, captions and text

| Target | Budget | Executions | Coverage | New units kept | Outcome |
| --- | --- | --- | --- | --- | --- |
| `asciidoc_import` | 600 s | 186,319 | 10,556 → 12,679 | 3,946 units, 16,044 KB | clean |
| `ass_read` | 1,200 s | 1,584,750 | 2,080 → 3,331 | 9,445 units, 39,948 KB | clean |
| `detect_format` | 600 s | 254,827,794 | 104 → 444 | 500 units, 2,044 KB | clean |
| `document_security` | 600 s | 13,678,339 | 239 → 2,268 | 15,872 units, 67,464 KB | clean |
| `docx_import` | 600 s | 1,016,734 | 6,042 → 6,900 | 1,017 units, 5,888 KB | clean |
| `eml_import` | 600 s | 261,433 | 4,828 → 9,008 | 6,558 units, 45,816 KB | clean |
| `epub_import` | 600 s | 1,093,394 | 4,555 → 5,390 | 829 units, 3,456 KB | clean |
| `fb2_import` | 600 s | 876,137 | 3,149 → 4,986 | 5,481 units, 22,304 KB | clean |
| `geojson_read` | 600 s | 1,013,253 | 3,723 → 5,382 | 5,104 units, 20,772 KB | clean |
| `geopackage_read` | 600 s | 672,029 | 4,208 → 5,587 | 597 units, 5,008 KB | clean |
| `gpx_read` | 600 s | 976,541 | 3,550 → 4,645 | 6,141 units, 24,988 KB | clean |
| `html_import` | 600 s | 59,605 | 12,987 → 16,115 | 3,808 units, 15,488 KB | clean |
| `html_tables_read` | 600 s | 106,895 | 4,905 → 7,555 | 3,906 units, 15,896 KB | clean |
| `icalendar_read` | 600 s | 1,628,486 | 1,547 → 2,558 | 9,090 units, 36,976 KB | clean |
| `ipynb_import` | 600 s | 916,041 | 3,920 → 6,763 | 4,883 units, 20,032 KB | clean |
| `kml_read` | 600 s | 940,677 | 3,805 → 4,970 | 6,409 units, 26,076 KB | clean |
| `kmz_read` | 600 s | 937,442 | 4,521 → 5,422 | 2,215 units, 9,004 KB | clean |
| `lrc_read` | 1,200 s | 1,920,841 | 1,573 → 2,571 | 6,769 units, 27,552 KB | clean |
| `markdown_import` | 600 s | 135,017 | 11,263 → 15,172 | 4,649 units, 19,272 KB | clean |
| `mbox_import` | 600 s | 468,655 | 2,581 → 7,420 | 8,147 units, 33,156 KB | clean |
| `microdvd_read` | 1,200 s | 1,685,228 | 1,415 → 2,295 | 4,627 units, 18,816 KB | clean |
| `odp_import` | 600 s | 700,509 | 11,335 → 12,447 | 4,320 units, 57,196 KB | clean |
| `odt_import` | 600 s | 974,761 | 6,269 → 7,289 | 1,296 units, 13,984 KB | clean |
| `pdf_to_docx` | 600 s | 190,081 | 13,216 → 17,223 | 4,010 units, 16,316 KB | clean |
| `pdf_to_pptx` | 600 s | 328,378 | 12,218 → 15,347 | 5,003 units, 20,344 KB | clean |
| `pptx_inspect` | 600 s | 1,555,047 | 6,808 → 7,583 | 1,202 units, 12,012 KB | clean |
| `rst_import` | 600 s | 173,980 | 10,595 → 12,597 | 3,847 units, 15,652 KB | clean |
| `rtf_import` | 600 s | 126,122 | 11,510 → 13,458 | 3,652 units, 16,044 KB | clean |
| `sbv_read` | 1,200 s | 1,709,452 | 1,222 → 2,181 | 4,364 units, 17,760 KB | clean |
| `shapefile_read` | 600 s | 767,454 | 3,516 → 3,815 | 314 units, 1,280 KB | clean |
| `sniff_delimiter` | 600 s | 223,914,941 | 122 → 152 | 1,317 units, 5,432 KB | clean |
| `srt_read` | 1,200 s | 1,973,641 | 1,698 → 2,615 | 5,721 units, 23,284 KB | clean |
| `ttml_read` | 1,200 s | 1,737,804 | 2,128 → 3,870 | 8,525 units, 34,668 KB | clean |
| `vcard_read` | 600 s | 1,552,358 | 1,693 → 2,772 | 9,857 units, 40,100 KB | clean |
| `vtt_read` | 1,200 s | 1,814,032 | 1,724 → 2,700 | 5,881 units, 23,928 KB | clean |
| `xml_read` | 600 s | 930,820 | 3,718 → 5,836 | 6,836 units, 27,828 KB | clean |

The campaign found no crash, timeout or out-of-memory input, so it added no seed, regression test or fix.

`document_security` has no committed seed directory, so its run started from an empty corpus. An earlier attempt, which passed the missing directory to libFuzzer, exited before fuzzing and is not counted.

## Campaign D: archives

| Target | Budget | Executions | Coverage | New units kept | Outcome |
| --- | --- | --- | --- | --- | --- |
| `archive_bzip2` | 600 s | 73,779 | 3,125 → 3,181 | 161 units, 656 KB | clean |
| `archive_gzip` | 600 s | 105,201 | 3,816 → 4,478 | 997 units, 6,976 KB | clean |
| `archive_lz4` | 600 s | 127,518 | 3,286 → 3,539 | 464 units, 1,896 KB | clean |
| `archive_tar` | 600 s | 135,333 | 4,412 → 5,239 | 1,282 units, 21,588 KB | clean |
| `archive_tarbz2` | 600 s | 14,940 | 4,304 → 4,635 | 217 units, 888 KB | clean |
| `archive_targz` | 600 s | 197,929 | 4,698 → 5,628 | 1,928 units, 19,336 KB | clean |
| `archive_tarxz` | 600 s | 7,986 | 4,290 → 4,537 | 249 units, 1,876 KB | clean |
| `archive_tarzst` | 600 s | 10,320 | 4,351 → 4,624 | 304 units, 1,240 KB | clean |
| `archive_xz` | 600 s | 228,263 | 3,119 → 3,290 | 723 units, 3,056 KB | clean |
| `zip_expansion` | 600 s | 451,791 | 1,272 → 1,917 | 2,396 units, 9,768 KB | clean |
| `iso_read` | 600 s | 582,830 | 3,407 → 5,697 | 2,446 units, 36,684 KB | clean |
| `archive_sevenz` | 1,200 s | 2,981,399 | 3,834 → 4,305 | 751 units, 5,928 KB | clean |
| `cab_read` | 1,200 s | 1,337,679 | 3,896 → 5,843 | 3,704 units, 16,088 KB | clean |
| `archive_zstd`, first run | 600 s | stopped at the finding | 3,197 → 3,344 | 208 units, 848 KB | out of memory, a harness artifact; see [Out-of-memory artifacts](#out-of-memory-artifacts) |
| `archive_zstd`, rerun with a higher RSS limit | 600 s | 276,573 | 3,196 → 3,353 | 363 units, 1,484 KB | clean |
| `archive_zip` | 1,200 s | 240,613 (one job; the other stopped at the finding) | 4,383 → 5,998 | 1,609 units, 10,192 KB | out of memory, a harness artifact; see [Out-of-memory artifacts](#out-of-memory-artifacts) |

`archive_tarzst`, `archive_tarxz` and `archive_tarbz2` ran far fewer executions than the other targets because each execution converts the input to four formats.

### Out-of-memory artifacts

The out-of-memory artifacts of `archive_zstd` and `archive_zip` are one harness artifact, not a product defect. Both minimize to the same tiny input.

The release command line handles that input as follows, for both `convert` and `inspect`:

- Under a 4 GiB address-space limit and under the default, it refuses the input after a few milliseconds, with a peak resident size of about 14 MiB.
- Under a smaller address-space limit, it refuses the input as `archive-needs-memory` before decoding.

The harness differed from the product in two ways. The two targets ran `inspect` and detection under the machine's default memory share instead of the conversion budget, and libFuzzer's malloc hook counts the size a decoder asks for, not the memory it touches. Both targets now run `inspect` and detection under the conversion budget of 256 MiB.

In the `archive_zip` run, one job stopped at the finding and the other ran to the end of its budget. After the harness fix, the only recorded run of `archive_zip` is a 120 s run with 8,632 executions, which was clean ([release candidate evidence](fuzz-runs/release-candidate-evidence.md)). A longer rerun of `archive_zip` is not recorded.
