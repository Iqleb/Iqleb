# Fuzzing the parsers

This page describes the [`cargo-fuzz`](https://rust-fuzz.github.io/book/cargo-fuzz.html) targets for Iqleb's input parsers: what each target drives, how to run it, how the seed corpora are kept, and what to do with a crash.

Every file that Iqleb opens is untrusted. The targets pass arbitrary and adversarial bytes to the parsers and check that a parser only ever returns a value or a clean `IqlebError`. A panic, a hang or a runaway allocation is a finding.

## Targets

The seed column gives the number of committed files in `corpus/<target>/`.

### Text parsers

| Target | What it drives | Entry point | Seeds |
|---|---|---|---:|
| `sniff_delimiter` | The `.txt` delimiter sniffer over the first lines of the input | `iqleb_core::fuzz::sniff_delimiter` | 20 |
| `csv_infer` | CSV schema inference and a full streaming read | `iqleb_core::fuzz::infer_csv` | 8 |
| `json_read` | The streaming JSON reader, for a direct or an object-wrapped array | `iqleb_core::fuzz::read_json` | 8 |
| `vcard_read` | The vCard line unfolder, quoted-printable and charset decoding, and card rows | `iqleb_core::fuzz::read_vcard` | 30 |
| `icalendar_read` | The iCalendar component walk, table selection, and event, to-do and journal rows | `iqleb_core::fuzz::read_icalendar` | 7 |
| `detect_format` | Input-format detection from the extension, over a path string | `iqleb_core::fuzz::detect_format` | 16 |

`lrc_read` and the other caption readers are [full-read targets](#captions).

### Binary parsers

| Target | What it drives | Entry point | Seeds |
|---|---|---|---:|
| `zip_expansion` | Both decompression-bomb ceilings in `core/src/read/guard.rs` | `iqleb_core::fuzz::zip_expansion` | 26 |
| `archive_sevenz` | The 7z signature and header parser, folder and coder planning, the dictionary charge, and a repack to ZIP under small limits: 1 MiB in total, 1 MiB per entry and 256 MiB of memory | `iqleb_core::fuzz::archive_sevenz` | 12 |
| `comic_pdf` | A comic archive to PDF: container detection, name checks, page selection and natural order, `ComicInfo.xml` and the image to PDF conversion, with a 256 MiB resource budget. The input is read as a `.cb7` when it starts with the 7z signature, and as a `.cbz` otherwise | `iqleb_core::fuzz::comic_pdf` | 20 |
| `excel_dimensions` | The size pre-flight over `.xlsx` sheet XML and `.ods` repeat runs | `iqleb_core::fuzz::excel_dimensions` | 31 |
| `nested_json` | Nested struct and list shape inference, and the JSON renderer | `iqleb_core::fuzz::infer_nested_json` | 28 |
| `sqlite_read` | The SQLite magic and open, table and type probing, and a full row drain | `iqleb_core::fuzz::read_sqlite` | 3 |
| `parquet_read` | The Parquet footer, metadata and row-group decode, and a JSON render of every batch | `iqleb_core::fuzz::read_parquet` | 28 |
| `orc_read` | The ORC tail, metadata and stripe decode, and a JSON render of every batch | `iqleb_core::fuzz::read_orc` | 2 |
| `arrow_ipc_read` | The Arrow IPC and Feather footer, block, schema and batch decode, the pre-flight included, and a JSON render of every batch | `iqleb_core::fuzz::read_arrow_ipc` | 7 |
| `msgpack_read` | A MessagePack array or stream of maps, every length prefix and the timestamp extension | `iqleb_core::fuzz::read_msgpack` | 11 |
| `bson_read` | A BSON document stream, nested documents, element types and Decimal128 | `iqleb_core::fuzz::read_bson` | 11 |
| `cbor_read` | A CBOR array or sequence of maps, indefinite lengths, tags and half floats | `iqleb_core::fuzz::read_cbor` | 13 |
| `dbf_read` | The dBase and FoxPro header, field list, record, deletion flag and code page. The memo file is absent, so a table with a memo field is refused | `iqleb_core::fuzz::read_dbf` | 10 |
| `fwf_read` | Fixed-width text through a fixed 4,6,5 layout into the delimited-text reader | `iqleb_core::fuzz::read_fixed_width` | 6 |
| `parquet_page_header` | Arbitrary bytes walked directly as a compact-protocol page header | `iqleb_core::fuzz::walk_page_header` | 4 |
| `parquet_walk_diff` | The footer walk compared with the bare decoder, which runs in a child process with an AddressSanitizer memory cap | `iqleb_core::walk_diff` | 0 |
| `document_security` | The package, XML and PDF limits of the document readers | `iqleb_core::fuzz::document_security` | 0 |

The sections below describe [the ZIP, workbook and nested JSON targets](#zip-workbook-and-nested-json-targets), [the single-file database and columnar targets](#sqlite-orc-and-arrow-targets), [the Parquet targets](#parquet-targets) and [the document limits](#document-limits).

### Image headers

| Target | What it drives | Entry point | Seeds |
|---|---|---|---:|
| `image_header` | The decode-bomb pre-flight: format sniff, container header, dimension budget, `image::Limits` and the EXIF orientation walk | `iqleb_core::fuzz::decode_image_header` | 14 |

The target reads the header only, for the same reason as `parquet_page_header` and `excel_dimensions`: the code under test is the code that decides. Decoding the pixels afterward would spend the iteration budget on work that the pre-flight already approved.

The surface is offset arithmetic over bytes that the file chooses:

- PNG chunk lengths and CRCs
- TIFF IFD offset chains
- the nested RIFF and VP8X sizes of WebP
- the logical screen descriptor of GIF
- the TIFF-in-JPEG structure that the orientation lookup walks

The corpus holds both halves of the guard's contract:

- real 4×4 and 16×16 files of each format (PNG, JPEG, GIF, WebP, TIFF and BMP), which must keep reading;
- PNG files of 57 bytes that declare 20000×20000, 64000×64000 and `u32::MAX` square, which must keep being refused.

`core/tests/malformed_inputs/` replays both on the stable toolchain.

### Add-on data

An add-on is a program that Iqleb does not trust, so everything it says is fuzzed. The seeds of `addon_protocol` and `addon_manifest` come from the [test vectors](../../docs/reference/add-ons/README.md#test-vectors).

| Target | What it drives | Entry point | Seeds |
|---|---|---|---:|
| `addon_protocol` | The message reader and the order of messages. The first byte picks the task: `i` is an inspection, `p` a conversion by an add-on with a program, and any other byte a conversion without one. Every line after it is one message | `iqleb_core::fuzz::addon_protocol` | 43 |
| `addon_manifest` | The reader of `addon.json` | `iqleb_core::fuzz::addon_manifest` | 35 |
| `addon_output` | The checks on a finished output file. The first byte, modulo 10, picks the format | `iqleb_core::fuzz::addon_output` | 19 |

`core/tests/fuzz_addons.rs` replays the seeds on the stable toolchain.

### Full-read targets

Each full-read target runs a whole conversion on the bytes, written to a temporary file. Unless a row says otherwise, it calls `convert_with_resources`, the entry that the command line uses, with a 256 MiB resource budget. A hostile input must therefore end as a refusal.

None of these targets has a dictionary.

#### Tables and containers

| Target | What it drives | Entry point | Seeds |
|---|---|---|---:|
| `xlsx_read` | XLSX to CSV | `iqleb_core::fuzz::read_xlsx` | 19 |
| `xls_read` | XLS to CSV | `iqleb_core::fuzz::read_xls` | 10 |
| `xlsb_read` | XLSB to CSV | `iqleb_core::fuzz::read_xlsb` | 15 |
| `ods_read` | ODS to CSV | `iqleb_core::fuzz::read_ods` | 10 |
| `avro_read` | Avro to CSV | `iqleb_core::fuzz::read_avro` | 10 |
| `stata_read` | Stata to CSV | `iqleb_core::fuzz::read_stata` | 14 |
| `xpt_read` | SAS transport to CSV | `iqleb_core::fuzz::read_xpt` | 11 |
| `jsonl_read` | JSONL to CSV | `iqleb_core::fuzz::jsonl_read` | 14 |
| `xml_read` | XML to CSV | `iqleb_core::fuzz::read_xml` | 10 |
| `html_tables_read` | The tables of an HTML file to CSV | `iqleb_core::fuzz::read_html_tables` | 10 |
| `geojson_read` | GeoJSON to CSV | `iqleb_core::fuzz::read_geojson` | 11 |
| `gpx_read` | GPX to CSV | `iqleb_core::fuzz::read_gpx` | 11 |
| `kml_read` | KML to CSV | `iqleb_core::fuzz::read_kml` | 10 |
| `kmz_read` | KMZ to CSV | `iqleb_core::fuzz::read_kmz` | 10 |
| `shapefile_read` | Shapefile to CSV. The input is the `.shp` file; the shim builds a matching `.shx` index and `.dbf` table beside it | `iqleb_core::fuzz::read_shapefile` | 25 |
| `geopackage_read` | GeoPackage to CSV | `iqleb_core::fuzz::read_geopackage` | 19 |
| `cab_read` | CAB to ZIP | `iqleb_core::fuzz::read_cab` | 15 |
| `iso_read` | ISO to ZIP | `iqleb_core::fuzz::read_iso` | 14 |

#### Documents and presentations

| Target | What it drives | Entry point | Seeds |
|---|---|---|---:|
| `pdf_to_docx` | PDF to DOCX | `iqleb_core::fuzz::pdf_to_docx` | 21 |
| `pdf_to_pptx` | PDF to PPTX | `iqleb_core::fuzz::pdf_to_pptx` | 20 |
| `pdf_tables` | The tables of a PDF to XLSX, CSV, TSV, PSV, JSON, JSONL, Parquet, Arrow or ODS, picked by the last byte of the input | `iqleb_core::fuzz::pdf_tables` | 21 |
| `docx_import` | DOCX to Markdown | `iqleb_core::fuzz::docx_import` | 36 |
| `odt_import` | ODT to Markdown | `iqleb_core::fuzz::odt_import` | 6 |
| `epub_import` | EPUB to Markdown | `iqleb_core::fuzz::epub_import` | 8 |
| `fb2_import` | FB2 to Markdown | `iqleb_core::fuzz::fb2_import` | 5 |
| `eml_import` | EML to Markdown | `iqleb_core::fuzz::eml_import` | 24 |
| `mbox_import` | MBOX to HTML | `iqleb_core::fuzz::mbox_import` | 13 |
| `ipynb_import` | Jupyter notebook to HTML | `iqleb_core::fuzz::ipynb_import` | 11 |
| `markdown_import` | Markdown to DOCX | `iqleb_core::fuzz::markdown_import` | 20 |
| `asciidoc_import` | AsciiDoc to DOCX | `iqleb_core::fuzz::asciidoc_import` | 14 |
| `rst_import` | reStructuredText to DOCX | `iqleb_core::fuzz::rst_import` | 14 |
| `html_import` | HTML to DOCX | `iqleb_core::fuzz::html_import` | 17 |
| `rtf_import` | RTF to DOCX | `iqleb_core::fuzz::rtf_import` | 17 |
| `rtfd_import` | RTFD text and attachments to Markdown and plain text; see [Targets with another entry](#targets-with-another-entry) | `iqleb_core::fuzz::rtfd_import` | 10 |
| `text_clipping_import` | A text clipping to DOCX, or to Markdown and plain text; see [Targets with another entry](#targets-with-another-entry) | `iqleb_core::fuzz::text_clipping_import` | 10 |
| `text_document` | A `.txt` file to DOCX, Markdown, HTML, EPUB or ODT, picked by the last byte of the input | `iqleb_core::fuzz::text_document` | 20 |
| `odp_import` | ODP to PPTX | `iqleb_core::fuzz::odp_import` | 10 |
| `slide_render` | A deck to PNG, JPG or PDF, picked by the length of the input, because the last byte of a ZIP file is almost always 0. The deck is read as an ODP when its first 128 bytes name `opendocument.presentation`, and as a PPTX otherwise | `iqleb_core::fuzz::slide_render` | 20 |
| `pptx_inspect` | `inspect` on a PPTX deck | `iqleb_core::fuzz::pptx_inspect` | 11 |

#### Captions

| Target | What it drives | Entry point | Seeds |
|---|---|---|---:|
| `srt_read` | SRT to WebVTT | `iqleb_core::fuzz::srt_read` | 19 |
| `vtt_read` | WebVTT to SRT | `iqleb_core::fuzz::vtt_read` | 18 |
| `lrc_read` | LRC lyrics to SRT: timestamps, ID tags, offset, word timestamps and the end-time rule | `iqleb_core::fuzz::lrc_read` | 14 |
| `ass_read` | The input as ASS to SRT, then as SSA to ASS | `iqleb_core::fuzz::ass_read` | 13 |
| `ttml_read` | TTML to SRT | `iqleb_core::fuzz::ttml_read` | 10 |
| `sbv_read` | SBV to TTML | `iqleb_core::fuzz::sbv_read` | 10 |
| `microdvd_read` | MicroDVD at 25 frames per second to SRT | `iqleb_core::fuzz::microdvd_read` | 13 |

#### Images, fonts and models

| Target | What it drives | Entry point | Seeds |
|---|---|---|---:|
| `image_decode` | An image to BMP, or to PNG when the input is a BMP. The magic bytes pick the input extension | `iqleb_core::fuzz::image_decode` | 20 |
| `tga_decode` | TGA to PNG | `iqleb_core::fuzz::tga_decode` | 15 |
| `pnm_decode` | PNM to PNG | `iqleb_core::fuzz::pnm_decode` | 15 |
| `qoi_decode` | QOI to PNG | `iqleb_core::fuzz::qoi_decode` | 14 |
| `ico_decode` | ICO to PNG | `iqleb_core::fuzz::ico_decode` | 15 |
| `icns_decode` | ICNS to PNG | `iqleb_core::fuzz::icns_decode` | 14 |
| `psd_decode` | PSD to PNG | `iqleb_core::fuzz::psd_decode` | 17 |
| `raw_preview_decode` | The preview of a camera raw file to PNG. The input is read as a CR3 when bytes 4 to 7 are `ftyp`, and as a DNG otherwise | `iqleb_core::fuzz::raw_preview_decode` | 21 |
| `svg_decode` | SVG to PNG, on a [64 MiB thread](#svg-targets-run-on-a-64-mib-thread) | `iqleb_core::fuzz::svg_decode` | 32 |
| `svg_pdf` | SVG to PDF through the vector or the image route, picked by the last byte of the input, on the same 64 MiB thread size | `iqleb_core::fuzz::svg_pdf` | 32 |
| `font_decode` | WOFF to WOFF2, WOFF2 to WOFF, and OTF, EOT and TTF to WOFF2, picked by the signature. Each member of a font collection is written as TTF and as WOFF2 | `iqleb_core::fuzz::font_decode` | 38 |
| `model_decode` | A 3D model to the other two of STL, OBJ and PLY. The first byte picks the input format and the rest is the file | `iqleb_core::fuzz::model_decode` | 23 |
| `image_pdf` | An image to PDF through the single-image route, the JPEG passthrough and the TIFF page order included. The magic bytes pick the input extension, and the last byte picks the page size, the orientation and a margin of 0, 10 or 20 mm | `iqleb_core::fuzz::image_pdf` | Those of `image_decode` |

`image_pdf` has no committed corpus. To run it with `cargo fuzz` directly, use a temporary copy of `corpus/image_decode`.

#### Audio and video

| Target | What it drives | Entry point | Seeds |
|---|---|---|---:|
| `wav_decode` | WAV to FLAC | `iqleb_core::fuzz::wav_decode` | 17 |
| `aiff_decode` | AIFF to WAV | `iqleb_core::fuzz::aiff_decode` | 15 |
| `flac_decode` | FLAC to AIFF | `iqleb_core::fuzz::flac_decode` | 15 |
| `mp3_decode` | MP3 to WAV | `iqleb_core::fuzz::mp3_decode` | 10 |
| `ogg_vorbis_decode` | Ogg Vorbis to WAV | `iqleb_core::fuzz::ogg_vorbis_decode` | 12 |
| `m4a_decode` | M4A to WAV | `iqleb_core::fuzz::m4a_decode` | 10 |
| `caf_decode` | CAF to WAV | `iqleb_core::fuzz::caf_decode` | 63 |
| `au_decode` | AU to WAV | `iqleb_core::fuzz::au_decode` | 28 |
| `alac_encode` | The ALAC encoder; see [Targets with another entry](#targets-with-another-entry) | `iqleb_core::fuzz::alac_encode` | 11 |
| `bmff_remux` | The MP4, MOV, 3GP, 3G2 and M4V reader into the Matroska, 3GP and M4V writers | `iqleb_core::fuzz::bmff_remux` | 29 |
| `matroska_remux` | The MKV and WebM reader into the MP4 writer | `iqleb_core::fuzz::matroska_remux` | 18 |
| `ts_remux` | The MPEG-TS and M2TS reader into the MP4 writer | `iqleb_core::fuzz::ts_remux` | 23 |
| `ps_remux` | The MPEG-PS and VOB reader into the Matroska writer | `iqleb_core::fuzz::ps_remux` | 15 |

The four `*_remux` targets call `convert_video` directly with a 256 MiB memory limit. Each reads its output again and panics when the packet count differs or when Iqleb's own reader refuses the file.

#### Targets with another entry

- `pptx_inspect` runs `inspect`, not a conversion.
- `alac_encode` has no file input. Its first two bytes pick the sample depth and the channel count. The rest are 32-bit samples, encoded packet by packet, and each packet is checked against Apple's output bound.
- `rtfd_import` calls the RTFD reader and the Markdown and plain-text writers directly. The input is an RTF text, or a count byte and up to 16 attachments followed by the RTF text.
- `text_clipping_import` converts a property list to DOCX through `convert_with_resources`. Any other input goes directly to the resource-fork reader and the Markdown and plain-text writers.
- `font_decode` reads and writes the members of a font collection directly.

#### Seeds of the full-read targets

The seeds are the repository fixtures and deterministic variants of them: truncations, a flipped byte, and hand-built Avro containers and DOCX packages.

Four targets use copies of other seeds, so Git stores each file once:

| Target | Seeds copied from |
|---|---|
| `text_document` | `sniff_delimiter` |
| `slide_render` | `pptx_inspect`, and the ODP files of `odp_import` |
| `pdf_tables` | `pdf_to_docx` |
| `svg_pdf` | `svg_decode` |

At run time `cargo xtask fuzz-smoke` adds the cached, pinned conformance files of the same format. Eight full-read targets have no format mapped in `xtask/src/fuzz_smoke/seeds.rs` and run from their committed seeds alone: `alac_encode`, `font_decode`, `model_decode`, `jsonl_read`, `text_document`, `slide_render`, `pdf_tables` and `svg_pdf`.

[The stable replay](#without-nightly-the-stable-replay) lists the tests that replay these seeds without nightly.

#### SVG targets run on a 64 MiB thread

`svg_decode` and `svg_pdf` run each input on a scoped thread with a 64 MiB stack. `usvg` builds the tree by recursing once per nested group, on the thread that calls the converter. The AddressSanitizer build of a fuzz target uses several times the stack of a normal build per frame.

The committed `svg_deep_nesting` seed is nested below the SVG depth limit. On libFuzzer's 8 MiB main-thread stack it overflows when the seeds are loaded. Without AddressSanitizer the same file converts on a default 2 MiB thread, as the stable replay shows.

With the larger stack, `cargo xtask fuzz-smoke` and a plain `cargo +nightly fuzz run svg_decode` need no `ulimit -s` on any platform. [Platforms](#platforms) describes the setup that Windows needs. A recursion that grows past the depth limit still overflows the stack. `xtask/tests/fuzz_smoke_real.rs` runs `svg_decode` from its committed seeds when nightly and cargo-fuzz are installed.

### Archive targets

Each archive target writes the bytes to one temporary file with the suffix in the table, runs `inspect`, and then converts the file to ZIP, TAR, TAR.GZ and 7z through `convert_with_resources` with a 256 MiB resource budget.

The format is read from the content, so a target also reaches the other readers whenever a mutation changes the signature. A run is clean when every conversion ends in a value or a classified refusal. The target returns the number of conversions that succeeded.

| Target | Input suffix | Entry point | Seeds |
|---|---|---|---:|
| `archive_zip` | `.zip` | `iqleb_core::fuzz::archive_zip` | 36 |
| `archive_gzip` | `.gz` | `iqleb_core::fuzz::archive_gzip` | 19 |
| `archive_tar` | `.tar` | `iqleb_core::fuzz::archive_tar` | 33 |
| `archive_targz` | `.tgz` | `iqleb_core::fuzz::archive_targz` | 20 |
| `archive_zstd` | `.zst` | `iqleb_core::fuzz::archive_zstd` | 20 |
| `archive_xz` | `.xz` | `iqleb_core::fuzz::archive_xz` | 17 |
| `archive_bzip2` | `.bz2` | `iqleb_core::fuzz::archive_bzip2` | 13 |
| `archive_lz4` | `.lz4` | `iqleb_core::fuzz::archive_lz4` | 15 |
| `archive_tarzst` | `.tar.zst` | `iqleb_core::fuzz::archive_tarzst` | 18 |
| `archive_tarxz` | `.tar.xz` | `iqleb_core::fuzz::archive_tarxz` | 18 |
| `archive_tarbz2` | `.tar.bz2` | `iqleb_core::fuzz::archive_tarbz2` | 18 |

None of these targets has a dictionary.

The targets set `IQLEB_MEMORY_BUDGET_MB=256` in `init`. `inspect` and format detection therefore run under the same 256 MiB budget as the conversions, not under the machine's default share. libFuzzer's malloc hook counts the size that a decoder asks for, not the memory it touches.

7z, CAB and ISO have their own targets and corpora: `archive_sevenz`, `cab_read` and `iso_read`.

#### Archive seeds

The seeds are the hostile-archive corpus described in [Hostile input, fuzzing and cross-tool checks](../../docs/reference/formats/archives/entries-limits-and-testing.md#hostile-input-fuzzing-and-cross-tool-checks). It holds well-formed archives that must keep reading, and archives of each defect class. The expected outcome of each seed is committed in `core/tests/archive_formats/corpus.rs`.

The builders in that file and in `core/tests/archive_formats/codec_corpus.rs` produce the corpus files. This command rewrites them:

```sh
IQLEB_WRITE_ARCHIVE_SEEDS=1 cargo test -p iqleb-core --test integration archive_formats::corpus_replay
```

Without the variable, the same test fails when a committed file differs from its builder.

An expected outcome holds under the 256 MiB budget of the targets, so `corpus_replay` converts every seed under that budget too. For example, `xz_dictionary_bomb` declares a dictionary of about 4 GiB and is refused as `archive-needs-memory`. Under a budget above the declared size, the same file is not refused up front and ends as `read-failed`.

The seeds replay on the stable toolchain through `core/tests/fuzz_conversions.rs` and `core/tests/malformed_inputs/fuzz_seeds.rs`.

### Document limits

`document_security` drives four arms for every input:

- the strict ZIP-directory and actual-expansion policy for OOXML packages
- the bounded XML and relationship events
- the raw-PDF pre-flight
- the PDF parser-accounting budget

It calls the limit checks without a document reader around them. A clean run is evidence about these checks only. It does not show that DOCX, PDF, PPTX or ODP conversion is free of defects, that an in-process timeout is hard, or that the operating system isolates a helper process from the network. Document conversion uses no such helper process.

### Parquet targets

The `parquet_*` targets are the only ones with a dictionary. `fuzz-smoke` passes `dict/parquet.dict` to them.

#### `parquet_read`: a footer-aware mutator

Parquet is the input format whose every type, row count, page offset and dictionary size comes from the file's own metadata, so a crafted footer steers allocation directly.

A random byte flip almost anywhere in a footer destroys the shape that the target exists to reach. With the default mutator, most inputs fail before the walk starts. `parquet_read` therefore has a custom mutator (`fuzz_mutator!`, in `libfuzzer-sys` 0.4.6 or later; the lockfile pins 0.4.13).

The mutator detects a footer-shaped buffer: a leading `PAR1` and a trailing `[metadata_len][PAR1]`. It flips bytes only in the metadata region and keeps the magic and the trailer. The mutations then land on the field headers, varints, list counts and lengths that the guard and the decoder can disagree about. Any other buffer gets the default mutator.

The unit tests in `iqleb_core::footer_mutator` pin the mutator on the stable toolchain: the magic and the trailer do not change over 512 seeds, a seed always gives the same mutation, different seeds give different ones, only the metadata region changes, nothing panics, and mutated footers walk or are refused cleanly.

Every batch is also rendered to JSON, as `nested_json` renders its own batch. A nested Parquet group therefore drives `nested::array_value_to_json` under the `nested::MAX_NESTED_DEPTH` guard. Here the schema comes from the file's own `SchemaDescriptor`, not from the inference in `read/json.rs`, which already bounds the depth.

#### `parquet_walk_diff`: the walk against the decoder

The walk half runs in-process and refuses most input at fuzz speed. Input that the walk accepts runs in a child process, capped by AddressSanitizer's `hard_rss_limit_mb` at 2048 MiB. Input without a recognizable Parquet footer is refused before a child starts.

The child takes the footer as the reader loads it, corrections included, and runs the reader's page-header check. It decodes pages only when that check admits them. A refusal ends the child cleanly. So does a panic, because the reader contains panics in footer load, page checks and decoding.

A dead child is a finding: memory that the walk should have refused, or a death that the reader cannot contain either. The parent then panics, so the input lands in `crash-*` and the run fails.

The stable tests in `iqleb_core::walk_diff` pin the known cases:

- `column_chunk_negative_offset`, and `page_levels_bit_overrun_second_page`, which fails in page decoding, end the child cleanly.
- `people.parquet` decodes cleanly.
- The walk refuses the footer `footer_field4_i08_oom`.
- Under an address-space cap, a huge declared row-group list kills the child instead of allocating. This test runs on Linux only.

The corpus of the target is empty on purpose. A seed that shows a real difference would fail every run.

#### `parquet_page_header`: a walk without a panic guard

This target feeds arbitrary bytes straight into the page-header walk of `parquet_guard` (`read_page_header` and `validate_page`) with no `catch_unwind` boundary. `parquet_read` differs: it runs the guards and reports the panics that they recover.

The missing boundary is deliberate. The walk is Iqleb's own code and must be free of panics by construction. A panic here is a defect to fix, so it fails the run and is not reported as a near-miss, as a recovered panic of the `parquet` crate is.

cargo-fuzz builds with overflow checks on, so an integer overflow in the walk panics here; see [A note on overflow-checks](../../docs/engineering/fuzz-runs/run-log-and-targets.md#a-note-on-overflow-checks). The committed seed `v2_levels_sum_overflow` pins one such case, the `i32` sum of the level lengths in a v2 page header.

### ZIP, workbook and nested JSON targets

#### `zip_expansion`

The target walks the End Of Central Directory record, the ZIP64 locator and every central-directory header. These hold offsets, lengths and `0xFFFF` and `0xFFFFFFFF` sentinels that the file chooses, followed with manual arithmetic and raw seeks.

The same bytes then go through the `.gz`, `.zst`, `.bz2`, `.xz` and `.lzma` decoder stacks (`.zstd` selects the same stack as `.zst`). Those stacks hold the decoded-byte ceiling, the cap on the zstd window log, and the `ExpansionTrip` of each reader, which restores a `DecompressionBomb` from an `io::Error`.

#### `excel_dimensions`

The target lists the raw sheet names that it can read from bounded `workbook.xml` metadata. It then resolves each name to a relationship id, a part path and a `<dimension ref>`, entirely by scanning XML for start tags and quoted attribute values. It also sums the `table:number-rows-repeated` runs of `.ods` files. This is several hundred lines of index arithmetic over untrusted text, next to `str` slicing.

It also drives `check_measured_extent`, which streams the whole sheet part in chunks of 64 KiB and tracks the furthest `<row r=…>` and `<c r=…>`. A tag that straddles a chunk boundary is reassembled.

The pre-flight sizes a `<dimension ref>` with checked `u64` arithmetic. The size measures `last - first`, so a narrow box at an extreme offset declares only a few cells. `reject_unaddressable_ref` therefore also refuses a ref that names a cell outside Excel's grid of 16,384 × 1,048,576, or that runs backwards.

The target fuzzes these refusals, not the workbook readers. Its shim calls only `check_declared_cells`, `check_measured_extent` and `check_ods_document`, and never opens a workbook with `calamine`. A run that reports an overflow inside `calamine::xlsx` means that the surface of the shim has changed. `xls_read`, `xlsb_read` and `ods_read` reach the `calamine` readers.

Iqleb reads the sheets of an `.xlsx` file as a stream, where a damaged `<dimension>` does not stop the read. The test `an_absurd_dimension_ref_no_longer_reaches_calamines_arithmetic` in `core/tests/malformed_inputs/workbook_limits.rs` pins this. It builds its own inputs. They are not seeds, because they would only repeat the pre-flight that the unit tests of `read::dimensions` cover ref by ref.

#### `nested_json`

The target applies the production reader's choice of the top-level array or wrapper and its refusal of records that are not objects. It then aims at the shape machinery: two recursive functions, `infer_value_type` and `TypeAcc::absorb`, that walk a structure the file chooses. A batch decode and a render back to JSON follow.

### SQLite, ORC and Arrow targets

#### `sqlite_read`

The target writes each input to one real `.sqlite` file and drains the first ordinary table through the production worker-thread reader. This covers the boundary between Iqleb's header check, table selection and identifier quoting, and SQLite's own parser.

Each case has its own temporary directory, so any `-wal` and `-shm` files that SQLite creates are removed with the input and do not accumulate.

WAL behavior itself needs a database, coordinated companion files and a live writer, which one buffer cannot represent. The SQLite integration tests cover it.

#### `orc_read`

The target writes the bytes as one `.orc` file and drives the production reader through its tail, postscript, metadata, schema and stripe paths. It then drains and renders every decoded batch.

The valid seed is Apache ORC's `TestOrcFile.test1.orc` example, taken from the `orc-rust` integration fixtures. A malformed seed covers the early refusals. Mutations therefore start from a small, real file that reaches the reader's bounded compression and allocation checks. The third-party decoder is not treated as a trusted boundary.

#### `arrow_ipc_read`

The target writes the bytes as one `.arrow` file and drives the production reader through the pre-flight, the `FileReader` construction and every batch. Every seed must be refused or read without a panic or an oversized allocation. The seeds are a valid file and crafted ones:

- a footer block that declares a body of a terabyte
- LZ4 and ZSTD buffers that declare an uncompressed length of 2^45 bytes
- a null column that declares 2^31 rows
- a run-end encoded column with a huge row count
- a schema with a time unit out of range

## Running

`cargo-fuzz` needs a nightly toolchain and libFuzzer:

```sh
rustup toolchain install nightly
cargo install cargo-fuzz
```

Then, from the `core/` directory:

```sh
# List the targets.
cargo +nightly fuzz list

# Fuzz one target (runs until you Ctrl-C or it finds a crash).
cargo +nightly fuzz run sniff_delimiter

# Run in spare cycles: cap the time and parallelism.
cargo +nightly fuzz run json_read -- -max_total_time=120 -jobs=4

# Just check that every target still builds.
cargo +nightly fuzz build
```

`cargo fuzz run` uses `corpus/<target>/` as output as well as input. It writes every input that it finds interesting back there, so one run of 60 seconds can leave a thousand untracked files. Check `git status` before you stage files, and commit only the seeds you meant to add. `git clean` on that directory removes the rest.

### The fuzz lockfile

`core/fuzz` is its own Cargo workspace with its own `Cargo.lock`. That lockfile must pin every crate it shares with the product at the version in the root `Cargo.lock`. The targets then fuzz the decoders that users run, and a fuzz build leaves the tree clean.

The `fuzz_lockfile` xtask test, part of `cargo test --workspace`, fails when the two differ, for example after a dependency update in the root workspace. To refresh the fuzz lockfile, run this from the repository root:

```sh
cp Cargo.lock core/fuzz/Cargo.lock
cargo update --workspace --manifest-path core/fuzz/Cargo.toml
```

`cargo update --workspace` keeps every version that the copied lockfile pins. It adds only the fuzz-only crates, such as `libfuzzer-sys`, and drops the crates that the fuzz targets don't use.

## Seed corpora

The seed corpora under `corpus/<target>/` are committed. They come from the shared fixtures in [`core/tests/fixtures`](../tests/fixtures) and from the edge cases of the unit and integration tests, such as nested JSON, integer overflow, duplicate columns, quoting, byte order marks and truncated input. The fuzzer therefore starts from inputs that already reach deep into each parser.

Seeds are generated deterministically, with fixed ZIP and gzip timestamps, so a seed changes only when someone means it to.

### Malformed binary seeds

The corpora of `zip_expansion`, `excel_dimensions`, `nested_json` and `parquet_read` add deliberately malformed files to the well-formed ones, so a mutation starts from something already at the edge:

- truncated and padded End Of Central Directory records
- `0xFFFF` sentinels with no ZIP64 record behind them
- a ZIP64 locator that points past the end of the file
- declared entry sizes of 3 GiB and 100 GiB
- `name`, `extra` and `comment` lengths of `0xFFFF` with nothing behind them
- unterminated XML tags and unclosed attribute quotes
- multibyte UTF-8 pressed against every slice boundary
- `.ods` repeat runs of `u64::MAX`
- a zstd frame of 2.4 KB that decodes to 78 MB
- a zstd frame that declares a window of 1 GiB
- a Parquet footer whose declared length is `0xFFFFFFFF`

Every seed of these four targets is under 2.5 KB, because a bomb is small by nature.

### SQLite and ORC seeds

The SQLite corpus has three deterministic seeds:

- a file with only the header, which is refused
- a valid database with quoted identifiers
- a hostile database with a column name that is not UTF-8, which must give a clean error

The ORC corpus pairs a malformed file that holds only the magic bytes with the Apache ORC example, which has scalar, binary and nested columns. The example is part of the `orc-rust` integration fixtures, which record its Apache ORC origin. It is small enough to mutate well and still has a real postscript, metadata and stripe layout.

## Bounded local campaign: `cargo xtask fuzz-smoke`

```sh
cargo xtask fuzz-smoke --minutes 30
cargo xtask fuzz-smoke --per-target-seconds 180 --targets avro_read,pdf_to_docx
```

The command needs the nightly toolchain and cargo-fuzz. They are developer tools, not product dependencies. Without them the command prints the install lines and exits 1.

These are the main options; `cargo xtask fuzz-smoke --help` lists all of them.

| Option | Meaning |
|---|---|
| `--minutes` | Total budget, split evenly across the targets that run |
| `--per-target-seconds` | Budget of each target. Give this or `--minutes` |
| `--targets` | Comma-separated target names. Without it, every target runs |
| `--rss-mb` | Passed as `-rss_limit_mb` and `-malloc_limit_mb`. Default 2048 |
| `--timeout-secs` | Passed as `-timeout`. Default 20 |
| `--seeds fixtures` | Skips the cached conformance files |

Each target also gets its own `-max_len`.

A target starts from a temporary corpus that holds the committed seeds and the cached conformance files of its format, which `node scripts/corpus/fetch.mjs` downloads. `image_pdf`, which has no committed corpus, takes the committed `corpus/image_decode` seeds and the cached image files. Nothing is written back to `corpus/`.

For each target the command prints the runs, the executions per second, the new units, the coverage, and the crash count with a generic class: `panic`, `oom`, `timeout`, `stack-overflow` or `crash`. It writes the same table to `target/fuzz-smoke/<date>.md`, and exits 1 when any target crashed.

libFuzzer stops a target at its first crash, so a run reports at most one crash class per target. The command does not group duplicates across runs.

### Crash artifacts

A crash input is minimized with `cargo fuzz tmin` into `$IQLEB_FUZZ_ARTIFACTS`. The default is `iqleb-fuzz-artifacts` in the user cache directory, created with mode 0700. Next to the original `crash-*`, `oom-*` or `timeout-*` input, only the smallest `minimized-from-*` file is kept. A directory inside the repository is refused before it is created.

The command prints no input bytes, stack or crash site. A memory-class or panic finding is a private vulnerability report ([`SECURITY.md`](../../SECURITY.md)), so never paste, commit or attach the artifact to a public issue.

See also the [local smoke routine](../../docs/engineering/fuzz-runs.md#local-smoke-routine).

### Platforms

The command and its tests are regularly exercised on Linux only, where cargo-fuzz runs libFuzzer with AddressSanitizer. cargo-fuzz sanitizer support on macOS and Windows differs from Linux. The `fuzz-smoke` tests were run on Windows 11 on 2026-11-21, with the [results described below](#rust-panics-on-windows-leave-no-input). Treat a result from a platform other than Linux as unverified.

The cache directories follow the platform:

| Platform | User cache directory |
|---|---|
| Linux | `$XDG_CACHE_HOME` or `~/.cache` |
| macOS | `~/Library/Caches` |
| Windows | `%LOCALAPPDATA%` |

`$IQLEB_CORPUS_CACHE` and `$IQLEB_FUZZ_ARTIFACTS` override the two directories that Iqleb keeps there. The 0700 mode is applied on Unix only. On Windows the artifact directory gets the default ACL of the user profile, so keep it under the profile.

#### Linking on Windows

On Windows `fuzz-smoke` links fuzz targets with the MSVC `link.exe`, not with the `rust-lld.exe` that `.cargo/config.toml` sets for other builds. With `rust-lld.exe` the nightly toolchain asks for `librustc-nightly_rt.asan.a`, which it does not ship for Windows, and no target links.

A linker set in `CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER` is kept. A direct `cargo +nightly fuzz` command does not get the `link.exe` default, so set the variable to `link.exe` first.

When a target does not build, `fuzz-smoke` prints up to ten of the compiler's or linker's error lines. It never prints the output of a target that started.

#### The sanitizer runtime on Windows

A fuzz target on Windows is linked against the AddressSanitizer runtime `clang_rt.asan_dynamic-x86_64.dll`. The MSVC build tools install it under `VC\Tools\MSVC\<version>\bin\Hostx64\x64`, which is not on `PATH` by default. A target then builds and fails to start with `STATUS_DLL_NOT_FOUND`. `fuzz-smoke` names the library when that happens.

The three tests in `xtask/tests/fuzz_smoke_real.rs` that start a target are ignored on Windows, so a test run there reports them as ignored, not as passed. To run them on Windows, add the folder to `PATH` and pass `--ignored`.

#### Rust panics on Windows leave no input

On Windows the crash input of a Rust panic is not kept. The `libfuzzer-sys` panic hook ends the target with `std::process::abort()`, which on Windows is a fast-fail. The process exits with `0xc0000409` and no signal or exception handler runs, so libFuzzer never writes the `crash-*` file and there is nothing to minimize.

`fuzz-smoke` still counts the crash, names its class and exits 1. Its closing message says how many crashes left no input file. Reproduce such a finding on Linux to get the input.

A finding that libFuzzer detects itself is kept on Windows: the planted allocation over `-malloc_limit_mb` in the tests writes its `oom-*` file. The planted-crash test skips its crash-file assertion for the panic on Windows and prints why. Both observations are from Windows 11 on 2026-11-21, with the runtime folder on `PATH`.

## When a crash is found

`cargo-fuzz` writes the offending input to `fuzz/artifacts/<target>/` and prints the path. Reproduce and minimize it with:

```sh
cargo +nightly fuzz run   <target> fuzz/artifacts/<target>/crash-<hash>
cargo +nightly fuzz tmin  <target> fuzz/artifacts/<target>/crash-<hash>
```

Do not paste the input or its trace into a public issue or pull request. A memory-class or panic finding goes to private vulnerability reporting ([`SECURITY.md`](../../SECURITY.md)).

Once the underlying defect is fixed, add the minimized input to `corpus/<target>/` as a regression seed. For a target in the stable replay below, the seed is then also checked without nightly.

### Which crash inputs belong in the corpus

A fuzz run starts each target from these corpora, so a seed that crashes would end the run before the fuzzer explores anything.

- No committed seed may cause a panic that escapes to the caller. Until the defect is fixed, such an input belongs in an `#[ignore]`d test that builds the input itself.
- The crashing bytes of a defect that a panic guard recovers do belong in the corpus. They pin the guard: the replay passes while the guard holds and fails as soon as someone removes or breaks it.

These `parquet_read` seeds pin a guard or a check:

| Seed | What it pins |
|---|---|
| `column_chunk_negative_offset` | `guarded()`, the panic guard around the steps before page decoding |
| `page_levels_bit_overrun_second_page` | `PanicGuardedPages`, the panic guard around page iteration |
| `page_uncompressed_size_overrun` | `check_page_headers`, the page-header check before page decoding |
| `page_type_unknown` | The same page-header check |
| `metadata_truncated_double` | The handling of a footer whose metadata is cut inside a double |

These stay as regression seeds only:

- `page_size_overrun`, `metadata_walk_resync_double` and `page_header_stats_len_overrun`, which version 59 of the `parquet` crate handles without a panic.
- `page_levels_bit_overrun`, the same overrun as above in the first data page of a column. The level check of the page pre-flight refuses it (`the footer is damaged`) before the decoder runs, so it does not pin the page-iteration guard.

## Without nightly: the stable replay

`cargo-fuzz` needs nightly. On any other toolchain, ordinary tests replay the committed seeds and hold each to the same contract: a value or a classified `IqlebError`, never a panic.

| Test file | What it replays | Needs |
|---|---|---|
| [`core/tests/malformed_inputs/fuzz_seeds.rs`](../tests/malformed_inputs/fuzz_seeds.rs) | The seeds of 31 targets: every text parser, `image_header`, every archive target but `archive_sevenz`; `srt_read` and `vtt_read`; and the binary parsers except `comic_pdf`, `dbf_read`, `fwf_read`, `parquet_walk_diff` and `document_security`. Each seed runs through the public `inspect` API under every extension its corpus is relevant to. The seeds of `zip_expansion`, `excel_dimensions`, `sqlite_read`, `orc_read`, `arrow_ipc_read` and `parquet_read` also run through `convert` | Nothing. It runs in `cargo test --workspace` |
| `core/tests/fuzz_conversions.rs` | The seeds of 81 targets through their fuzz entry points: `archive_sevenz`, `comic_pdf`, the archive targets and the full-read targets except `image_pdf` and those below. A separate test replays the `image_decode` seeds through `image_pdf` | The `fuzzing` feature |
| `core/tests/fuzz_addons.rs` | The seeds of the three add-on targets | The `fuzzing` and `addons` features |

```sh
cargo test -p iqleb-core --features fuzzing --test fuzz_conversions
```

No stable test replays the seeds of `dbf_read`, `fwf_read`, `epub_import`, `fb2_import` and `odt_import`. `document_security` and `parquet_walk_diff` have no seeds.

`fuzz_seeds.rs` collects panics and does not let the first one end the sweep, so a failure names every offending seed at once.

## How panic guards work under fuzzing

The harness of `libfuzzer-sys` installs a process-wide panic hook (`initialize()`, run once at process start). The hook prints the panic and calls `std::process::abort()` before any unwinding starts, so an inner `catch_unwind` never runs. No build profile changes that. The crate's source describes the hook as a deliberate workaround, because `-C panic=abort` cannot be used alongside compiler plugins.

With that hook alone, a panic that Iqleb recovers (`PanicGuardedPages`, `core/src/read/parquet/pages.rs`) looks the same as one that escapes. Only the second breaks the contract of `core/src/fuzz.rs`.

Every `fuzz_target!` therefore runs `iqleb_core::fuzz::install_panic_hook()` in its `init`, which wraps libFuzzer's hook after `initialize()` has installed it:

- A panic inside a live `crate::panic_scope` region, the region that a guard's `catch_unwind` recovers from, is reported once per source location as `iqleb: recovered panic at …` and unwinds into its guard.
- Every other panic still reaches libFuzzer's hook and aborts at the panic point, so the grouping of crashes by stack frame does not change.

## Implementation

Each target calls into `iqleb-core` through its `fuzzing` feature, which exposes thin, byte-oriented shims over parsers that are otherwise internal (`core/src/fuzz.rs` and `core/src/fuzz/`). The shims carry no stability guarantees and exist only for this harness.
