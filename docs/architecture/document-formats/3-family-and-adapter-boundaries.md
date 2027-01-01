# Family and adapter boundaries

This page describes how content flows through the document and presentation
adapters, and the rules that keep formats and backends separate.

The intended flow is:

```text
local bytes
  -> shared hostile-input and cancellation boundary
  -> format adapter (parser, writer, or renderer)
  -> backend-neutral document/presentation model + diagnostics
  -> explicitly supported output adapter
  -> validated temporary output
  -> atomic commit
```

The direct Markdown APIs (`read_markdown`, `read_markdown_bytes` and
`write_markdown`) remain in-memory: they apply their own UTF-8, structure, link,
and size budgets and neither create staged files nor commit a destination.

The product routes commit a file:

- Markdown to DOCX reads a bounded local file through the Markdown reader and
  hands the canonical model to the DOCX writer. The writer's private staging,
  package validation, reopening by the DOCX reader, and atomic commit apply to
  the output.
- Markdown to plain text writes a bounded plain-text projection to a staged
  sibling `.txt` file and atomically commits it. It is selected as `plain-text`,
  never `txt`, since a `.txt` name alone does not say whether it holds a table or
  prose.

The plain-text projection follows these rules:

- Headings and flow paragraphs are joined with one blank line.
- Table rows use one LF and ` | ` cell separators, and cell paragraphs use ` / `.
- Code-block line breaks remain LF, and CRLF/CR normalize to LF.
- Non-empty output ends in one LF, and an empty document is empty.
- The deliberate flattening emits a structured formatting-loss warning.

The following invariants prevent long-term coupling:

- The canonical model describes Iqleb's supported semantics, not one crate's
  object graph and not the complete OOXML, ODF, or PDF specifications.
- Parsing, semantic conversion, writing, and rendering are separate adapter
  responsibilities. A renderer is never placed on the default semantic path.
- Document and Presentation are distinct families. Conversions are offered
  only for directions with an implemented mapping; family membership alone
  does not imply an all-to-all matrix.
- A page or slide raster fallback is an explicit model item with a diagnostic,
  not an undeclared switch to the Image family.
- A format is not added to `core-formats` until a usable vertical slice has its
  safety limits, diagnostics, command-line and desktop behavior, fixtures, and exact tests. An
  input-only format may be registered as input-only; placeholder targets are
  forbidden.
- Unknown extension, unsupported direction, and missing-backend cases fail
  through the normal typed error path. They must not be guessed from file
  contents or delegated to an arbitrary application.
