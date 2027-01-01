# Pinned limits

This page lists the default limits for document packages, XML and PDF. The
[Markdown](05-markdown-adapter-enforcement.md),
[HTML](12-html-reader-enforcement.md) and [mail](13-mail-reader-enforcement.md)
readers have their own tables, and some of those limits are higher, such as the HTML
nesting depth of 256.

The defaults are policy, not suggestions from a parser library. An adapter covered
here may choose a smaller limit for its job. Raising a limit requires a separate
security review and new regression tests at and past the limit.

| Surface | Default limit |
|---|---:|
| Expansion ratio | 500×; up to 64 MiB of output is allowed whatever the ratio |
| Structural/reference depth | 32 |
| PDF array and dictionary nesting | 64 |
| Compressed package input (OOXML, ODT, ODP, EPUB, zipped FB2) | 512 MiB |
| ZIP entries | 10,000 |
| ZIP expanded total | 2 GiB |
| One expanded ZIP entry | 256 MiB |
| ZIP entry name / components | 1,024 bytes / 32 components / 255 bytes each |
| Nested packages | refused, except a workbook that a chart embeds |
| One XML part / all XML parts | 64 MiB / 256 MiB |
| XML decoded text / one text event | 64 MiB / 8 MiB |
| XML events / attributes on one element | 1,000,000 / 128 |
| Relationships per part / package | 4,096 / 65,536 |
| Relationship target / chain | 2,048 bytes / 32 links |
| Raw PDF input | 512 MiB |
| PDF objects (top-level and inside object streams) / pages | 250,000 / 10,000 |
| PDF collected ruling-line segments per page (excess dropped, never refused; see the [PDF path collector](../../engineering/pdf-path-collector.md)) | 4,096 |
| PDF compressed cross-reference entries (type 2, summed over all cross-reference streams) / `/Index` pairs / `/W` fields | 250,000 / 250,000 / 3 |
| PDF object stream header | `/N` × 4 ≤ `/First` + 1: the header must be long enough to list the `/N` objects it declares |
| One object inside a PDF object stream | 256 KiB |
| PDF retained parser bytes | 512 MiB |
| One / all decoded PDF streams | 256 MiB / 1 GiB, also under the 500×/64 MiB rule |
| One decoded PDF object stream | 16 MiB (a sixteenth of the per-stream limit; the 500×/64 MiB rule cannot bind below it) |
| All decoded PDF object streams | 8 × file length + 1 MiB, at most 32 MiB |
| PDF reference traversals / chain | 1,000,000 / 32 links with cycle detection |
| PDF decoded strings/text | 64 MiB |
| PDF content tokens per page / one literal string | 200,000 / 4,096 bytes |
| PDF content-stream bytes interpreted across all pages | 128 MiB |

## Why these values

- The 500× ratio and the 64 MiB allowance match the
  [limit for compressed text input](../security.md#compression-ratio-ceiling-sec-1),
  such as `.csv.gz`.
- Depth 32 matches the depth to which Iqleb keeps
  [nested data](../../reference/formats/tabular/json.md#nested-structures), such as
  JSON objects.
- The package and PDF hard caps are deliberately below the 32 GiB that an `.xlsx`
  file may expand to when it is read row by row. A rich-document parser retains graphs, strings, styles
  and media metadata that a row-streaming reader does not.

## PDF nesting

PDF arrays and dictionaries may nest deeper than 32, to 64 levels below the page
dictionary. The depth of a value is the number of arrays and dictionaries around it
below that dictionary, and it may be at most 64. So a 65th nested array or dictionary
is accepted only when it is empty. A value inside it has depth 65 and is refused with
`dictionary nesting is 65, above the 64 limit`.

## DOCX pictures

DOCX input keeps its picture bytes only for a target that writes them:

- For every target except Markdown and plain text, such as HTML, EPUB or ODT, the reader
  reads every referenced picture once and refuses past 64 MiB of retained embedded
  media (`limit-exceeded` at `docx-model`).
- Markdown and plain-text output never use the bytes. The reader keeps each
  picture's reference, media type, alt text and description, skips its bytes and
  charges no media budget.

The package limits above still apply to every target. A ZIP whose declared
expansion is far above its compressed size is refused at the package preflight
whatever the output.

## Helper processes

A local helper other than an add-on would take these limits. No code enforces them,
because [add-on processes](../security.md#add-on-processes) are the only helpers Iqleb
starts, and they have their own limits.

| Helper resource | Limit |
|---|---:|
| Standard output / standard error | 1 MiB each |
| Output / resident memory | 2 GiB / 2 GiB |
| Wall / CPU time | 120 seconds each |
| Child processes | 16 |
