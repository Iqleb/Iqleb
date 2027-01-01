# Compression

This page describes how Iqleb reads compressed text files and writes compressed output, and which compressed inputs it refuses.

## Transparent compression

Text formats compressed with gzip, zstd, bzip2, XZ or LZMA are decompressed during conversion, as a stream that feeds the Arrow record batches. You do not need to extract the file first.

Example, converting a gzip-compressed CSV straight to Parquet:

```sh
iqleb convert data.csv.gz --to parquet
```

This writes `data.parquet` beside the input.

| Compression | Input suffix | `--output-compression` value |
|---|---|---|
| gzip | `.gz` | `gzip` |
| zstd | `.zst`, `.zstd` | `zstd` |
| bzip2 | `.bz2` | `bzip2` |
| XZ | `.xz` | `xz` |
| LZMA | `.lzma` | `lzma` |

To compress an output, use `--output-compression` or end the name given to `-o` with `.gz`, `.zst`, `.bz2`, `.xz` or `.lzma`.

- Default output names drop the compression suffix together with the input's own extension: `data.json.gz` converts to `data.parquet`, `data.jsonl` or `data.csv`. Nothing is compressed again unless you ask for it.
- Binary formats (Parquet, Arrow, Excel) refuse a compression suffix. Parquet compresses its own blocks, chosen with `--codec`. That option applies to Parquet only, and Iqleb does not compress Arrow output.

### Archive targets

With an archive target, a compressed file is treated as an archive of one file, not as a table. `data.csv.gz --to zip`, `--to tar` or `--to 7z` packs the file inside as one entry. The same applies to `.zst`, `.zstd`, `.xz` and `.bz2`. Every other target reads the table, as in `data.csv.gz --to parquet`.

