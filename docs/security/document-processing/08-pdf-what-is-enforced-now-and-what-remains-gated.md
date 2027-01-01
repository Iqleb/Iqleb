# PDF reader enforcement

This page describes the checks on PDF input, the extra limits of PDF-to-DOCX, and
what the PDF reader does not do. The PDF reader supports a limited set of PDF
features within fixed limits. These checks do not prove that every hostile PDF is
handled safely.

## Raw preflight

The raw preflight can enforce only properties visible without decoding an object
graph:

- the byte ceiling;
- a PDF header near the beginning;
- bounded trailer and `%%EOF` discovery;
- cancellation and deadline checks.

It must not claim that scanning raw bytes proves object, page, encryption, action,
xref-stream, object-stream, reference or decoded-stream safety. Those structures can
be compressed or indirect.

## Parser budget

After the preflight, the PDF reader reads objects from the file body and from object
streams. It charges object, page, decoded-stream chunk, text, media and reference
work to a parser budget (`PdfBudget`) before retained or decoded data is appended.

- Every page-content reference is charged to the traversal budget, including
  repeated array members.
- Unfiltered, Flate, ASCII85 and ASCIIHex members of a page's content decode under
  per-stream expansion limits and aggregate decoded and retained-byte limits.
  Inserted newline separators also count as retained bytes.
- One content-parser pass preserves text and graphics state and enforces the token
  limit across the whole array.
- Invalid content values or referenced streams return `unsupported-content` before
  DOCX staging or destination replacement. Cancellation and limit failures retain
  their own codes.
- Unsupported content-stream filters are refused.

## Catalog lookup

The catalog lookup reads `startxref` from the final 1,024 bytes and then seeks to at
most 64 trailers along `/Prev`, stopping at a cycle. It does not
scan the file again. When it cannot follow the chain, it takes the catalog from the
objects that were already read.

## Object streams

Object streams are inflated once, when the object table is built, before their
objects are parsed:

- Each stream is capped at 16 MiB, and all of them together at 8 times the file plus
  1 MiB, at most 32 MiB.
- Their objects, at most 256 KiB each, are charged to the object limit as the header
  is read.
- The compressed cross-reference entries are counted against the same limit.
- The header size, nesting and `/Extends` rules refuse hostile streams.

Additional PDF object-stream limits are documented in [security.md](../security.md).

## Encryption

Encrypted input is refused. It is recognized by an `/Encrypt` key in a trailer or
cross-reference stream dictionary, not by text that merely mentions the name. The
message names encryption and a next step (save an unprotected copy). The refusal
also holds for files with only an owner password.

## Actions and links

The reader tokenizes the dictionary of every scanned object, reachable or not, and
refuses external or active actions:

- the `Launch`, `GoToR`, `SubmitForm`, `ImportData` and `JavaScript` names;
- a `/JS` key;
- external file specifications.

`#xx` escapes in names are decoded before matching. Names inside strings, comments,
content streams and stream bodies are not action names.

URI link annotations and actions are inert: the page text is kept, the target is
dropped, and nothing is fetched.

## File specifications and attachments

A file specification is an embedded attachment, not an external one, only when all
of these hold:

- It has `/Type /Filespec`.
- It has an `/EF` entry that holds an indirect-reference token.
- It has none of the `/Win`, `/Mac`, `/Unix`, `/DOS` or `/FS` keys.
- It has no non-name token in a key position of its dictionary.
- Every reference to it comes from a `/Names` array, the top-level `/AF` array, or
  the `/FS` of a `/FileAttachment` annotation. The annotation is the object itself,
  or a direct dictionary one level down, such as an element of the page's `/Annots`
  array.

Any other reference (an action, `/OpenAction`, a link) keeps the file specification
refused.

The `/EF` target is not resolved: a reference to a missing object, or to an object
that is not a stream, still counts. `/F` and `/UF` are labels that are never opened,
so a URL, a path or a UNC path there changes nothing.

A file specification written inline as a direct dictionary in one of those three
places counts like an indirect one and is judged by the same rules. A direct
`/Type /Filespec` dictionary anywhere else, or one that fails the rules, is refused.
One that never closes or cannot be parsed is refused as an external file
specification.

Attachment streams are never decoded, and one note reports how many were not read.

## PDF to DOCX

PDF-to-DOCX conversion runs the reader and the DOCX writer under one 30-second
cooperative `WorkControl`. It checks cancellation before PDF input and at bounded
input-read, page and element mapping, document-XML, package-write, validation, copy
and final commit boundaries.

Before DOCX XML is constructed, these reflow limits apply. The limits on XML events, relationships and embedded media equal the limits that apply elsewhere; the others are added for reflow:

| Reflowed content | Limit |
|---|---:|
| Logical text | 8 MiB |
| Blocks or table-cell paragraphs | 50,000 |
| Table cells | 100,000 |
| Estimated document XML (conservative) | 48 MiB |
| XML events in `word/document.xml`, as staged-output validation allows | 1,000,000 |
| Relationships of the document part | 4,096 |
| Embedded media | 64 MiB |

The event count is exact, not an estimate. The DOCX writer's event functions give
each picture 35 events, each page break 5, and each paragraph, run and table cell
what the writer emits for its properties, escaped characters, tabs and line breaks.
A picture-heavy PDF is therefore refused at reflow instead of after its package is
built.

Cancellation, timeout, malformed or unsafe input, a limit, or an output path that
aliases the source refuses before final commit and preserves prior destination
bytes.

## What the PDF reader does not do

The PDF reader does not render, run OCR or convert arbitrary PDFs. The PDF-to-DOCX
path opens only local files and imports no network client, helper, renderer, OCR
engine or process launcher.

PDF-to-DOCX embeds only JPEG images. A page that consists of one full-page JPEG becomes a labeled image. Other images are omitted with a note, and so is a
JPEG with a transparency mask or remapped colors. A page that has no text and only
omitted images refuses the PDF with `unsupported-content`.

## Refusals on the command line and in the desktop app

These refusals are reported as `document-refused` with stable `code`, `stage`,
`path` and safe detail fields, in the JSON of the command line and in the error
bridge of the desktop app.

The desktop app keeps a cancellation handle for each active conversion, keys
progress and cancellation by a bounded operation identifier, and removes the handle
after worker completion. PDF-to-DOCX and the tabular routes share one
`ConversionCancellation` token; see
[conversion cancellation](../../architecture/conversion-cancellation.md) for its
checkpoints. The 30-second deadline and the atomic output of PDF-to-DOCX apply in
the desktop app as on the command line.

## Tests

- `reflow_budget_counts_the_xml_events_the_docx_writer_emits` fails when the
  writer's output and its event functions disagree.
- The PDF-to-DOCX regression suite proves that a PDF external-resource action is
  refused locally before output. It is not a system-call network-denial harness and
  must not be presented as one.
