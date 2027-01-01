# Decision

This page records how Iqleb models documents and presentations, and what the
DOCX and Markdown readers and writers and the reading preview do and do not
cover.

Iqleb has two offline-only rich-content families:

- Document: local files such as `.docx`, `.pdf`, `.md`, and `.markdown`
  (every registered input is in the [format registry](../../../core-formats/src/)).
  DOCX and Markdown are reflowable semantic documents. PDF is a fixed-page
  representation whose semantic reading order may be incomplete or ambiguous.
- Presentation: local `.pptx` and `.odp` files. Both are fixed-canvas slide
  packages, but they use different standards and cannot share a parser merely
  because their product purpose is similar.

These families cross into others only on the approved
[cross-family routes](../product-boundaries.md#cross-family-routes). They also
do not use Arrow `RecordBatch` as an intermediate representation, except that the
tables of a PDF become record batches on the way to a tabular format.

Both families use the backend-neutral
[`rich_content`](../../../core/src/rich_content/mod.rs) model and its structured
diagnostics, which cover the subset that Iqleb can preserve honestly.
Format-specific parser, writer, renderer, and process types stay behind
adapters, so a backend can be replaced without changing the public model or
every caller. The model registers no extension or conversion target by itself.

The default quality contract is semantic and editable, not visual identity.
Pixel-faithful rendering is a separate capability with its own backend,
packaging, security, and quality gates. Neither profile may be silently
substituted for the other.

## DOCX reader

The DOCX reader is an in-process, backend-neutral adapter over the package and
XML safety layer that the document readers share. It reads local ZIP parts
without extraction and resolves only local package relationships. The source
handle is read-only, and no sidecar or network is used.

It retains:

- paragraphs, runs and basic styles, and headings;
- lists, and simple rectangular tables;
- embedded image bytes;
- bookmarks, and safe inert `http`/`https`/`mailto` and same-document `#fragment` links;
- headers, footers, and sections;
- metadata, Unicode, and right-to-left direction.

Other link targets are dropped with a warning while their text stays.

Unsupported OOXML constructs produce deterministic structured warnings.
Malformed, unsafe, external-resource, cancellation, and budget failures refuse
before any output surface is committed. Inspection exposes bounded counts, a
text preview, and warnings only.

The outputs of a DOCX source are the `DOCX_ROW` of
`core-formats/src/matrix.rs`. Plain text is written by the shared plain-text
writer, not by the DOCX writer, and only when the user selects `plain-text`.

The [Word section of the documents reference](../../reference/formats/documents/word-markdown-and-markup.md)
describes the behavior in full. The sections below record the reasons for it.

### Footnotes and endnotes

The model has no concept for footnotes and endnotes, so the reader flattens
them, as the Markdown reader flattens `[^1]`:

- Each reference becomes a `[n]` mark in the run text, numbered in order of
  first reference, with a hard cap of 10,000 distinct notes.
- The referenced note bodies follow the last section, each starting with its
  mark.
- A reference with no note warns.

A footnote concept in the model would replace this flattening.

### Hyperlinks with a relationship and an anchor

A `w:hyperlink` carrying both `r:id` and `w:anchor` resolves to one target:
the relationship's external target with `#<anchor>` appended. Word encodes an
external URL fragment exactly that way, with the base URL in the relationship
and the fragment in `w:anchor`, so discarding the anchor would silently change
the destination.

This combination is a deliberate Iqleb policy rather than a format requirement.
The OOXML `hyperlink` attribute definitions state that `r:id` supersedes
`w:anchor`
([MS-OI29500 §3.1.3.1.3](https://learn.microsoft.com/en-us/openspecs/office_standards/ms-oi29500/cc9e4bbd-134f-4d35-b2c7-95fde8c633a7)),
which would equally permit dropping the anchor.

Iqleb drops the anchor only when it cannot be appended safely: when the resolved
target already carries a fragment, or the anchor contains whitespace, control
characters, or `#`. A `w:anchor` without `r:id` reads as the internal
`#<anchor>` bookmark target, and an empty `w:anchor` is malformed.

### Characters stored as elements

Word stores some characters as elements rather than text, and the reader keeps
their text:

| Element | Read as |
|---|---|
| `w:noBreakHyphen` | U+2011 NON-BREAKING HYPHEN |
| `w:cr` | a line break, like `w:br` |
| `w:sym` in the Symbol or Wingdings font | the Unicode character for its code, read with or without Word's 0xF000 private-use offset |
| `w:sym` in any other font, or with a code outside the range of those two tables | the Unicode code point that `w:char` names |

- The Symbol table follows Adobe's Symbol encoding
  ([`symbol.txt`](https://www.unicode.org/Public/MAPPINGS/VENDORS/ADOBE/symbol.txt)),
  except that the bracket, integral, and arrow pieces and the serif and
  sans-serif ®, ©, and ™ it assigns to private-use code points take their
  standard Unicode characters.
- The Wingdings table follows the Unicode 7.0 Wingdings mappings, cross-checked
  against mammoth's `dingbat-to-unicode`, calibre, and pandoc.
- A code is omitted with an `unsupported-content` warning when the table of its
  font has no entry for it, when it is a private-use code in any other font, or
  when it is not a valid Unicode character or is a control character. The
  warning's construct names the font and the code, such as
  `sym: Wingdings 2 F050`, because a private-use code point is meaningless
  without its font.

`mc:AlternateContent` inside a run is read through its `mc:Fallback`. Markup
Compatibility selects the fallback because the reader understands none of the
namespaces a `mc:Choice` requires, with one exception: a choice that requires
`wpg` (a drawing group) is read, so the pictures of a group are kept. A fallback
that holds `w:pict` reports `pict`, and alternate content with neither a
fallback nor a `wpg` choice is reported as omitted.

`w:bookmarkStart`, `w:bookmarkEnd`, `w:proofErr`, `w:lastRenderedPageBreak`, and
`w:softHyphen` hold no text, so the body, paragraph, and run parsers skip them
without a warning, and a long document's markers never count toward the
1,024-warning limit. The optional hyphen is dropped rather than kept as U+00AD
because Word shows it only where it breaks a line, while an invisible soft
hyphen in Markdown or plain text would split the word for search and comparison.

### Lists

A paragraph is a list item when a nonzero `w:numId` in `w:numPr` numbers it. The
`w:numId` can be set on the paragraph, on its paragraph style, or on a style that
style is based on. The nearest `w:numId` wins, and 0 removes the numbering.

- A paragraph without a `w:pStyle`, or whose `w:pStyle` names no paragraph style
  that `styles.xml` defines, takes the default paragraph style, the last one
  marked `w:default`.
- Numbering in `w:docDefaults` is not read.
- Style numbering is resolved along `w:basedOn` chains visiting each style once
  however long the chains are. A chain that loops back on itself before reaching
  a `w:numId` counts as unnumbered.
- Tracked `w:pPrChange` properties in a style are ignored, for numbering and
  outline levels alike, because they hold the formatting from before the change.

The reader resolves the numbering through `numbering.xml`, and the output
carries the marker that Word shows: `1.` or `-` in Markdown, and `1.` or `•` in
plain text.

Numbering the reader cannot render stays a plain paragraph and reports one
`list` warning for each part that holds one, a list item in a table cell
included:

- picture bullets;
- `w:isLgl`;
- a number format it does not support, a level that shows no marker included;
- `w:numStyleLink`;
- a `w:numId` that no numbering definition backs.

[Reading DOCX](../../reference/formats/documents/docx-reading.md#lists) lists the
supported number formats and levels.

### Tables

Every table is kept as a rectangular grid:

- A `w:gridSpan` greater than 1 is followed by one fewer empty cells than its
  value. A value of 1 is no merge, and a value above 63 is read as 63.
- `w:vMerge` and `w:hMerge` cells keep their own text.
- Columns skipped by `w:gridBefore` become empty cells on the left, and columns
  skipped by `w:gridAfter` become empty cells on the right.
- A row shorter than the widest row is padded with empty cells on the right.

Each table with a merged cell, a skipped column or a padded row raises one
`merged or irregular table` warning with action `flattened`.

A picture, page break or section break in a cell is omitted, and a nested table
is omitted with its own warning, while the cell's other text stays. Markdown
output joins a cell's paragraphs with a space and notes
`multiple cell paragraphs` as normalized. Plain text joins them with ` / `.

### Warning limit

The reader records each warning once however often a part repeats it, so the
1,024-warning limit counts distinct warnings rather than occurrences. A citation
manager inserts every citation as a complex field, and Track Changes marks every
edit, so a long document can hold thousands of `w:fldChar`, `w:instrText`,
`w:ins`, and `w:del` elements. In each part, `fldChar` and `instrText` report one
warning each, and all tracked changes share one `tracked changes` warning.

The limit refuses a document only when it would report more than 1,024 distinct
warnings, such as that many different `sym` font and code pairs.

The reader keeps its warnings sorted in report order, by part, object, code,
construct, and message, and finds a repeat by binary search. A file that repeats
one of 1,024 distinct warnings a million times therefore costs about ten
comparisons per repeat rather than a scan of the list. That key is a warning's
identity: each warning's message determines its action and fidelity impact, so a
new kind of warning needs a message of its own.

## DOCX writer

The DOCX writer, the engine-level `write_docx` adapter, writes only a validated
`Document` model. It is the destination of every row in `core-formats/src/matrix.rs` that lists Docx.

Before any destination is touched, it refuses:

- invalid model diagnostics, and XML-invalid text;
- non-rectangular or empty tables;
- unsafe links;
- an entry of the model's media map or header/footer map that no section uses;
- unsupported media;
- model states whose metadata cannot round-trip.

It emits a fixed, Transitional OOXML part order with fixed ZIP timestamps and
generated internal part names and relationship IDs. The package holds:

- styles, list numbering, and basic run and paragraph properties;
- local PNG/JPEG image parts;
- inert `http`/`https`/simple `mailto` and same-document `#fragment` links
  (written as `w:anchor`, no bookmark);
- headers/footers and section breaks.

The completed private-stage package is preflighted and reopened by the DOCX
reader, and only then copied to Iqleb's same-directory atomic destination path.

The writer preserves semantic content, not Word rendering. It claims none of
these: identical pagination, line metrics, font substitution, field evaluation,
layout, tracked changes, comments, footnotes/endnotes, equations, macros/OLE,
floating drawings, merged/nested tables, or arbitrary media formats.

PDF and Markdown sources reach DOCX by composing their own reader with this
writer. The product adapters carry their structured diagnostics and refusals
without another backend. PDF additionally carries cancellation and stage/page
progress.

## Markdown reader and writer

The engine exposes backend-neutral `read_markdown`, `read_markdown_bytes`, and
`write_markdown` APIs over the canonical `Document` model. The supported
semantic subset is:

- flow paragraphs, and ATX or setext headings H1-H6;
- emphasis, strong text, strikethrough, and inline code spans;
- bullet and numbered lists;
- safe inert links;
- simple rectangular GFM tables;
- Unicode/RTL text;
- the exact standalone `<!-- iqleb:page-break -->` marker.

Code spans use the portable run-style name `code` because the canonical model
does not have a dedicated inline-code flag. The table header is retained as model
row zero. Source alignment is reported because `SimpleTable` cannot represent it.

Code in a Markdown fenced or indented block reads as one `code` run whose text
keeps its line endings. The writer closes the loop: a paragraph written entirely
in code-styled runs with a line break is written as a fenced code block whose
fence is longer than any backtick run in the code, so lines and indentation
survive. Single-line code, code mixed with plain runs, table cells and headings
stay inline code spans, whose line endings become spaces with a warning, because
CommonMark has no line break inside a span and a GFM table cannot hold a fenced
block.

The deterministic writer emits ATX headings, GFM tables, LF line endings, and
one trailing newline. A normal thematic break such as `---` is unsupported and
diagnosed; it is never reinterpreted as a page break. Unsupported CommonMark or
GFM nodes and unrepresentable model state produce structured diagnostics or a
typed refusal instead of disappearing silently. Links remain inert data and are
never resolved or fetched.

The public format matrix registers the reader for local `.md` and `.markdown`
inputs and lists its targets in `MARKDOWN_ROW` of `core-formats/src/matrix.rs`.
Markdown to Markdown is refused as already in that format, and there is no
Markdown-to-PDF.

Markdown also converts to a bounded plain-text projection of the same model. It
is selected as `plain-text`, never `txt`, since a `.txt` name alone does not say
whether it holds a table or prose. That target does not select the plain-text
document reader, which follows the content and target rules of
[plain text document ingestion](../../reference/formats/documents/word-markdown-and-markup.md#plain-text-document-ingestion-txt).

## Markdown to PDF

PDF is not an output of Markdown. The
[Markdown-to-PDF decision](../decisions/markdown-pdf-decision.md) defers it and
lists the layout, resource, font and extraction gates a future semantic PDF
profile must pass before registration.

## Structured reading preview

Inspection of every document input (see `core/src/inspect/document.rs`) also
builds a bounded list of preview blocks from the canonical model the reader
already produced, so the desktop app can show a reading view with real
headings and paragraphs. Each block has a `kind` (`heading`, `paragraph`,
`listItem`, `quote`, `code`, `tableRow`, `imagePage`, or `image`), a `level`, a
`page`, and its `text`:

- A heading's `level` is 1 to 6. A Markdown list item's `level` is its
  nesting depth, starting at 1. Other blocks have no level.
- Markdown list items, quotes, and code blocks come from the Markdown parser's
  own structure: the canonical model keeps list items but flattens quotes and code
  blocks.
- A DOCX paragraph's kind comes from its style name. A style whose name starts
  with `List` is a list item, one naming `Quote` is a quote, and one naming
  `Code` or `Preformatted`, or a paragraph written entirely in code-styled runs,
  is code.
- A table row is one block, its cells separated by a tab.
- PDF blocks carry their page number. A PDF page with no extracted text,
  including an image-fallback page, becomes one `imagePage` block with empty
  text. DOCX and Markdown blocks have no page.
- A picture with alternative text or a description is an `image` block with
  that text.
- DOCX headers and footers, other images, and page breaks are left out, and
  empty paragraphs are skipped.

The list stops after 80 blocks or 16,000 characters of text. `image` blocks count
toward neither limit and have [bounds of their own](../desktop-ipc/planning-and-conversion.md#stage-preview-accessors).
The block that crosses the character limit is cut at a character boundary,
trailing whitespace is dropped, and `…` ends it, so the text of the counted
blocks never exceeds the limit. The preview is part of the desktop IPC contract only;
`iqleb inspect --json` does not print it.
