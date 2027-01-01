# OOXML package enforcement

This page describes the checks on the ZIP package before and while its entries
are read. DOCX, PPTX, ODT, ODP and EPUB packages pass them, with the one difference
for EPUB scripts named below.

- A zipped FB2 book passes them too. Only its single `.fb2` entry is read, up to
  64 MiB.
- `.xlsx` and `.ods` workbooks do not use these checks. See
  [workbook limits and refusals](../../reference/formats/tabular/workbook-limits.md).

## Central directory

The strict preflight reads the central directory before it constructs a
`ZipArchive`. It checks classic ZIP and ZIP64 record counts, offsets, sizes and
exact directory consumption with checked arithmetic. It refuses malformed or
truncated directories instead of passing them to a parser.

## Refused entries

An entry is refused before extraction when it:

- is encrypted or duplicated;
- uses an unsupported compression method;
- exceeds its declared or ratio limit;
- has an unsafe name: an absolute, rooted, UNC, drive-prefixed,
  backslash-containing, NUL-containing, empty, `.` or `..` path, or a name over
  the component limits;
- is a macro, ActiveX or other executable content;
- is an embedded or nested package.

There are two exceptions:

- An `.xlsx` workbook in an `embeddings` folder, targeted only by chart parts'
  `package` relationships, holds those charts' data. It is never opened, and the
  reader reports the chart itself as omitted. Any other referrer, or none,
  refuses the package as active content.
- An EPUB may hold `.js` entries. They are never run.

A change that makes Iqleb read a nested package must set an explicit nesting limit.
It may not extract one silently.

## Local headers and decoded bytes

Central-directory declarations are only the first layer. Each entry's local
header must repeat the central name, flags, compression method, CRC-32 and
sizes.

General-purpose flag bit 3 relaxes this. A streaming writer, such as Apache POI,
Java's `ZipOutputStream`, Go's `archive/zip`, or Python's `zipfile` writing to an
unseekable stream, sets the bit and leaves the local CRC-32 and sizes as
placeholders. For such an entry only the name, flags and method are compared.

The data descriptor that may follow the data of such an entry is not read. Every
entry is read through the central directory, and some writers set bit 3 without
writing a descriptor, such as the Rust `zip` crate's stream writer for directory
and raw-copied entries.

Entry reads use a decoded-byte wrapper. It enforces the per-entry, aggregate and
expansion limits against the bytes actually produced, with cancellation and
deadline checkpoints throughout. Decoded bytes must match the central size and
CRC-32. A declaration that disagrees with its local header or decoded output is
a malformed-input refusal.

## Extraction advisories

No package is ever extracted to disk. The `zip` 9 line fixes the extraction
advisories `RUSTSEC-2026-0367`, `-0368` and `-0369`, so `deny.toml` carries no
exception for them. The resolved graph is recorded in the
[dependency strategy](../../architecture/decisions/document-format-feasibility/3-dependency-strategy.md#dependency-strategy).