See [GZIP, an archive of one file](../archives/formats-and-routes.md#gzip-an-archive-of-one-file) and [Zstandard, XZ, BZIP2 and LZ4](../archives/formats-and-routes.md#zstandard-xz-bzip2-and-lz4-tar-filters-and-archives-of-one-file).

### Which inputs accept a wrapper

A compression suffix (a wrapper around the file) is accepted on exactly `.csv`, `.tsv`, `.psv`, `.txt`, `.json`, `.jsonl` and `.ndjson`, because only the streaming text readers pass through the decompression layer. The list is `iqleb_formats::DECOMPRESSED_INPUT_EXTENSIONS`, mirrored into the desktop app as `DECOMPRESSED_INPUT_EXTENSIONS`. `iqleb formats --json` states the same policy for each format as `supportsCompression`.

Every other reader opens its path directly and cannot see that it is compressed: Parquet, Arrow IPC and Feather, Avro, ORC, SQLite, Stata, SAS transport, the workbooks, the image formats and the document formats. A path such as `source.parquet.gz` or `book.xlsx.zst` is refused with the kind `unsupported-compressed-input`. `convert --json` reports the kind as `errorKind` and the input path in `errorFields.path`:

```
'source.parquet.gz' has a compression suffix, but Iqleb decompresses only .csv,
.tsv, .psv, .txt, .json, .jsonl and .ndjson inputs. Extract the file first, then
convert what's inside.
```

The refusal reads the path, never the bytes, and happens before any reader runs. No destination is planned, no existing file is replaced, and no `IQLEB` temporary file is created. CLI conversion, `iqleb inspect`, the desktop file picker, drag-and-drop and the Explorer menu all report the same refusal.

A compressed file with no inner extension, such as `archive.gz`, `.zst`, `.xz` or `.bz2`, is read as an [archive of one file](../archives/formats-and-routes.md#gzip-an-archive-of-one-file). A bare `.lzma` is an unrecognized-extension error.

## When the name and the content disagree

The file name chooses the decoder. Iqleb never decompresses a file because of its content.

### Compression the name does not announce

A text input, such as a `.csv`, `.tsv`, `.json` or `.jsonl` file, that holds compressed bytes under a name that does not say so is refused as `invalid-data`. The message names the compression and the fix:

`'lie.csv' isn't valid — expected a .csv text file: it holds gzip-compressed data; give the file the suffix .csv.gz, or decompress it first`

Before the text is decoded, Iqleb compares the first bytes with these headers:

| Compression | Header |
|---|---|
| gzip | `1f 8b 08` |
| zstd | `28 b5 2f fd` |
| XZ | `fd 37 7a 58 5a 00` |
| bzip2 | `BZh`, a level digit `1` to `9`, the block marker `1AY&SY`, and then a byte that cannot be text |

`convert` and `inspect` use the same wording. `--json` reports the sentence as `errorFields.detail` with the `detailTag` `read-refused`. The message does not advise `--input-encoding windows-1252`, because the encoding is not the cause.

The message differs in two cases:

- For standard input it ends with `decompress it first`, because a stream has no name to change. The same applies to a file whose extension does not accept a compression suffix, such as `.fwf` or `.dat`.
- When a compressed file such as `nest.csv.gz` decodes to another gzip, zstd, XZ or bzip2 header, the refusal says `the decompressed content holds gzip-compressed data again; decompress it once first`.

The check only turns a refusal into a clearer one. A file that converts without it converts unchanged with it:

- A plain-text file that merely begins with text such as `BZh9` converts. The gzip, zstd and XZ headers contain bytes that are never valid UTF-8, and a bzip2 header counts only when binary data follows it.
- LZMA (`.lzma`) streams have no signature to check, so an unannounced one gets the ordinary encoding refusal.
- A declared `--input-encoding` other than UTF-8 on delimited input skips the check, so the bytes are read or refused in that encoding. JSON and JSONL ignore that setting and always get the check.

### A suffix over bytes that are not compressed that way

A name with a compression suffix over other content is refused as `invalid-data`. The `detailTag` is `read-refused` for the first two rows below, and `compressed-data-damaged` for the rows with the damaged-data message. The message does not contain the text of the decoder library, such as `invalid gzip header`, `bzip2: bz2 header missing`, `stream/file format not recognized` or `Unknown frame descriptor`.

| Content | Message |
|---|---|
| Text | `'plain.csv.gz' isn't valid — expected gzip-compressed data: it is not compressed; drop the .gz suffix (plain.csv)` |
| Another codec whose signature is recognized | `it holds bzip2-compressed data; rename it to bz2_named.csv.bz2` |
| The right signature, but truncated or damaged data | The [damaged-data message](#damaged-or-truncated-streams) |
| Neither text nor a known codec | The damaged-data message |
| Anything under `.lzma` that the decoder refuses, because LZMA has no signature to check | The damaged-data message |

The check reads the first 4 KiB. It runs only when the decoder has already failed, so a valid compressed file is never affected.

## Damaged or truncated streams

A cut-off download, a corrupt block, a bad checksum or a damaged header in gzip, bzip2, XZ, LZMA or zstd data is refused as `invalid-data` with the `detailTag` `compressed-data-damaged`:

`'<file>' isn't valid — expected <codec> data: the compressed data is damaged or cut short; download or copy the file again`

- `convert` and `inspect` report this sentence for CSV, TSV, PSV, TXT, JSON and JSONL, never with a `Csv error:` prefix and never as `read-failed`.
- The decoder library's wording never reaches the message: `incomplete deflate stream`, `unexpected end of file`, `decompression not finished but EOF reached`, `premature eof`, `incomplete frame`, `Unknown frame descriptor`, `Dictionary mismatch` or `lzma data error`.
- A failure of the operating system while it reads the file, such as an unreadable disk, stays `Could not read '<file>': <system message>` with the kind `io`.
- A parse failure in a stream that decoded intact, such as a row with the wrong number of fields, keeps its own wording and kind.

### Damage that appears as a data error

Damage in a gzip or bzip2 body can first appear as an error in the data. The checksum is checked only when a member ends, so a flipped bit in the middle can decode to bytes that the parser rejects. The message then names a line that is intact in the original file, for example `line 2467 has 1 field where 2 expected; every row must have as many fields as the first row, so add the missing values to line 2467, or delete the line if it is a note such as a footer`. Iqleb does not read the rest of the stream to check the checksum before it chooses the message.

When a message names a line of a compressed file that looks right, run `gzip -t`, `xz -t` or `bzip2 -t` on the file. These commands name the damage precisely.

### Bytes after the last member

A gzip or bzip2 stream can hold several members back to back. Their decoded bytes are concatenated and counted together against the decompression ceiling. XZ, LZMA and zstd follow the rules of their own codecs.

After the last gzip or bzip2 member:

- Zero bytes are accepted in any number, as `gzip -d`, Python's `gzip.decompress` and the XZ reader accept them. Tape and `dd conv=sync` pipelines pad files this way. The padding is skipped through a fixed buffer, so a gigabyte of zeros costs time but no memory. It is not decoded data and does not count toward the ceiling. It does lengthen the file on disk, and the ceiling is a multiple of that length.
- Any non-zero byte is refused as `invalid-data`, including one that follows zero padding and one that equals the first byte of the codec (`0x1f` for gzip, `B` for bzip2). The message is `the file has extra bytes after the end of the compressed data, starting at byte N`, where `N` is the file offset at which the last member ended and the extra bytes begin. `iqleb inspect`, CSV, JSON and JSONL report it in the same way, without a `Csv error:` prefix.

A later member counts as a member only when its header decodes:

- For gzip, the header is the magic bytes, method 8, the flags with every optional field they declare, and the header checksum when present.
- For bzip2, it is `BZh`, a level from `1` to `9` and the block or end-of-stream magic (10 bytes).

Bytes that start like a member but whose header does not decode are extra bytes and get the message above. This includes a header that the end of the file cuts off. A member whose header decodes but whose body is cut short or corrupt is a truncated or damaged stream. Only the header is inspected, so the stream is still read in one pass.

### Empty compressed files

A compressed input of zero bytes is refused exactly like the same empty file without the compression suffix: the kind is `empty-input`, and the wording is that of the inner format (`contains no data to convert`). `convert` and `inspect` decide this from the file length before a decoder is built, so no codec reports a truncated stream for an empty file.

A valid stream that decodes to nothing gets the same refusal. A non-empty file that is cut short, at any byte, gets the [damaged-data message](#damaged-or-truncated-streams).

## Dictionary and window limits

| Codec | Limit | Largest dictionary or window that converts | Refused example |
|---|---|---|---|
| XZ, LZMA | 128 MiB of decoder memory, which holds the dictionary that the file declares and a small working area | A dictionary of 96 MiB. `xz` writes sizes of 2^n or 3 × 2^(n−1), so this is the largest one it writes below the limit | `xz --lzma2=dict=128MiB` |
| zstd | A window of 2^27 bytes (128 MiB) | `zstd --long=27` | A frame that declares a larger window |

The limits are fixed. They are a safety budget that parallel conversions share.

A file over the limit is refused with the kind `needs-memory` and the `errorFields.detailTag` `decoder-memory-limit`. The fields are `codec` (`xz`, `lzma` or `zstd`), `declared` and `limit`. `declared` is absent when the header cannot be read, or when the refusal comes from a later stream of a concatenated file, whose header is not inspected.

The message names the file, the dictionary or window that the header declares, and the limit. It says that the file itself is fine and that only Iqleb's memory guard refuses it. It advises one of these fixes:

- recompress with a smaller dictionary: `xz --lzma2=dict=64MiB`, or `xz --format=lzma --lzma1=dict=64MiB` for `.lzma`;
- recompress with a smaller window: `zstd --long=27`;
- decompress the file first.

`convert`, `inspect` and a batch give the same wording for every text reader. The header is read only after the decoder has refused the file, so a file that converts costs nothing extra.

## When standard output is refused

Writing to standard output (`-o -`, or standard input with no `-o`) is refused before any data is written in these cases:

- There is more than one input: `writing to stdout needs a single input.`
- The output needs a seekable file, such as Parquet, Arrow IPC or XLSX. The kind is `unsupported-streaming-output`. [Piping](../../cli.md#piping-with-standard-input-and-output) lists the formats that can be written to standard output.
- `--verify` is given, because there is no file to read again.
- `--json` is given, because the summary would share standard output with the data. `--json` is also refused with standard input and a file output.
- `--sheet all`, `--table all` or `--page all` is given.
- `--output-dir` is given.
- `--overwrite` or `--skip-existing` is given.
- `--output-compression` names a compression.

A value that contradicts an inferred column type stops a conversion to standard output partway; see dynamic column widening in [Delimited text](delimited.md#sniffing-and-schema-inference).
