# Archive formats

This page lists the archive formats that Iqleb reads and writes, and links to the pages that describe them.

Archive conversion repacks the entries of one container into another. The one exception is a comic archive, which converts to PDF. Some formats can also be [repacked to the same format](#supported-archive-conversions).

Iqleb does not extract an archive to a folder, it does not add, remove or rename entries on request, and it does not handle passwords: an [encrypted archive](archives/entries-limits-and-testing.md#encrypted-and-unusual-containers) is refused.

For example, this command repacks a ZIP as a 7z:

```sh
iqleb convert photos.zip --to 7z
```

## Supported archive formats

| Format | Input | `--to` token | Tier | Details |
|---|---|---|---|---|
| ZIP | `.zip` | `zip` | Stable | [ZIP, TAR and TAR.GZ](archives/formats-and-routes.md#zip-tar-and-targz) |
| TAR | `.tar` | `tar` | Stable | [ZIP, TAR and TAR.GZ](archives/formats-and-routes.md#zip-tar-and-targz) |
| TAR.GZ | `.tar.gz`, `.tgz` | `tar.gz` | Stable | [ZIP, TAR and TAR.GZ](archives/formats-and-routes.md#zip-tar-and-targz) |
| TAR.ZST | `.tar.zst`, `.tar.zstd`, `.tzst` | `tar.zst` | Stable | [Zstandard, XZ, BZIP2 and LZ4](archives/formats-and-routes.md#zstandard-xz-bzip2-and-lz4-tar-filters-and-archives-of-one-file) |
| TAR.XZ | `.tar.xz`, `.txz` | `tar.xz` | Stable | [Zstandard, XZ, BZIP2 and LZ4](archives/formats-and-routes.md#zstandard-xz-bzip2-and-lz4-tar-filters-and-archives-of-one-file) |
| TAR.BZ2 | `.tar.bz2`, `.tbz2` | `tar.bz2` | Stable | [Zstandard, XZ, BZIP2 and LZ4](archives/formats-and-routes.md#zstandard-xz-bzip2-and-lz4-tar-filters-and-archives-of-one-file) |
| 7z | `.7z` | `7z` | Stable | [7z](archives/formats-and-routes.md#7z) |
| GZIP, one file | `.gz` | `gz` | Stable | [GZIP](archives/formats-and-routes.md#gzip-an-archive-of-one-file) |
| Zstandard, one file | `.zst`, `.zstd` | `zst` | Stable | [Zstandard, XZ, BZIP2 and LZ4](archives/formats-and-routes.md#zstandard-xz-bzip2-and-lz4-tar-filters-and-archives-of-one-file) |
| XZ, one file | `.xz` | `xz` | Stable | [Zstandard, XZ, BZIP2 and LZ4](archives/formats-and-routes.md#zstandard-xz-bzip2-and-lz4-tar-filters-and-archives-of-one-file) |
| BZIP2, one file | `.bz2` | `bz2` | Stable | [Zstandard, XZ, BZIP2 and LZ4](archives/formats-and-routes.md#zstandard-xz-bzip2-and-lz4-tar-filters-and-archives-of-one-file) |
| LZ4, one file | `.lz4` | `lz4` | Stable | [Zstandard, XZ, BZIP2 and LZ4](archives/formats-and-routes.md#zstandard-xz-bzip2-and-lz4-tar-filters-and-archives-of-one-file) |
| Windows cabinet (CAB) | `.cab` | Input only | Beta | [CAB and ISO 9660](archives/formats-and-routes.md#cab-and-iso-9660-inputs-only-beta) |
| ISO 9660 disc image | `.iso` | Input only | Beta | [CAB and ISO 9660](archives/formats-and-routes.md#cab-and-iso-9660-inputs-only-beta) |
| Comic archives (CBZ, CB7) | `.cbz`, `.cb7` | Input only | Stable | [Comic archives to PDF](archives/formats-and-routes.md#comic-archives-to-pdf) |

The tier is set for each conversion. [Beta routes](../beta-routes.md) explains the beta tier.

A plain `.gz`, `.zst`, `.zstd`, `.xz`, `.bz2` or `.lz4` is an archive of one file. A compressed table such as `data.csv.gz` can also be read as a table. The file name and the target decide which it is: see the rule for [GZIP](archives/formats-and-routes.md#which-gz-is-an-archive) and for [Zstandard, XZ, BZIP2 and LZ4](archives/formats-and-routes.md#which-zstandard-xz-bzip2-or-lz4-name-is-an-archive). A `.lz4` is never read as a table.

## Supported archive conversions

An archive output format is one that has a `--to` token in the [table of formats](#supported-archive-formats).

| From | To |
|---|---|
| ZIP, 7z | Every archive output format, including the format itself |
| TAR | Every archive output format, except TAR, which has no compression level to change |
| TAR.GZ, TAR.ZST, TAR.XZ, TAR.BZ2 | ZIP, TAR, TAR.GZ, TAR.ZST, TAR.XZ, TAR.BZ2 and 7z, including the format itself |
| GZIP, Zstandard, XZ, BZIP2, LZ4 (one file) | ZIP, TAR and 7z |
| CAB, ISO 9660 (beta) | ZIP, TAR, TAR.GZ and 7z |
| CBZ, CB7 | PDF |

A one-file output (GZIP, Zstandard, XZ, BZIP2 or LZ4) needs an archive with exactly one entry, which must be a regular file. A folder counts as an entry, but the metadata that macOS adds does not. See [Writing GZIP](archives/formats-and-routes.md#writing-gzip).

The option `--archive-level` sets the compression level. The [table of levels](archives/formats-and-routes.md#zip-tar-and-targz) gives the range and the default of each output. TAR and LZ4 have no level.

A conversion to the format of the input needs `--archive-level`, and is refused without it. See [Compression level](archives/entries-limits-and-testing.md#compression-level).

## Topic guides

| Guide | Covers |
|---|---|
| [Archive formats and routes](archives/formats-and-routes.md) | ZIP, TAR, GZIP, Zstandard, XZ, BZIP2, LZ4, CAB, ISO 9660, 7z, comic archives to PDF, repacking and level ranges |
| [Archive entries, names, limits and testing](archives/entries-limits-and-testing.md) | The entry model, the policy for path names, refusals for encrypted and unusual containers, resource limits, the metadata that each target keeps, output rules, inspection and checks against other tools |

## RAR is not read

Iqleb does not read or write RAR, which includes the comic archive `.cbr`. [Formats Iqleb does not convert](unsupported-and-beta.md) gives the reason.

## Scope of archive conversion

The [archive fence](../../architecture/product-boundaries.md#archive-fence) states what archive conversion may and may not do. [New families and cross-family routes](../../architecture/decisions/product-boundary-families-and-routes.md) records the decision behind it.

## Implementation and tests

The archive engine is in `core/src/archive/`. The conversion of comic archives to PDF is in `core/src/comic.rs`, `core/src/comic/` and `core/src/convert/comic.rs`. The routes and their tiers are declared in `core-formats/src/archive.rs`. The topic guides name the tests of each format, and [Hostile input, fuzzing and cross-tool checks](archives/entries-limits-and-testing.md#hostile-input-fuzzing-and-cross-tool-checks) describes the shared ones.
