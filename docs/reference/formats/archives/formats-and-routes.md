# Archive formats and routes

This page describes the archive formats that Iqleb reads and writes, and the routes between them: ZIP, TAR and its compressed forms, files compressed with GZIP, Zstandard, XZ, BZIP2 or LZ4, CAB, ISO 9660 and 7z. It also covers comic archives to PDF, repacking and the level ranges. [Supported archive conversions](../archives.md#supported-archive-conversions) lists which format converts to which.

[Notes and refusals](#notes-and-refusals) lists the codes that conversions between all these archive formats share.

[Archive entries, limits and testing](entries-limits-and-testing.md) describes the rules that all archive formats share: entry names, safety limits, metadata, inspection and the tests with hostile input. [Archive formats](../archives.md) is the parent page.

## ZIP, TAR and TAR.GZ

This table lists the archive formats, the compressed and the 7z ones included, and their `--to` tokens. CAB and ISO 9660 are beta and inputs only. Comic archives are in [their own section](#comic-archives-to-pdf).

| Format | `--to` token | Input extensions |
|---|---|---|
| ZIP | `zip` | `.zip` |
| TAR | `tar` | `.tar` |
| TAR.GZ | `tar.gz` | `.tgz`, `.tar.gz` |
| TAR.ZST | `tar.zst` | `.tzst`, `.tar.zst`, `.tar.zstd` |
| TAR.XZ | `tar.xz` | `.txz`, `.tar.xz` |
| TAR.BZ2 | `tar.bz2` | `.tbz2`, `.tar.bz2` |
| 7z | `7z` | `.7z` |
| GZIP | `gz` | `.gz` that is not `.tar.gz` |
| ZSTD | `zst` | `.zst`, `.zstd` that is not `.tar.zst` or `.tar.zstd` |
| XZ | `xz` | `.xz` that is not `.tar.xz` |
| BZIP2 | `bz2` | `.bz2` that is not `.tar.bz2` |
| LZ4 | `lz4` | `.lz4` |
| CAB (beta) | none, input only | `.cab` |
| ISO 9660 (beta) | none, input only | `.iso` |

The input format of a `.tgz` or `.tar.gz` in `inspect --json` is `targz`, while its `--to` token is `tar.gz`. `iqleb inspect` prints the [inspection](entries-limits-and-testing.md#inspection), and `inspect --json` carries it as `archive`.

The next table gives the `--archive-level` range of each output and what the output holds.

| Output | Levels | Default | Output details |
|---|---|---|---|
| ZIP | 0 to 9 | 6 | Deflate at 1 to 9, stored at 0. See [Writing ZIP](#writing-zip) |
| TAR | none | none | See [Writing TAR](#writing-tar) |
| TAR.GZ | 0 to 9 | 6 | The TAR writer through gzip, with a zero gzip time and no file name, so the bytes are deterministic |
| TAR.ZST | 1 to 19 | 3 | The TAR writer through zstd, with the frame checksum on |
| TAR.XZ | 0 to 9 | 6 | The TAR writer through xz, with a CRC-64 check |
| TAR.BZ2 | 1 to 9 | 9 | The TAR writer through bzip2 |
| 7z | 0 to 9 | 5 | LZMA2 at 1 to 9, stored at 0. See [7z](#7z) |
| GZIP | 0 to 9 | 6 | One gzip member, with the name and time of the entry in the header |
| ZSTD | 1 to 19 | 3 | One zstd frame |
| XZ | 0 to 9 | 6 | One xz stream |
| BZIP2 | 1 to 9 | 9 | One bzip2 stream |
| LZ4 | none | none | One LZ4 frame with a content checksum |

TAR and LZ4 have no level, so `--archive-level` is refused for them. A conversion to the format of the input needs a level, see [Compression level](entries-limits-and-testing.md#compression-level).

The GZIP, ZSTD, XZ, BZIP2 and LZ4 outputs hold the one regular file of a ZIP, TAR or 7z. As inputs, each of them is an archive of one entry: the whole stream. See [GZIP](#gzip-an-archive-of-one-file) and [Zstandard, XZ, BZIP2 and LZ4](#zstandard-xz-bzip2-and-lz4-tar-filters-and-archives-of-one-file).

A compressed TAR is read by the TAR reader over the decompressed stream:

- TAR.GZ: concatenated gzip members are one stream.
- TAR.ZST: frames are read one after another, and skippable frames are skipped.
- TAR.XZ: concatenated streams and the padding between them are one stream.
- TAR.BZ2: concatenated streams are one stream.

Iqleb reads stored and MSZIP folders in a CAB, and ISO 9660 with Joliet and Rock Ridge. See [CAB and ISO 9660](#cab-and-iso-9660-inputs-only-beta).

### How the format is recognized

Iqleb reads the format from the content of the file. It looks for:

- a ZIP signature;
- the 7z signature;
- the CAB signature;
- a gzip, zstd, xz or bzip2 stream that decodes to a TAR header in its first 512 bytes;
- an ISO 9660 volume descriptor;
- a TAR header.

A valid header of an uncompressed TAR, with its checksum written in it, counts before the ZIP, 7z and CAB signatures, because the header starts with the name of the first entry, and that name can start like a signature.

The extension decides only when the content matches none of them, and the reader then reports the file as damaged. So a `.tar` that is gzipped is read as TAR.GZ, a `.tar.zst` that is really xz is read as TAR.XZ, and a `.tgz` that is a ZIP is read as ZIP.

These inputs follow other rules:

- A `.gz`, `.zst`, `.xz`, `.bz2` or `.lz4` without a `.tar` before it is always read by its name, never by its content, even when it holds a TAR. It is read as [GZIP](#gzip-an-archive-of-one-file) or as [one of the other single-file streams](#zstandard-xz-bzip2-and-lz4-tar-filters-and-archives-of-one-file).
- An uncompressed block of zeros alone is not taken for a TAR header, so a zero-filled file is read by its name. As `.tar` it is an empty archive. As a cut `.iso`, a `.zip` or any other archive name it is refused as damaged.
- A CAB or ISO image under a ZIP, TAR or 7z name, or under each other's name, is refused. The message gives its real format and the extension to rename it to, because its routes and their maturity are not those of the name.
- A self-extracting ZIP, which starts with an `MZ` or ELF stub, is refused.
- A `.fb2.zip` is not an archive input. It is one two-part extension of the FictionBook document token and wins over bare `.zip`, which stays the ZIP archive input. Iqleb reads it as a book from its one `.fb2` entry under the shared package limits, and never repacks it.

### Reading ZIP

Iqleb reads stored and deflate entries, and ZIP64 sizes, offsets and counts. For an entry with a data descriptor it uses the sizes in the central directory. Every body is checked against its CRC-32.

Entries with another method (bzip2, LZMA, zstd, Deflate64, AES) are named in `inspect`, and are refused as unsupported when an entry body is read.

An archive without a ZIP64 record can hold more entries in its central directory than its 16-bit count can state, so that the count is short by a multiple of 65,536. Iqleb reads such an archive in full.

Names with the UTF-8 flag and names in a DOS code page are both copied as bytes. The UTF-8 name in the Info-ZIP Unicode Path field `0x7075` replaces the stored name when the field is version 1 and its CRC-32 matches the stored name.

The modification time comes from the first of these sources that the entry has:

1. The Info-ZIP Unix time field. A negative value is read as unsigned when the DOS date is 2038 or later.
2. The NTFS extra field `0x000A`, which is UTC to 100 nanoseconds.
3. The [DOS time](#dos-times).

Iqleb reads Info-ZIP Unix modes. An entry from a DOS or Windows tool has no Unix mode. A read-only file from such a tool gets the mode `0444`, as in a CAB. Its hidden, system and archive attributes, and the attributes of a folder, are not kept and not reported.

The archive comment and the entry comments are not kept, also from ZIP to ZIP, and no note reports them.

### Writing ZIP

Bodies are deflated at `--archive-level` 1 to 9 (default 6). They are stored at level 0, and empty files and links are always stored. Large bodies are packed in pieces on [several cores](#zip-output-on-several-cores).

"Version made by" is Unix, so the mode is kept. An entry without a mode gets 0644, a folder 0755 and a link 0777. A file whose mode has no write bit also gets the DOS read-only attribute. File Explorer ignores that attribute in a ZIP marked as made by Unix, and `unzip` applies the mode.

The UTF-8 flag is set on a name that is valid UTF-8 and not ASCII.

A DOS time and the Info-ZIP Unix time field carry the modification time. The Unix field is left out for a time outside its signed 32-bit range. An entry of a ZIP or CAB input that has only a DOS time is written with only that DOS time, so an unpacking tool restores the same time from both archives. See [DOS times](#dos-times).

The local header is written first, and its CRC and sizes are filled in after the body, so no data descriptor is used. ZIP64 fields are written only where they are needed:

- for an entry above 3.75 GiB. Its ZIP64 header is written before its body, and the distance to 4 GiB leaves room for the overhead of deflate on incompressible data;
- for an entry past the 4 GiB offset;
- for an archive with more than 65,534 entries, or whose central directory starts past 4 GiB or is that large.

A ZIP holds a symbolic link target of at most 4,096 bytes, so a longer one fails the write.

ZIP has no hard links, special files or owners. TAR to ZIP therefore copies hard links, leaves out special files and owners, and rounds times to two seconds, each with its note. ZIP to TAR keeps every stored time and mode, with a [DOS time](#dos-times) taken as UTC.

### Reading TAR

Iqleb reads these header forms:

| Form | What is read |
|---|---|
| ustar | The header, with the name prefix |
| GNU | `L` and `K` long names and links, base-256 numbers |
| pax | `path`, `linkpath`, `size`, `mtime` to the nanosecond, `uid`, `gid`, `SCHILY.xattr.*`, and the `LIBARCHIVE.xattr.*` records of bsdtar |

In a `LIBARCHIVE.xattr.*` record, the name is percent-encoded and the value is base64, with or without padding. An entry that carries both attribute forms keeps only its `LIBARCHIVE.xattr.*` attributes, because bsdtar writes that form for every attribute.

Pax headers follow these rules:

- A global header applies to later entries, and a later global header replaces an earlier one.
- An empty `path`, `linkpath`, `size`, `mtime`, `uid` or `gid` record counts as no value.
- Only the last of several extended headers in a row applies.

The size field of a symbolic link, device or folder is ignored, and so is that of a hard link in an archive without pax headers, because no data follows them. A volume label is skipped.

Reading stops at the first end-of-archive marker (a block of zeros), as GNU tar does without `--ignore-zeros`. When anything but zeros follows the marker, such as a second archive joined to the first, the rest is left out with the loss note `archive-data-after-end`.

Sparse entries (`S` or `GNU.sparse.*`), multi-volume continuations (`M`) and unknown entry types are refused.

An archive with any of these is damaged:

- a header whose checksum fails;
- a body that is cut short;
- an extended (pax or GNU) header above 1 MiB;
- extended attributes of one entry above 64 KiB in total;
- a pax size above 2^63 - 1.

#### Hard links in a TAR

For a hard link, Iqleb reads the body of the earlier file again from the source, up to the hard-link ceiling in [Limits](entries-limits-and-testing.md#limits-and-refusals).

In a plain TAR this is a seek. In a compressed TAR, such as a TAR.GZ, it is a second decoder that only moves forward and keeps what it has decoded in an unnamed temporary file. Every byte of the archive is therefore decompressed at most once more, however many hard links there are and in whatever order they point back. A compressed TAR with a hard link whose target ends beyond 64 GiB of the decompressed archive is refused as unsupported.

### Writing TAR

Iqleb writes POSIX ustar headers, and the archive ends with two zero blocks.

A pax header is added only when a field does not fit or a name needs its encoding stated:

- a name over 100 bytes that cannot be split at a `/` into 155 and 100 bytes;
- a link target over 100 bytes;
- a name or link target that is valid UTF-8 and not ASCII;
- a size of 8 GiB or more;
- a time before 1970, past the octal range or with nanoseconds;
- an id above 2,097,151;
- extended attributes.

#### Names that are not ASCII

For a name or link target that is valid UTF-8 and not ASCII, the ustar header keeps the same bytes. The `path` or `linkpath` record tells readers such as the Windows `tar.exe` that they are UTF-8. A name that is not UTF-8 gets no such record.

`tar.exe` skips an entry whose recorded name has characters outside the ANSI code page of the computer, and reports an error. It does the same with a TAR from Python. File Explorer, GNU tar and Python read the entry.

#### Extended attributes

Extended attributes are written as `SCHILY.xattr.<name>=<value>` records. A `SCHILY.xattr.*` name ends at its first `=`, so this form cannot carry every name.

An attribute name needs encoding when it holds `=`, `%`, a byte at or below space or a byte above `~`. When an entry has any such name:

- all its attributes are also written as `LIBARCHIVE.xattr.<name>=<value>` records, the form of bsdtar. The name is percent-encoded (those bytes as uppercase `%XX`) and the value is base64 without `=` padding;
- an attribute with such a name gets no `SCHILY.xattr.*` record.

GNU tar reads only the `SCHILY.xattr.*` form, so it drops the attributes with such names and keeps the others. bsdtar and Iqleb read both forms.

### ZIP output on several cores

Each entry body is cut every 256 KiB. Each piece is deflated on its own by a new encoder, with the last 32 KiB of the piece before it as its dictionary. A piece ends in a sync flush, and the last piece ends in the end of the deflate stream. The pieces follow each other, so an entry is one ordinary deflate stream, and it grows by about 0.01%.

The cuts and the way each piece is fed to deflate depend only on the body and the level. The bytes are therefore the same on any number of cores and with any memory budget.

Small entries share a job until it holds 256 KiB, so an archive of many tiny files is packed on several cores too.

The workers and their share of the cores and the memory follow the same rule as [7z](#7z). 2.5 MiB is charged for each worker and 960 KiB for the job being filled. A conversion that loses some of its workers waits for them and writes out the pieces they leave before the next entry.

When two workers do not fit, one deflate encoder packs the bodies as they arrive and holds 32 KiB of them. The charge is then the 320 KiB of a conversion without workers, which is about 200 KiB less than the encoder and its buffers use.

Two properties of the libraries shape this design. Each piece gets a new encoder because `Compress::reset` of zlib-rs 0.6.8 leaves state behind that changes the next piece. `Compress::set_dictionary` of `flate2` needs its zlib-rs backend, which `parquet` enables for the whole build.

### DOS times

A DOS time has no time zone. File Explorer writes the local time of its computer. Iqleb takes a DOS time as UTC and never uses the time zone of the computer it runs on, so the same input always gives the same bytes.

TAR, 7z and GZIP store UTC. A time that came from a DOS field of a ZIP or CAB can therefore move by the time zone offset when a tool unpacks that output, and no note reports it. A ZIP written from a ZIP or CAB gets the DOS time and no Unix time field, so there the time does not move.

### Implementation and tests of ZIP, TAR and the compressed formats

The readers and writers are in `core/src/archive/`: `zip/`, `tar/`, `gzip/`, `single/` (the other single-file streams) and `codec.rs` (the decoders and encoders). `formats.rs` recognizes the format from the content.
| Tests | What they cover |
|---|---|
| `core/tests/archive_formats/` | Every pair, readers, writers, options and detection |
| `cli/tests/archive_routes.rs` | The routes on the command line |
| `core/tests/gzip_archive/`, `cli/tests/gzip_routes.rs` | GZIP, with fixtures from `gzip`, `pigz` and zlib in `core/tests/fixtures/gzip/` |
| `core/tests/codec_archive/`, `cli/tests/codec_routes.rs` | zstd, xz, bzip2 and lz4, with fixtures from those tools and from `tar` with each filter in `core/tests/fixtures/codecs/` |

[Hostile input, fuzzing and cross-tool checks](entries-limits-and-testing.md#hostile-input-fuzzing-and-cross-tool-checks) describes the hostile-input corpus, fuzzing and the cross-tool checks.

#### Large-file tests

Two tests in `core/tests/archive_formats/writers.rs` are ignored by default because of their size. Run them with `--ignored`.

`a_five_gib_pax_sized_tar_entry_round_trips_through_zip64` is the 5 GiB ZIP64 round trip. It carries a TAR entry whose size is in a pax `size` record to ZIP at level 1 and back to TAR. The TAR writer adds a pax `size` record only above the 8 GiB octal limit, so the TAR it writes back is 1,024 bytes shorter than its input. The test writes three files and needs about 10.1 GiB at its peak in the system temporary folder. The files are removed at the end:

| File | Bytes |
|---|---:|
| Input TAR | 5,368,711,680 |
| ZIP | 51,807,512 |
| Output TAR | 5,368,710,656 |

On Windows 11 Home 26H2 (build 26300, NTFS on an SSD, debug test build, other builds running on the machine) this test passed on 2026-11-23 in 154 s of test time. Another run of the same conversions took 303 s. `fsutil sparse queryflag` reported none of the files as sparse, the staged `.iqleb-tmp` files included: Iqleb writes every byte, and NTFS sparse handling does not come into play.

`a_zip64_entry_above_the_octal_size_limit_gets_a_pax_size_record_in_tar` covers the pax `size` record. It writes a stored ZIP64 entry of 8,589,934,592 zero bytes (one byte above 0o77777777777) with the `zip` crate and converts it to TAR. It checks that the first header is a pax header holding `size=8589934592`, and reads the entry back through the TAR reader, streaming, at its full size. The entry is stored because zeros at the default deflate level compress about 1,000 to 1, past the per-entry ratio limit of 500. The test needs about 16.1 GiB free in the system temporary folder, for an 8 GiB ZIP and an 8 GiB TAR, both written in full and removed at the end:

```sh
cargo test -p iqleb-core --test integration_archives -- --ignored --exact archive_formats::writers::a_zip64_entry_above_the_octal_size_limit_gets_a_pax_size_record_in_tar
```

#### Fixtures from other tools

The test files named here are in `core/tests/archive_formats/`.

Each folder has a `README.md` that records the commands and the tools with their versions.

`core/tests/fixtures/archives/windows/` holds archives written by File Explorer, PowerShell `Compress-Archive` and the Windows `tar.exe`. `windows_producers.rs` carries each through every pair among ZIP, TAR and TAR.GZ except TAR to TAR, which has no level option and is refused as a same-format conversion.

`core/tests/fixtures/archives/linux/` holds:

- ZIP, TAR and TAR.GZ archives of the same tree, written by 7-Zip 23.01 on Linux;
- two bsdtar 3.7.2 archives with extended attributes in `LIBARCHIVE.xattr.*` records, one with `SCHILY.xattr.*` copies too;
- GNU tar 1.35 sparse (GNU and pax) and multi-volume archives, as refusal fixtures.

These tests use the Linux fixtures and the attribute records:

- `linux_producers.rs` carries the 7-Zip archives through the same pairs as the Windows ones, reads each attribute once and checks the refusals. Its test `bsdtar_xattrs_survive_tar_tar_gz_and_tar_zst_output` carries the attributes of `bsdtar-xattr.tar` (among them `user.key=1`) through TAR.GZ to TAR and TAR.ZST unchanged.
- `writers.rs` checks which entries get which record form.
- `cross_tool.rs` has bsdtar copy the TAR.GZ that Iqleb writes from `bsdtar-xattr.tar`, and checks the attributes in the copy.

There is no fixture from 7-Zip on Windows, and no record of the 7-Zip checks on Windows.

## GZIP, an archive of one file

A `.gz` that is one compressed file, not a tarball, is an archive of one entry. It converts to ZIP, TAR and 7z: `data.csv.gz --to zip`, `data.gz --to tar`. In the other direction, a ZIP, TAR or 7z that holds exactly one regular file converts to it: `report.zip --to gz`.

Its input format in `inspect --json` is `gzip` and its `--to` token is `gz`. The output is written next to the input as `NAME.gz`, so `--to gz` is always explicit: `-o report.gz` alone does not select it.

### Which `.gz` is an archive

A `.gz` over a tabular or text file is normally a compressed table, read by [transparent decompression](../tabular/compression.md#transparent-compression): `data.csv.gz --to parquet` reads the CSV inside. The name alone is ambiguous when the target is an archive. As with the [`.txt` rule](../documents/word-markdown-and-markup.md#plain-text-document-ingestion-txt), the extension names the candidates and the conversion target decides.

| Input name | `--to` | Read as |
|---|---|---|
| `.csv.gz`, `.tsv.gz`, `.psv.gz`, `.txt.gz`, `.json.gz`, `.jsonl.gz`, `.ndjson.gz` | none, or any tabular or document target | The compressed table |
| The same text names | `zip`, `tar`, `7z` | GZIP: one entry, named `data.csv` for `data.csv.gz` |
| `data.gz` and any name ending in `.gz` whose inner extension is not one Iqleb registers (`data.bin.gz`, `photo.raw.gz`) | `zip`, `tar`, `7z` | GZIP |
| The names of the row above | any other target | Refused as an unsupported conversion: GZIP has only those three routes |
| A registered binary or document extension under `.gz` (`data.parquet.gz`, `book.xlsx.gz`, `data.zip.gz`) | any | Refused with the compression-suffix message. To pack the file as one entry, rename it (`book.xlsx.gz` to `book.bin.gz`) |
| `.tar.gz`, `.tgz` | any | TAR.GZ, by name and content, never GZIP. A `.tar.gz` that holds no TAR is damaged |

The content never decides whether a `.gz` is an archive of one file. A `data.gz` that holds a TAR is one entry, named by the gzip header or else `data`, until it is renamed `.tar.gz`. `--to gz` is the only way to write a `.gz` from an archive.

Names under `.zst`, `.zstd`, `.bz2` and `.xz` follow [the same rule](#zstandard-xz-bzip2-and-lz4-tar-filters-and-archives-of-one-file). A `.lzma` is never an archive input.

### Reading GZIP

The stream is decoded twice, with the memory of one chunk each time. The first pass learns the size and checks every member. A TAR header needs the size before the body, and the ratio limit needs it before anything is written. The second pass copies the body. A damaged stream is therefore refused before the staged output is created.

The ratio limit of [Limits](entries-limits-and-testing.md#limits-and-refusals) applies during the first pass. The ceiling is 500 times the compressed size, at least 64 MiB and at most 16 GiB. A stream that decodes past it is refused as `archive-entry-ratio` as soon as it crosses the ceiling.

| Header field | Entry |
|---|---|
| Original name (`FNAME`) | The name, cut to its last component after `/` or `\`, so a stored path or `..` can never reach the output. Bytes are copied as written |
| `FNAME` absent or empty | The name of the file without `.gz` (`data.csv.gz` gives `data.csv`) |
| Modification time (`MTIME`) | The time of the entry in whole seconds; 0 means none |
| Other fields (`FEXTRA`, `FCOMMENT`, `FHCRC`, the OS and flag bytes) | Read and not kept |

Concatenated members are read as one stream, as RFC 1952 defines. `cat a.gz b.gz > c.gz`, `cmd /c copy /b a.gz+b.gz c.gz` on Windows, and `pigz` write such files. The note `archive-gzip-members` reports them. It is not a loss, and its `count` is the number of members. The name and time come from the first member.

### Damaged GZIP files

A damaged file is refused, never repaired. The error kind is `read-failed`, and the message is `Failed while reading 'PATH': it is not a valid GZIP file: REASON`. An empty file is refused with the error kind `empty-input`.

| Damage | `REASON` |
|---|---|
| Does not start with `1f 8b` | `it does not start with the gzip signature` |
| Ends inside a header, a block or a trailer | `the data ends early, so the file is cut short` |
| The CRC-32 of a member differs from its data | `its CRC32 check fails, so the data is damaged` |
| The stored length (`ISIZE`) of a member differs from its data | `its stored length (ISIZE) is N but the data is M bytes modulo 2^32` |
| Any byte after the last member, zero padding included | `bytes follow the end of the gzip data, starting at byte N` |
| Anything else that flate2 reports (a bad header or deflate block) | `its data is damaged (DETAIL)` |

### Writing GZIP

A GZIP file holds one file, so the source must hold exactly one entry, and that entry must be a regular file.

The metadata that macOS adds does not count, so a file compressed in Finder converts. These entries are left out:

- the folders under `__MACOSX/`, that one included;
- the files under `__MACOSX/` named `._*`;
- every file named `.DS_Store`.

Any other entry counts, a real file under `__MACOSX/` included. A file is judged by its name alone, not its content. Each `__MACOSX/` file named `._*` holds the extended attributes of another entry and is reported as `archive-xattrs-dropped`, which `--fail-on-loss` refuses. A left-out entry still passes the name, encryption, size and entry-count checks.

These sources are refused, and no output file is created:

| Source | Kind | Message |
|---|---|---|
| More than one entry, a folder included | `archive-single-entry` | `Cannot write 'OUTPUT': a GZIP file holds one file and 'PATH' holds more than one entry. Convert it to tar.gz to keep all of them in one compressed file.` |
| One entry that is a folder, link or special file | `archive-not-regular-file` | `Cannot write 'OUTPUT': a GZIP file holds one regular file, and the entry 'ENTRY' in 'PATH' is a folder, link or special file.` |
| No entries, or only left-out macOS metadata | `archive-no-entries` | `Cannot write 'OUTPUT': 'PATH' holds no file to convert, and a GZIP file holds exactly one file.` |

`archive-single-entry` comes before the staged output is created when the source states its entry count (a ZIP or 7z), and otherwise at the entry that breaks the rule. The other two come when the entries are read.

#### GZIP header and level

The header of the member carries the last name component of the entry and its time in whole seconds:

- A time before 1970 or past 2106 is moved into that range with `archive-times-clamped`.
- A sub-second time is rounded down with `archive-times-rounded`.
- An entry without a time writes 0, and so does the time 1 January 1970 00:00:00 itself, which gzip reads as no time.

A GZIP with no time converts to a ZIP entry dated 1 January 1980 and to a TAR entry dated 0, the fixed earliest times of those formats. Those times travel back into a GZIP header.

Mode, owner and extended attributes are left out with their notes (`archive-modes-dropped`, `archive-owners-dropped`, `archive-xattrs-dropped`).

`--archive-level` 0 (stored deflate blocks) to 9 sets the level, default 6. The bytes are deterministic: the same entry and level give the same file.

## Zstandard, XZ, BZIP2 and LZ4: TAR filters and archives of one file

Zstandard, XZ and BZIP2 appear in two ways:

- As the filter of a TAR archive: `tar.zst`, `tar.xz` and `tar.bz2`, also named `.tzst`, `.txz` and `.tbz2`. These are TAR archives like `tar.gz`. They convert to ZIP, TAR, TAR.GZ, 7z and each other.
- As one compressed file: a `.zst`, `.xz` or `.bz2` is an archive of one entry, as [GZIP](#gzip-an-archive-of-one-file) is.

LZ4 is supported only as one compressed file, `.lz4`.

```sh
iqleb convert data.csv.zst --to zip
iqleb convert data.lz4 --to tar
iqleb convert report.zip --to xz
```

| Format | Input format in `inspect --json` | `--to` token | Output name |
|---|---|---|---|
| TAR with Zstandard | `tarzst` | `tar.zst` | `NAME.tar.zst` |
| TAR with XZ | `tarxz` | `tar.xz` | `NAME.tar.xz` |
| TAR with BZIP2 | `tarbz2` | `tar.bz2` | `NAME.tar.bz2` |
| Zstandard, one file | `zstd` | `zst` | `NAME.zst` |
| XZ, one file | `xz` | `xz` | `NAME.xz` |
| BZIP2, one file | `bzip2` | `bz2` | `NAME.bz2` |
| LZ4, one file | `lz4` | `lz4` | `NAME.lz4` |

Because a single-file output is written as `NAME.zst`, `NAME.xz`, `NAME.bz2` or `NAME.lz4`, those targets are always explicit: an `-o` name alone does not select them.

LZ4 as a TAR filter and `.lzma` (LZMA-alone) are not registered. Brotli, lzip, dictionary training, long-distance matching and flags for parallel compression are out of scope.

### Which Zstandard, XZ, BZIP2 or LZ4 name is an archive

The rule is the one for [GZIP](#gzip-an-archive-of-one-file): the extension names the candidates and the conversion target decides.

| Input name | `--to` | Read as |
|---|---|---|
| A tabular or text name under `.zst`, `.zstd`, `.xz` or `.bz2`, such as `data.csv.zst`, `.json.xz` or `.tsv.bz2` | None, or a tabular or document target such as `parquet` | The compressed table, by [transparent compression](../tabular/compression.md#transparent-compression) |
| The same names | `zip`, `tar`, `7z` | An archive with one entry, named `data.csv` for `data.csv.zst` |
| `data.zst`, and any `.zst`, `.zstd`, `.xz` or `.bz2` whose inner extension Iqleb does not register | `zip`, `tar`, `7z` only | An archive with one entry |
| A registered binary or document extension under one of these wrappers, such as `data.parquet.xz` or `book.xlsx.zst` | any | Refused with the compression-suffix message |
| Any `.lz4` | `zip`, `tar`, `7z` only | An archive with one entry. LZ4 is not a text wrapper, so `data.csv.lz4 --to parquet` is an unsupported conversion |
| `.tar.zst`, `.tar.zstd`, `.tar.xz`, `.tar.bz2`, `.tzst`, `.txz`, `.tbz2` | any | A compressed TAR, never a single-file stream |

Content never decides which of these kinds a name is. It decides only which TAR filter a `.tar.*` or `.t*` file really holds.

### Reading a Zstandard, XZ, BZIP2 or LZ4 stream

A single-file stream is decoded twice, as GZIP is, with the memory of one chunk each time. The first pass learns the size and checks every frame and checksum before the staged output is created. The second pass copies the body.

The entry is named after the file without its last extension, so `data.csv.zst` gives `data.csv`. Standard input has no name, so its entry is named `data`. The entry carries no time, because none of these formats stores a name or a time.

| Codec | What is read |
|---|---|
| zstd | Frames one after another. Skippable frames (magic `0x184D2A50` to `0x184D2A5F`) are skipped. The frame checksum is verified. |
| xz | Concatenated streams, with the zero padding between them. Every block check (CRC-32, CRC-64 or SHA-256) is verified. |
| bzip2 | Concatenated streams, which `pbzip2` writes. Every block and stream CRC is verified. |
| lz4 | LZ4 frames one after another. Skippable frames are skipped. Block and content checksums are verified. |

A zstd frame that needs a dictionary is refused as damaged, because Iqleb never has one. An LZ4 frame with a dictionary is refused too. An LZ4 frame whose end mark is missing or incomplete is refused as cut short, with or without a content checksum.

### Memory for decoding

The first frame or stream header declares the memory that a decoder needs. Iqleb charges it to the memory share of the conversion before it decodes a single byte. `IQLEB_MEMORY_BUDGET_MB` sets the memory cap that the share is part of. The charges are:

| Codec | Charged before decoding |
|---|---|
| zstd | The window size of the first frame, read from its header: the window descriptor, or the content size of a single-segment frame |
| xz | The LZMA2 dictionary size of the first block, read from its header |
| bzip2 | 4 MiB, the largest block state |
| lz4 | 8 MiB, two of the largest 4 MiB blocks |

A stream is refused as `archive-needs-memory` when its declared window or dictionary, plus the fixed buffers of the reader, does not fit the memory share. This happens before any decoder is allocated, so a 128 MiB zstd window or a 1.5 GiB xz dictionary on a small budget never allocates.

The zstd or xz decoder is then built with the memory share as its own ceiling. A later frame or stream that declares more is refused as unsupported instead of allocating.

A TAR over a zstd, xz or bzip2 filter is charged the amount in the table for the whole run.

### Expansion guard of a compressed TAR

A compressed TAR has no compression ratio for each entry, so Iqleb holds the decoder as a whole to an expansion guard. The guard applies to TAR.GZ, TAR.ZST, TAR.XZ and TAR.BZ2 alike. The decoded TAR stream may not exceed the smaller of:

- 500 times the size of the compressed file, or 64 MiB if that is more;
- the total limit plus the TAR framing allowance.

The framing allowance is 1 KiB for each allowed entry (one header block and its padding) plus 11 KiB for the end marker and record padding. The allowance as a whole is capped at 1 GiB. With the default limits, the total limit plus the allowance is 64 GiB plus about 1 GiB.

A stream that crosses the guard is refused as `archive-total-limit` as soon as its output does. The refusal has the same fields in the first read, in a later read, in the copy pass and in the drain after the end marker.

The guard is separate from the total limit, which counts entry bytes in every TAR format. A compressed TAR whose entries sum to exactly the total limit therefore converts like a plain TAR. Extended headers beyond the allowance for each entry count toward the guard only.

A single-file stream is capped in its first pass by the ratio for each entry (`archive-entry-ratio`); see [Limits](entries-limits-and-testing.md#limits-and-refusals).

### Trailer check of a compressed TAR

Two zero blocks end the TAR inside a TAR.GZ, TAR.ZST, TAR.XZ or TAR.BZ2. After them, Iqleb reads the rest of the compressed stream to its end. It reports these as a damaged file and writes nothing:

- a failed trailer or checksum: the gzip CRC-32 and length, the zstd checksum, the xz footer or the bzip2 stream CRC;
- a stream that is cut short;
- any byte after the stream. Zero padding after the last gzip member is damage here, as in a plain GZIP file.

This is one pass with a fixed buffer, so its work is linear. It checks for cancellation between reads. The data after the end marker counts against the same expansion guard as the rest of the stream: zero padding up to that ceiling is read, and more is refused as `archive-total-limit`.

### Damaged Zstandard, XZ, BZIP2 and LZ4 streams

Damaged streams are refused, never repaired. The error kind is `read-failed`. For a single-file stream the message is `Failed while reading 'PATH': it is not a valid CODEC file: REASON`, where CODEC is `ZSTD`, `XZ`, `BZIP2` or `LZ4`:

| Cause | REASON |
|---|---|
| It does not start with the signature of the codec | `it does not start with the zstd signature` (or `xz`, `bzip2`, `lz4`) |
| It ends inside a header, a block or a trailer | `the data ends early, so the file is cut short` |
| A checksum fails, a block is corrupt, or a frame needs a dictionary | `its data is damaged (DETAIL)` |
| A byte after the last frame or stream is not part of another frame or stream. Zero padding in multiples of four is allowed in xz | `its data is damaged (DETAIL)` |
| The file is empty, in `inspect`. A conversion refuses an empty file with the error kind `empty-input` | `the file is empty` |

A compressed TAR gives the same message and names its filter, which can also be `GZIP`. When the stream decodes but the TAR inside is damaged, the message is `Failed while reading 'PATH': it is not a valid TAR archive: REASON`.

### Writing Zstandard, XZ, BZIP2 and LZ4

A single-file output follows the [GZIP writing rules](#gzip-an-archive-of-one-file): the source must hold exactly one regular file. Otherwise the refusal is `archive-single-entry`, `archive-not-regular-file` or `archive-no-entries`.

The compression level is the only encoding option. Each default keeps memory modest:

| Output | `--archive-level` | Default | Memory charged while writing |
|---|---|---|---|
| `tar.zst`, `zst` | 1 to 19 | 3 | 16 MiB up to level 9, 48 MiB up to level 15, 128 MiB above, plus the buffers |
| `tar.xz`, `xz` | 0 to 9 | 6 | By level, as listed below |
| `tar.bz2`, `bz2` | 1 to 9 | 9 | 8 MiB |
| `lz4` | none | none | 320 KiB |

The memory for XZ follows the xz preset table:

| XZ level | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 |
|---|---|---|---|---|---|---|---|---|---|---|
| MiB | 3 | 9 | 17 | 32 | 48 | 94 | 94 | 186 | 370 | 674 |

A level outside the range is refused as `archive-level-range`, and any level for LZ4 as `archive-level-unsupported`. The memory charge is made again once the level is known. For example, `--archive-level 9` for xz on a 512 MiB budget is refused as `archive-needs-memory` before the staged output is created.

Zstd frames carry a checksum, xz streams a CRC-64 and LZ4 frames a content checksum. The bytes are deterministic: the same entry and level give the same file.

None of these four single-file formats stores a time, so the modification time of an entry is counted as moved out of range (`archive-times-clamped`). Modes, owners and extended attributes are left out with their notes. A source link is refused.

### Zstandard, XZ, BZIP2 and LZ4 implementation

The decoder ceiling is `window_log_max` for zstd and the memory limit of liblzma for xz. A TAR over a zstd, xz or bzip2 filter adds the decoder memory to `working_set_bytes`. The source files and tests are listed under [ZIP, TAR and the compressed formats](#implementation-and-tests-of-zip-tar-and-the-compressed-formats).

## CAB and ISO 9660, inputs only (beta)

Iqleb reads Windows cabinets and ISO 9660 disc images as archive inputs and repacks them as ZIP, TAR, TAR.GZ or 7z. Both are beta, and Iqleb writes neither. Entry names, symbolic links, limits and refusals follow the [rules for every archive](entries-limits-and-testing.md).

### CAB input

Iqleb reads cabinets whose folders are stored or use MSZIP compression.

| Part | Behavior |
|---|---|
| Names | Carried as stored. Backslashes are folder separators, and a UTF-8 name is copied as its bytes. |
| Times | The DOS time, in steps of two seconds. |
| Modes | `0444` for a read-only file and `0644` for any other, plus `0111` for an executable. |
| Not kept | The hidden, system and archive attributes, the reserve fields, and the cabinet set and disk labels. |

#### CAB compression

MSZIP is the bytes `CK` followed by raw deflate ([RFC 1951](https://www.rfc-editor.org/rfc/rfc1951)). The 32 KiB window is carried across the data blocks of a folder, as [[MS-MCI]](https://learn.microsoft.com/en-us/openspecs/exchange_server_protocols/ms-mci/27f0a9bf-9567-4e40-ad66-6ae9ab9d2786) (v7.3, 2016-10-17) defines. The checksum of each data block is checked when the cabinet sets one.

LZX and Quantum are refused by name. The message for LZX is `a folder uses LZX compression, which Iqleb does not read; Iqleb reads cabinets that are stored or use MSZIP`. Quantum and unknown types have the same wording.

#### CAB refusals and special cases

| Case | Result |
|---|---|
| The cabinet names a previous or next cabinet, or holds a file continued from another | Refused with the kind `archive-cab-span`: `'PATH' is one part of a spanned cabinet set and needs NAMES.` Join the set first. |
| The cabinet is behind an executable stub | Refused as self-extracting |
| A folder has no data blocks, which `makecab` writes for a folder that holds only empty files | Read, also when the folder starts at the end of the cabinet |
| A file that is not empty is in a folder without data blocks | Refused as damaged |
| The files are not listed in folder order with non-overlapping offsets | Refused as damaged |

Every cabinet tool lists files in folder order with non-overlapping offsets. Iqleb requires it so that a hostile cabinet cannot make the reader decode a folder twice.

#### Why CAB is beta and input only

The CAB route is beta, and CAB is an input only, because of the patent information that Microsoft publishes. There is no CAB writer, and no LZX, Quantum or `[MS-PATCH]` decoder. Microsoft's pages, read on 2026-10-29 and 2027-01-01, show the following:

- Microsoft published the container as [`[MS-CAB]`](https://download.microsoft.com/download/4/d/a/4da14f27-b4ef-4170-a6e6-5b1ef85b1baa/%5Bms-cab%5D.pdf), version of 2011-03-04. Its notice says that Microsoft has patents that may cover implementations, and grants no patent license. The `learn.microsoft.com` addresses tried for it return 404.
- Microsoft's 1997 [Cabinet Format](https://learn.microsoft.com/en-us/previous-versions/bb417343(v=msdn.10)) page also describes the container. It carries a copyright notice and no patent grant.
- `[MS-MCI]` is an Open Specifications document. Its notice grants copyright permission to implement it, says that Microsoft has patents that might cover implementations, and grants no patent license.
- The [Open Specification Promise](https://learn.microsoft.com/en-us/openspecs/dev_center/ms-devcentlp/1c24c7c8-28b0-4ce1-a47d-95fe1ff504bc) page (revised 2023-02-24) does not list `[MS-CAB]`, `[MS-MCI]`, `[MS-PATCH]`, LZX or a cabinet format.

Microsoft's [Community Promise](https://learn.microsoft.com/en-us/openspecs/dev_center/ms-devcentlp/8b8d1b7a-a10a-4667-9558-6d9c43adf60d) (revised 2023-01-31) does not list `[MS-CAB]`, `[MS-MCI]`, `[MS-PATCH]` or a cabinet format either.

RFC 1951 says deflate "can be implemented readily in a manner not covered by patents", and Iqleb only decompresses. LZX is not read because its patent status could not be confirmed from a primary source: the 1997 page carries no patent grant, and the Open Specification Promise does not list LZX.

Microsoft's [patent map](https://learn.microsoft.com/en-us/openspecs/dev_center/ms-devcentlp/13571077-e344-4e6f-a477-369894979798) (data of 2026-07-08, read on 2027-01-01) identifies Microsoft's US patents and applications that may cover its specifications. It lists none for `[MS-MCI]` or `[MS-PATCH]`, and has no entry for a cabinet format. This is what the map lists. It is not a license, and it does not show that no patent exists. If a later map names one, the CAB route becomes unsupported.

### ISO 9660 input

Iqleb reads the primary volume descriptor at sector 16, with blocks of 2,048 bytes only. Other block sizes are refused by name.

The image is read in place. Each directory is walked one record at a time and each file is copied from its extent, so memory does not grow with the image.

#### Names in an ISO image

Iqleb chooses the best name set that the image holds and reports it with the note `archive-iso-names`. The order is:

1. Rock Ridge: long names, permissions, owners, times, symbolic links and relocated directories.
2. Joliet: UCS-2 names.
3. Plain ISO 9660 names, with the `;version` suffix and a trailing dot removed.

When a folder holds several versions of a file, the newest gets the plain name and each older one keeps its suffix (`A.TXT` and `A.TXT;1`), so none is lost.

An image with Joliet names is read through Rock Ridge only when its root directory carries Rock Ridge fields: `PX`, `NM`, `RR`, or an `ER` that names Rock Ridge. The sharing marker `SP` alone is not enough, because it also announces other extensions.

A path longer than the 4,096-byte name limit is refused with the name-length refusal.

#### UDF images

A UDF image with no ISO 9660 file system is refused by name. A bridge image, which has both, is read through its ISO 9660 tree with the note `archive-udf-not-read`.

Iqleb does not compare the two trees. The note, and the refusal under `--fail-on-loss`, therefore also apply to a bridge image that holds the same files in both.

#### Files and directories in an ISO image

| Case | Result |
|---|---|
| Files, directories and symbolic links | Read |
| Devices, FIFOs and sockets named by Rock Ridge | Dropped and counted |
| A file stored in several extents | Joined |
| An interleaved file | Refused by name |
| The extended attribute record that ISO 9660 can place before the data of a file or directory | Skipped and not kept |
| A directory relocated by Rock Ridge | Read at its real place. The root folder `rr_moved` or `.rr_moved` that stores such directories is left out when it holds nothing else |
| A Macintosh associated file (a resource fork) that has the name of its data file | The image is refused as holding two entries with the same name |
| A directory reachable by two names, or one that contains itself | Refused as damaged, which also bounds a hostile tree to the real directories of the image |
| Media whose directories cannot be read | Refused as damaged. ISO 9660 has no encryption, so there is no refusal for encrypted media |

#### zisofs compression

A file stored with zisofs compression is unpacked one block at a time. Iqleb reads the Rock Ridge field `ZF` with the algorithm `pz` and blocks of 32, 64 or 128 KiB.

A block that does not unpack to exactly its length, or that lies outside the file, is refused as damaged. The later form `PZ`, other block sizes and a compressed file in several extents are refused by name.

#### Boot records and sessions

Boot records and El Torito boot catalogs are skipped. A boot catalog that is a file in the tree is copied as a file. A boot image that no directory lists is not copied.

Only the volume descriptors of the first session are read. Iqleb does not detect a later session of a multi-session disc.

### CAB and ISO 9660 implementation and tests

The readers are in `core/src/archive/cab/` and `core/src/archive/iso/`. Both are Iqleb's own code and add no dependency.

| Format | Tests | Fuzz target | Fixtures |
|---|---|---|---|
| CAB | `core/tests/cab_archive/` | `cab_read` | `core/tests/fixtures/cab/` |
| ISO 9660 | `core/tests/iso_archive/` | `iso_read` | `core/tests/fixtures/iso/` |

#### Fixture provenance

The fixtures outside the `windows/` folders were made on Linux with `xorriso`, `genisoimage` and `gcab`.

The fixtures in the `windows/` folders were made on 2026-11-22 with tools that ship with Windows 11 Home 26H2, OS build 26300.9974. The `README.md` of each of these folders records the source tree, the tool versions and the exact commands.

| Folder | Tool | Fixtures |
|---|---|---|
| `core/tests/fixtures/cab/windows/` | `makecab.exe` 5.00 (`makecab /F NAME.ddf`) | `makecab-stored.cab`, `makecab-mszip.cab` (two folders), `makecab-lzx.cab` |
| `core/tests/fixtures/iso/windows/` | IMAPI2: `IMAPI2FS.MsftFileSystemImage` from `imapi2fs.dll` 10.0.26100.9949, through Windows PowerShell 5.1 | `imapi-iso9660.iso`, `imapi-joliet.iso`, `imapi-udf-bridge.iso` |

`core/tests/cab_archive/windows_producers.rs` checks the cabinets:

- The stored and MSZIP cabinets list six files with their names, sizes, bodies, method, time and mode, and repack as ZIP, TAR and TAR.GZ.
- The LZX cabinet (folder type `0x0F03`) is refused by name.

`core/tests/iso_archive/windows_producers.rs` checks the disc images:

- The ISO 9660 and Joliet images hold seven files and four folders, checked with their names, sizes, bodies and times. The Joliet image reads through its Joliet names and repacks as ZIP, TAR and TAR.GZ. The ISO 9660 image reads through its short names.
- The UDF bridge image holds ISO 9660, Joliet and UDF 1.02 in one image, from a smaller tree. It reads through its Joliet names as three files and two folders with their sizes, bodies and times.

The bridge image is 1,179,648 bytes, the smallest UDF image that IMAPI2 writes, so its path is on `.agents/policy/large-file-allowlist.txt`. The `README.md` beside it lists the sizes measured.

#### What the Windows tools write

The readers return these values as the tools stored them:

- `makecab` stores a name in the ANSI code page without the UTF attribute. `café.txt` is therefore carried into the output archive with the byte `0xE9`, which is not UTF-8.
- `makecab` writes the DOS time with the UTC offset in force when it runs, not the offset of the file's own date. Iqleb reads the DOS time as stored.
- IMAPI2 writes ISO 9660 short names with a `~` (`NAMEWI~1.TXT`), which is outside the ISO 9660 d-characters. It writes no Rock Ridge, so its entries have no mode.

#### What CAB and ISO 9660 support does not cover

- An LZX decoder, which needs verified patent evidence first, and a Quantum decoder.
- Detection of multi-session ISO images, and El Torito boot images.
- A fixture from Windows installation media. That media is Microsoft's and is not redistributed in the repository.
- Extraction checks with other tools.

## 7z

Iqleb reads `.7z` files and writes them with `--to 7z`.

### What the 7z reader accepts

| Part | Read |
|---|---|
| Coders | Copy, LZMA, LZMA2, BZip2 and Deflate |
| Filters, in front of any of these coders | BCJ (x86, PowerPC, IA-64, ARM, ARM Thumb, SPARC, ARM64, RISC-V) and Delta |
| Folders | Solid and non-solid |
| Headers | Plain and compressed |
| Names | UTF-16. An unpaired surrogate is damaged |
| Modification times | FILETIME, to 100 nanoseconds |
| Entries | Files, empty files, folders and symbolic links |
| Unix modes | The high bits of the attributes, when attribute bit `0x8000` is set |

Without a Unix mode, a read-only file gets the mode `0444`. The hidden, system and archive attributes and the attributes of a folder are not kept and not reported.

Every body is checked against its CRC-32, and a compressed header against its own.

### What the 7z writer produces

- The bodies go into one LZMA2 folder of independently packed blocks at `--archive-level` 1 to 9 (default 5), or into a Copy folder at level 0.
- The header is plain, and times are FILETIME.
- The attributes hold the Unix mode in the high bits and the Windows folder or archive bit. A file whose mode has no write bit also gets the read-only bit.
- A symbolic link is an entry whose body is the target.
- Entries keep the source order.
- Every name must be valid UTF-8.

The same input and options give the same bytes on any number of cores and with any memory budget.

### 7z levels and encoder memory

| Level | Dictionary | Block | Encoder memory |
|---|---|---|---|
| 0 (Copy folder) | none | none | none |
| 1 | 1 MiB | 4 MiB | 9 MiB |
| 2 | 2 MiB | 4 MiB | 17 MiB |
| 3 | 4 MiB | 4 MiB | 32 MiB |
| 4 | 4 MiB | 4 MiB | 48 MiB |
| 5 (default) | 4 MiB | 4 MiB | 48 MiB |
| 6 | 8 MiB | 8 MiB | 94 MiB |
| 7 | 16 MiB | 16 MiB | 186 MiB |
| 8 | 32 MiB | 32 MiB | 370 MiB |
| 9 | 64 MiB | 64 MiB | 674 MiB |

The encoder memory is the figure that the xz documentation gives for the same dictionary and match finder. It is charged to the memory share of the conversion.

### Memory for reading a 7z

A 7z header can declare a dictionary of up to 4 GiB. For each folder, the reader adds up the memory that its decoder needs: the declared dictionary plus the tables and buffers of the decoder. The largest of these sums is charged to the memory share before Iqleb reads an entry or allocates a decoder. An archive that declares more than the budget holds is refused with `archive-needs-memory`.

The header is read whole. The header and the tables read from it are charged to the memory budget before they are built, so an archive whose header needs more is refused with `archive-needs-memory` when it is opened.

A compressed header is limited to a 64 MiB dictionary, 64 MiB packed and 128 MiB unpacked.

These header values are treated as damaged or refused before any body is read:

- a count larger than the bytes left;
- an entry count above `MAX_ENTRIES`;
- sizes that overflow or exceed their folder;
- a pack stream that runs past the end of the file.

### 7z output on several cores

The writer joins all entry bodies into one stream and cuts it into blocks of the size in the [level table](#7z-levels-and-encoder-memory). Each block is packed on its own and starts with an LZMA2 dictionary reset. The packed blocks follow each other in source order, in one folder with one end marker, so a reader sees an ordinary LZMA2 folder.

The cut depends only on the data and the level, never on the cores or the memory, so the bytes do not depend on them either.

There is at most one worker per core of the conversion's share (`IQLEB_CPU_BUDGET`, divided between the files of a batch), and at most as many workers as fit the memory share. Each worker is charged its encoder and three blocks: its input, its output and one finished block that waits for its turn. The writer is charged one more block, the one being filled. Four workers at level 5 take 244 MiB.

When two workers do not fit, one encoder packs the stream as it arrives. It holds no block and is charged the encoder memory alone.

The memory share is computed again before every entry, because the list of seen names grows. A conversion that loses its workers carries on with one encoder. Before the next entry is read, the writer waits for the workers it lost. Before the next entry is written, it writes out the packed blocks that they leave, also when that entry has no body.

Independent blocks limit the gain in two ways:

- An archive smaller than one block gains little speed, and so does level 8 or 9 below a few hundred MiB, because there are few blocks to share out.
- A repeat is found only inside its own block. Two copies of a file that land in different blocks are packed twice.

### 7z files that are refused

| Input | Refusal |
|---|---|
| AES-encrypted entries | `archive-encrypted` |
| AES-encrypted headers | `archive-encrypted-headers` |
| The first part of a split set, when it reaches the reader | `archive-multi-volume` |
| A self-extracting stub: a file that starts with `MZ` or an ELF header | `archive-self-extracting` |

The command line refuses the name `.7z.001` for its extension, before the file reaches the reader.

Reading refuses these as unsupported:

- PPMd, BCJ2, Deflate64 and any other coder. The message names the coder;
- a folder with more than four coders or more than one packed stream;
- header data kept in a separate stream;
- anti-items, which are the deletion records of a 7z update.

Reading reports these as damaged:

- a failed CRC-32 of the start header, the header, the header stream or an entry;
- a file that is cut short;
- coder properties that `liblzma` rejects;
- a header whose list of sections is malformed;
- headers that nest more than four levels.

Writing refuses a name that is not valid UTF-8 and a level outside 0 to 9.

### 7z implementation and tests

The container parser is in `core/src/archive/sevenz/` and is written for Iqleb. The codecs are the crates that also read `.xz`, `.bz2` and `.gz`, so 7z needs no crate of its own: `liblzma` (LZMA, LZMA2, BCJ, Delta), `bzip2` and `flate2`. A BCJ or Delta filter over a Copy, BZip2, Deflate or LZMA coder runs through `liblzma` by wrapping the output of the coder as stored LZMA2 chunks. `working_set_bytes` gives the memory that a reader or writer is charged.

`core/tests/fixtures/archives/sevenz/` holds archives packed by 7-Zip 23.01 (Debian `7zip` package). The ignored test `write_the_source_tree_of_the_sevenz_fixtures` writes their source tree into `$IQLEB_7Z_SOURCE_DIR`. Run `touch -h -d '2020-09-13 12:26:40.1234567 UTC'` on every path, then these commands in the source directory:

```sh
7z a -snl ../solid.7z docs bin ünï empty-dir link
7z a -snl -ms=off ../nonsolid.7z …            # one folder per file
7z a -snl -m0=lzma ../lzma1.7z …
7z a -snl -m0=bcj -m1=lzma2 ../bcj.7z …
7z a -snl -m0=delta:4 -m1=lzma2 ../delta.7z …
7z a -snl -m0=bzip2 ../bzip2.7z …
7z a -snl -m0=deflate ../deflate.7z …
7z a -snl -m0=copy -mf=off ../copy.7z …
7z a -snl -mhc=off ../plain-header.7z …
7z a -snl -mhe=on -pSECRET ../encrypted-headers.7z …
7z a -snl -pSECRET ../encrypted-entries.7z …
7z a -snl -m0=ppmd ../ppmd.7z …
```

The repository holds no fixtures from p7zip or from 7-Zip on Windows, and no test lists an Iqleb archive with 7-Zip on Windows.

`core/tests/archive_formats/sevenz_repack.rs` runs `7z t` on every archive that Iqleb writes when a `7z`, `7zz`, `7za` or `7zr` program is installed, and skips that check when none is.

The fuzz target `archive_sevenz` (`core/fuzz/`) parses and repacks arbitrary bytes under small limits. Its seeds are the fixtures and crafted headers.

## Comic archives to PDF

A comic book archive converts to a PDF with one page per image. PDF is the only output:

```sh
iqleb convert issue.cbz --to pdf
```

| Format | Input extension | Container | Tier |
|---|---|---|---|
| CBZ | `.cbz` | ZIP | Stable |
| CB7 | `.cb7` | 7z | Stable |

The [product boundary decision](../../../architecture/decisions/product-boundary-families-and-routes.md) lists the route. `.cbr` (RAR) is not registered, because RAR is unsupported. See [Formats Iqleb does not convert](../unsupported-and-beta.md).

The container is read from its content, as for any archive, so a `.cbz` that is really a 7z reads as 7z. A file that is neither a ZIP nor a 7z is refused.

### Which entries become pages

An entry is a page when both of these are true:

- its name ends in `.jpg`, `.jpeg`, `.png`, `.gif`, `.webp`, `.bmp`, `.tif` or `.tiff`, in any letter case;
- it holds at least one byte.

AVIF is not a page format, because Iqleb does not register it.

These entries are ignored and counted:

- files without one of these extensions, such as text files, thumbnail files, `Thumbs.db` and `.DS_Store`. A `ComicInfo.xml` that Iqleb reads does not count;
- a `ComicInfo.xml` that is unreadable or not at the top of the archive;
- empty entries;
- everything under `__MACOSX/` or named `._*`;
- symbolic and hard links, which are never followed.

Folders are not counted. One note, `comicEntriesIgnored` (`comic-entries-ignored`), carries the count, and `--fail-on-loss` refuses the conversion because of it.

### Page order

Pages are ordered by a natural sort of the entry names, the way comic readers order them:

- The name is split at `/` and the parts are compared in turn. `ch2/1.png` comes before `ch10/1.png`, and the pages of a folder stay together.
- Inside a part, runs of ASCII digits compare as numbers: `2` comes before `10`. `007` and `7` tie on value, and the shorter run comes first.
- Other text compares ignoring case. A digit run sorts before text.
- A tie is broken by the raw name bytes, so the order never changes between runs.

### How a comic page is written

Every page goes through the image to PDF writer, with its page-size, orientation and margin options. Each image is a whole PDF page. Nothing is resized, cropped or split, so a double-page spread is one wide page.

| Image | In the PDF |
|---|---|
| JPEG | Embedded byte for byte, as for any JPEG |
| Animated image, such as an animated GIF | Its first frame, with the usual `frameChosen` note |
| Multi-page TIFF | One page per frame |
| Any other | Decoded, then written as the image to PDF writer writes it |

`--page` does not apply and is refused.

### Metadata from ComicInfo.xml

Iqleb reads a `ComicInfo.xml` at the top of the archive, in any letter case, when it is UTF-8 and at most 1 MiB. Each element supplies its value when present:

| Element | In the PDF |
|---|---|
| `Title` | Title. Without it, `Series` is the title |
| `Writer` | Author |
| `Series` | Subject |
| `Manga` set to `YesAndRightToLeft` | The viewer preference `/Direction /R2L`, which records a right-to-left reading direction. The pages are never reordered |
| `Manga` set to `Yes`, `No` or `Unknown` | No direction |

Values are cut at 1,000 characters. No XML entity beyond the predefined and numeric ones is expanded, and nothing is fetched.

A `ComicInfo.xml` that is over 1 MiB, not UTF-8 or not well-formed XML supplies nothing and is counted as an ignored entry.

### Comic archive limits

The [limits and refusals](entries-limits-and-testing.md#limits-and-refusals) of every archive route apply to entry names, the entry count, encrypted entries, split and self-extracting containers, and the memory budget. They also apply to the declared size of each entry against its compressed size (the decompression-ratio ceiling) and to the declared size of the archive in total.

A comic archive has these limits as well:

- The page images together may not exceed 2 GiB. More is refused as an archive total-bytes refusal.
- The page count may not exceed the PDF fan-out ceiling that image to PDF uses. More is refused as a too-many-pages error.
- Each image goes through the image pre-flight (dimension and decode-memory limits) before it is decoded. The largest decode is admitted against the memory budget, as for any image to PDF conversion.
- An archive without a page image is refused: `it holds no page images (JPEG, PNG, GIF, WebP, BMP or TIFF)`.

Cancellation is checked between entries and while an image is copied or decoded.

### How messages name a comic page

Messages about a page name the archive and the page number in reading order, never the private folder that holds the page images.

A page that is not a valid image is refused with a message such as `'book.cbz (page 2)' isn't valid — expected PNG: …`. When the page holds another image format than its extension says, the refusal also names the entry inside the archive and the extension it needs: `the entry '1.jpg' inside the archive holds PNG data; rename that entry to .png`.

Every other refusal of a page names the archive, the page number and the entry:

| Refused page | Message starts with |
|---|---|
| A JPEG, BMP or TIFF variant that Iqleb does not read | `Failed while reading 'book.cbz (page 2, art/2.jpg)': …` |
| A page that needs too much memory | `'book.cbz (page 2, big.bmp)'`, then the reason. For a page past the side limit: `is 60,000 px wide` |

A cancel while a page is read names the archive, the page number and the entry too. So do two notes:

- the note about an animated page, of which the PDF holds the first frame;
- the note about a dropped color profile, in a book of more than one page.

### Temporary files of a comic conversion

Page images are copied one at a time into a private folder next to the output, because a natural sort needs every name before the first page is written. The folder is removed when the conversion ends, whether it succeeds, fails or is canceled.

The PDF is written to a temporary file and moved into place only when it is complete. A refusal or a cancel therefore leaves no output and keeps an existing one.

### Comic archive implementation and tests

The conversion is in `core/src/comic.rs`, `core/src/comic/` and `core/src/convert/comic.rs`. The tests are in `core/tests/comic_pdf/` (order, pixels, spreads, metadata, refusals, 7z). The fuzz target `comic_pdf` (`core/fuzz/`) converts arbitrary bytes, read as a `.cb7` when they start with the 7z signature and as a `.cbz` otherwise.

## Notes and refusals

### Archive notes

These pages name an archive note by its code. A conversion reports it as a `NoteKind` with its `count`:

| Code | `NoteKind` |
|---|---|
| `archive-special-dropped` | `archiveSpecialDropped` |
| `archive-hardlinks-copied` | `archiveHardlinksCopied` |
| `archive-times-rounded` | `archiveTimesRounded` |
| `archive-times-clamped` | `archiveTimesClamped` |
| `archive-modes-dropped` | `archiveModesDropped` |
| `archive-owners-dropped` | `archiveOwnersDropped` |
| `archive-xattrs-dropped` | `archiveXattrsDropped` |
| `archive-windows-names` | `archiveWindowsNames` |
| `archive-case-collisions` | `archiveCaseCollisions` |
| `archive-gzip-members` | `archiveGzipMembers` |
| `archive-iso-names` | `archiveIsoNames` |
| `archive-data-after-end` | `archiveDataAfterEnd` |
| `archive-udf-not-read` | `archiveUdfNotRead` |

Four of these notes are not a loss: `archive-windows-names`, `archive-case-collisions`, `archive-gzip-members` and `archive-iso-names`. Every other one is, and `--fail-on-loss` refuses a conversion that has it. See [Metadata losses](entries-limits-and-testing.md#metadata-losses).

The desktop app shows each archive note as a translated notice in every interface language.

### Archive refusals

A refusal with an `archive-...` kind has the error kind `archive-refused`. The exception is `archive-fidelity-loss`, which is `fidelity-loss` with `output` and the note kinds in `kinds`.

An `archive-refused` error carries `refusal` (the kind), `message` and the values that the message was built from, as strings. A user interface can therefore word it in another language. The values are:

| `refusal` | Values |
|---|---|
| `archive-name-length` | `path`, `entry`, `bytes`, `limit` (plain numbers) |
| The other `archive-name-...` kinds, `archive-encrypted`, `archive-hardlink-target` | `path`, `entry` |
| `archive-encrypted-headers`, `archive-multi-volume`, `archive-self-extracting`, `archive-cab-span` | `path` |
| `archive-entry-limit` | `path`, `limit` (plain number) |
| `archive-total-limit`, `archive-needs-memory` | `path`, `size`, `limit` |
| `archive-hardlink-limit` | `path`, `entry`, `size`, `limit` |
| `archive-entry-ratio` | `path`, `entry`, `size`, `ceiling` |
| `archive-size-mismatch` | `path`, `entry`, `declared`, `actual` (byte counts) |
| `archive-symlink-unsupported` | `output`, `format`, `entry` |
| `archive-disk-space` | `output`, `size`, `available` |
| `archive-same-format`, `archive-level-unsupported` | `output`, `format` |
| `archive-level-range` | `output`, `level`, `min`, `max` |
| `archive-single-entry`, `archive-no-entries` | `path`, `output`, `format` |
| `archive-not-regular-file` | `path`, `output`, `format`, `entry` |

The values `size`, `ceiling` and `available`, and the `limit` beside a `size`, are texts such as `1.5 MiB`. The `message` of `archive-cab-span` also names the missing cabinets, in English only.

The desktop app words every refusal kind in every interface language from these values, with its own title for `archive-refused`. A refusal kind that it has no wording for shows `message`.

## Repacking

Repacking reads entries from one archive and writes them to another, one entry at a time and in source order. Nothing is extracted to a folder, no entry is added, removed or renamed on request, and no password is asked for.

Three cases are not covered by that rule. A compressed TAR with hard links uses an [unnamed temporary file](#hard-links-in-a-tar). Special files are left out with the note `archive-special-dropped`, and a one-file output leaves out [the metadata that macOS adds](#writing-gzip).

A nested archive, such as a `.zip` inside a `.tar`, is an ordinary file entry. Its bytes are copied unchanged, and it is never opened.

### Reader and writer traits

Both sides are traits in `iqleb_core::archive`, and `repack` runs them.

`EntryReader` has these methods:

| Method | Contract |
|---|---|
| `container()` | Describes the archive. See [Encrypted and unusual containers](entries-limits-and-testing.md#encrypted-and-unusual-containers) |
| `next_entry()` | Yields the next entry header in source order, and skips any unread body of the previous entry |
| `read_body()` | Fills a buffer from the body of the current entry, and returns 0 at its end. For a hard link, the reader serves the bytes of the file it points to |

`EntryWriter` has these methods:

| Method | Contract |
|---|---|
| `caps()` | Declares what the format keeps. See [Metadata](entries-limits-and-testing.md#metadata) |
| `begin`, `start_entry`, `write_body`, `finish_entry` and `finish` | Write to a seekable sink that the pipeline owns |
| `allot(room, jobs, cancellation)` | Tells the writer, before every entry, how much of the memory share is left for it and how many cores it may use |

Every writer accepts `write_body` with an empty slice and writes nothing for it, also after an empty file entry. The pipeline itself never passes one.

The default `allot` ignores its arguments. `working_set_bytes` must stay within `room` after the call whenever the smallest setup of the writer does.

Bodies are copied through one buffer of `CHUNK_BYTES` (64 KiB). The 7z and ZIP writers hold blocks of the bodies while their workers pack them. No other writer holds more than the buffer.

## Level ranges as data

`iqleb_formats::archive_level_range(target)` gives the lowest, highest and default level of each archive target on this page. It gives nothing for TAR and LZ4, which take no level.

`cargo xtask gen-frontend-formats` writes the ranges to `src/formats.generated.ts` as `ARCHIVE_LEVEL_RANGES`, keyed by the token of the target.

`core/tests/codec_archive/level_table.rs` converts to every target with a level and compares the table with the writers:

- No level and the default level give the same bytes.
- The lowest and the highest level convert, and their outputs differ.
- One level outside either end is refused with `archive-level-range` and writes nothing.
