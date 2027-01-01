# HTML reader enforcement

The HTML reader is an in-process text adapter for `.html` and `.htm` inputs, like
the [Markdown adapter](05-markdown-adapter-enforcement.md). No package, process,
network or renderer is involved. The parser, `html5ever`, hands each element and text
run to Iqleb's own code, the tree sink, which stores the page tree. The limits on the
tree are therefore enforced while it is built, not afterward.

| HTML surface | Limit | Refusal |
|---|---:|---|
| Raw input | 64 MiB | `limit-exceeded`, before any byte is parsed |
| Nodes (elements, text runs, comments and template contents) | 500,000 | `limit-exceeded`, `node count` |
| Attributes of one tag, checked after each piece of at most 4 KiB; a tag that ends within its last piece may hold more | 1,024 | `limit-exceeded`, `attributes of one tag` |
| Different element names | 1,000 | `limit-exceeded`, `element names` |
| Formatting steps: an upper bound on the work the parser does to keep formatting open across elements | 1,000,000,000 | `limit-exceeded`, `formatting steps` |
| Element nesting depth, after the parser's own repairs and through `<template>` contents | 256 | `limit-exceeded`, `nesting depth` |
| Text of all text nodes | 8 MiB | `limit-exceeded`, `text bytes` |
| Attribute values kept, in total | 32 MiB | `limit-exceeded`, `attribute bytes` |
| One attribute value (16 MiB for `src`, a data URI) | 64 KiB | the attribute is dropped and counted (`oversized attributes`) |
| Table cells, counting the empty cells that spans and short rows add | 250,000 | `limit-exceeded`, `table cells` |
| `colspan` and `rowspan` | clamped to 1,000 | none; the table-cell limit bounds the product |
| Embedded images / their total bytes | 1,000 / 64 MiB | further images are dropped and counted |
| Link targets and titles, added up over every text run that carries a link | 64 MiB | `limit-exceeded`, `link bytes` |
| One link target | 2,048 bytes | the link is dropped and counted |
| Metadata strings | 2,048 bytes each | truncated |
| Structured diagnostics | one per construct | none; the set is fixed |

## How the limits hold

### Bounded steps

The decoded text is fed to the parser in 64 KiB steps. After each step, and after
each tag or 4 KiB within it, the budget of the tree sink is checked. A page that is
deeper or larger than a limit therefore stops within one step instead of building
the whole tree, and a step cannot add more nodes than it has bytes. Cancellation is
checked once for each 64 KiB step.

### Attributes of one tag

A layer between the text and the parser feeds the parser piece by piece and follows
the tag syntax to count the attributes of the tag that the parser is in. Words in
text, scripts, comments, CDATA sections and quoted values are not attributes.

### Flat storage

Nodes live in one arena and refer to each other by index, so dropping a deep tree
does not recurse. The walk that builds the document recurses only to the depth
limit.

### Only what is read is kept

The sink keeps only the attributes that the reader uses:

- `href`, `src`, `alt`, `title`, `dir`, `lang`, `colspan`, `rowspan`, `start`,
  `reversed`, `type`, `value`, `name` and `content`;
- `linethickness`, `open`, `close` and `separators`, for formulas.

It counts event handler attributes without keeping them. `<template>` contents sit
in a node that is never attached to the page.

### Decoding before parsing

A byte-order mark and the 1,024-byte `<meta>` pre-scan decide the encoding. The
decoder replaces invalid bytes and never fails after the encoding is chosen. A
declared encoding that the reader knows of but does not decode is refused by name
instead of guessed. An unknown label is ignored, as in the HTML specification.

### No resource is opened

The reader has no network, file or process API. Link targets and image sources are
text. Only a well-formed base64 `data:image/png` or `data:image/jpeg` image with a
valid header can be kept. Iqleb decodes the base64 and reads the image size from the
header; it does not decode the pixels.

### No state survives a refusal

The read finishes before the destination is staged, so a refused page leaves an
existing output and the source untouched.

## Implementation and tests

- The tokenizer and tree builder come from `html5ever` 0.40.1, adopted under the
  [dependency rule](../../engineering/dependency-policy.md#choosing-a-dependency).
- `core/src/rich_content/html/pages.rs` is the layer that counts attributes.
  `core/src/rich_content/html/work_tests.rs` checks on seeded pages that a page is
  refused exactly when the parser itself builds a tag over the limit.
- `core/tests/html_conversion/inert.rs` converts a page whose every resource points
  at a local listening socket and checks that nothing connects. It also checks that
  the DOCX package carries no script, handler or target of a dropped link.
- `core/fuzz/fuzz_targets/html_import.rs` drives the whole HTML-to-DOCX conversion
  over arbitrary bytes. It is seeded from the fixtures in `core/tests/fixtures/html/`
  plus hostile cases: deep nesting, span explosions, raw-text states, entities,
  damaged data images, UTF-16 and invalid UTF-8.
