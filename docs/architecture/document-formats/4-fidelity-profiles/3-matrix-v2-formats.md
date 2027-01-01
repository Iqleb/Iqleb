# Document format profiles

Every format in the [document conversion matrix](../../../reference/formats/documents.md#document-conversion-matrix)
has one profile here. All of them use the
[semantic/editable](1-semanticeditable.md) profile: they preserve supported
meaning and editability, never page appearance, and the
[visual/pixel-faithful](2-visualpixel-faithful.md) label stays unclaimed. A
profile is a contract for the format's routes, not a statement that the format is
supported; support begins when its route is registered and tested.

Rules that apply to every profile:

- Reading is offline and bounded. No resource named by a document is fetched,
  no script, macro, field or embedded object is executed, and limits on size,
  nesting depth, entry count and expansion ratio refuse instead of truncating.
  The exception is a cap on pictures, attachments or single attributes where a
  profile lists the item over the cap under Reported or says that it is omitted
  with a note: that item is left out and the rest converts.
- Anything the destination cannot carry is a structured diagnostic naming its
  construct class and count; nothing is described as lossless that is not.
- A refusal happens before any destination is replaced, and the source bytes
  and metadata are unchanged.
- Package formats (EPUB, ODT, and the bundle forms) reuse the shared ZIP, XML
  and containment limits and their adversarial regression pattern.
- Text is Unicode, with right-to-left text and per-paragraph direction kept
  wherever the destination can carry it.

Each section lists the tier, what is preserved, what is reported as lost, and
what is refused.

## HTML (`html`, reader and writer)

Tier: stable for the reader and the writer, except that HTML output from EML, MBOX, AsciiDoc and reStructuredText is beta. See [HTML ingestion](../../../reference/formats/documents/word-markdown-and-markup.md#html-ingestion-html-htm) and [HTML Output](../../../reference/formats/documents/html-ebooks-and-mail.md#html-output---to-html).

- Preserved: headings, paragraphs and landmark elements as ordinary content, nested lists with numbers, rectangular tables (header cells bold, captions kept), `pre` and `code`, links that are inert, bold, italic and underline, `data:` PNG and JPEG images, paragraph direction from `dir` (else the first strong character), and the document title, author, description, keywords and language.
- Reported: scripts, style sheets, templates, event attributes, forms and controls (their text is kept), frames, objects, media and vector graphics, every image that is not an embedded PNG or JPEG, every link that is not absolute `http`, `https`, `mailto` or in-page, spanned and missing table cells, nested tables, block quotes, definition lists, preformatted blocks, equations with a layout (read as linear text such as `1/2`), strikethrough, subscript, superscript, horizontal rules, an assumed or damaged text encoding, and single attributes over the size limit (64 KiB, or 16 MiB for `src`), which are dropped. Nothing is ever fetched.
- Refused: input over the size, node, nesting, text or table-cell limits, a tag with more than 1,024 attributes, more than 32 MiB of attribute values in total, and a declared encoding the reader does not decode (named in the refusal). CSS is not rendered, so color, font, size, alignment, floats and visibility have no effect.
- Writer: deterministic, valid HTML5, every character escaped, links inert, images as data URIs up to a size cap, no script, no external reference, and `dir` set per paragraph. The sources, the construct-by-construct rules and the counted omissions are in [HTML Output](../../../reference/formats/documents/html-ebooks-and-mail.md#html-output---to-html).

## RTF (`rtf`)

Tier: stable.

- Preserved: paragraphs, runs with bold, italic, underline, strikethrough and size, headings from outline levels or `heading N` styles, bullet and numbered lists, simple tables, embedded PNG and JPEG pictures, hyperlinks, code pages and Unicode escapes, and paragraph and run direction.
- Reported, with a count: fonts, colors and highlight the model does not carry, hidden text, fields other than hyperlinks, headers and footers, footnotes, pictures of other types, and links whose target is not inert.
- Refused: group nesting, control-word, text, object and picture limits exceeded, a file that is truncated or does not start with an RTF header, and a code page Iqleb cannot read.
- Never executed: embedded OLE objects and fields; no field instruction is evaluated and no target is fetched.

## RTFD (`rtfd`)

Tier: beta.

- Preserved: the text of the bundle's `TXT.rtf` part and attached PNG/JPEG pictures referenced by `\NeXTGraphic`.
- Reported: missing attachments, attachments of any other type, and attachments inside table cells (`rtf-attachment-omitted`).
- Refused: an entry that leaves the bundle, a symbolic link (root or child), a nested directory, a flat single-file `.rtfd`, a missing `TXT.rtf`, and a bundle over the entry or size limits (1,024 entries, 64 MiB `TXT.rtf`, 16 MiB per attachment, 64 MiB total).
- A `.rtfd` folder is treated as one input and never expanded into its entries.
- Beta because bundle variants are weakly specified.

## Text clipping (`text-clipping`)

Tier: beta.

- Preserved: the clipped text in priority order (`public.rtf`, `public.html`, `public.utf8-plain-text`, `public.utf16-plain-text`, `public.utf16-external-plain-text`, `public.plain-text`, `com.apple.traditional-mac-plain-text`; resource fork `RTF `, `HTML`, `utf8`, `utxt`, `TEXT`).
- Reported: type flavors other than text and source-application metadata.
- Refused: a clipping whose text is not in the file supplied, such as an empty data fork on non-macOS systems where a resource fork cannot be read (`unsupported-feature`, naming macOS and resource forks), or a malformed/unsupported plist.
- Beta because the container is weakly specified.

## Jupyter notebook (`ipynb`)

Tier: stable, for Markdown, HTML and plain text. The contract is the [notebook section of the documents reference](../../../reference/formats/documents/html-ebooks-and-mail.md#jupyter-notebook-ingestion-ipynb).

- Preserved: Markdown cells as Markdown, code cells as code blocks tagged with the kernel language, text outputs and error tracebacks, and PNG and JPEG outputs and attachments up to a size cap.
- Reported: HTML, SVG, JavaScript and widget outputs, other output types, unknown cell types, and images and attachments over a cap or not valid PNG or JPEG data. Execution counts, cell ids and tags are not shown.
- Refused: notebook format versions other than nbformat 4 (older ones named), invalid JSON, nesting, value, cell, output and text limits, and input over 64 MiB.
- Never executed: code, HTML or JavaScript outputs. The notebook is read, not run.

## AsciiDoc (`asciidoc`)

Tier: beta.

- Preserved: sections, paragraphs, lists, tables, code blocks, admonitions as labeled paragraphs, links, and the description of each image as an `[image: description]` placeholder.
- Reported: images, which are never read, include directives, conditionals, attributes the reader does not resolve, macros, and extension blocks.
- Refused: nesting and size limits exceeded.
- Never done: reading another file named by an include, running an extension, or fetching a URL.
- Beta because the syntax has no complete formal grammar and the parse is heuristic.

## reStructuredText (`rst`)

Tier: beta.

- Preserved: sections, paragraphs, lists, tables, literal blocks, links, and the description of each image as an `[image: description]` placeholder.
- Reported: images, which are never read, directives and roles the reader does not know, substitutions, and raw blocks.
- Refused: nesting and size limits exceeded.
- Never done: reading a file named by an include or table directive, running a directive, or fetching a URL.
- Beta because directives and roles make the parse heuristic.

## EPUB (`epub`, reader and writer)

Tier: stable for the reader (reflowable books only) and the writer, except that PDF to EPUB is beta. The contracts are the [EPUB input](../../../reference/formats/documents/html-ebooks-and-mail.md#epub-ingestion-epub) and [EPUB output](../../../reference/formats/documents/html-ebooks-and-mail.md#epub-output---to-epub) sections of the documents reference.

- Preserved: reading order from the package spine, chapter headings, paragraphs, lists, tables, images, links, title, language and direction.
- Reported: scripts, audio and video, remote images, and styling the model does not carry.
- Refused: fixed-layout books, package limits exceeded, a missing or invalid package document, DRM or encrypted content, and a spine entry outside the package.
- Writer: deterministic package, chapters split before each heading of the shallowest level and, past a size bound, at later headings or blocks, a generated navigation document, and no remote reference.

## FictionBook (`fb2`)

Tier: stable, for DOCX, Markdown and plain text. The contract is the [FictionBook section of the documents reference](../../../reference/formats/documents/html-ebooks-and-mail.md#fictionbook-ingestion-fb2).

- Preserved: body sections and titles, paragraphs, poems and citations as quoted paragraphs, tables, embedded pictures within a cap, annotation and author metadata.
- Reported: notes beyond the model and styles the model does not carry.
- Refused: documents using external entities or exceeding the XML limits.
- Pictures over the cap are omitted with a note.

## Kindle (`mobi`)

Tier: unsupported, because there is no published specification or patent statement; see [unsupported formats](../../../reference/formats/unsupported-and-beta.md). Nothing is registered. This profile applies only if a later decision admits the containers.

The recheck of the primary sources is open. It was first due on 2026-11-15 and is due before v0.1.0.

- Preserved: text flow, headings, paragraphs, lists, simple tables, pictures within a cap, and title metadata.
- Reported: layout the container stores as metrics, and content the model does not carry.
- Refused: a DRM-protected file, by name; corrupt record tables and offsets; decompression past the expansion limit.
- Both MOBI and AZW3 containers would be read through this one token.

## EML (`eml`) and MBOX (`mbox`)

Tier: beta, for Markdown, plain text and HTML. The contract is the [mail section of the documents reference](../../../reference/formats/documents/html-ebooks-and-mail.md#mail-ingestion-eml-mbox-beta).

- Preserved: the subject as a heading; sender, recipients and date as a header block; the text body, or the HTML body through the HTML reader; and encoded words decoded.
- Reported: attachments, listed by name and type but not written; embedded images in HTML bodies unless the HTML reader can carry them; remote content never fetched.
- Refused: an encrypted message, MIME depth, part count and size limits exceeded, and malformed headers that leave no readable body.
- MBOX: one file is one input and, by default, one output; `--message N` selects one message, and `--message all` writes one output per message. In the default output, each message is a numbered section separated by a page break, and a message that cannot be read, an encrypted one included, is marked in place and counted, so no message is dropped silently.
- Beta because mail is loosely specified in the wild and message-boundary detection in MBOX is heuristic.

## ODT (`odt`, reader and writer)

Tier: stable. The contract is the [ODT sections of the documents reference](../../../reference/formats/documents/html-ebooks-and-mail.md#odt-ingestion-odt).

- Preserved: the same semantic subset as DOCX: paragraphs, runs, headings, lists, simple tables, pictures, links, direction and basic metadata.
- Reported: tracked changes, fields, frames and text boxes, and styles the model does not carry.
- Refused: package limits exceeded, an encrypted document, a document with macros, scripts or event listeners, and a missing or invalid content part.
- Never executed: macros and scripts. External links and linked objects are inert.
- Writer: deterministic package with the ODF mimetype entry first and uncompressed, reopened by the ODT reader before the destination is committed.
- Output to PDF is not part of this profile; no Document input has a PDF target ([Markdown-to-PDF decision](../../decisions/markdown-pdf-decision.md)).

## Pages (`pages`)

Tier: unsupported and not planned, because Apple has published no specification or patent statement (decision of 2026-10-25); see [unsupported formats](../../../reference/formats/unsupported-and-beta.md). Nothing is registered.
