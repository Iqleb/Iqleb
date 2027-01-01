# Parquet and Arrow IPC limits and refusals

This page describes which Parquet and Arrow IPC (Feather) files Iqleb reads although their writer departed from the format, which files it refuses, and the limits that protect a conversion. It is for users who need to understand a refusal and for contributors who work on the readers. For column types and conversion memory, see [Parquet and Arrow IPC](parquet-arrow.md).

## Reading Parquet files of other writers

The Parquet reader tolerates the quirks of known writers and does not call their files damaged. Every other disagreement that Iqleb detects between the footer and the data is refused. [Edits that are not detected](#edits-that-are-not-detected) lists edits that pass the checks.

### Footer fields

| File | How it is read |
|---|---|
| A `UUID` annotation on a column that is not `FIXED_LEN_BYTE_ARRAY(16)` | The annotation is ignored and the column is read as its physical type |
| A file total of zero rows, written by parquet-rs 0.x | The total is replaced by the sum of the row groups |
| A `dictionary_page_offset` of 0 | The column chunk has no dictionary page |
| A list in the `bloom_filter_length` field of a column chunk, as Dremio writes | The field is ignored |
| ConvertedType 24, which parquet-cpp 1.x wrote for the columns of an empty pandas frame | The column has the `UNKNOWN` logical type, a column of nulls. Such a file converts to zero rows with its column names |
| An empty `row_groups` or `key_value_metadata` list with the Thrift element type 0, as fastparquet writes the footer of an empty frame | The list is empty, because the element type of a zero-length list carries no meaning. pyarrow reads it too |
| ConvertedType `INTERVAL` and the `UNKNOWN` logical type on one column, as Spark writes it | The column is read as `UNKNOWN`: every cell is null, as pyarrow and DuckDB read it |

The Thrift element type 0 on a non-empty list, or an empty `schema` list, is refused as a damaged footer.

For the Spark `INTERVAL` column, a `valueDetailLost` note says `UNKNOWN -> nulls (INTERVAL values ignored)`, because the stored 12-byte values are not read. The note names the top-level column that holds the `INTERVAL`.

### Older list and map layouts

A list whose repeated element is itself a `MAP` group is read as a list of maps, the way pyarrow and DuckDB read it. parquet-mr 1.8, Hive and Impala wrote this layout before the three-level list layout.

- A repeated `MAP` group with exactly one repeated child anywhere else is refused with `unsupported-parquet-column`, naming the column and `repeated MAP`.
- Every other `MAP`-annotated shape, such as a `key_value` group annotated `MAP` inside a map, is left to the Parquet reader.

A list of lists can be stored as a repeated group annotated `LIST` directly under another `LIST` group, `repeated group array (LIST)` inside `repeated group array (LIST)`. parquet-mr 1.6 and parquet-avro wrote this layout. It is read as the nested list that pyarrow returns.

- A repeated `LIST` group that is not directly under another `LIST` group is refused with `unsupported-parquet-column`, naming the column and `repeated LIST`. This includes `repeated group l (LIST) { repeated int32 array; }` at the root or as a struct field. pyarrow 26.0.1 also refuses that layout on open with `LIST-annotated groups must not be repeated`.
- A repeated `LIST` group inside such a repeated `LIST` group is refused with the same kind and the same names when its shape is not a single repeated child.
- A repeated `LIST` group directly under a `LIST` group that is not itself repeated, and that holds no further repeated `LIST` group, is left to the Parquet reader. With two fields it is read as a list of structs.

### Page data

These departures inside the pages are read:

- The data pages of a pre-3.0 parquet-cpp or pyarrow file that a `DataPageV2` header marks as uncompressed are decompressed, because that writer compressed them anyway.
- The final bit-packed group of a level run or dictionary-index run may stop after the last value that the page declares. The Polars 0.17 to 0.20.3 writer (Arrow2 / parquet2) leaves the level group of a list or struct column without its padding. pyarrow and DuckDB read such a group too.
- Zero bytes may follow the last index of the dictionary page of a categorical column, as fastparquet 0.7 to 2024.11 leaves them. pyarrow and DuckDB read them too.
- A single bit-packed run may follow the declared values at the very end of a level stream, and its bytes must all be present. DuckDB 1.3.0 writes one after the last definition level of a nullable column, as in the `issue90.parquet` page of hyparquet with 6,144 rows.

These departures are refused:

- a level run that is cut before its last value;
- a bit-packed run that declares more groups than its values need;
- a repeated run, or more than one run, that follows the declared values in a level stream;
- a run that holds values after the last index of a dictionary page;
- an index above the dictionary.

### Column chunk sizes

A column chunk whose stated `total_compressed_size` is wrong while its pages are intact is read through the pages that hold the chunk's declared `num_values`. The walk starts at the chunk, stops at the last page that completes `num_values`, and uses the length it found. It never reads past the footer.

| Writer | Stated size |
|---|---|
| parquet-mr 1.2.5 (CDH4) and the `nation.dict` fixtures | A page header or a few bytes short |
| Impala 4.0 | 23 bytes long |
| DuckDB 1.3.0 | Past the start of the footer |

A chunk that is stated too short is tolerated only when its stated end lies inside the last page it needs. These chunks are refused:

- a chunk whose pages end past the footer or the file;
- a chunk whose pages hold fewer or more values than declared;
- a chunk whose stated size omits a whole page;
- a chunk that states a size of zero. When it holds values, it is refused as `invalid-data` with `a data page is damaged`. It would otherwise read as no pages at all and convert to an empty table with exit code 0.

A chunk whose stated size covers only its first pages, and so omits at least one whole page, is refused as `invalid-data` with `the footer is damaged`, because the table then has fewer rows than the footer declares. The other chunks in the list are refused with the message of the check that finds the disagreement; see [damaged Parquet files](#damaged-parquet-files).

Chunks may be stored in any order, and zero-length chunks are ignored by the check for overlapping chunks under [footer damage](#damaged-parquet-footers).

## Parquet files that Iqleb does not read

### Unsupported features

A Parquet file that uses a feature Iqleb cannot read is refused naming the feature, not as damaged, in `convert` and `inspect` alike. The first four rows have the kind `read-failed` and the last has the kind `invalid-data`. `--json` carries the `detailTag` and the `errorFields`.

| Feature | Message | `detailTag` | `errorFields` |
|---|---|---|---|
| A column chunk compressed by an unreadable codec, such as LZO from old Hadoop, Impala and Hive pipelines | `Failed while reading 'lzo.parquet': the file uses the Parquet codec LZO, which Iqleb can't read. It reads uncompressed, snappy, gzip, brotli, lz4, lz4_raw and zstd; re-save the file with one of them.` | `parquet-codec-unsupported` | `codec` |
| An `ARROW:schema` footer entry that declares an integer wider than 64 bits, such as the `Int128` column that polars writes as `FIXED_LEN_BYTE_ARRAY(16)` | `Failed while reading 'i128.parquet': column 'a' is a 128-bit integer, which Iqleb can't read. Cast it to Int64 or Decimal in the program that wrote the file.` | `parquet-wide-integer` | `column`, `bits` |
| The ALP encoding | `the file uses the Parquet encoding ALP, which Iqleb can't read. Re-save the file without it.` | `parquet-encoding-unsupported` | `encoding` |
| A `TIMESTAMP` stored as `FIXED_LEN_BYTE_ARRAY` | `column 'stamp' stores a FIXED_LEN_BYTE_ARRAY TIMESTAMP, which Iqleb can't read. Re-save it as an INT64 timestamp in the program that wrote the file.` | `parquet-flba-timestamp` | `column` |
| Repetition or definition levels with the deprecated `BIT_PACKED` level encoding (encoding 4 in a data page v1 header), written by 2013-era parquet-mr and Impala | `a data page stores its levels with the deprecated BIT_PACKED encoding, which Iqleb can't read` | `parquet-bit-packed-levels` | |

- A file with a wide integer is not corrupt, and it is never converted or read as 16 raw bytes. A column inside a struct is named with its parent (`s.x`), and a list or map item by its list or map column.
- Any encoding number other than that of ALP, such as 11, and every other footer that cannot be decoded, get `the footer is damaged`.
- The `BIT_PACKED` refusal covers only levels that are actually stored. A required, non-repeated column that names `BIT_PACKED` for levels it does not write converts. DuckDB, polars and fastparquet refuse pages with stored `BIT_PACKED` levels too.

The specification packs `BIT_PACKED` levels most-significant-bit first. The `parquet` crate reads them least-significant-bit first and exposes no way to choose, so without the refusal a file would convert silently to shifted list lengths and nulls.

### Fixed-size lists of width 0 in Parquet

A Parquet file whose recorded Arrow schema has a fixed-size list of width 0 at any depth is refused with `invalid-data`, naming the column. It is never read as `[null]` rows. Parquet stores a list, and pyarrow writes a width-0 fixed-size list as one null element per row, so pyarrow itself can't read its own file back.

### Encrypted files

A Parquet file written with modular encryption is refused before any footer decoding or structure check, for `convert`, `inspect`, `--verify` inputs and batches alike. The error kind is `document-refused` and the code is `encrypted`. The message names the file, says that Iqleb reads only unencrypted Parquet, and asks for an unencrypted copy from the program that wrote it.

A file counts as encrypted when one of these holds:

- Its last four bytes are the `PARE` magic of an encrypted footer, whatever the declared footer length.
- Its footer is in plaintext and the footer's `FileMetaData` has an `encryption_algorithm` field.
- Its footer is in plaintext and any column chunk has `crypto_metadata`.

The two signals of a plaintext footer, where the footer is readable but the columns are encrypted, hold for both `AES_GCM_V1` and `AES_GCM_CTR_V1` and for a file that encrypts only some columns. They hold even when the footer is signed and every column is stored in the clear.

The check reads the footer once, in the same walk that bounds it, never tries a key, and allocates nothing for an encrypted footer. It does not change the message of a file that is not Parquet or that is truncated.

Recognition is by these format fields alone. A corrupt unencrypted footer in which a damaged byte happens to form one of those fields is therefore also refused as encrypted.

## Damaged Parquet files

Damage is refused as `invalid-data` under the wording `expected Parquet`, with one sentence for each region of the file. These sentences contain neither the decoder's own error class (`not implemented`, `bad data`, `end of file`, `protocol error`) nor the text of the Parquet library.

| Message | `detailTag` | Region |
|---|---|---|
| `the footer is damaged` | `parquet-footer-overruns` | A footer that cannot be decoded. `errorFields.innerMessage` carries the error class, for debugging |
| `the footer is damaged` | `parquet-footer-damaged` | Damaged footer values, and a footer that disagrees with itself or with the data |
| `the embedded Arrow schema is damaged` | `parquet-arrow-schema-damaged` | The `ARROW:schema` entry of the footer |
| `the file is shorter than its footer says` | `parquet-file-ends-before-footer` | A file shorter than its footer length |
| `a page header is damaged` | `parquet-header-overruns` | A page header that cannot be decoded or that contradicts the page. `errorFields.innerMessage` carries the error class or the name of the check |
| `page header exceeds its column chunk's byte budget` | `parquet-header-over-budget` | A page header larger than 16 MiB, or one that the column chunk ends inside |
| `a data page is damaged` | `parquet-data-page-damaged` | The body of a page, or a chunk that holds values but states a size of 0 |
| `a data page is damaged: column 'x' (row group 0) holds a page whose bytes do not match its stored checksum` | `parquet-page-checksum-mismatch` | A page whose stored checksum does not match |
| `a data page is damaged: column 'x' (row group 0) holds a delta-encoded page whose lengths contradict one another` | `parquet-delta-lengths-invalid` | A delta-encoded page with impossible lengths |

The two tags `parquet-footer-overruns` and `parquet-footer-damaged` share the footer sentence and are told apart by `detailTag` only.

A Parquet file that is cut short is refused as `invalid-data` with its own message, `the file ends early, so it looks incomplete; download or copy it again` (`file-ends-early`); see [refused inputs](refused-inputs.md). A healthy file takes no extra pass for the wording of these refusals.

### Damaged Parquet footers

`the footer is damaged` covers damaged Thrift fields, enum values, the schema shape, text in the footer that is not valid UTF-8, and a damaged closing magic that the rule for a file that is cut short does not cover. It also covers these cases:

- A damaged `page_type`, `encoding` or `count` field of a column's page-encoding statistics. These statistics live in the footer, so the message names the footer and not a page header.
- A column chunk whose offset and size point outside the file, because the offset is a footer field.
- Column chunks whose byte ranges overlap.
- A column's physical type, a column chunk's value count or a row group's row count that the footer states differently in two places: a column chunk's own type against the file schema, a chunk with fewer values than its row group has rows, or row groups whose rows do not add up to the file's row count. Only a repeated column, such as a list, may hold more values than rows. A file with no rows is accepted.
- A name of a schema element that differs from the `path_in_schema` of its column chunks, as after an edited column name.
- A table with fewer or more rows than the footer declares, for example from a chunk size that covers only the first pages of the chunk.

The result of an edited name depends on whether the file has an embedded `ARROW:schema`:

| Edit | Without `ARROW:schema` | With `ARROW:schema` |
|---|---|---|
| A changed schema element name | `the footer is damaged` | `the embedded Arrow schema is damaged` |
| A changed chunk path | `the footer is damaged` | `the footer is damaged` |

The conversion counts the rows it reads and compares them with the footer's row count when the stream ends, so a table with missing rows is never written as a short table. `inspect` refuses such a file too and does not print the footer's row count.

### First data page against the schema

Some footer edits keep every physical type, value count and row count consistent, so they can't be detected from the footer. An example is a schema column changed between required, optional and repeated, which makes the data pages read as different cells or values. To catch them, Iqleb compares the first data page of each column with the schema, without reading any of its values. A mismatch is refused as `invalid-data` with `the footer is damaged` for `convert`, `inspect` and `--verify`.

Which page is compared:

- The page is the first one of the first column chunk that has pages. A later page or row group of the column is not compared. Damage there is refused as `a data page is damaged` only when the decoder notices it; in a file without page checksums it can also give wrong values or move them to other rows.
- Only a page whose compressed and uncompressed sizes are each at most 2 MiB is compared. A first page above 2 MiB, stored or inflated, is not compared at all.
- The first page of a column is read and compared at most once per file, whatever the verdict, so the work does not grow with the number of row groups. A column whose first page was skipped for its size is looked at again in the next row group, which reads no page body.

What is compared:

- A version 1 page is read as stored, or after snappy, gzip, zstd or lz4_raw decompression. Its definition and repetition level streams must cover the value count of the page, hold no level above the schema's maximum, and end with the run that completes the count.
- The values after the levels of a version 1 page must be exactly as many as the levels at the maximum. Plain fixed-width and byte-stream-split pages are counted by size, plain byte-array pages by their length-prefixed entries, and dictionary pages by their index runs, with each index below the dictionary's entry count. The other encodings (delta, RLE booleans) are compared only through their levels.
- The level streams of a version 2 page are read without decompressing the page, and a column with levels must carry them. A column with no levels is allowed an empty level stream or one run of zeros, as one writer emits it.
- A plain or byte-stream-split fixed-width page of a column with no levels must be exactly its values, in either version and on every page.

A file whose `created_by` starts with `fastparquet-python version ` pads its plain value bytes, so only its levels are compared.

### Edits that are not detected

These edits of a footer pass the checks. An edit in the second, third or fourth row converts to wrong cells.

| Case | Reason |
|---|---|
| A removed `LIST` or `MAP` annotation | The three-level layout without it is a valid legacy file, which reads as a struct |
| A first page compressed with brotli or the Hadoop `lz4` codec | The page is not decompressed for the comparison |
| A file of one row, or whose first page is too small to tell the schemas apart | The page is consistent with both schemas |
| Some edits of a group node in a small nested file | The first page is consistent with both schemas |
| A required/optional edit of a column in a file whose `created_by` starts with `fastparquet-python version ` | Only the levels are compared |

Two limits of the first-page comparison are deliberate:

- The plain value bytes of a fastparquet file are not compared, because two writer versions are not enough evidence for a rule that may not refuse a valid file.
- Only the first data page of each column is compared. Comparing a page of every chunk cost 16% on a file of 20,000 chunks, and the schema is the same in every row group.

### Damaged page headers

These page headers are refused with `a page header is damaged`, and `errorFields.innerMessage` names the check:

- an unsupported page type;
- a negative compressed size, or a negative uncompressed size;
- a size or value count that cannot fit the chunk;
- an uncompressed page whose two sizes differ;
- a version 2 level length longer than the page;
- an uncompressed size beyond what the codec can expand the compressed bytes to;
- a dictionary page of a `FIXED_LEN_BYTE_ARRAY` column that does not hold exactly its number of values times the footer's type length, for example a type length of 0 beside a 16-byte dictionary entry. Every value would otherwise read as an empty byte string. Files of the writer that pads its plain values, `fastparquet-python`, are exempt, as they are from the data page check;
- an uncompressed size that contradicts the length stored in the page, as described under [stored page lengths](#stored-page-lengths).

A negative uncompressed size, an uncompressed page whose two sizes differ and a size beyond the codec's expansion carry `invalid page size` as the name of the check.

`page header exceeds its column chunk's byte budget` is not worded as damage, because the sentence names the 16 MiB limit that Iqleb sets on a header. A chunk that ends inside a header is not told apart from a header over that limit.

The largest uncompressed size that Iqleb accepts for each compressed byte depends on the codec:

| Codec | Bytes for each compressed byte |
|---|---|
| snappy | 22 |
| lz4, lz4_raw | 256 |
| gzip | 1,032 |
| zstd | 65,536 |
| brotli | 2,097,152 |

A brotli metablock decodes at most 16 MiB and takes at least 13 bytes, so a page of `n` bytes cannot hold more than about `n` times 1.3 million bytes, and the bound keeps headroom over that. A size at the bound passes to the page limit and the memory budget. One byte above it is damage.

### Page checksums

A data page or dictionary page whose header stores a CRC-32 is checked against the page body as stored, before decompression. The value is the optional `crc` field, which pyarrow writes with `write_page_checksum=True`. The check covers every codec and both V1 and V2 pages. A mismatch is refused with the checksum message in the table above, and `errorFields.column` and `errorFields.rowGroup` name the place. Row groups are counted from zero.

A file whose headers carry no `crc` reads no page body for this check.

### Delta-encoded pages

These delta-encoded pages are refused with the `parquet-delta-lengths-invalid` message:

- a `DELTA_BYTE_ARRAY` page whose first prefix length is above 0, whose prefix length is negative or longer than the previous value, or whose suffix lengths are negative;
- a `DELTA_LENGTH_BYTE_ARRAY` page with a negative length;
- a `DELTA_BINARY_PACKED` page of an `INT32` or `INT64` column with a bit width above the width of the type;
- a `DELTA_BINARY_PACKED` page of an `INT32` or `INT64` column with a delta header whose block size is not a multiple of 128, whose miniblock count does not divide the block size, whose per-miniblock size is not a multiple of 32, or whose miniblock byte length overflows.

The checks walk the length streams of the page in place. A delta page is read and inflated whenever its stored size plus its inflated size is at most the conversion's memory budget, whatever its size. Only a page over that budget, and a page whose codec Iqleb cannot inflate there, is left to the decoder, which refuses an over-budget byte-array page as `needs-memory`.

### Stored page lengths

The `uncompressed_page_size` of a page is not covered by the checksum. Iqleb therefore compares it with the length that the compressed data states, where the codec has one. For a V2 page, the compared size is the page size less the level bytes, and the compressed data starts after the level bytes.

| Codec | Compared with | Bytes read for each page |
|---|---|---|
| snappy | The length in the preamble of the stream. An unterminated preamble is refused too | At most the first 5 |
| gzip | The length in the trailer. A page size is at most 2^31 - 1, so the trailer's modulo 2^32 loses nothing | The last 4 |
| zstd | The content size in the first frame header, when the frame states one. A frame without a content size, as the streaming encoder writes it, is left to the decoder | At most 18 |

A mismatch is refused as `invalid-data` with `a page header is damaged`. The refusal does not name the column.

Not compared are a V2 page whose `is_compressed` flag is false, a page with no value bytes, and a page of any other codec. `lz4_raw` has no length field, so an edited size on those pages is caught only by the decoder.

A flipped bit in a page with no stored checksum, or in the bytes of a string suffix, is undetectable by the format, and Iqleb does not claim to detect it.

### Panics of the Parquet library

A panic of the Parquet library is caught and reported as a refusal:

| Panic during | Message or tag |
|---|---|
| Validation of page headers | `a page header is damaged` (`parquet-header-overruns`) |
| Decoding of a page | `a data page is damaged` (`parquet-data-page-damaged`) |
| Reading of the footer | `parquet-panicked`, except for the integer wider than 64 bits under [unsupported features](#unsupported-features) |

## Parquet limits

### Schema depth

A schema that nests groups deeper than 64 levels is refused before any schema is decoded. The sentence is the `schema-too-deep` sentence that also refuses a column nested past 32 levels.

A list or map takes two group levels for each level of nesting, so 64 groups is the deepest schema that can still be within 32 levels. A schema between 33 and 64 group levels deep reaches the check on each column, which refuses a column nested past 32 levels with the same sentence.

A file of any size is refused in time proportional to its footer, on the main thread and on the worker threads of a batch alike.

### Memory refusals

Iqleb charges a Parquet file against the [memory budget](parquet-arrow.md#conversion-memory) in several steps. A file that does not fit is refused as `needs-memory`. Each message has the shape `'wide.parquet' needs more memory to convert than is safe to use — <part> requires <n> MiB; limit is <m> MiB`, where `<part>` names what did not fit.

| Part in the message | Charged |
|---|---|
| `<columns> Parquet columns`, alone or with the row-group count or the batch | The schema, the column chunks and the rows of a batch |
| `<columns> Parquet columns of page buffers` | The page buffers of one row group, read together |
| `Parquet page` | One page, including the declared values of a nested list |
| `Parquet list row` | One row of a repeated column |

### Column count

The schema is charged before the footer is decoded, as the columns of a delimited file are. Each leaf column, each group of a nested column and each byte of a column name is charged a fixed amount. A file that stores no rows is charged less for each column than one that stores rows.

The row count is the larger of the footer's own count and the sum over its row groups. A footer that states zero rows over row groups that hold rows, as some old writers produced, is therefore charged as a file that stores rows.

Two more charges come from the same footer pass, before the footer is decoded:

- One fixed amount for every column chunk that the footer declares beyond the first row group, that is, the leaf count times one less than the row-group count. The amount for each column already covers the first row group.
- One fixed amount per column for each row of a batch after the first, with the batch capped at the reader's batch size.

A file of one row group and one row takes neither of these two charges.

A schema that does not fit is refused for `convert` and `inspect` alike, with the file and the column count in the sentence. When one of the two further charges does not fit, the sentence names the column count together with the row-group count or the batch. No per-column state exists at the time of the refusal.

The bound is the memory budget, so there is no fixed column limit, and `IQLEB_MEMORY_BUDGET_MB` raises or lowers it.

The charge is an estimate with these properties:

- The amounts are constants in the reader. For one row, they are rounded up from the highest peak seen across the column shapes and codecs tried, so no shape or codec tried peaks above its charge. The amounts for column chunks and batch rows are set above the peak seen on the shapes tried.
- The charge for each column is one constant, so it is above what a file uses unless the file is compressed with a heavy codec and dictionary-encoded. For every codec and every column kind (flat, struct, list, map), a file can be refused with `needs-memory` at a column count several times lower than the one at which its real peak would exhaust the budget. The gap is widest for uncompressed and lightly compressed files.
- The charge does not cover the values that a file stores beyond the batch. A file of many columns and many rows can need more memory than the charge suggests.

### Page size

A page that declares more than 1 GiB uncompressed is refused as `needs-memory` whatever the memory budget. A page of exactly 1 GiB is admitted by this check, and a page one byte over is refused. `IQLEB_MEMORY_BUDGET_MB` does not raise this limit.

A page is also refused when its size, once its dictionary memory or repeated levels are added, is more than the memory budget.

The message is `Parquet page requires <n> MiB; limit is <m> MiB`, where `<m>` is the limit that was exceeded: 1024 for the declared size, the budget for the memory test, and the smaller when both are. The page is not called damaged, because the file can be valid. A brotli page of 14 bytes can legitimately decode to 1 MiB, and `large_string_map.brotli.parquet` from apache/parquet-testing, which this limit refuses, holds two 1 GiB strings in 4,325 bytes.

The 1 GiB limit is a fixed part of the memory-safety design. The budget check alone would admit such a page on a large machine, but the file would still not convert. The batch that holds its values has to fit 32-bit string offsets and the conversion's pipeline-batch charge, and neither follows the page-size limit. A higher limit would need a reader that sizes batches from the page walk, reads long strings in a 64-bit-offset layout and charges the pipeline batch for it, and separate evidence that the memory of that reader stays bounded.

The memory test charges each page before it is decompressed:

| Page | Charge |
|---|---|
| Dictionary page, any type but `FIXED_LEN_BYTE_ARRAY` | The declared uncompressed size, plus the larger of a fixed amount for every declared entry and the declared size again, plus four times the longest value the page can hold |
| Dictionary page, `FIXED_LEN_BYTE_ARRAY` | The declared uncompressed size plus a fixed amount for every declared entry |
| Data page of a `BYTE_ARRAY` column, `PLAIN` or `DELTA_LENGTH_BYTE_ARRAY` | Three times the declared uncompressed size |
| Data page of a `BYTE_ARRAY` column, `DELTA_BYTE_ARRAY` | Four times the declared uncompressed size |
| Dictionary-index page, and a data page of any other column type | The declared uncompressed size once |

- A dictionary page is charged for its decompressed buffer and for the values decoded from it.
- The longest value that a dictionary page can hold is the declared size less four bytes for each declared entry. It is charged because `inspect` and `convert` materialize that value of a `BYTE_ARRAY` dictionary again when they read a row.
- The factors of three and four cover the decompressed buffer and the copies decoded from it.

`inspect` skips the footer statistics of a `FIXED_LEN_BYTE_ARRAY` column, and answers the column by scanning, when the memory they would take for an oversized declared value is more than the memory budget. The declared value stays bounded and the file is not refused.

### Page buffers of a row group

The page buffers that the reader holds at the same time for the columns of one row group are charged together before any page is decoded. A file whose pages each fit the memory budget but whose page buffers together do not is refused with `<columns> Parquet columns of page buffers requires <n> MiB; limit is <m> MiB`, for `convert` and `inspect` alike, instead of being read until the allocator fails.

A column is charged the decode estimate of its widest page, plus the retained dictionary beside it, less the amount that the schema charge already covers for that column. The charge is the largest total over the row groups and is released once the check has passed. It does not change the values or the output of a file that fits.

### List columns

A row of a repeated (list) column is charged to the memory budget before the decoder reads it. The reader charges the widest row of a column chunk, accumulated across its pages, before any element is allocated.

- A row that does not fit is refused as `needs-memory` with `Parquet list row requires <n> MiB; limit is <m> MiB`, for `convert` and `inspect`. The message names the list row and not the page. A file whose repeated-list levels declare more elements than the budget can hold gets this message.
- A row whose element count alone exceeds what one flattened cell may hold is refused with this message at any budget.
- A column chunk whose footer counts show that no row can reach either bound takes no extra pass. The check does not change the output of a file that fits.

A nested list column, with more than one level of list, has a further check. Before the reader reads a data page, it checks the value count that the page declares against the memory budget and charges every declared value at a minimum in-memory size. A page whose charge passes the budget is refused as `needs-memory` with the `Parquet page` message, at any `IQLEB_MEMORY_BUDGET_MB`, instead of using memory that the size of the file does not show.

- A column with a single level of list is not charged in this further check.
- A file whose pages declare few values is not affected.
- The charge is an estimate, not a bound. It can refuse a valid file whose page declares more values than the budget holds.
- Nested arrays of Arrow IPC, ORC and Avro have separate checks.

## Reading Arrow IPC files of other writers

These files depart from what the Arrow library accepts, or read wrongly through it, and Iqleb reads them.

### Null structs over an empty dictionary

A dictionary-encoded field inside a struct, or inside a list of structs, may sit under a null struct whose key slot is not read. pyarrow writes this when a batch holds only null structs and its dictionary is empty. The reader checks every dictionary key when it decodes a batch, so such a batch fails the check with `Value at position 0 out of bounds`.

When a batch fails that way, the reader decodes it again with each empty dictionary replaced by one null value, and the column reads as null in those rows. It uses the retried batch only if no key under a non-null struct points at the replacement.

These files are refused:

- a key that is out of range under a valid struct, with `the data of a column in the Arrow IPC file is inconsistent`;
- a key other than 0 under a null struct;
- a replaced dictionary reached through a run-end-encoded column.

A file that decodes on the first try never takes this path.

### Fixed-size lists of width 0 in Arrow IPC

A fixed-size list of width 0 keeps its rows. Each row is an empty list (`[]` in text output), and a null row stays null. This holds for a list at the top level, inside a struct or a list, or as the child of another fixed-size list.

The row count of a batch comes from the batch header, never from the child values of a list, which are empty whatever the row count. The reader turns every fixed-size list into a plain list before it widens the element type. The cast between fixed-size list types rebuilds a width-0 list from its null buffer or values, and would read a column with no nulls as zero rows.

A column that comes out with fewer rows than its batch is refused with a message that names the file and the column.

### View columns written by Polars

An Arrow IPC file written by Polars 1.0 to 1.27 with its default settings converts when it has a string, binary, categorical, enum or struct-of-string column.

Those releases write such columns as `Utf8View` or `BinaryView`. They lay out the `variadicBufferCounts` vector of the record-batch message with its 64-bit integers 4 bytes past an 8-byte boundary. The flatbuffer verifier of the pinned arrow-rs refuses that alignment (`Unaligned` at `variadicBufferCounts`). pyarrow, which does not check it, reads the file.

Iqleb repairs a copy of the message before the verifier runs:

1. The reader locates that one vector with its own bounds-checked walk (message, record batch or the batch inside a dictionary batch, vector offset, count).
2. Only when the data of the vector is misaligned, it appends an aligned copy of the vector to a copy of the message and points the field at it.
3. The full arrow-rs verification runs on the copy. A truncated message, an offset or count that points outside the message, and every other damage are refused as `the metadata of a record batch in the Arrow IPC file is damaged`.

Polars 1.0.0 also writes one extra zero entry in that vector for every categorical or enum field, which makes the arrow-rs reader panic on a count it never consumes. The copy leaves those entries out. They are found from the schema in depth-first order, and only when the vector has exactly one entry per view or dictionary field.

A file with such a message is read batch by batch from its footer blocks, the way the retry for [null structs over an empty dictionary](#null-structs-over-an-empty-dictionary) reads. It does not go through the arrow-rs `FileReader`, which would verify the original bytes. The batches are the ones pyarrow reads. A file whose messages are all aligned takes the ordinary path.

Releases from 1.32, and `compat_level=pl.CompatLevel.oldest()` on any release, write messages that need no copy.

## Damaged Arrow IPC files

### Empty and short files

| File | Refusal |
|---|---|
| Empty | `empty-input`, `contains no data to convert` |
| Starts with `ARROW1` and is cut short | `invalid-data`, `the file ends early, so it looks incomplete; download or copy it again` (`file-ends-early`); see [refused inputs](refused-inputs.md) |
| Shorter than 10 bytes (the 6-byte magic plus the 4-byte footer length) and does not start with `ARROW1` | `invalid-data`, `the file is too short to be an Arrow IPC file` |
| Longer, with a missing or damaged closing magic that the rule for a file that is cut short does not cover | `invalid-data`, `the footer or schema of the Arrow IPC file is damaged` |

None of these refusals shows an operating-system error.

### Agreement of footer and body

An Arrow IPC file is accepted only when its footer agrees with its body:

- The schema message at the start of the file equals the footer schema.
- Each footer block starts a message of the kind that its list names, with the body size that the message declares.
- The dictionary and record-batch blocks of the footer follow one another from the schema message to the end-of-stream marker, with none missing, repeated or out of place.

A disagreement is refused as `invalid-data` with `the footer or schema of the Arrow IPC file is damaged` for `convert`, `--verify` and `inspect`. Such a file would otherwise convert to zero rows or to values of a type that the file never had.

Some files have a first message of another layout:

- A legacy-layout file, whose messages carry a 4-byte length and no continuation marker, is read under the same rules, including one with no record batches.
- A first message that has no length prefix, as polars writes it, is read from where it starts to the next message.
- A first message that cannot be read at all leaves the footer in charge.

The check reads the schema message, one message header per block and the end-of-stream marker. It uses constant memory and decodes no batch.

### Damage in the body or schema

Damage that appears after the footer is accepted is refused as `invalid-data` under `expected Arrow IPC (Feather)`, with one plain sentence for each class. The text of the Arrow or compression library is not printed. Each sentence carries the `detailTag` `arrow-ipc-damaged` and is repeated as `errorFields.innerMessage`.

| Message | Cause |
|---|---|
| `a compressed buffer in the Arrow IPC file is damaged` | A compressed buffer that does not decompress, or an undefined compression codec |
| `the metadata of a record batch in the Arrow IPC file is damaged` | A message that cannot be verified |
| `the footer or schema of the Arrow IPC file is damaged` | The footer or the schema |
| `a column in the schema has a type that Arrow does not define` | A type that the format does not define, such as an integer of 65 bits or an unknown precision or type number |
| `a column has the Arrow type <name>, which Iqleb does not read` | A named type that the library does not read |
| `the data of a column in the Arrow IPC file is inconsistent` | Inconsistent column data, such as an offset or dictionary key out of bounds |
| `the contents of the Arrow IPC file are damaged` | Other damage |
| `the file ends before a record batch does` | A record batch that is cut short |
| `the file was written with a byte order Iqleb does not read` | The byte order of the file |

- A read error that carries an operating-system error code stays a read failure, because it is the disk and not the file.
- A string that is not valid UTF-8 has its own wording.
- The refusals for stream files and for memory, `block extends past the end of the file` and `footer length is out of range` also have their own text.
- A healthy file takes no extra pass.

## Arrow IPC limits

### Compressed record batches

A compressed Arrow IPC (Feather) record batch converts when its decompressed size, as the file declares it, is at most two thirds of the memory share of the conversion. This limit is never below 64 MiB and never above 1 GiB. A pyarrow `write_feather` export with LZ4 or Zstandard compression and the default chunk size is one such file.

A larger batch is refused as `needs-memory` before anything is allocated. The message gives its size, the limit, and the `IQLEB_MEMORY_BUDGET_MB` value that would admit it, which is omitted above 1 GiB. It advises to re-save with a smaller chunk size, for example `chunksize=16384`.

An uncompressed batch has no such limit.

### Memory held for a file

The reader charges the memory that it holds for a file to the [memory budget](parquet-arrow.md#conversion-memory) of the conversion, cumulatively across the conversion:

- the decoded dictionaries, and the joined copy made while they are accumulated;
- the block lists of the footer;
- the footer and the decoded schema, charged from the number of type-tree nodes that the footer declares and held for the conversion;
- the metadata read for each block, held while that block is checked.

A file whose charge passes the budget is refused as `needs-memory` with the `IQLEB_MEMORY_BUDGET_MB` advice. The charge does not change the output of a file within the budget.

The schema is walked once per file to find the dictionaries that nest other dictionaries, so the work of the dictionary pass grows in proportion to the file.

## Row counts with --verify

`convert --verify` of an Arrow IPC or Parquet input compares the row count of the output with the row count in the footer of the source, not with the rows that the conversion counted. An output with fewer rows than the source therefore never verifies.

## Cost of the Parquet page checks

The page checks cost time on large files. The measurements below compare a build with the check and a build without it.

- The checksum adds one seek and one read for each page that stores one. This is under 1.5% on a 290 MB file of ordinary pages and grows with the page count: +44% on a file of a million tiny pages.
- The comparison of stored page lengths adds one read for each snappy page, and one more seek and a read of at most 18 bytes for each gzip or zstd page.
- The walk of delta-encoded pages inflates each delta page a second time. The tables below give its cost.

Measured on pyarrow files of 0.5 to 100 MB (median of 11 runs, the two builds alternated):

| Column | Cost |
|---|---|
| `DELTA_BINARY_PACKED` integers | 1% to 8%, within the run-to-run noise |
| `DELTA_LENGTH_BYTE_ARRAY` or `DELTA_BYTE_ARRAY`, uncompressed pages | 7% to 10% |
| `DELTA_LENGTH_BYTE_ARRAY` or `DELTA_BYTE_ARRAY`, snappy or zstd pages | 21% to 50% |
| No delta encoding | -2% to +8%, also noise |

Measured separately on a file of three delta columns:

| File | Cost |
|---|---|
| 58 MB, snappy, pages under 2 MiB | +21% to +24% |
| The same file, uncompressed | +9% to +13% |
| Pages of a million rows (above 2 MiB) | +8% to +14% |
| Pages of a million rows, left unwalked | +84% to +88%, because the decoder then sizes its batches for the whole page |

See [Cost of the delta page walk](../../../engineering/parquet-delta-walk-cost.md).

## Implementation

### Parquet footer checks

- The depth check runs in `check_footer_metadata`, ahead of every Parquet footer decoder. It reads the footer once, after the footer walk that bounds its lists. The footer's schema is a flat list of elements in depth-first order, so the check counts group nesting from the child count of each element, with a stack that never holds more than 66 entries, however many elements the footer declares.
- The counts for the schema charge come from the same single pass over the footer's schema as the depth check, whatever order the footer lists its fields in. A footer that repeats its schema list is read once, from the first list, as the footer decoder does.
- The footer is decoded in one call, so the wording of a damaged footer follows the `ParquetError` variant. `General` (Thrift fields, enum values, schema shape, the footer magic) is the footer. `EOF` is the file shorter than its footer length. `External` is mapped only when it wraps a UTF-8 error from a footer string.
- `ArrowError` is the embedded schema only when its text names `ARROW:schema`, starts with `incompatible arrow schema` or is `the message is not Arrow Schema`. The variant alone also carries refusals of a Parquet schema conversion, which keep their text. The crate offers no finer type for those three.

### Parquet page checks

- The page-header check visits each page at most once. It sorts the byte ranges of all non-empty column chunks before it walks any of them, so the work of the walk is bounded by the size of the file and does not grow with the number of chunks that the footer lists.
- The check of page headers, which precedes decoding, also reads the two level-encoding fields of every v1 data page for the `BIT_PACKED` refusal.
- The checksum is computed in the same walk, with `flate2::Crc` over a fixed 64 KiB buffer, so it allocates nothing sized from the file. The `parquet` crate can verify the field only with its `crc` feature, which would change the dependency set, so Iqleb checks it on the file's own bytes.
- The page-guard unit tests pin both ends of the 1 GiB page limit.
- The `list-eight-hundred-million-elements` hostile-replay case expects the `Parquet list row` wording.

### Unsupported Parquet features

- The readable codecs are the ones that the default features of the `parquet` crate compile in (`snap`, `flate2`, `brotli`, `lz4`, `zstd`). The list lives in `PARQUET_READABLE_CODECS` in `core/src/detail.rs`. A test converts a file in each listed codec, so a change of features cannot leave it wrong.
- The library reports an unsupported codec only as the string `NYI: The codec type <name> is not supported yet`, so that exact sentence is the match. Any other `NYI:` message keeps the library's wording and the `foreign` tag.
- The `parquet` crate reports the ALP encoding and the `FIXED_LEN_BYTE_ARRAY` timestamp only as `ParquetError::General` text (`Unexpected Encoding 10` and `Cannot annotate Timestamp(..) from FIXED_LEN_BYTE_ARRAY for field '<name>'`), so those sentences are the match. The encoding error carries no column, and the type error carries no length.
- The Arrow library panics on a hint with an integer wider than 64 bits while it builds the schema. Only after that panic is caught does Iqleb read the hint itself, from the footer's key-value metadata without the panicking path, and look for such an integer. A panic for any other reason, or in a file whose hint has no such integer, keeps the `parquet-panicked` wording. A healthy file takes no extra pass.

### Arrow IPC error mapping

- The reader maps the `ArrowError` variant in one place: `IoError`, `IpcError`, `ParseError`, `NotYetImplemented` for an undefined compression codec, and the rest as column data.
- `IpcError` and `NotYetImplemented` have no finer type, so their text picks the compressed-buffer and byte-order sentences.
- Except for a string that is not valid UTF-8, every `InvalidArgumentError` that is refused is `the data of a column in the Arrow IPC file is inconsistent`.
- The errors for schema types reach Iqleb as panics inside the library, so only their text can be matched.

### Tests of the Arrow IPC charges

- `core/tests/arrow_ipc_dictionary_charge.rs` and `core/tests/arrow_ipc_schema_charge.rs` compare the charged figure with the peak of a counting allocator.
- `core/src/read/arrow_ipc/charge_tests.rs` compares the step counter at N and at 8N.

## Comparison with files of other Parquet writers

The comparison of the [first data page against the schema](#first-data-page-against-the-schema) was measured against 544 files. Each file converted to CSV with byte-identical output, exit code 0 and the same message on a build with the comparison and on a build with it switched off. None of these writers therefore needs an exemption like the one for fastparquet.

| Writer | Files | Generator |
|---|---|---|
| Spark 3.3.4, 3.4.4, 3.5.7 and 4.3.0, which bundle parquet-mr 1.12.2, 1.12.3, 1.13.1 and 1.17.0 | 256, 64 for each version | `tools/parquet-writers/gen_spark.py <dir>` |
| Spark 4.3.0 | 16 | `tools/parquet-writers/gen_spark_arrow.py` |
| Standalone parquet-mr 1.10.1, 1.12.3, 1.16.0 and 1.18.2 | 136 | The Maven project `tools/parquet-writers/parquet-mr` |
| pyarrow 26.0.1 (parquet-cpp) | 120 | `tools/parquet-writers/gen_spark_arrow.py` |
| parquet-go v0.32.0 | 16 | `tools/parquet-writers/go/main.go` |

The files cover these options:

- The 256 Spark files: `writeLegacyFormat` on and off, `PARQUET_1_0` (v1 data pages) and `PARQUET_2_0` (v2 data pages), none, snappy, gzip and zstd, and dictionary on and off. One file has required, nullable, struct, list, list-of-list and map columns, and one has required columns only.
- parquet-mr: v1 and v2 pages, dictionary on and off, and uncompressed, snappy, gzip, zstd and lz4_raw where the version has them. 1.10.1 has no pure-Java zstd, and 1.10.1 and 1.12.3 have no lz4_raw. The columns are a three-level list, a two-level legacy list, a bare repeated column, a map, a struct and a list of lists.
- pyarrow: none, snappy, gzip, zstd and lz4, format versions 1.0, 2.4 and 2.6, v1 and v2 data pages, dictionary on and off, and nullable and required columns.
- parquet-go: the four codecs, v1 and v2 pages, dictionary on and off, and nested and nullable columns.

Spark 3.3 and 3.4 ran on OpenJDK 17 (3.3 with Python 3.10), because they do not start on Java 21.

To generate the parquet-mr files, run these commands in the Maven project:

```sh
mvn -Dparquet.version=<v> compile dependency:build-classpath -Dmdep.outputFile=cp.txt
java -cp target/classes:$(cat cp.txt) WriteFiles <dir>
```

`tools/parquet-writers/compare.sh <dir>` runs the comparison over `<dir>/files/*/*.parquet`. It expects the binary with the comparison off at `<dir>/tgt-base/release/iqleb` and the other one at `<dir>/tgt-main/release/iqleb`.

The baseline is a build of the same source with the `header_agrees`/`body_agrees` refusal in `pages.rs` disabled. It reports the fuzz seed `core/fuzz/corpus/parquet_read/page_levels_bit_overrun` as `a data page is damaged`, where the normal build reports `the footer is damaged`, which shows that the refusal is off in the baseline.
