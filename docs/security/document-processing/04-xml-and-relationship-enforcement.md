# XML and relationship enforcement

This page describes the checks on the XML parts of a document package and on the
relationships between them. Every part that the `.docx`, `.pptx`, `.odt`, `.odp`
and `.epub` readers parse passes these checks first. An `.fb2` book is a single XML
document without relationships, so only the XML event checks apply to it.

## XML events

XML is read as bounded events. Depth, event count, attributes, bytes, text and
package totals are checked before retention.

| Construct | Result |
|---|---|
| XML declaration, predefined XML entities, valid numeric character references | allowed |
| DTD or DOCTYPE, custom entities, invalid references, oversized events | refused, except what EPUB and FB2 accept as described below; no custom entity resolver exists |
| Processing instructions | refused, except in `customXml/` parts and in EPUB and FB2 |

Document libraries such as SharePoint write `<?mso-contentType?>` in `customXml/`
parts. No reader opens those parts, and each instruction is bounded like any
other event.

EPUB and FB2 XML is read in an XHTML mode. It also accepts named XHTML entities,
DOCTYPE without an internal subset and processing instructions, and it does not
decode attribute values.

## DOCX entries that no reader opens

### Depth

In a DOCX, the depth limit applies to the parts that the reader always reads and
to the parts that a relationship names as the main document, styles, numbering, a
header, a footer, footnotes or endnotes. A part that the reader never opens is
not refused for its depth. The other limits apply to every `.xml` entry, as
described below.

### Entries that are not XML

A DOCX package may hold an `.xml` entry that is not XML, such as the AppleDouble
`__MACOSX/._document.xml` that macOS tools add when they re-zip a folder, or a
binary `customXml/item1.xml`. Every other `.xml` entry must have a balanced root
element.

The scan notes a missing root element and decides after the relationship graph is
known. The entry is exempt when no relationship chain from `_rels/.rels` reaches
it and it is not one of these:

- `[Content_Types].xml`
- a `.rels` part
- `docProps/core.xml`
- `word/document.xml`
- `word/styles.xml`
- `word/numbering.xml`

An AppleDouble file is an entry whose path starts with exactly `__MACOSX/` and
whose file name starts with `._`. It is exempt even when its name ends in `.rels`
or is `._[Content_Types].xml`, because it is never read as package structure.
`__MACOSX/[Content_Types].xml` and `__MACOSX/_rels/.rels` are not AppleDouble
files and keep the refusal. An AppleDouble file that a relationship chain reaches
keeps its refusal like any other reached entry.

### Entries that do not decode

The text decoding checks follow the same rule:

- When no relationship reaches the entry, bytes that are not UTF-8 stop the scan
  of that entry, as in an AppleDouble file or a PNG stored under a `.xml` name.
  The rest of the entry is still read and counted against the size, ratio and
  package limits, and the document converts.
- A reached entry keeps the `the XML is not valid UTF-8` refusal.
- The UTF-16 decoding checks (odd byte count, unpaired surrogate, a UTF-16 start
  without a byte-order mark) are treated the same way. Reading the rest of the
  entry continues past such a decoding error.

### What the exemption covers

The exemption covers the root-element and text decoding checks alone. The scan of
an unreferenced entry stops at its first byte that does not decode, so the checks
differ before and after that byte:

| Check | Applies to |
|---|---|
| DTD, DOCTYPE, entity and processing instruction refusals; event and text limits | the part of the entry before that byte |
| Size, ratio, package and entry-count limits; entry-name checks | every byte of every entry, because the rest of the entry is still read |

For example, `\x80` followed by a DOCTYPE with an entity converts when nothing
references the entry. The same DOCTYPE before the `\x80` is refused.

