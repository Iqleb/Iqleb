# Archive entries, names, limits and testing

This page describes the rules that all archive conversions share: what happens to each kind of entry, which names are accepted, which containers are refused, the limits with their messages, the metadata that each target keeps, the output rules, inspection, and how the archive code is tested.

It is part of the [archive formats reference](../archives.md). For the rules of one format, see [Archive formats and routes](formats-and-routes.md).

## Entries

| Source entry | What happens |
|---|---|
| Regular file | Copied, with its body byte for byte |
| Directory | Copied as a directory entry |
| Symbolic link | Copied as a symbolic link with its target bytes unchanged |
| Hard link | Written as a separate copy of the earlier file that it points to |
| Character device, block device, FIFO or socket | Dropped and counted in an `archive-special-dropped` note |

### How the kind of an entry is determined

A TAR entry of type `0` or NUL whose name ends in `/` is a directory. This follows the V7 convention for a NUL type.

A ZIP entry with a body is a regular file, even when its Unix mode carries device, FIFO or socket bits. Info-ZIP writes such a mode for `cmd | zip out.zip -`.

### Symbolic and hard links

Iqleb never follows a symbolic link and never resolves its target. A target format that cannot hold links refuses the archive (`archive-symlink-unsupported`).

A hard link to an earlier hard link copies the body of the first file. The copies are counted in an `archive-hardlinks-copied` note. A link to a file above the [hard-link limit](#limits-and-refusals) refuses the archive (`archive-hardlink-limit`), and so does a link that points to no earlier regular file (`archive-hardlink-target`).

## Names

Names are carried byte for byte, except for the [backslash separators](#backslashes-in-names) of some producers. Iqleb applies no Unicode normalization, so a macOS NFD name and a Windows NFC name that look alike stay two different names. Names that are not UTF-8 are kept as they are.

### Refused names

One of these names refuses the whole archive. [Messages for refused names](#messages-for-refused-names) gives the wording.

| Name | Kind |
|---|---|
| Empty | `archive-name-empty` |
| Longer than 4,096 bytes | `archive-name-length` |
| Contains a NUL byte | `archive-name-nul` |
| Starts with `/` or `\` (absolute or UNC) | `archive-name-absolute` |
| Starts with a drive letter and `:` | `archive-name-drive` |
| Has a `..` component, split at `/` or `\`, also with trailing spaces | `archive-name-parent` |
| Same as an earlier entry once empty and `.` components are dropped (`a/b`, `./a/b` and `a//b/` are one name) | `archive-name-duplicate` |

Iqleb does not detect a file `a` next to an entry `a/x`. The tool that extracts the archive decides what to do with it.

### Backslashes in names

Some producers use `\` as the separator between folders. Iqleb treats these entries as written by such a producer:

- every entry of a cabinet;
- a ZIP entry whose "version made by" host is MS-DOS, OS/2, NTFS or VFAT, which means a Windows tool.

For these entries, every `\` becomes `/` before the checks and in the output, with one exception for ZIP. In a ZIP name that is not valid UTF-8, a `\` byte (`5C`) that can be the second half of a two-byte Japanese or Chinese character, such as `95 5C` in Shift JIS, stays as it is, because changing it would destroy the name.

The bytes of a name do not say which code page they use. A ZIP separator directly after a lone accented letter in a Western code page, or after many letters of another one-byte code page such as Cyrillic CP866, therefore stays a `\` too. Some folders of one archive can then be split and others not, and no note says so. In a cabinet, where `\` is the usual separator, it always becomes `/`.

For any other entry, a `\` is an ordinary name byte and is copied. The checks still split at it, so `a\..\b` is refused from every producer.

### Names that are copied and reported

These names are copied unchanged and reported in a note, because they are a problem only when the archive is later unpacked on another system.

The `archive-windows-names` note counts the entries whose name has a component that Windows cannot create:

- a reserved name: `CON`, `PRN`, `AUX`, `NUL`, `CONIN$`, `CONOUT$`, `COM1` to `COM9`, `COM¹` to `COM³`, `LPT1` to `LPT9` or `LPT¹` to `LPT³`, in any letter case and with any extension, also with spaces before the extension;
- a component that ends in `.` or a space;
- a component with one of `<>:"|?*` or a control byte.

The `archive-case-collisions` note counts the names that differ from an earlier one only in letter case. The comparison uses Unicode lowercase for UTF-8 names and ASCII lowercase for the others.

## Encrypted and unusual containers

Each of these containers refuses the archive, and nothing is published:

| Container | Kind | When it is refused |
|---|---|---|
| An encrypted entry | `archive-encrypted` | When the conversion reaches the entry |
| An encrypted list of entries (7z header encryption) | `archive-encrypted-headers` | Before the staged file is created |
| A split or multi-volume set | `archive-multi-volume` | Before the staged file is created |
| A self-extracting program stub | `archive-self-extracting` | Before the staged file is created |

A ZIP is one part of a split set in either of these cases:

- its end record names another disk;
- it starts with the split marker `PK\x07\x08` and has no usable end record, as the first part of a set does.

A ZIP that starts with that marker or with `PK00`, but whose end record names a single disk, is complete and is read.

## Limits and refusals

| Limit | Default | Checked |
|---|---|---|
| Entries | 1,000,000 | Before reading, against a declared count (a ZIP central directory), and on every entry |
| [Total uncompressed bytes](#total-uncompressed-bytes) | 64 GiB | Before reading, against a declared total, and as entry sizes add up |
| [Uncompressed bytes of one entry](#uncompressed-bytes-of-one-entry) | 500 times the compressed size, at least 64 MiB, at most 16 GiB | On every entry header, before its body |
| Actual against declared size | Exact | While the body is copied |
| Name length | 4,096 bytes | On every entry |
| Hard-link copy | 256 MiB | On every hard link |
| [Working memory](#working-memory-of-an-archive-conversion) | The memory share of the conversion (`IQLEB_MEMORY_BUDGET_MB`) | Before reading and on every entry |
| [Free disk space](#free-disk-space) | An estimate: the declared total for a target that stores bodies uncompressed, otherwise the size of the input | After the output folder is checked, before the staged output is created |

A body that is longer or shorter than its header says is refused as damaged.

The ZIP, TAR and ISO readers also bound the work that a file can ask of them against its own size. They refuse a file past that bound as damaged.

### Total uncompressed bytes

The total counts entry bytes in every format, a compressed TAR included. The decoded stream of a compressed TAR has its own expansion guard, see [the TAR filters](formats-and-routes.md#zstandard-xz-bzip2-and-lz4-tar-filters-and-archives-of-one-file).

### Uncompressed bytes of one entry

The ratio of 500 to 1 and the floor of 64 MiB are the same as in the check that Iqleb makes before it reads an OOXML file. An entry whose container states no compressed size for it, such as a TAR entry, has only the 16 GiB limit.

The name check for OOXML files is not used for archives. It works on text, refuses every backslash and colon, and reports nothing. Archive names are bytes, and names that are only a problem on Windows are reported, not refused.

### Working memory of an archive conversion

Memory per entry is constant, O(1). A conversion holds:

- the copy buffer;
- the working sets of the reader and the writer;
- the names seen so far, which the duplicate and letter-case checks need. Each name is held twice, once as written and once case-folded, plus 64 bytes.

For zstd, xz, bzip2 and lz4, the declared window or dictionary is charged before the decoder exists. The memory of the writer depends on the compression level and is charged once the level is known.

The 7z and ZIP writers use the memory that is left for more workers ([7z](formats-and-routes.md#7z), [ZIP](formats-and-routes.md#zip-output-on-several-cores)). They never refuse a conversion that one encoder fits.

### Messages for refused names

The messages for refused names differ only in the part between the path and the entry. For an empty name, the message is `'PATH' has an entry with an empty name ('ENTRY'), so Iqleb refuses the whole archive.` The middle part for each kind is:

| Kind | Middle part |
|---|---|
| `archive-name-empty` | `has an entry with an empty name` |
| `archive-name-length` | `has an entry name of N bytes, above the LIMIT Iqleb accepts` |
| `archive-name-nul` | `has an entry name that contains a NUL byte` |
| `archive-name-absolute` | `has an entry with an absolute path` |
| `archive-name-drive` | `has an entry name that starts with a drive letter` |
| `archive-name-parent` | `has an entry name with a '..' component` |
| `archive-name-duplicate` | `holds two entries with the same name` |

### Messages for other refusals

| Kind | Message |
|---|---|
| `archive-encrypted` | `'PATH' has an encrypted entry ('ENTRY'). Iqleb does not handle passwords; decrypt the archive with the tool that made it, then convert it.` |
| `archive-encrypted-headers` | `'PATH' encrypts its list of entries. Iqleb does not handle passwords; decrypt the archive with the tool that made it, then convert it.` |
| `archive-multi-volume` | `'PATH' is one part of a split or multi-volume archive. Join the parts into one archive with the tool that made them, then convert it.` |
| `archive-self-extracting` | `'PATH' is a self-extracting program, not a plain archive. Iqleb does not convert executables.` |
| `archive-entry-limit` | `'PATH' holds more than LIMIT entries, the most Iqleb converts in one archive.` |
| `archive-total-limit` | `'PATH' unpacks to at least SIZE, above the LIMIT Iqleb converts in one archive.` |
| `archive-entry-ratio` | `'PATH' has an entry ('ENTRY') that unpacks to SIZE, above the CEILING its compressed size allows.` |
| `archive-size-mismatch` | `'PATH' is damaged: the entry 'ENTRY' declares N bytes but holds M.` (or `holds more than N.`) |
| `archive-hardlink-limit` | `'PATH' has a hard link ('ENTRY') to SIZE, above the LIMIT Iqleb copies for one link.` |
| `archive-hardlink-target` | `'PATH' has a hard link ('ENTRY') that does not point to an earlier file in the archive.` |
| `archive-symlink-unsupported` | `Cannot write 'OUTPUT': FORMAT cannot hold the symbolic link 'ENTRY', and Iqleb never follows links. Choose a format that holds links.` |
| `archive-needs-memory` | `Converting 'PATH' needs about SIZE of working memory, above the LIMIT this run may use. Free memory or raise IQLEB_MEMORY_BUDGET_MB, then try again.` |
| `archive-disk-space` | `Cannot write 'OUTPUT': it needs about SIZE and its drive has FREE free. Free some space or choose another folder.` |
| `archive-same-format` | `Cannot write 'OUTPUT': it would be the same FORMAT archive again. Set a compression level to repack it.` |
| `archive-level-unsupported` | `Cannot write 'OUTPUT': FORMAT has no compression level. Remove the level, or choose a format that has one.` |
| `archive-level-range` | `Cannot write 'OUTPUT': compression level N is outside the MIN to MAX its format accepts.` |
| `archive-fidelity-loss` | `Refusing to write 'OUTPUT': the conversion would lose fidelity (KINDS). Nothing was written to that path.` |

An entry name in a message is shown with control characters escaped and is cut at 120 characters. Sizes use binary units (`64.0 GiB`), and counts are grouped (`1,000,000`).

Four more kinds belong to single formats: `archive-single-entry`, `archive-not-regular-file` and `archive-no-entries` to the [outputs that hold one file](formats-and-routes.md#writing-gzip), and `archive-cab-span` to [cabinets](formats-and-routes.md#cab-refusals-and-special-cases).

### Free disk space

Before it writes, Iqleb compares the size that it plans to write with the free space of the output volume. The plan is an estimate and not a bound.

| Target | Planned size |
|---|---|
| Stores entry bodies uncompressed: TAR, and ZIP, 7z, GZIP and TAR.GZ at level 0 | The total size that the container declares, or the size of the input when it declares none, as a TAR or compressed TAR does not |
| Every other target, including XZ and TAR.XZ, which compress even at level 0 | The size of the input |

The declared total of a ZIP counts every entry that the reader copies as a file. This includes an entry whose Unix mode names no file type, such as one added with `writestr` in Python's `zipfile`.

A target that is planned at the size of the input can need more, when it compresses less well than the source. Headers, padding and hard-link copies are not counted in any plan.

When the plan passes and the volume still fills up, the write fails as `write-failed`, the staged file is removed and nothing is published.

#### How the free space is read

On each platform, Iqleb looks for the volume of the output folder in a list of volumes. The list leaves some volumes out:

| Platform | How the volume is found | Volumes that the list leaves out |
|---|---|---|
| Linux | The listed mount point with the device number of the folder | nfs, nfs4, cifs and autofs; mounts under `/run` other than `/run/media` (GVFS and KIO file-manager mounts); read-only or kernel file systems such as squashfs and proc |
| macOS | The listed mount point with the device number of the folder | Volumes that are not local, and volumes hidden from Finder |
| Windows | The longest listed mount path that the folder starts with | Every drive that is not fixed or removable, such as a mapped network drive |

The free space is unknown in these cases:

- the volume reports no size;
- the folder cannot be resolved;
- on Linux and macOS, the folder is on a volume that is not in the list. A Btrfs subvolume that is not mounted by itself has its own device number, so it is unknown too;
- on Windows, the folder is on a drive that is not in the list.

An unknown answer never refuses a conversion.

On Windows, an unlisted volume that is mounted into a folder of a listed drive is read as that drive.

On Linux and macOS, several listed mounts can have the device number of the folder, as bind mounts do. Iqleb then reads the longest one above the folder. If none is above it, Iqleb reads the one that reports the most free bytes. A project quota can make such mounts report different amounts.

#### Conversions that run at the same time

The archive and video conversions that Iqleb runs at the same time, such as the jobs of one batch, reserve the bytes that they plan to write. A conversion that does not fit beside the others waits until reserved space is released, and then reads the free space again. It is refused with `archive-disk-space` when it still does not fit and nothing else holds a reservation.

A batch with parallel jobs therefore usually ends like one with `--jobs 1`. A smaller job can still overtake a waiting one and take the space that it waited for.

The reservations are counted together, not per volume, so a job can wait for one that writes to another volume. When a progress callback is active and none finishes for a quarter of a second, the waiting job stops waiting and is checked against the free space alone.

Video conversions use the same reservations and are refused with `video-disk-space`. When only the audio is written, the reservation covers the copied audio stream and not the decoded output.

Other programs are not seen. Conversions that a program starts directly through the library function `repack` reserve nothing.

### Implementation and tests

`ArchiveLimits` holds the limits. These constants are its defaults:

| Constant | Limit |
|---|---|
| `MAX_ENTRIES` | Entries |
| `MAX_TOTAL_BYTES` | Total uncompressed bytes |
| `MAX_ENTRY_BYTES` | Upper bound for the uncompressed bytes of one entry |
| `MAX_NAME_BYTES` | Name length |
| `MAX_HARDLINK_BYTES` | Hard-link copy |

- The limit for one entry comes from `expansion_ceiling` in `core/src/document_security`, which the OOXML check also uses.
- A reader describes its container with `ContainerInfo`, and marks an entry `backslash_separators` when its producer used `\` as the separator.
- A writer says in `WriterCaps::stores`, once the level is known, whether it stores bodies uncompressed.
- `available_space` takes the free bytes from the list of volumes of the `sysinfo` crate.

The tests are in `core/tests/archive_contract/`. `refusals.rs` pins every message in the two message tables above. `names.rs`, `containers.rs`, `limits.rs`, `memory.rs`, `entries.rs` and `options.rs` trigger each refusal through `repack`.

## Metadata

The writer of each format declares in `WriterCaps` what the format keeps: the time resolution and range, the Unix mode, the owner (uid and gid), extended attributes and symbolic links. The pipeline adjusts each entry to these limits before the writer sees it.

### What each format keeps

| Output | Time | Mode | uid, gid | Extended attributes | Links |
|---|---|---|---|---|---|
| ZIP | DOS time, two-second steps, 1980 to 2107 | Yes (Unix external attributes) | No | No | Yes (Unix mode) |
| TAR, TAR.GZ, TAR.ZST, TAR.XZ, TAR.BZ2 | Nanoseconds | Yes | Yes | Yes | Yes |
| 7z | 100 nanoseconds, 1601 to the year 60,000 | Yes (attribute high bits) | No | No | Yes |
| GZIP | Whole seconds, 1970 to 2106 | No | No | No | No |
| ZSTD, XZ, BZIP2, LZ4 | None | No | No | No | No |

A plain ustar header holds whole seconds, the mode, uid, gid and links, but no extended attributes. The TAR writer adds a pax header to an entry that needs one, for example for nanoseconds or extended attributes.

ZIP to TAR therefore keeps every stored time, where a [DOS time](formats-and-routes.md#dos-times) is taken as UTC. TAR to ZIP rounds times to two seconds and drops owners and extended attributes.

An entry with no time stays without one. A 7z leaves the time of such an entry unset. Any other format that has a time field stores a fixed time, never the current clock: 1 January 1980 in a ZIP, and 0 in a TAR or GZIP header.

### Metadata losses

The pipeline counts every change, and each kind of change has a note that is a loss:

| Field | When the target lacks it | Note |
|---|---|---|
| Modification time finer than the target holds | Rounded down to the step of the target: 100 nanoseconds, a whole second or an even second | `archive-times-rounded` |
| Modification time outside the target's range | Moved to the nearest end of the range | `archive-times-clamped` |
| Unix mode | Left out | `archive-modes-dropped` |
| uid and gid | Left out | `archive-owners-dropped` |
| Extended attributes | Left out | `archive-xattrs-dropped` |

The `archive-special-dropped` and `archive-hardlinks-copied` notes are losses too. The notes about [Windows names and letter case](#names-that-are-copied-and-reported) are not. [Archive notes](formats-and-routes.md#archive-notes) lists every note.

The option [`--fail-on-loss`](../../cli.md#fidelity-policy---fail-on-loss) (`ArchiveOptions::fail_on_loss` in the library) refuses a conversion with a loss as `archive-fidelity-loss`. The refusal comes after the entries are written to the staged file and before anything is published, because the losses of a streamed archive are known only at its end.

## Output

### Same bytes for the same input

The same input and options give the same bytes. Entries keep the source order and the source timestamps, and no field is random or taken from the clock.

### Staged file

The writer writes to a staged file next to the output. The file is renamed into place only after the last entry, so a failure, a refusal or a cancellation publishes nothing and leaves an existing output unchanged. On the command line, an existing output is replaced only with [`--overwrite`](../../cli.md#collision-handling). In the library, `OnExisting::Preserve` never replaces an existing output.

Before the staged file is created, Iqleb checks the output folder, the memory budget, the declared counts and sizes, and the free disk space.

### Compression level

The compression level, `--archive-level` on the command line, is the only encoding option. The [table of levels](formats-and-routes.md#zip-tar-and-targz) gives the range and the default of each output.

Repacking into the source's own format needs a level and is refused without one (`archive-same-format`), because the [product boundary](../../../architecture/product-boundaries.md#archive-fence) requires a meaningful encoding choice for same-format output.

### Cancellation and progress

Cancellation is checked before each entry, during each body chunk and before the commit.

Progress reports copied bytes at the start, at every MiB and at the end. `ArchiveProgress` holds the bytes done, the declared total when the container states one, and the entries done.

## Inspection

`iqleb inspect` describes an archive without converting it. It accepts ZIP, TAR, TAR.GZ, TAR.ZST, TAR.XZ, TAR.BZ2, GZIP, ZSTD, XZ, BZIP2, LZ4, 7z, CAB and ISO 9660 inputs, and the comic archives CBZ and CB7. In a comic archive, the entries that are not pages count too.

Inspection applies the entry-count limit, the limit on the total that a container declares, cancellation and the container refusals, except encryption, which it reports instead. It does not refuse names, because it writes nothing.

### Inspection fields

`inspect_archive` reads entry headers only and returns `ArchiveInspection`:

| Field | Meaning |
|---|---|
| `format` | The reader's format name. |
| `entries`, `files`, `directories`, `symlinks`, `hardlinks`, `special` | Counts by entry kind. |
| `declaredBytes` | Sum of the declared sizes of file and hard-link entries. |
| `compressedBytes` | Sum of compressed sizes, or none when an entry does not state one (TAR). |
| `methods` | The compression methods used, sorted. |
| `encrypted` | Any entry or the entry list is encrypted. An encrypted entry list lists no entries. |
| `topLevel` | The distinct first path components in source order, ignoring `.`, at most `MAX_TOP_LEVEL_NAMES` (64). |
| `topLevelTruncated` | The archive has more distinct first path components than `topLevel` can hold. |
| `topLevelEntries` | One row per name in `topLevel`; see [Top-level rows](#top-level-rows). |
| `singleRoot` | Every entry sits under one top-level folder: an entry of kind directory, or any entry with a further path component. |

### Top-level rows

The rows of `topLevelEntries` have the same order and the same bound as `topLevel`. The field is left out of the JSON when `topLevel` is empty. Each row holds:

| Field | Meaning |
|---|---|
| `name` | The top-level name. |
| `directory` | The name is an entry of kind directory or has entries below it. |
| `files` | The number of file entries at or below the name. |
| `bytes` | Their declared sizes, added as `declaredBytes` adds them, so a hard link counts. |

The rows are counted in the same single pass over the entry headers. When `topLevelTruncated` is false, the `files` of the rows add up to the archive's `files`, and their `bytes` to `declaredBytes`. When it is true, an entry under a name past the bound is counted in the totals and in no row.

### Single-file streams and TAR filters

A GZIP, ZSTD, XZ, BZIP2 or LZ4 file reports one file of the decoded size, its method (`deflate`, `zstd`, `xz`, `bzip2` or `lz4`) and the entry name as its only top-level name. Iqleb reads the file through once to learn that size.

A TAR filter reports its method as `zstd`, `xz` or `bzip2`.

### Inspection tests

`core/tests/archive_formats/top_level_entries.rs` checks that the top-level rows add up for a ZIP and a TAR.GZ, and that a TAR.GZ past the bound has no more rows than names. `core/tests/archive_contract/inspection.rs` checks the rows for the entry kinds.

## Hostile input, fuzzing and cross-tool checks

The archive readers and writers are tested against hostile and unusual input. ZIP, TAR, TAR.GZ, GZIP and the zstd, xz, bzip2 and lz4 formats, TAR filters included, share the corpus and the tests described here. A test file named without a folder in this section is in `core/tests/archive_formats/`.

7z, CAB and ISO keep their own fuzz targets, seeds and hostile tests:

| Format | Fuzz target | Hostile tests |
|---|---|---|
| 7z | `archive_sevenz` | `core/tests/archive_formats/sevenz_hostile.rs` |
| CAB | `cab_read` | `core/tests/cab_archive/hostile.rs` |
| ISO 9660 | `iso_read` | `core/tests/iso_archive/hostile.rs` |

A newly registered format adds its own.

Defects that hostile input exposes in any archive reader follow the [withheld-issue rules](../../../contributing/withheld-issues.md): classes and acceptance criteria are public, recipes and measurements are not.

### Fuzz targets and seeds

The targets are in `core/fuzz/fuzz_targets/` and their entries in `iqleb_core::fuzz`. Each target in this table runs `inspect` and converts the input to ZIP, TAR, TAR.GZ and 7z through the production entry. The seeds are in `core/fuzz/corpus/archive_*`.

| Target | Seeds |
|---|---|
| `archive_zip` | 36 |
| `archive_gzip` | 19 |
| `archive_tar` | 33 |
| `archive_targz` | 20 |
| `archive_zstd` | 20 |
| `archive_xz` | 17 |
| `archive_bzip2` | 13 |
| `archive_lz4` | 15 |
| `archive_tarzst` | 18 |
| `archive_tarxz` | 18 |
| `archive_tarbz2` | 18 |

The seeds are produced by builders in `core/tests/archive_formats/`: `corpus.rs` for ZIP, GZIP, TAR and TAR.GZ, and `codec_corpus.rs` for the zstd, xz, bzip2 and lz4 targets. `seeds()` in `corpus.rs` lists them all, and the encoders are in `codecs.rs`.

The builders also commit the expected outcome of each seed: `reads`, a refusal kind from [Limits and refusals](#limits-and-refusals), `read-failed` (a damaged or unsupported input) or `archive-multi-volume`. One test fails when a committed file differs from its builder, and another when an outcome changes.

The seeds replay in the normal test run through `core/tests/fuzz_conversions.rs` and `core/tests/malformed_inputs/fuzz_seeds.rs`. `cargo xtask fuzz-smoke` stages them like every other target. One more replay test converts every TAR filter seed that reads to each of the other two filters and back, and compares names and bodies.

### Defect classes

| Defect class | Covered by seeds and tests |
|---|---|
| Decompression-ratio bombs | See [Decompression bombs](#decompression-bombs). |
| Nesting | A nested archive is opaque payload copied unchanged: three levels deep in ZIP and TAR, and a TAR.GZ inside a TAR.GZ (`valid_nested_archive_payload`). |
| Central and local headers that disagree or overlap | Different names, a missing local header, an offset beyond the file, entries sharing data, an entry count or directory offset beyond the file. |
| Duplicate and colliding names | Duplicates after `.` and empty components, in a pax path override and across formats. Case collisions are reported (`name_policy.rs`). |
| Name tricks | See [Hostile names and links](#hostile-names-and-links). |
| Links | See [Hostile names and links](#hostile-names-and-links). |
| Oversized or inconsistent size fields | ZIP central sizes, ZIP64 fields, CRC, TAR octal, base-256 and pax sizes, extended-header and extended-attribute limits. |
| Sparse files | Both TAR sparse forms are refused. |
| Multi-member and extra-field abuse in gzip | Members split anywhere, thousands of empty and one-byte members, header fields at their limits, truncation, trailer damage, a gzip that holds no TAR. |
| Oversized dictionary and window declarations | See [Zstandard, xz, bzip2 and lz4 seeds](#zstandard-xz-bzip2-and-lz4-seeds). |

#### Decompression bombs

A deflate entry above its ratio ceiling is refused before its body (`limits.rs`, seed `ratio_beyond_ceiling`). The seeds also cover ZIP64 and sentinel sizes (`declared_total_beyond_limit`, `zip64_sizes_beyond_ceiling`), and a test covers a body longer than its header says.

A compressed TAR, including TAR.GZ, is held to an expansion guard on its decoded stream instead of a per-entry ratio.

#### Hostile names and links

One table of names is checked in ZIP, TAR, TAR.GZ and the three TAR filters, and through every TAR writer (`name_policy.rs`). It holds traversal, absolute, drive-letter, backslash, empty and repeated names. `name_policy.rs` tests a NUL byte in a ZIP name, and `limits.rs` tests over-long names. Traversal is also tested from a pax path and from a ustar prefix. A single-file stream is one entry named by its file, whatever its body holds.

Symbolic links to parents, to absolute paths, in chains and to themselves are carried and never followed. A hard link to nothing or to a later file is refused. A hard link to a hard link is copied as the first file's body.

#### Zstandard, xz, bzip2 and lz4 seeds

These seeds cover valid files, joined frames and streams, level and checksum variants, skippable frames, truncation, flipped bytes and trailing bytes. They also cover a decompression bomb: `archive-entry-ratio` for zstd, xz and bzip2, and `archive-total-limit` for the three TAR filters.

A zstd window or xz dictionary above the memory budget is refused before a decoder exists, in the first frame or stream and in a later one. A frame that needs a dictionary is refused. `core/tests/codec_archive/hostile.rs` and the seeds `zstd_window_bomb`, `xz_dictionary_bomb` and `zstd_needs_dictionary` cover these cases. See [Zstandard, XZ, BZIP2 and LZ4](formats-and-routes.md#zstandard-xz-bzip2-and-lz4-tar-filters-and-archives-of-one-file).

### Limit tests

`core/tests/archive_formats/limits.rs` tests the limits at the limit and one past it:

| Limit | Inputs |
|---|---|
| Entries, name length | ZIP, TAR, TAR.GZ and the TAR filters |
| Total bytes, per-entry bytes | The same inputs, and the zstd, xz, bzip2 and lz4 streams |
| Hard-link copy | TAR, TAR.GZ and the TAR filters |
| Memory for the decoder | The bzip2 and lz4 streams |

A stream has no entry count, names or hard links, so those limits do not apply to it. A memory budget of 1,024 bytes is refused for ZIP, TAR, TAR.GZ, the TAR filters and the four streams. The file also tests a real deflate bomb and a body that outruns its header.

### Bounded work

`core/tests/archive_work.rs` is a standalone target that checks that work grows no faster than the input. It runs 37 shapes at N and at 8N entries, frames or body size, and measures:

- the process's read counter, which counts the bytes that `read` returned;
- the peak memory and the copied bytes from the report.

Work at 8N must be at most 8 times the work at N plus a constant. For reads the factor is 9. The reads must also grow by at least half of what the input grows by, which no fixed read of the process, such as the mount table, can hide. The test does not see CPU work that reads nothing.

| Shapes | Number |
|---|---|
| ZIP, TAR and TAR.GZ inputs | 16 |
| The three TAR filters, as many files and as many frames or streams | 6 |
| The four single-file formats, as one file and as many frames or streams | 8 |
| The TAR filters and the single-file formats as targets | 7 |

Three of the sixteen ZIP, TAR and TAR.GZ shapes are seeded mixes of every entry kind, built like the `zip-reader` and `tar-reader-entries` mockdata families.

### Cancellation tests

`cancel_stages.rs` cancels at seven stages: the reader's entry and body, and the writer's begin, start of entry, body, end of entry and finish. Every run ends `cancelled`, publishes nothing and leaves no staging file. A second test runs the stages with an existing output, from ZIP to the four compressed TAR formats and from each single-file format to another one, and the output stays unchanged.

| Input | Targets |
|---|---|
| ZIP | ZIP, TAR, TAR.GZ, TAR.ZST, TAR.XZ, TAR.BZ2 |
| TAR.ZST, TAR.XZ, TAR.BZ2 | ZIP, TAR, TAR.ZST |
| ZSTD, XZ, BZIP2, LZ4 | ZIP, TAR and the other three single-file formats |

`core/tests/claim_sweep.rs` checks that the pipeline stages its output through the claim gate.

### Windows path semantics

`name_policy.rs` checks that these names give `archive-windows-names`:

- every reserved device name, `CON` to `LPT9` with the superscript forms, in any case, with extensions, in folders and with spaces before the extension;
- names with trailing dots and spaces;
- names with an illegal byte or a control byte.

Near misses such as `CONSOLE` and `COM10` give no note.

Long paths are carried unchanged and are not reported. A 255-byte component and a 1,500-component path below the name limit convert without a note.

### Round-trip properties

`core/tests/roundtrip_props/archives.rs` has two archive properties:

- random entry sets convert between ZIP, TAR, TAR.GZ, the three TAR filters and 7z, and the test compares names, kinds, bodies, link targets, modes and times;
- a random single file converts from each of the zstd, xz, bzip2 and lz4 formats to ZIP and TAR, and from ZIP and TAR to each of them, and the test compares its body.

### Cross-tool verification (development only)

`core/tests/archive_formats/cross_tool.rs` compares Iqleb with independent tools:

| What is checked | Tools |
|---|---|
| ZIP, TAR and TAR.GZ outputs made from a ZIP and a TAR fixture | `unzip -t` and `-Z1`; `tar -tf`, `-tvf` and `-xOf`; Python `zipfile` and `tarfile`, run with `-I` |
| ZIP, TAR and 7z outputs made from a ZIP fixture | `7z t`, `7z l` and `7z x -so`; `bsdtar -xOf` |
| The TAR.GZ output made from the same ZIP fixture | `7z t`; `7z l`, which lists the one gzip member; `gzip -t`; `bsdtar -xOf` |
| Every zstd, xz, bzip2 and lz4 output at levels 1 and 9 | `zstd -t`, `xz -t`, `bzip2 -t` and `lz4 -t`; `<tool> -dc` to read a single file back |
| Each TAR filter output at levels 1 and 9 | `tar --zstd`, `-J` and `-j` to list, read and extract |
| A TAR and a text file that each tool compressed at several levels | Iqleb reads them back |
| The CAB, ISO and GZIP fixtures | `cabextract -p`, `7z x -so` and `gzip -dc` |

The `7z` and `bsdtar` checks compare every ASCII-named body byte for byte with the source, and the `7z l -slt` listing of a 7z, ZIP or TAR output must name every ASCII-named file. Names that are not ASCII are left out of the comparisons, because `bsdtar` folds NFC and NFD names together and `7z` cannot match the Unicode ISO name.

Tools run with `LC_ALL=C.UTF-8`. A missing tool skips its test with a visible `skipped:` message, or fails it when `IQLEB_REQUIRE_CROSS_TOOLS` is set.

These tool versions listed, tested and extracted every output and fixture identically: GNU tar 1.35, Info-ZIP UnZip 6.00, p7zip 16.02 (the Linux port of 7-Zip), bsdtar 3.7, cabextract, GNU gzip and Python 3.13. The 7z test has also run with 7-Zip 23.01 (Ubuntu package `7zip`) and bsdtar 3.7.2. It has not run on Windows, because the file starts with `#![cfg(unix)]`.

### Public files compared with bsdtar

The conformance manifest holds no ZIP or TAR files, so public files are compared by hand. The comparison of 2026-12-24 used the 30 `.zip` and 38 `.tar` test files that Go 1.27.5 ships in `src/archive/zip/testdata` and `src/archive/tar/testdata` (BSD-3-Clause; not committed here). Files stored as Base64 or bzip2 beside them, several of them with entries of many gigabytes, were left out.

Each ZIP was converted to TAR and 7z, and each TAR to ZIP and 7z. `bsdtar` 3.7.2 listed the source and the output as mtree with the type, size, SHA-256 and link target of every entry, and the two lists were compared.

| Result of the 136 conversions | Conversions | Files |
|---|---|---|
| Every entry equal | 89 | |
| bsdtar reports the source as malformed; no file body to compare (`pax-path-hdr` has no entry, `pax-multi-hdrs` one symbolic link) | 4 | `pax-multi-hdrs`, `pax-path-hdr` |
| bsdtar cannot read the source; GNU tar lists the entry Iqleb wrote, but also reports a malformed header | 2 | `pax-nul-xattrs` |
| Hard link stored as a copy of its file, as the report says | 2 | `hardlink` |
| Iqleb and GNU tar 1.35 read a 14-byte file, bsdtar reads 2,176 bytes | 2 | `nil-uid` |
| Refused by Iqleb and by bsdtar | 14 | `issue10968`, `issue11169`, `issue12435`, `pax-bad-hdr-file`, `writer-big`, `test-badbase`, `test-baddirsz` |
| Refused by Iqleb by design: sparse files, repeated names, a NUL in a name, a malformed time, a name that is not Unicode in a 7z | 21 | `gnu-incremental`, `gnu-nil-sparse-*`, `pax-nil-sparse-*`, `sparse-formats`, `hdr-only`, `dupdir`, `pax-nul-path`, `pax-bad-mtime-file`, `gnu-not-utf8` |
| Converted; entry names compared with GNU tar 1.35 in a separate check | 2 | `pax-global-records` |

The entry names that Iqleb reads from `pax-global-records` and `pax-multi-hdrs` are the ones GNU tar 1.35 lists. `pax-global-records` has an extended header value left empty, which counts as no value. `pax-multi-hdrs` has several extended headers in a row, and only the last one applies.
