# Damage replay value changes

This page classifies the single-bit flips that `cargo xtask damage-replay` reports as converting with different values. For each class it says whether the reader refuses the damaged file or still converts it, and why.

A flip inside a stored value or name changes that value by definition and is accepted as a value range. A flip in structure is a value change and belongs to one of the classes below:

- Refused: bytes of the file contradict the changed field, and an exact check finds the contradiction.
- Inherent: nothing in the file contradicts the changed field, so the file still converts with a different value.

## Which flips are tried

The replay takes every fixture of 1 byte to 64 KiB in the formats below. For each one it lists every (offset, bit) pair of the sampled bytes, and the seed chooses which of those pairs are flipped, one flip per mutant. `--budget` is the largest number of flips per fixture; without it the budget is 2,000.

| Format | Sampled bytes of a file |
|---|---|
| every format | the first 4,096 and the last 4,096 bytes |
| parquet, arrow, orc | also the whole footer at the end of the file |
| xlsx, xlsb, ods | also the whole ZIP central directory |

The sampled bytes hold stored values as well as structure. The rest of a larger file is never flipped.

## How a flip is judged

Each mutant is converted with `--json`, and its outcome is read from the exit status:

| Exit status | Outcome |
|---|---|
| 0 | Converts: identical, allowed (the offset lies in a value range) or a value change |
| 1, with an `errorKind` in the printed summary | Refusal |
| Another exit code, a signal, 1 with no `errorKind`, or a CLI that cannot be started | FAILED |

The CLI catches a panic at its entry point and exits 1 without an `errorKind` (never 101), so a reader panic shows as exit 1 without one.

A conversion that takes longer than 5 seconds is stopped and counted as a timeout.

A FAILED mutant is printed as `FAILED <file> offset <n> bit <b>` and fails the command. The per-format line carries a `failed` count.

The verdict digest hashes one code per mutant, with `f` for FAILED and `r` for a refusal. The code for an accepted value range differs from the code for a value change, so the digest depends on the fixtures, the value ranges and the reader checks.

Each digest on this page belongs to the build and ranges named beside it. A run with other ranges or checks gives another verdict digest, which is not a sign of a fault. In particular, the seed 1 verdict digests of ORC (124 value changes) and XLS (96) were recorded without the zstd decoder and without the shared-string index check. The counts with them are 95 and 74, and no verdict digest is recorded for those.

## Value ranges

The replay derives, per fixture, the byte ranges that hold stored values or names from the format's own structure. A range is derived only from lengths and counts the file itself declares, never from offsets chosen by hand.

- `cargo xtask damage-replay --emit-accepted [--format <name>]` prints the ranges with the reason.
- `--accepted <file>` replaces the derived ranges with those of a file.