A part that a relationship reaches keeps every refusal except the depth refusal,
which follows the [depth rule](#depth) above. Its first decoding error is its
refusal. A package that has both a relationship cycle and an entry that does not
decode, reached or not, is refused with the message about the cycle.

"Reached" on this page means reached in the relationship graph that the cycle and
chain checks walk.

### Other packages

Only DOCX defers the root-element, decoding and depth checks. Other packages run
them immediately:

- PPTX, ODT and ODP: for every `.xml` and `.rels` entry.
- EPUB: for every `.xml`, `.opf`, `.ncx`, `.xhtml`, `.html` and `.htm` entry
  outside `__MACOSX/`.

The `.xlsx` and `.ods` readers do not use this scan.

## UTF-16 parts

An XML part may be UTF-8, or UTF-16 with a byte-order mark. The guard transcodes
UTF-16 to UTF-8 ahead of the XML byte count, so the 64 MiB part and 256 MiB
package limits apply to the decoded size. The declaration is rewritten to UTF-8
for the later readers. A part with an odd byte count, an unpaired surrogate, or
no byte-order mark (UTF-16 text starting `<`) is a `malformed` refusal that names
UTF-16.

The `.xlsx` and `.ods` readers do not use that guard, since calamine and the
streaming reader each open the package by path. A workbook with no UTF-16 part is
read from the original file. When any `.xml` or `.rels` part starts with a UTF-16
byte-order mark, or with `<` in UTF-16 and no mark, the reader first writes a
temporary UTF-8 copy of the package:

- The package is checked against the ZIP expansion limit before the copy is
  written.
- Each UTF-16 part streams through the same decoder. Its decoded size is held to
  the per-part expansion ceiling (500 times its compressed size, at least
  64 MiB). A part that decodes past it is refused as a decompression bomb.
- Every other part is copied unchanged.
- A malformed part is refused as invalid data that names the part and UTF-16.
- The copy is deleted when the reader finishes, and errors still name the
  original file.

## Relationships

Relationship parts additionally enforce unique IDs, counts, target length, safe
relative paths, existing internal targets and bounded reference chains. A
package-absolute target such as `/word/document.xml` resolves from the package
root. URI schemes, UNC and drive targets, and traversal out of the package are
refused.

No external target is ever resolved or fetched. `TargetMode="External"` is
refused, except in DOCX and PPTX as described below.

### External targets in DOCX

- A hyperlink keeps an inert `http`, `https` or simple `mailto` target as literal
  data. Inert means that Iqleb never opens it. A simple `mailto` has one address and
  no `/`, `?` or `#`.
- A same-document `#fragment` target (a `w:anchor` bookmark name, or a Markdown
  `#fragment`) is inert. It is kept without a note when it holds no
  whitespace, control character, markup delimiter or second `#`. The DOCX writer
  emits it as `w:anchor` and writes no bookmark.
- Any other hyperlink target is dropped, including a `file:` URL and a relative,
  drive or network-share (UNC) path, for a `w:hyperlink` relationship and a
  `HYPERLINK` field alike. The link text stays, with an `external-resource`
  note. The target is never resolved, so the document is not refused for it.
- An `attachedTemplate` relationship is ignored, because nothing opens the
  template.
- Every other external relationship, such as a linked picture, refuses the document
  with `external-resource`.

### External targets in PPTX

PPTX uses the DOCX rules for hyperlinks and attached templates: an inert `http`,
`https` or simple `mailto` target is kept, any other external hyperlink target is
dropped, and an external `attachedTemplate` relationship is ignored. Every other
external relationship in a deck, such as a remote image, a linked video or a
linked OLE object, refuses the deck with `external-resource`.

### Cycles

PresentationML links parts both ways by design. A master lists its layouts and
each layout points back to its master, and a slide and its notes page point at
each other. The PPTX check therefore accepts a relationship chain that returns to
a part already on it and stops walking there.

Each part is explored once, so a densely cross-linked package costs one visit per
part and relationship instead of one per path. The chain-depth limit applies to
the first path that reaches a part. The PPTX reader reads each master, layout and
theme once, whatever points at it.

Every other package is refused for a relationship cycle.

## Implementation

Iqleb uses `quick-xml` 0.42.0, both directly and through `calamine`, the library that
reads spreadsheets. That version contains the fixes for `RUSTSEC-2026-0194` and
`RUSTSEC-2026-0195`, so neither advisory needs a `deny.toml` exception. The
dependency graph, advisory reachability and recheck date are recorded in the
[dependency
strategy](../../architecture/decisions/document-format-feasibility/3-dependency-strategy.md#dependency-strategy).

The entry points are in `core/src/document_security/package.rs`, except
`validate_book_xml`, which is in `core/src/document_security/mod.rs`:

| Function | Used by |
|---|---|
| `validate_docx_ooxml` | DOCX; defers the root-element, decoding and depth checks as described above |
| `validate_presentation_ooxml` | PPTX; accepts back references and keeps the immediate checks |
| `validate_epub` | EPUB; uses the XHTML mode and keeps the immediate checks |
| `validate_book_xml` | FB2; checks one XML document in the XHTML mode |
| `validate_ooxml` | ODT and ODP, through `validate_odf`, and the `document_security` fuzz target; keeps the immediate checks |
