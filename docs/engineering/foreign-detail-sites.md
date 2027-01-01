# Sites that keep the `foreign` detail tag

This page lists the places in `core/src` that give an error the `foreign` detail tag, with the reason for each, and describes the tests that keep the list complete.

`errorFields.detailTag` is `foreign` for text that comes from the operating system or a dependency, shown as its source wrote it. In one listed case, an invalid PNG preset in `core/src/image.rs`, it is the value the user typed. A sentence that Iqleb writes entirely has its own tag, called an `Ours` tag on this page. [JSON output and field sets](../reference/cli/json-schemas.md) describes the tags.

## Rules for a new site

- A site is listed only when its reason is true of the code.
- A site whose whole sentence is Iqleb's gets an `Ours` tag instead of an entry.
- There are two exceptions in product conversion paths, `core/src/read/excel/sax/row.rs` and `core/src/verify.rs`. Both re-wrap the text of an inner error, which can be Iqleb's.
- The cargo-fuzz shims may pass a typed error of Iqleb, because no user sees it. See [the typed-value scan](#why-the-typed-value-scan-exists).

## The three scans

Three tests in `core/tests/foreign_sentence_scan.rs` compare the non-test code of `core/src` with three allowlists in `core/tests`.

| Scan | Test | What it counts | Allowlist |
| --- | --- | --- | --- |
| Literal scan | `a_foreign_call_with_a_literal_or_formatted_sentence_is_on_the_allowlist` | `Detail::foreign`, `write_foreign`, `IqlebError::read` and `Self::read` calls whose last argument is a string literal or `format!`, by file | `foreign_sentence_allowlist.txt` |
| Call scan | `every_foreign_call_site_is_on_the_allowlist_with_a_reason` | Every `Detail::foreign(` call, whatever its argument (a literal, `format!`, a variable or a helper parameter), by file and enclosing function | `foreign_call_sites.txt` |
| Typed-value scan | `every_typed_funnel_call_is_on_the_allowlist_with_the_types_that_reach_it` | Every `IqlebError::read(`, `IqlebError::write_foreign(`, `Self::read(` and `Self::write_foreign(` call whose last argument is not a string literal or `format!`, by file and enclosing function | `foreign_funnel_sites.txt` |

All three fail on a new call, a changed count and a stale entry, so a removed call fails until its count is lowered. The call scan and the typed-value scan also fail on a reason of fewer than four words.

To run the scans:

```sh
cargo test -p iqleb-core --test integration_text foreign_sentence_scan < /dev/null
```

A failure names each file, and for the last two scans the function too.

An allowlist holds one entry per line. Paths start at `core`, such as `src/image.rs`:

| Allowlist | Entry |
| --- | --- |
| `foreign_sentence_allowlist.txt` | `<count> <path>` |
| `foreign_call_sites.txt`, `foreign_funnel_sites.txt` | `<count> \| <path> \| <fn> \| <reason>` |

The allowlist of the literal scan is meant only to shrink. Adding a site to it needs a reason in [the table of these sites](#literal-and-formatted-sentences-that-wrap-library-text) in the same pull request.

`the_foreign_site_documentation_names_every_allowlisted_file` checks that this page names every file of the last two allowlists.

### Why the call scan exists

An Iqleb sentence could reach `foreign` through a helper. The call scan makes sure that this cannot happen without a written reason why the text is not Iqleb's.

### Why the typed-value scan exists

`IqlebError::read` and `IqlebError::write_foreign` take any `ToString` and tag the text `foreign`. A typed error whose arms carry Iqleb's own sentence, such as an archive, audio, video or font error or an `io::Error` built in this repository, would therefore reach `foreign` without a literal at the call.

The reason in this allowlist names the types that reach the call. It is one of these:

- only `std::io::Error` from the operating system;
- only the error of the named library;
- a typed error of Iqleb whose every arm with an Iqleb sentence is tagged first, with the helper that tags it;
- a cargo-fuzz shim compiled only under the `fuzzing` feature, where the fuzzer reads only `Ok` or `Err` and the error is not shown to a user.

Outside those shims, a typed error of Iqleb is not allowed here while one of its arms still carries an Iqleb sentence. Tag that sentence with `read_ours`, `write_ours_message`, `ours_io` or the `Detail` constructor of the family, as `archive/pipeline.rs`, `audio/pipeline.rs`, `video/pipeline.rs` and the font and comic readers do.

### What the scans cannot see

The scans count calls and do not read the text. For a call that passes a variable, the reason in the allowlist is a claim that a reviewer checked at the call sites, for every type that reaches the call. If a later change lets a typed error of Iqleb reach a listed call, the count does not change and the test stays green.

The tests in `core/tests/*_refusal_tags.rs` and the `tests` modules next to the typed-value calls cover part of this gap. They pin the `Ours` tag of sentences that Iqleb writes, so a test fails if one of those sentences returns to `foreign`.

## Literal and formatted sentences that wrap library text

The literal scan allows 10 sites in 7 files.

| File | Sites | Why it stays `foreign` |
| --- | --- | --- |
| `core/src/image.rs` | 1 | An image encode failure that is not an operating system error prints the encoder library's text after the format name. |
| `core/src/read/dimensions/entries.rs` | 1 | A part that is not UTF-8 prints the standard library's `FromUtf8Error` after the part name. |
| `core/src/read/dimensions/ods.rs` | 4 | Each prints a zip, UTF-8 or XML parser error after `content.xml:`, including the XML library message a scan returns as `OdsScanError::Library`. The ODS sentences Iqleb writes there (`OdsScanError::Ours`) are tagged `ods-refused`. |
| `core/src/read/excel/workbook.rs` | 1 | Prints the XML parser's error after the workbook part name. |
| `core/src/read/excel/sax/row.rs` | 1 | Exception: re-wraps the inner detail of a shared-string failure with the sheet and cell. The inner text is Iqleb's for an index or size problem and the XML parser's otherwise. Keeping an inner `Ours` tag would route the error through `damaged::in_our_words` and change its `errorKind`, which must not change. |
| `core/src/read/sqlite/errors.rs` | 1 | Prints SQLite's own error after `table '...' can't be read:`. |
| `core/src/verify.rs` | 1 | Exception: re-wraps the rendered text of whatever error the verification re-read returned, with Iqleb's note for a file past a limit its own reader enforces. |

## Every `Detail::foreign(` call

The call scan lists 45 calls in 30 files and 35 functions. Most of them pass the text of an operating system, Arrow, Parquet, zip or XML parser error unchanged. The reasons below follow the entries of `foreign_call_sites.txt`.

### Arrow errors from building a batch

These 15 calls pass the text of an Arrow error from `RecordBatch::try_new`.

| File | Function | Calls |
| --- | --- | --- |
| `core/src/binary.rs` | `text_batch` | 1 |
| `core/src/nested/flatten.rs` | `flatten_batch` | 1 |
| `core/src/read/arrow_ipc/normalize.rs` | `normalize_batch` | 2 |
| `core/src/read/excel/cells.rs` | `build_batch` | 1 |
| `core/src/read/json/batch.rs` | `build_nested_column`, `finish` | 3 |
| `core/src/read/parquet/intervals.rs` | `raw_intervals` | 1 |
| `core/src/read/parquet/legacy_maps.rs` | `repaired`, `with_list_element_maps` | 2 |
| `core/src/read/parquet/normalize.rs` | `normalize_batch` | 2 |
| `core/src/read/sqlite/stream.rs` | `pump` | 1 |
| `core/src/write/header.rs` | `name_colliding_blanks` | 1 |

### Other calls

| File | Function | Calls | Why it stays `foreign` |
| --- | --- | --- | --- |
| `core/src/error/constructors.rs` | `read` | 1 | The text of an operating system or library error; the descriptor-limit case is tagged `input-open-file-limit`; callers that pass a literal sentence are held by the literal scan, and callers that pass a typed value by the typed-value scan |
| `core/src/error/constructors.rs` | `write_foreign` | 1 | The text of an operating system or library error; the descriptor-limit case is tagged `output-open-file-limit`; callers that pass a literal sentence are held by the literal scan, and callers that pass a typed value by the typed-value scan |
| `core/src/error/os_failure.rs` | `input_detail` | 1 | The operating system's own `io::Error` text; the descriptor-limit case is tagged `input-open-file-limit` |
| `core/src/fuzz.rs` | `infer_nested_json` | 1 | The fuzz entry point reports `serde_json`'s text for malformed input; it is not a product conversion path |
| `core/src/image.rs` | `map_error` | 5 | Each image arm passes text Iqleb does not write: the decoder library's failure text for an operating system read error, the SVG parser, an operating system write error, the encoder library's text, or the PNG preset value the user typed; the sentences Iqleb writes are tagged `image-refused` |
| `core/src/nested/empty_struct.rs` | `compat_failed` | 1 | The text of an Arrow error while rebuilding a batch |
| `core/src/nested/json_text.rs` | `displayed` | 1 | The text of an Arrow error from `ArrayFormatter` |
| `core/src/nested/temporal.rs` | `time_to_text` | 1 | The text of an Arrow error from a temporal cast |
| `core/src/read/avro/errors.rs` | `invalid_library` | 1 | Carries the Avro library's header-magic and allocation errors and the standard library's integer conversion error; the Avro sentences Iqleb writes use `invalid` and are tagged `avro-refused` |
| `core/src/read/csv/errors.rs` | `read_error` | 1 | The Arrow CSV reader's message with its line number shifted |
| `core/src/read/excel/damaged.rs` | `xml_error` | 1 | The operating system's `io::Error` text carried by a `quick_xml` read error |
| `core/src/read/excel/sax/row.rs` | `read_row_cells` | 1 | Exception: re-wraps an inner detail with the sheet and cell, and keeping an inner `Ours` tag would route the error through `damaged::in_our_words` and change its `errorKind` |
| `core/src/read/excel/shared_strings.rs` | `from_temp_file_bounded` | 1 | The operating system's `io::Error` text from the temporary file |
| `core/src/read/excel/shared_strings.rs` | `read_entry` | 3 | The zip library's or the operating system's text while reading the shared-strings entry |
| `core/src/read/excel/utf8_parts.rs` | `refusal` | 1 | The detail of a document-security check, which is an operating system `io::Error` or the XML parser's text after the part name |
| `core/src/read/excel/xlsx_stream/parts.rs` | `memoised_detail` | 1 | An `IqlebError::Io`, whose text is the operating system's; every other variant is tagged `read-refused` |
| `core/src/read/excel/xlsx_stream/parts.rs` | `text_table_unreadable` | 1 | The operating system's `io::Error` text from the text-table read |
| `core/src/read/geodata/mod.rs` | `invalid` | 1 | Carries the zip library's text, a KML entry read error and the XML parser's text; the geodata sentences Iqleb writes use `refused` and are tagged `read-refused` |
| `core/src/read/jsonl/arrow_stream.rs` | `read_error` | 1 | The Arrow JSON reader's message for a value that cannot be decoded |
| `core/src/read/parquet/errors.rs` | `footer_error` | 1 | The Parquet library's own error for kinds Iqleb does not classify |
| `core/src/read/sqlite/errors.rs` | `table_error` | 1 | SQLite's own error after `table '...' can't be read:` |
| `core/src/value_verify.rs` | `digest_file` | 1 | The text of the operating system or Parquet or Arrow reader error from re-reading the staged output |
| `core/src/verify.rs` | `verify_read_failed` | 2 | Exception: re-wraps the rendered text of whatever error the verification re-read returned, with Iqleb's note for a file past a limit its own reader enforces |

## Typed values through `IqlebError::read` and `IqlebError::write_foreign`

The typed-value scan lists 157 calls in 80 files and 114 functions. A file can appear in more than one of the tables below.

### Operating system errors from the output

Only `std::io::Error` from the operating system reaches these 42 calls, from opening, writing or flushing the output.

| File | Function | Calls |
| --- | --- | --- |
| `core/src/audio/pipeline.rs` | `stage_failure` | 1 |
| `core/src/comic.rs` | `unpack` | 4 |
| `core/src/convert/documents.rs` | `run_document_to_epub`, `run_document_to_html`, `run_document_to_markdown`, `run_document_to_odt`, `run_document_to_plain_text`, `run_pdf_to_plain_text` | 6 |
| `core/src/convert/font.rs` | `convert_font_file` | 2 |
| `core/src/convert/image.rs` | `write_image` | 2 |
| `core/src/convert/model.rs` | `stage` | 3 |
| `core/src/convert/pdf_epub.rs` | `run_pdf_to_epub` | 1 |
| `core/src/convert/pdf_html.rs` | `run_pdf_to_html` | 1 |
| `core/src/convert/pdf_markdown.rs` | `run_pdf_to_markdown` | 1 |
| `core/src/convert/pdf_tables.rs` | `run_pdf_to_table`, `write_workbook` | 2 |
| `core/src/convert/stream.rs` | `stream_document`, `stream_once` | 2 |
| `core/src/convert/subtitle.rs` | `convert_caption_file` | 1 |
| `core/src/convert/table_markdown.rs` | `convert_table_to_markdown`, `render`, `stage` | 4 |
| `core/src/convert/table_pdf.rs` | `convert_table_to_pdf` | 1 |
| `core/src/convert/temp_output.rs` | `publish_failure` | 1 |
| `core/src/image_icon.rs` | `write_icon` | 2 |
| `core/src/table_pdf.rs` | `write` | 2 |
| `core/src/table_pdf/values.rs` | `read` | 3 |
| `core/src/video/pipeline.rs` | `stage_failure` | 1 |
| `core/src/write/binary_json.rs` | `write` | 1 |
| `core/src/write/geodata/mod.rs` | `io` | 1 |

### Arrow errors from building a table batch

Only `arrow::error::ArrowError` from `RecordBatch::try_new` reaches these 7 calls.

| File | Function | Calls |
| --- | --- | --- |
| `core/src/read/csv/strict_text.rs` | `strict_text` | 1 |
| `core/src/read/dbf.rs` | `next` | 1 |
| `core/src/read/geodata/geopackage.rs` | `convert` | 1 |
| `core/src/read/geodata/shapefile.rs` | `build` | 1 |
| `core/src/read/html_tables.rs` | `next` | 1 |
| `core/src/read/stata/batches.rs` | `batch` | 1 |
| `core/src/read/xpt/batches.rs` | `batch` | 1 |

### Other calls in the readers

| File | Function | Calls | Types that reach the call |
| --- | --- | --- | --- |
| `core/src/read/arrow_ipc/errors.rs` | `library_refusal` | 1 | Only an `arrow::error::ArrowError::IoError` whose source is an operating-system error |
| `core/src/read/avro/batches.rs` | `next` | 2 | Only `arrow::error::ArrowError` from the Arrow JSON decoder (`build_decoder` and flush) |
| `core/src/read/avro/errors.rs` | `read_error` | 2 | Only `apache_avro::Error`; an `io::Error` with Iqleb's text inside it is tagged `avro-refused` by `in_house_io_text` first |
| `core/src/read/csv/reader.rs` | `decode_range` | 1 | Only `arrow::error::ArrowError` from the CSV reader builder |
| `core/src/read/dimensions/fault.rs` | `into_read_error` | 1 | `PartFault::Damaged` and `PartFault::Refused`: the zip library's and the operating system's text (`Rejected` and `Over` are Iqleb's own words and are tagged `read-refused` and `workbook-over-limit`) |
| `core/src/read/dimensions/ods.rs` | `ods_content_present`, `streamed` | 4 | `std::io::Error` from opening the file and `zip::result::ZipError` |
| `core/src/read/encoding/read_errors.rs` | `csv_read_error` | 1 | The message of an arrow csv error not matched by any earlier arm |
| `core/src/read/excel.rs` | `calamine_failure`, `sheet_range` | 4 | Only `calamine::Error` (the operating-system case is checked by `is_operating_system_error` first) |
| `core/src/read/excel/utf8_parts.rs` | `copy_parts`, `probe`, `refusal` | 7 | `zip::result::ZipError` and `std::io::Error` that is not a `SafetyError` (a `SafetyError` is tagged `workbook-damaged` or, for `SafetyCode::Io`, `foreign`) |
| `core/src/read/excel/xls/source.rs` | `scan` | 1 | Only `std::io::Error` from the operating system (opening the workbook, reading its length or reading it) |
| `core/src/read/excel/xlsx_stream.rs` | `walk_part` | 1 | Only `zip::result::ZipError` other than `FileNotFound` |
| `core/src/read/excel/xlsx_stream/parts.rs` | `read_shared_strings`, `read_styles` | 2 | Only `zip::result::ZipError` other than `FileNotFound` |
| `core/src/read/geodata/mod.rs` | `open` | 1 | Only `arrow::error::ArrowError` from the geodata table's batches |
| `core/src/read/json/array_blocks.rs` | `next` | 1 | Only `arrow::error::ArrowError` from `concat_batches` |
| `core/src/read/jsonl/arrow_stream.rs` | `read_error` | 1 | Only an `arrow::error::ArrowError` message from the Arrow JSON reader that names no column |
| `core/src/read/orc/errors.rs` | `orc_error` | 1 | Only `orc_rust::error::OrcError` that is not a damage kind |
| `core/src/read/parquet.rs` | `open_with` | 2 | Only `parquet::errors::ParquetError` and `arrow::error::ArrowError` from the Parquet reader |
| `core/src/read/parquet/errors.rs` | `page_error` | 1 | Only `parquet::errors::ParquetError` not classified by an earlier arm |
| `core/src/read/parquet/stats.rs` | `scan_file` | 1 | Only `parquet::errors::ParquetError` from the statistics scan |
| `core/src/read/people/stream.rs` | `next` | 1 | Only `arrow::error::ArrowError` from the table builder |
| `core/src/read/sqlite/connection.rs` | `connect` | 1 | Only `std::io::Error` from canonicalizing the path (Windows builds) |
| `core/src/read/sqlite/errors.rs` | `read_error` | 1 | Only `rusqlite::Error` not classified as descriptor, environment or damage |
| `core/src/read/xml_records/events.rs` | `next`, `resolve`, `start` | 5 | Only `quick_xml` errors (reader events, declared encoding, character references, attributes) |
| `core/src/read/xml_records/mod.rs` | `batch` | 1 | Only `arrow::error::ArrowError` from the table builder |

### Other calls outside the readers

The calls in `core/src/fuzz.rs` and `core/src/fuzz/conversions.rs` are shims for cargo-fuzz.

| File | Function | Calls | Types that reach the call |
| --- | --- | --- | --- |
| `core/src/addon/convert.rs` | `convert_with_addon` | 1 | Only `std::io::Error` from the operating system (opening, reading or writing the copy of the checked output) |
| `core/src/archive/pipeline.rs` | `write_failure` | 1 | A `std::io::Error`; the sentences the archive writers build are marked with `ours_io`, found by `ours_text` and tagged `output-refused`; the rest is operating-system text or a compression library's `io::Error` |
| `core/src/convert/admission.rs` | `next` | 1 | Only `arrow::error::ArrowError` from `take_record_batch` |
| `core/src/convert/document_errors.rs` | `map_docx_read_error`, `map_epub_read_error` | 2 | Only a message that is the operating system's descriptor-limit text, guarded by `ends_with_out_of_descriptors` |
| `core/src/convert/output_path.rs` | `output_len` | 1 | Only `std::io::Error` from the operating system (opening, writing or flushing the output); the name or directory refusals have their own `Ours` tags |
| `core/src/convert/presentation.rs` | `convert_presentation_to_pdf`, `render_error` | 3 | `render_error`: the String of `RenderError::Output`, built from a `std::io::Error` from the operating system (`RenderError::OutputOwn`, Iqleb's own words, is tagged `output-refused`); the other calls pass `std::io::Error` |
| `core/src/convert/split_plan.rs` | `count` | 1 | Only `arrow::error::ArrowError` from `ArrayFormatter::try_new` in `Split::group_of` |
| `core/src/error/constructors.rs` | `write_error` | 2 | `write_error`'s fallthrough after `in_house_text` and `system_failure`: an error value that is neither an Iqleb sentence (tagged `output-refused`) nor an operating-system text; callers hand it `std::io::Error`, zip, `XlsxError` or `serde_json` errors |
| `core/src/error/ours_failure.rs` | `read_ours`, `write_ours_message` | 2 | Only a message that is the operating system's descriptor-limit text, which keeps its `input-open-file-limit` path; every other message is tagged by the caller's `Ours` constructor |
| `core/src/fuzz.rs` | `archive_sevenz` | 1 | Cargo-fuzz shim compiled only under the `fuzzing` feature; the fuzzer reads only `Ok` or `Err`; the typed archive, font or video error is not shown to a user |
| `core/src/fuzz/conversions.rs` | `font_collection_members`, `ps_remux`, `remux_bytes`, `ts_remux` | 4 | Cargo-fuzz shim compiled only under the `fuzzing` feature; the fuzzer reads only `Ok` or `Err`; the typed archive, font or video error is not shown to a user |
| `core/src/image.rs` | `map_error` | 1 | The operating system's own failure text found by `iqleb_image::os_failure_text` |
| `core/src/image_pdf.rs` | `map_io`, `write_pdf_with` | 3 | `std::io::Error` from the operating system, including the one a failed output sink recorded (`SinkFailed`) |
| `core/src/nested/flatten.rs` | `compacted` | 1 | Only `arrow::error::ArrowError` from `take_record_batch` |
| `core/src/shared_archive.rs` | `open_archive` | 1 | Only the zip library's error from opening the archive, after a plain `File::open` succeeded |
| `core/src/shared_archive.rs` | `reporting_failed_reads` | 1 | Only `std::io::Error` from the operating system (rebuilt from the raw error code of a failed open, metadata or read call) |
| `core/src/write/csv/batch.rs` | `write_failure`, `write_to` | 4 | Only `arrow::error::ArrowError` (its `CsvError` text, the io source of an `IoError`, or another variant) and `std::io::Error` from the operating system |
| `core/src/write/geodata/geojson.rs` | `write` | 1 | Only `serde_json::Error` from writing a feature |
| `core/src/write/geodata/kml.rs` | `write_kmz` | 2 | Only `zip::result::ZipError` from the KMZ archive |
| `core/src/write/json.rs` | `write_array_to` | 2 | Only `std::io::Error` from the operating system or the output compressor |
| `core/src/write/json/rows.rs` | `write_record` | 1 | Only `serde_json::Error` from serializing a `Value` into a memory buffer |
| `core/src/write/json/sharing.rs` | `emit`, `write_pieces` | 2 | Only `std::io::Error` from the operating system or the output compressor |
| `core/src/write/ods.rs` | `failed`, `write_package`, `write_to` | 3 | `zip::result::ZipError` and the first `std::io::Error` recorded by the output sink (`FirstFailure`) |
| `core/src/write/ods/sheets.rs` | `write_package`, `write_text_sheets` | 2 | `zip::result::ZipError` and the first `std::io::Error` recorded by the output sink (`FirstFailure`) |
| `core/src/write/text.rs` | `flush`, `write`, `write_to_full_device` | 10 | `std::io::Error` from the operating system and the xz library's error text from liblzma |
| `core/src/write/xlsx.rs` | `saved_or_failed` | 1 | `rust_xlsxwriter::XlsxError` and `std::io::Error` from the operating system |
| `core/src/write/xlsx.rs` | `write_workbook` | 3 | `rust_xlsxwriter::XlsxError`, `arrow::error::ArrowError` from building the text of the split column, and `std::io::Error` from the operating system |
| `core/src/write/xlsx/cells.rs` | `write_row` | 2 | Only `rust_xlsxwriter::XlsxError` from writing a cell |
| `core/src/write/xlsx/parts.rs` | `add` | 1 | Only `rust_xlsxwriter::XlsxError`; the sheet limit is tagged `split-too-many-sheets` before the call |
| `core/src/write/xlsx/parts.rs` | `finish` | 1 | Only `rust_xlsxwriter::XlsxError` from naming a sheet |
| `core/src/write/xlsx/parts.rs` | `next_row` | 1 | Only `rust_xlsxwriter::XlsxError` from finding a sheet by its index |
| `core/src/write/xlsx_sheets.rs` | `write_workbook` | 2 | `rust_xlsxwriter::XlsxError`, `csv::Error` from re-reading the staged text, and `std::io::Error` from the operating system |