| Format | Derived value ranges | Everything else is structure |
|---|---|---|
| dta (113 to 115) | variable names, value-label names, variable labels, row cells, value-label codes and text | header, type codes, sort list, display formats, characteristics, label table offsets |
| dta (117 to 119) | same, plus long-string payloads | `<map>`, counts, type codes, display formats, long-string headers |
| xpt (v5) | variable names, variable labels, observation cells | library and member headers, every other field of a name record (type, width, format name and justification) |
| orc | the body of every PRESENT, DATA, LENGTH, DICTIONARY_DATA and SECONDARY stream (compressed streams: each chunk body, not its 3-byte header), and the column name text in the file footer when the footer bytes are stored rather than compressed | postscript, metadata, file footer fields, stripe footers (stream lengths, kinds, column numbers, encoding kinds, writer time zone), compression chunk headers, row index and bloom filter streams, a column name's length |
| xls | the number, RK, MULRK, BOOLERR and FORMULA result bytes of a cell, some bytes of the shared-string index of a text cell (see [XLS ranges](#xls-ranges)), the text bytes of LABEL, STRING and BOUNDSHEET (sheet names) records, and the character bytes of every string in the SST including those that continue in CONTINUE records | the CFB header, FAT, miniFAT and directory, record ids and lengths, BOF and EOF, BOUNDSHEET offsets, DIMENSIONS, row and column indexes and XF indexes inside cell records, SST counts, string length and flag bytes (including the flag byte that starts a continued string) |
| parquet | the body of every page of every column chunk (levels, encoded values, dictionary text; compressed pages: the whole compressed body), and the column name text of the footer's schema elements | page headers (type, sizes, number of values, encodings, CRC), the footer fields (schema element type, converted type, repetition, child count, name length, row groups, chunk offsets, sizes and codecs, statistics, key-value metadata), the footer length and the magic |
| arrow | every buffer of every record batch and dictionary batch body (validity, offsets, data), and the column name text of the schema message and of the footer's schema, at every nesting level | magic, continuation markers and message lengths, the flatbuffer of every message (field nodes, buffer offsets and lengths, body length, types, dictionary ids), the footer blocks, footer length and trailing magic |

A range lets a flip that changes a cell, a name or a label pass. It also lets through a flip that corrupts the encoding of a cell, which the file cannot detect: these formats store fixed-width cells with no checksum.

### ORC ranges

The ORC walk reads the postscript (the last byte is its length), the file footer, and each stripe footer, all protobuf. It takes stream positions from the stripe footer's stream lengths.

- A compressed footer is decoded to find the streams. Column name text is a range only when the footer bytes are stored rather than compressed.
- A stream body is accepted without decoding it, since only the chunk headers are needed to find it.
- A null mask, a string length and a list length are accepted with the cells they describe: the file stores them in the same unchecksummed way.

`orc-hardening/stream-sets/all_null_root.orc` has no derived range, because it has no value stream.

`orc-decimals/decimal64_v2.orc` offsets 202, 203 and 205 look like structure, but they lie inside DATA stream bodies (the unscaled decimal values) and are accepted ranges. They are not scale or precision.

### XLS ranges

The XLS walk reads the CFB header and follows the FAT to find the file offset of every byte of the `Workbook` stream. For a stream below the 4,096-byte cutoff it also follows the miniFAT. It then walks the BIFF records of the stream from their 4-byte headers. A value range that spans sector boundaries is split into per-byte file offsets.

The SST walk follows the string headers (length, flags, rich-text run and phonetic counts) across CONTINUE records, where each continuation starts with its own flag byte.

`xls/truncatable.xls` keeps its `Workbook` stream in the miniFAT (3,764 bytes). Its ranges come from the same walk through the root entry's mini stream.

A text cell's shared-string index selects which string the cell shows, and the file stores it without a checksum. An index byte is a range only when every single-bit flip of it keeps the index below the unique string count of the SST, because a byte range cannot tell the bits of a byte apart. In small workbooks the index bytes are therefore structure, and a flip of one is reported.

### Arrow ranges

The Arrow walk parses the flatbuffers of the IPC file by hand. From the first message on it reads:

- the message length and the Message table (header kind and body length);
- the Schema fields (names, children);
- the RecordBatch or DictionaryBatch buffers, which give each buffer's offset and length inside the message body.

No arrow crate is used.

`arrow-narrow-decimals/dec3264.arrow` offsets 454 and 462 look like structure, but they lie inside buffer 1 of the record batch (432 to 466, the stored decimal values) and are accepted ranges.

### Parquet ranges

The Parquet walk parses Thrift compact protocol by hand, with no thrift crate:

- The footer is a `FileMetaData` struct, found from the 4-byte footer length.
- Each column chunk's `ColumnMetaData` gives the first page offset (the dictionary page offset when present, else the data page offset) and the compressed chunk size.
- Each page is a `PageHeader` struct followed by `compressed_page_size` bytes.

No decompressor is needed, because a page body is accepted whole. A flip inside a compressed body mostly breaks the codec or changes a value. Both are inherent: the page stores no checksum the reader verifies. The level and dictionary boundaries inside a body are not located.

Statistics (footer and page header) need no range: no flip of them changed a conversion at seed 1.

### Check of the ranges

The replay was run at seeds 2 to 12 with an empty accepted file, and every value change was matched against the derived ranges. The changes outside a range are exactly those that the runs with ranges reported. The changes of seeds 5 to 12 that lie inside a range were converted again and compared with the baseline.

Every range reason held, except that of a shared-string index accepted whole, which is why an index byte is a range only under the condition in [XLS ranges](#xls-ranges). No other range changed the number of records or a column name outside a name range. In three pairs the line count differs because a character of a string value became a newline or stopped being one.

## Results at seed 1

All measurements in this section use `--seed 1 --budget 300`, so at most 300 flips per fixture, and the release CLI. The formats were measured on different builds.

Without value ranges and without the reader checks described below, the replay reports 8,696 value changes in 73,500 mutations over 245 fixtures, with 87 fixtures skipped (plan digest `3caf5777…cb6874`). No flip of an xlsx, xlsb or ods fixture changes a value.

| Format | Fixtures | Value changes, no ranges | With ranges and first checks | With all ranges and checks | Remaining |
|---|---|---|---|---|---|
| orc | 107 | 4,875 | 124 | 95 | [ORC](#orc-at-seed-1) |
| parquet | 45 | 1,985 | 5 | 5 | [Parquet](#parquet-at-seed-1) |
| dta | 33 | 1,373 | 8 | 8 | display format text, [Stata and XPT](#stata-and-xpt-at-seed-1) |
| xls | 11 | 279 | 96 | 74 | [XLS](#xls-at-seed-1) |
| arrow | 34 | 110 | 8 | 8 | [Arrow](#arrow-at-seed-1) |
| xpt | 3 | 74 | 6 | 6 | format name, [Stata and XPT](#stata-and-xpt-at-seed-1) |
| xlsx, xlsb, ods | 12 | 0 | 0 | 0 | none |

Two differences separate the last two counts:

- ORC: the ranges of two fixtures with zstd-compressed footers, see [ORC zstd-labeled fixtures](#orc-zstd-labeled-fixtures-seeds-1-to-12).
- XLS: the refusal of a [shared-string index past the table](#xls-shared-string-index-past-the-table).

### Stata and XPT at seed 1

| File | Offsets | What changes |
|---|---|---|
| `stata/dates_114_be.dta` | 233 | date column read as a number |
| `stata/dates_114_le.dta` | 185, 233 | same |
| `stata/dates_117_le.dta` | 485 | same |
| `stata/dates_118_le.dta` | 634, 690 | same |
| `stata/dates_119_be.dta` | 643 | same |
| `xpt/dates_v5.xpt` | 697, 699, 700, 702, 703, 836 | format name: date read as a number |

These flips still convert; see [inherent classes](#classes-that-stay-inherent). Flips of the variable count, row count and storage type codes of a dta file are refused, because the reader checks the section map against the declared counts.

### ORC at seed 1

This run covers 107 fixtures and 32,100 mutations (plan digest `ee4f8a00…cb188b46`, verdicts `9dc9620f…ea99625f`). It reports 124 value changes at 103 distinct offsets, measured without the zstd decoder in `xtask`. With the decoder the count is 95, see [ORC zstd-labeled fixtures](#orc-zstd-labeled-fixtures-seeds-1-to-12). Fifty-two ORC fixtures do not convert at baseline and are skipped.

| Class | Files | Offsets | Behavior |
|---|---|---|---|
| stripe footer: writer time zone name (timestamp column) | 10 | 10 | still converts, inherent |
| file footer: writer identifier (timestamp column) | 3 | 3 | still converts, inherent |
| file footer: decimal scale | 3 | 3 | still converts, inherent |
| stripe footer: column encoding kind | 3 | 3 | still converts, inherent |
| file footer: length of a column name, uncompressed footer | 8 | 8 | still converts, inherent |
| file footer: compressed footer block (column name or type) | 33 | 53 | still converts, inherent |
| two fixtures with zstd-compressed footers, measured without their ranges | 2 | 23 | see [ORC zstd-labeled fixtures](#orc-zstd-labeled-fixtures-seeds-1-to-12) |

Without the [stream layout checks](#orc-stream-layout) the same replay reports 130 value changes. The difference is two classes that are refused: a stripe footer stream kind or column number (4 offsets) and a compression chunk header (2 offsets).

### XLS at seed 1

This run covers 11 fixtures and 3,300 mutations (plan digest `f46b4ae9…713df9e`, verdicts `64ccf51f…bd68e4a4`). It reports 96 value changes at 95 distinct offsets, measured without the check of a [shared-string index past the table](#xls-shared-string-index-past-the-table). With the check the count is 74. Every offset lies inside the `Workbook` stream, in a record header or in a cell's row, column or shared-string index.

| Class | Files | Offsets | Behavior |
|---|---|---|---|
| row index of a text cell (LABELSST) | 4 | 15 | still converts, inherent |
| column index of a text cell (LABELSST) | 4 | 11 | still converts, inherent |
| row index of a number cell (RK) | 1 | 7 | still converts, inherent |
| column index of a number cell (RK) | 1 | 8 | still converts, inherent |
| record id | 6 | 18 | still converts, inherent |
| record length | 5 | 12 | still converts, inherent |
| shared-string index of a text cell | 4 | 24 | refused when the index is past the table, else still converts, inherent |

With the whole shared-string index accepted as a range, the same replay reports 71 value changes: the same ones without the last class.

### Arrow at seed 1

This run covers 34 fixtures and 10,200 mutations (plan digest `e50b49c7…9c1f4c`, verdicts `19de6ca7…625fa9`). It reports 8 value changes at 8 distinct offsets, in 7 files.

All of them lie in the offset of a buffer in a record batch message's flatbuffer. They still convert and are inherent. Flips of buffer lengths, field-node lengths and null counts, body lengths and block fields are refused or convert identically at this seed.

### Parquet at seed 1

This run covers 45 fixtures and 13,500 mutations (plan digest `2ab02bce…b6321c18`, verdicts `108bb1d4…7489f29d4`). It reports 5 value changes at 5 distinct offsets. Three fixtures do not convert at baseline and are skipped.

| Class | Files | Offsets | Behavior |
|---|---|---|---|
| data page header: encoding (dictionary-encoded column) | 2 | 2 | still converts, inherent |
| footer: field header of a schema element's converted type (text column read as binary) | 2 | 2 | still converts, inherent |
| footer: length of a column name | 1 | 1 | still converts, inherent |

Every other flip of a page header, a footer field, statistics or key-value metadata is refused or converts identically at this seed.

## Seeds 2 to 12 (budget 300)

The seed only chooses which (offset, bit) pairs of the same [sampled bytes](#which-flips-are-tried) are flipped, so another seed finds more offsets of the same classes. The number of offsets is a sample, and only the number of classes says how complete the classification is.

`cargo xtask damage-replay --format <f> --seed <s> --budget 300` ran for every format at every seed with the release CLI. Seeds 2 to 4, 5 to 8 and 9 to 12 ran on three different builds. Every run had 0 timeouts, and seeds 5 to 12, where it was counted, FAILED 0.

| Format | Value changes per seed | Measured |
|---|---|---|
| orc | 74 to 112 | with the zstd decoder |
| orc | 113 to 144 | without the decoder; 144, at seed 2, also without the [type kind check](#orc-type-kind) |
| xls | 56 to 70 (seeds 2 to 8), 63 to 79 (seeds 9 to 12) | with the [shared-string index check](#xls-shared-string-index-past-the-table) |
| xls | 78 to 97 (seeds 2 to 8) | without the check |
| dta | 7 to 15 | |
| arrow | 4 to 14 | |
| parquet | 1 to 8 | |
| xpt | 1 to 5 | |
| xlsx, xlsb, ods | 0 | |

For ORC and XLS, compare a new run with the rows that have the decoder and the check.

Every value change was labeled by field. The next table gives the distinct offsets per seed, without the ORC fixtures of [the zstd section](#orc-zstd-labeled-fixtures-seeds-1-to-12). "Inherent" means that the flip still converts; "refused" means that the reader has a check for the class. Where a refused row names seeds, those runs used a build without the check.

| Format | Class | Offsets per seed | Behavior |
|---|---|---|---|
| dta | display format string of a date column | 5 to 14 | inherent |
| xpt | format name | 1 to 4 | inherent |
| orc | stripe footer writer time zone (raw or compressed footer) | 5 to 18 | inherent |
| orc | file footer writer identifier | 0 to 5 | inherent |
| orc | decimal scale | 4 to 9 | inherent |
| orc | column encoding kind | 0 to 4 | inherent |
| orc | stripe footer stream kind or column number | 0 to 5 | refused in part, see [ORC stream layout](#orc-stream-layout) |
| orc | compression chunk header | 0 to 1 | refused in part, see [ORC stream layout](#orc-stream-layout) |
| orc | length of a column name, uncompressed footer | 5 to 11 | inherent |
| orc | compressed file footer block (column name or type) | 42 to 61 | inherent |
| orc | kind of a type in an uncompressed file footer | seed 2 only, 0 in later runs | refused, see [ORC type kind](#orc-type-kind) |
| orc | precision of a decimal type, compressed footer | 1, seeds 9 and 11 | inherent, see [ORC decimal precision](#orc-decimal-precision) |
| xls | row of a text cell | 7 to 19 | inherent |
| xls | column of a text cell | 9 to 21 | inherent |
| xls | row of a number cell | 2 to 10 | inherent |
| xls | column of a number cell | 3 to 9 | inherent |
| xls | record id | 13 to 22 | inherent |
| xls | record length | 1 to 11 | inherent |
| xls | shared-string index of a text cell | 2 to 3 with the reader check | inside the table inherent, [past the table refused](#xls-shared-string-index-past-the-table) |
| xls | name length of a compound file directory entry | seed 3 only, 0 in later runs | refused, see [XLS directory entry name length](#xls-directory-entry-name-length) |
| xls | version of the first BOF record | seed 5 only, 0 in later runs | refused, the early versions inherent, see [XLS version of the first BOF record](#xls-version-of-the-first-bof-record) |
| xls | name length of a BOUNDSHEET record | seed 6 only, 0 in later runs | refused, see [XLS character count of a sheet name](#xls-character-count-of-a-sheet-name) |
| xls | text of a FORMAT record | 1, seeds 5 and 11 | inherent, see [XLS text of a FORMAT record](#xls-text-of-a-format-record) |
| xls | character count of a shared string | seeds 6 to 8, 0 in later runs | refused, see [XLS character count of a shared string](#xls-character-count-of-a-shared-string) |
| xls | number format index of an XF record | 1, seed 10 | inherent, see [XLS number format index of an XF record](#xls-number-format-index-of-an-xf-record) |
| arrow | buffer offset in a record batch or dictionary batch message | 4 to 12 | inherent |
| arrow | null count of a field node | 1, seeds 3 and 6 | inherent, see [Arrow field node null count](#arrow-field-node-null-count) |
| parquet | encoding of a data page header (version 1 and 2) | 0 to 3 | inherent |
| parquet | converted type of a schema element (field header or value) | 0 to 4 | inherent |
| parquet | length of a column name | 0 to 1 | inherent |
| parquet | type length of a schema element | seed 5 only, 0 in later runs | refused, see [Parquet type length](#parquet-type-length) |

## Classes the reader refuses

A check is added only when it is exact, so that no valid file fails it, and cheap. The XLS refusals below carry the detail tag `workbook-damaged`. The ORC refusals use the damaged-file sentence and the detail tag `orc-undecodable`.

### ORC stream layout

The reader refuses a stripe with any of these:

- A footer that lists a stream with no column number. A flipped field tag leaves the column at its default 0, which would move a column's `PRESENT` stream to the root.
- A fixed-width column at any depth with a `PRESENT` stream that is not all zero and no `DATA` stream.
- A string or binary column with `DATA` or `DICTIONARY_DATA` bytes and no `LENGTH` stream.
- A compressed stream whose chunk headers do not tile it. Each 3-byte header and its body must end at the next header, the last at the stream's length.

The pinned `orc-rust` fork itself checks the sums of the index and data stream lengths against the stripe's `indexLength` and `dataLength`, and the stream kinds a column's type can carry.

These cases are not refused, because a valid file can contain the combination or the file cannot tell:

- A stream moved to another column of the same type when the column it left has no `PRESENT` stream. The value counts of a nested column come from list lengths, not from the row count.
- A root `PRESENT` stream with any bit pattern. pyorc and ORC C++ write one for null rows.
- A chunk longer than the postscript's compression block size. The fork does not expose the size, and the tiling check already covers the replayed flips.
- Streams not in column order. The specification fixes only index before data.
- A string column with no `DATA` bytes and no `LENGTH` stream, since a writer may omit empty streams.

A few flips of a stream kind, a column number or a chunk header therefore still convert with a different value. Examples are `orc-hardening/stream-sets/all_null_numbers_none.orc` 190, `orc-invalid-text/nested_key.orc` 101 and `orc-hardening/null-root-union/null_root_rows.orc` 72.

### ORC type kind

Four offsets hold the kind byte of an `INT` type, 3, in an uncompressed file footer. A flip of bit 1 turns it into 1, `BYTE`. They were found at seed 2:

- `orc-invalid-text/nested_key.orc` and `nested_struct.orc` 411
- `nested_value.orc` 469
- `orc-writer-zone/pst.orc` 211

Two parts of the file do not separate the kinds. Both have a `PRESENT` and a `DATA` stream, and the column statistics of the file footer are the integer statistics for both.

The stripe footer does separate them. The writer stored the column as `DIRECT_V2` (run-length encoding version 2 of the integers), and the ORC specification and every writer give `BOOLEAN`, `BYTE`, `FLOAT` and `DOUBLE` the `DIRECT` encoding only (Java, C++ and orc-rust write `DIRECT` for them). The stream layout check refuses a stripe whose footer gives such a column any other encoding.

The check is exact (no writer produces the combination) and costs one pass over the stripe footer's column list, which is already decoded. The pinned `orc-rust` fork does not refuse the combination: it reads the integer runs as bytes.

The same check covers the other flips of a kind bit that land on one of the four types from a type with a dictionary or version 2 encoding: `SHORT` to `BOOLEAN`, `LONG` to `DOUBLE`, and `STRING` to `FLOAT`, whose `LENGTH` stream the fork also refuses, because a `FLOAT` column cannot carry one.

These flips are not refused and stay inherent, because nothing in the file separates the kinds and the file stores the kind without a checksum:

- A kind that turns one of the four types into a type with the same stored form: `BYTE` to `INT`, `BOOLEAN` to `SHORT` and `DOUBLE` to `LONG` in a file that stores its integers as `DIRECT` (the run-length encoding version 1 that the Hive 0.11 writer produced).
- Flips among `SHORT`, `INT` and `LONG`, or among `STRING`, `VARCHAR` and `CHAR`. They have the same encoding and streams, and only the width or the length cap differs.

Value changes of orc at budget 300 with the release CLI, without the zstd decoder in `xtask`, where the four offsets are the whole difference:

| Seed | Without the check | With the check | Verdict digest with the check |
|---|---|---|---|
| 1 | 124 | 124 | `9dc9620f…ea99625f` (the same without it) |
| 2 | 144 | 140 | `5f9378d5…de25aebd` |
| 3 | 142 | 142 | `a023dabf…c6cea4f6` |

### XLS directory entry name length

The flip lies in the 2-byte name length of the `Workbook` directory entry (`xls/byte_order_marks_sheets.xls` offset 5313, found at seed 3).

The pre-flight finds the workbook stream by the stored name read through the declared length. When no entry matches, it has nothing to check. The reader that then opens the file finds the stream by another rule, so without a refusal a text cell reads differently: the leading byte order mark is lost, or the string is a different one altogether. In the measured build without the check, every flip of either byte of that length has this effect except the one that makes the length odd and still rounds down to the same name (`Workbook` stays `Workbook`).

The name field itself contradicts the length: the bytes hold `Workbook` followed by a NUL. The reader refuses a root stream whose stored name, read up to its first NUL, is `Workbook` or `Book` in any letter case while the declared length does not give that name. The check is exact because it fires only after the lookup by declared length has failed: a valid file has a length that gives the name. An odd length never gives it, so it is refused too. The even lengths below 64 (16, 22, 26, 50 for a name of 18 bytes) are covered by the same rule, since the NUL stays in the name field. No flip of the length is left in this class.

Iqleb's check is not the whole MS-CFB rule (even length, at most 64 bytes, terminating NUL counted), because the length of an unrelated stream cannot change a conversion. The `cfb` crate, with which calamine opens the file, applies part of that rule to every entry: it refuses an odd length or one over 64 bytes. See [Name length of the directory entry](../reference/formats/tabular/legacy-excel.md#name-length-of-the-directory-entry).

Replay at budget 300 over 11 fixtures, with the whole shared-string index accepted as a range:

| Seed | Without the check | With the check |
|---|---|---|
| 1 | 71 | 71 |
| 2 | 60 | 60 |
| 3 | 58 | 57 |

With the check, offset 5313 is gone and no other changed offset lies in a directory sector.

### XLS version of the first BOF record

The flip lies in the 2-byte version at the start of the first BOF record of the `Workbook` stream (`xls/byte_order_marks.xls` offsets 516 and 517, found at seed 5). In the measured build without the check, all 16 single-bit flips of the version change a text cell of that file.

Iqleb's in-house passes (code page, records, formulas) act only on a version of Excel 5.0/95 (`0x0500`) or Excel 97-2003 (`0x0600`) or an early BOF. They skip an unknown version, while calamine reads it as BIFF8, so the file converts without what those passes correct.

The measured build used calamine 0.37, and the cell that changed holds U+FFFE followed by `c`. The library took the leading U+FFFE for a byte order mark and read the rest with its bytes swapped, as `挀`. The Iqleb pass that restores such text runs only for version `0x0600`. The pinned calamine 0.40 keeps a leading U+FFFE itself, see [Text](../reference/formats/tabular/legacy-excel.md#text).

The reader refuses a first BOF record with the record id `0x0809` whose version is none of these:

- `0x0500` and `0x0600`;
- the early versions the reader handles: `0x0002`, `0x0007`, `0x0200`, `0x0300` and `0x0400`;
- `0x0000`, for which calamine has a rule of its own: BIFF5 when the next field of the record is `0x1000`, else BIFF8;
- `0x0003` and `0x0004`, which Iqleb reads with the BIFF8 layout, see [Excel 2.x to 4.x records](../reference/formats/tabular/legacy-excel.md#excel-2x-to-4x-records). The tests build workbooks with these versions and require them to be read, so refusing them fails those tests.

The MS-XLS version field of a BIFF8 workbook is `0x0600`, and no producer writes another value there. The check costs nothing beyond the one record that is already read. It refuses 14 of the 16 flips of the fixture's version.

The two flips that give `0x0400` and `0x0200` (bits 1 and 2 of the high byte) are not refused and stay inherent. Iqleb's own tests build workbooks with a `0x0809` BOF and each early version and require them to be read as early workbooks. A `0x0809` record with an early version is therefore a combination the reader accepts by design, and nothing in the file contradicts it except the record id.

The version of a BOF record that starts a sheet substream is not checked.

### XLS character count of a sheet name

The flip lies in the 1-byte character count of the sheet name in a `BOUNDSHEET` record (`xls/byte_order_marks.xls` offset 1429, found at seed 6). Without a check, seven of the eight single-bit flips convert a text cell of that file with a different value. The flip to a count of 0 does not.

The BIFF8 layout fixes the record length: 8 bytes (sheet position, visibility, type, count, flag byte) plus the count times the character width, 1 byte or 2 bytes by the low bit of the flag byte at offset 7. The pre-flight refuses a BIFF8 workbook (first BOF version `0x0600`) with a `BOUNDSHEET` record whose length differs from that sum. The refusal covers the flips that raise the count (the name would run past the record) and the ones that lower it (bytes left over).

The check is exact by that layout and cheap: one comparison per `BOUNDSHEET` record, in a walk of the workbook globals. A BIFF5 `BOUNDSHEET` has no flag byte and is not checked. No fixture or producer file in the repository has a `BOUNDSHEET` of another length.

Both `convert` and `sheet_names` refuse such a workbook, rather than list the truncated name.

### XLS character count of a shared string

The flip lies in the 2-byte character count at the head of a string of the shared string table. Without a check, text cells convert with different values. The offsets were found at seeds 6 to 8.

All eight bits of each of the three bytes were parsed with a scratch parser. Seven of the eight bits of each byte make a string run past the end of the SST and its CONTINUE records, which the reader refuses in any case. The one bit of each byte that converts is exactly the one for which the strings still end on the last byte of the table, but there are fewer of them than the header declares:

| File | Offset and bit | Strings parsed | `cstUnique` |
|---|---|---|---|
| `xls/dense_block.xls` | 1871 bit 1 | 173 | 250 |
| `xls/dense_block.xls` | 1805 bit 0 | 208 | 250 |
| `xls/byte_order_marks.xls` | 1541 bit 4 | 19 | 23 |

The damaged count contradicts the string count of the header, `cstUnique` (MS-XLS 2.4.265: it must equal the number of strings in the table). It does not contradict `cstTotal`, which counts references and differs from the unique count in valid files (`xls/byte_order_marks.xls` stores 34 and 23).

The pre-flight refuses a shared string table whose parsed string count is not its `cstUnique`. Trailing bytes after the last string are not checked, because there is no evidence about how producers pad a table.

The evidence that the check is exact:

- Every `.xls` fixture of the repository (11 files) has a `cstUnique` equal to its parsed string count, among them the table that continues in `CONTINUE` records (`xls/byte_order_marks_continued.xls`, 63 strings) and the workbook whose stream is in the miniFAT (`xls/truncatable.xls`, 33 strings).
- A comparison of the conversions of every fixture with and without the check shows no new refusal.
- calamine reads the table without the count.

The repository holds no workbook from Excel, LibreOffice, POI or xlwt other than its generated ones. That a real producer never writes a wrong `cstUnique` therefore rests on the specification, on those fixtures and on calamine. The check is one comparison and is reversible if a producer is found that does.

### XLS shared-string index past the table

A flip that sets the index of a LABELSST record at or past the number of strings of the SST contradicts the file: the table holds no such string. Without a check the cell is silently dropped and, in two files, its whole row:

- `xls/byte_order_marks_continued.xls` offset 14909 (bit 0, seed 7) converts with 61 rows in place of 62.
- `dialog-sheets/two_sheets.xls` offset 1789 (bit 3, seed 5) converts with 0 rows in place of 1.

The pre-flight refuses a `LABELSST` record whose index is not below the parsed string count, when the table was parsed. A workbook with no readable table is left to the checks that refuse it for that reason. The sheet scan already resolves each `LABELSST` index to charge its text, so the check adds no pass. It is exact: a valid file refers only to strings of its table, and no `.xls` fixture is newly refused.

Value changes of xls with the release CLI at budget 300:

| Seed | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 |
|---|---|---|---|---|---|---|---|---|
| Without the check | 96 | 81 | 78 | 80 | 78 | 82 | 92 | 97 |
| With the check | 74 | 61 | 62 | 56 | 59 | 63 | 63 | 70 |

The flips that the check removes are spread over many offsets. Four examples, reported at seeds 5 to 8, are `xls/plain.xls` 1888, `dialog-sheets/two_sheets.xls` 1789, `xls/byte_order_marks_continued.xls` 14909 and `xls/dense_block.xls` 3477.

A flip to another index inside the table selects another string of the same file. Nothing else in the file repeats the index, so this case stays inherent. The replay still reports it for the index bytes of small workbooks, which are not value ranges.

### Parquet type length

The flip lies in the `type_length` of a `FIXED_LEN_BYTE_ARRAY` schema element (`parquet-dictionary/device_no_arrow_schema.parquet` offset 248, bit 5, found at seed 5). It turns the length 16 into 0. Without a check, every value of the dictionary-encoded column reads as an empty byte string (`1,base64:` in place of `1,base64:AAAAAAAAAAAAAAAAAAAAAQ==`). The other seven flips of that byte are refused as a damaged page header or footer without this check.

The file's own bytes contradict the length. A dictionary page is PLAIN encoded, so for a fixed-length column its uncompressed size is exactly the number of values times the type length (16 bytes for one value of 16, against 0). The reader refuses, with the damaged page header sentence, a dictionary page of a `FIXED_LEN_BYTE_ARRAY` column whose uncompressed size is not exactly `num_values * type_length`.

It is not enough to require that the values fit (`values * length <= size`, with the length raised to at least 1 byte), because a length of 0 passes that test.

The check is exact for every writer except fastparquet, which pads its plain values. The `created_by` prefix of fastparquet switches the `padded_values` flag, which turns off this check as it does the data page check. The cost is one multiplication per dictionary page.

These cases are not covered and stay inherent:

- a PLAIN data page of a nullable or repeated column, because the page size depends on the definition levels that the check would have to decode;
- the other encodings (`DELTA_BYTE_ARRAY`, `BYTE_STREAM_SPLIT` of a nullable column).

A flat required column is covered by the data page check. The flips of the type length that those pages show are refused by the page header and footer checks.

## Classes that stay inherent

These flips still convert with a different value. In each class the field is stored once and without a checksum, so the file cannot tell the damage from a deliberate choice of the writer.

| Format | Field | Why it is not refused |
|---|---|---|
| dta | display format string of a date column | The format is a free-form string, and a valid file can carry any numeric or string format. Refusing every string that is not read as a date would refuse valid files. A flip often gives another valid date format. |
| xpt | format name | The name is free text chosen by the writer and can be user-defined. Refusing every name that is not read as a date or time would refuse valid files. |
| orc | stripe footer writer time zone | A flip that gives another known zone or abbreviation, or that drops the zone, leaves a valid footer. A zone name Iqleb does not know is refused for a file with timestamps. |
| orc | file footer writer identifier | It tells the reader which implementation wrote the file, and another valid identifier is legal. |
| orc | decimal scale | The column stores unscaled integers, and the scale is only in the file footer's type entry. |
| orc | column encoding kind | A flip between kinds that are legal for the column type leaves a decodable file. A dictionary encoding on a column that is not text is refused. |
| orc | length of a column name, uncompressed footer | The name extends into the bytes that follow, and the footer still parses. Refusing names that hold control characters would also refuse files of other writers. |
| orc | compressed file footer block | The block still decompresses, into a different name or type. A block that fails to decompress is refused. |
| xls | row or column of a cell | BIFF stores a cell's address only in the cell record. The DIMENSIONS record only bounds the range. |
| xls | record id | The format has many ids used by different writers and versions, so refusing unknown ids would refuse valid files. |
| xls | record length | The length decides where the next record starts, and nothing repeats the record boundaries. |
| arrow | buffer offset | The format does not fix where a buffer lies in the message body, and writers differ. Requiring consecutive buffers that do not overlap would refuse files of other writers. |
| parquet | encoding of a data page header | A chunk with a dictionary page may carry plain data pages after the dictionary overflows, and the footer's list of encodings for the chunk also names plain. |
| parquet | converted type of a schema element | The annotation is optional. A text column stored without one is a valid file that converts as binary. |
| parquet | length of a column name | A name with extra bytes is a different valid name, and the rest of the footer still parses. |

The classes in the next sections need a longer reason.

### ORC decimal precision

The flip lies in the field tag of the precision of a decimal type in a compressed file footer (`orc-generated/dec_p1_s0_snappy_0000.orc` offset 222, bit 6, at seeds 9 and 11). The tag byte changes from field 5 to field 13, which no reader knows, so the decimal type has a scale (0, offset 225 untouched) and no precision.

Measured with a debug CLI, the file converts the column as `decimal(38, 10)`: the cell `1` reads `1.0000000000` and `9` reads `9.0000000000`. That is the rule for a [footer with no precision](../reference/formats/tabular/orc.md#footers-with-no-precision), as Hive 0.11 wrote it. A recorded scale of 0 with no precision is read like a footer with neither.

Nothing in the file separates a damaged tag from an old writer that never wrote the precision. Both are a footer with no precision, and the file stores no checksum over the footer.

### XLS text of a FORMAT record

A flipped bit in a character of the number format string of a `FORMAT` record converts a number cell as a date (`dialog-sheets/two_sheets.xls`, record index 164, the string `General`).

Measured with the release CLI on all 8 bits of each of the 4 bytes at offsets 967 to 970 (the flag byte and the characters `G`, `e` and `n` at offsets 968, 969 and 970), two flips change the output. Both are of offset 969 (the character `e`): bit 0 (`d`, giving `Gdneral`) and bit 3 (`m`, giving `Gmneral`). Both turn the cell `1` into `1900-01-01`, because the classifier of format strings finds a date letter in the text.

The text is free-form stored text that selects how a number is presented, and each changed string is itself a valid format code (in `Gdneral` the classifier reads the unquoted `d` as the day code, and in `Gmneral` the `m` as the month code). Nothing else in the file repeats it: an `XF` record names the format by its index and the cells name the `XF`, so no other byte holds the text, and the file stores no checksum over it. A check could only refuse a format string that classifies as a date, and valid workbooks contain such strings.

### XLS number format index of an XF record

A flipped bit in the format index of an `XF` record converts the number cells that use that `XF` as another kind of value. At `error-cells/errors.xls` offset 2690, bit 4 (found at seed 10), the index 0, the built-in `General`, becomes 16, a built-in date format. The cells `1` and `10` of the first sheet read `1900-01-01` and `1900-01-10`.

The index selects which number format a cell uses: a built-in index (0 to 49) or the index of a `FORMAT` record. Nothing else in the file repeats it: the cells name the `XF`, the `XF` names the format, and the file has no checksum over either. A flip to another built-in index is a valid file that shows the number differently, the same reason as for the [text of a FORMAT record](#xls-text-of-a-format-record).

An index that is neither built-in nor defined by a `FORMAT` record would contradict the file, but this flip is not that case (16 is built-in). In the runs of seeds 9 to 12, the only ones whose value changes were kept for this check, no value change in an XF record points to an index that is not built-in and has no `FORMAT` record. The one XF flip is this offset. The value changes of seeds 1 to 8 were not run again for it; their field tables list no XF field.

### Arrow field node null count

A flipped bit can turn the null count of a field node into zero while the node's validity bitmap still holds an unset bit. That column then converts with the null read as a value (`arrow-required-nested/two_children_under_null_struct_required_then_nullable.arrow` offset 544 bit 0, found at seed 3).

The bitmap is the only other byte range that carries the same fact, and the reader compares it with the count in the other cases. A count above the row count, a negative count, and a nonzero count that differs from the number of unset bits are refused. A count of zero is read as "no nulls" and the bitmap is ignored, as pyarrow reads it; see [Null counts of an Arrow IPC column](../reference/formats/tabular/parquet-arrow.md#null-counts-of-an-arrow-ipc-column), which also names the one column type where such a file is refused.

The Arrow specification lets a writer omit the bitmap when the count is zero, and the reference reader does not consult a bitmap it was told is irrelevant. Refusing a zero count beside a bitmap with unset bits would refuse a file that the reference reader converts. A check that counts every unset bit of a bitmap against the count, with the node-to-buffer walk of the schema, is therefore not used: it fails the test `a_zero_null_count_reads_as_no_nulls_like_pyarrow`.

The file stores the count without a checksum, and nothing in it contradicts a zero count except the bitmap the format allows a reader to ignore.

## ORC zstd-labeled fixtures (seeds 1 to 12)

Six ORC fixtures with value changes declare zstd compression:

| Fixtures | Footers |
|---|---|
| `orc-hardening/java/java_longs_v011.orc`, `java_longs_v012.orc` | The file footer is one zstd-compressed chunk; the stripe footers are stored chunks |
| `java_walls_asia_kolkata.orc`, `java_walls_america_los_angeles.orc`, `java_dst_australia_sydney.orc`, `orc-generated/ts_pyarrow_us_zstd_2338.orc` | Both footers are stored as original chunks |

The ranges of the last four need no zstd decoder. The two `java_longs` files get stream-body ranges (`64-75` and `64-89`) because `xtask` decodes zstd.

Replay of orc at seeds 1 to 12, budget 300, release CLI, with and without the zstd decoder in `xtask` (seed 1 plan digest `ee4f8a00…cb188b46`, the plan of [ORC at seed 1](#orc-at-seed-1)). Value changes over all ORC fixtures per seed:

| Seed | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| With the decoder | 95 | 112 | 104 | 98 | 98 | 93 | 74 | 81 | 106 | 88 | 92 | 91 |
| Without it | 124 | 140 | 142 | 134 | 129 | 128 | 121 | 113 | 142 | 123 | 118 | 138 |

The seed 1 verdict digest without the decoder is `9dc9620f…ea99625f`. The difference is only in the two `java_longs` files: 30 to 49 changes per seed without the decoder, 0 to 4 with it. Every other change is the same file, offset and bit in both runs.

All 420 changes that lie inside the `java_longs` ranges change one integer cell of a data row (rows 2 to 4) to another integer, so the range reason holds.

With the decoder, the value changes in the six fixtures lie at 34 distinct offsets in all. Each was labeled by decoding the damaged footer and naming the first protobuf field that differs. Every offset lies in a class of the tables above:

| Class | Fixture and offsets | Per seed (1 to 12) |
|---|---|---|
| stripe footer writer time zone: field tag 3 becomes 7 or 11, the zone is dropped | `java_dst_australia_sydney.orc` 127, `java_walls_asia_kolkata.orc` 130 | 1 / 1 / 2 / 2 / 1 / 0 / 0 / 0 / 0 / 0 / 0 / 0 |
| file footer writer identifier (value or field tag) | `java_walls_america_los_angeles.orc` 261, 262; `java_walls_asia_kolkata.orc` 254, 255 | 3 / 4 / 4 / 2 / 0 / 3 / 1 / 3 / 2 / 3 / 2 / 2 |
| stripe footer column encoding kind (`DIRECT` becomes `DIRECT_V2`) | `java_longs_v011.orc` 110 | 0 / 0 / 0 / 0 / 0 / 0 / 0 / 0 / 0 / 1 / 0 / 1 |
| compression chunk header of a stream (the original-chunk flag) | `ts_pyarrow_us_zstd_2338.orc` 383 | 0 / 1 / 0 / 0 / 0 / 0 / 0 / 0 / 1 / 0 / 0 / 0 |
| length of a column name, stored footer | `ts_pyarrow_us_zstd_2338.orc` 1305 | 0 / 0 / 0 / 0 / 0 / 0 / 0 / 0 / 0 / 1 / 0 / 0 |
| compressed file footer block: a column name byte inside the zstd literals (the frame has no checksum) | `java_longs_v011.orc` 200, `java_longs_v012.orc` 214 | 1 / 2 / 3 / 2 / 4 / 0 / 0 / 2 / 0 / 2 / 4 / 1 |

## Completeness

Every format with a damage-replay plan has a derived range set, and no value change of seeds 1 to 12 is unclassified. Classified is not zero changes: each structural class above is refused by a reader check or inherent for a recorded reason, and another seed adds offsets to the inherent ones.

## Implementation

| Part | Source |
|---|---|
| Choice of the sampled bytes and flips | `xtask/src/damage_replay/plan.rs` |
| Range derivation | `xtask/src/damage_replay/ranges.rs`, and `orc.rs`, `xls.rs`, `arrow.rs` and `parquet.rs` in the same folder |
| ORC footer decoding | In-house inflate, Snappy and LZ4 block decoders in `xtask/src/damage_replay/codecs.rs`; the workspace `zstd` crate for a zstd footer |
| ORC stream layout and type kind checks | `core/src/read/orc/stream_layout.rs` |
| XLS pre-flight: `BOUNDSHEET` length, directory name length, `LABELSST` index (`strings::past_table`) | `core/src/read/excel/xls/guard.rs` |
| XLS version of the first BOF record | `core/src/read/excel/xls/records.rs` |
| XLS shared string count | `core/src/read/excel/xls/guard/strings.rs` |
| Parquet dictionary page size | `core/src/read/parquet_guard/pages.rs` |

`iqleb-core` already uses the `zstd` crate. Its use in `xtask` adds one dependency edge and no package to `Cargo.lock`.

## Tests

| Behavior | Test |
|---|---|
| XLS versions `0x0003` and `0x0004` under a `0x0809` BOF | `core/tests/xls_early_biff_*.rs` |
| A flipped version of the first BOF record never changes the text, apart from the flips that give an early version | `a_flipped_bof_version_never_changes_the_text` in `core/tests/xls_flipped_bytes.rs` |
| Arrow null counts | `core/tests/arrow_ipc/node_null_count.rs` |
| A sheet name longer than its record is refused by `convert` and `sheet_names` | `an_xls_sheet_name_longer_than_its_record_is_refused` in `core/tests/sheet_names_byte_order_marks.rs` |
