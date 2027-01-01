# Document formats

This page lists the document formats that Iqleb reads and writes, the conversions between them, the tokens and extensions that select them, and the messages for damaged documents. The topic guides describe how each format is read and written, with its options, limits, refusals and loss notes. [Files that are refused](documents/html-ebooks-and-mail.md#files-that-are-refused) lists the encrypted, active and corrupt files that the document readers refuse.

Iqleb converts documents strictly in-process and offline. It does not call LibreOffice, PDFium, Pandoc, an OCR engine or a remote cloud service.

## Topic guides

| Guide | Covers |
|---|---|
| [PDF conversion routes](documents/pdf-conversion.md) | PDF tables, headings, lists and links, and PDF to DOCX, Markdown, HTML and EPUB |
| [Reading PDF files](documents/pdf-reading.md) | Supported PDF content, stream filters, object structure, tolerated damage and work bounds |
| [PDF page layout](documents/pdf-layout.md) | Lines and reading order, columns, form fields, page fallbacks, text direction and rotation |
| [Reading Word documents](documents/docx-reading.md) | DOCX input |
| [Reading and writing Markdown documents](documents/markdown.md) | Markdown input and output |
| [RTF, HTML, plain text and markup documents](documents/word-markdown-and-markup.md) | RTF, RTFD, text clippings, HTML input, plain text input and output, AsciiDoc and reStructuredText |
| [HTML, EPUB, FictionBook, ODT, notebooks and mail](documents/html-ebooks-and-mail.md) | HTML and EPUB output, EPUBCheck results, the EPUB, FictionBook, ODT, Jupyter, EML and MBOX readers, and the safety and diagnostic rules of the document readers |

## Supported formats & conversion directions

This table lists every registered route of the document inputs. The default target is the same in all rows of one input.

| Input format | Extensions | Default target | Targets | Tier |
|---|---|---|---|---|
| Portable Document Format | `.pdf` | `docx` | `docx`, `markdown`, `plain-text`, `html` | Stable |
| Portable Document Format | `.pdf` | `docx` | `epub`, `pptx` | Beta |
| Portable Document Format | `.pdf` | `docx` | `xlsx`, `csv`, `tsv`, `psv`, `json`, `jsonl`, `parquet`, `arrow`, `ods` | Beta |
| Word document | `.docx` | `markdown` | `markdown`, `plain-text`, `html`, `epub`, `odt` | Stable |
| Markdown | `.md`, `.markdown` | `docx` | `docx`, `plain-text`, `html`, `epub`, `odt` | Stable |
| HTML | `.html`, `.htm` | `docx` | `docx`, `markdown`, `plain-text` | Stable |
| Plain text document | `.txt` | `docx` | `docx`, `markdown`, `html`, `epub`, `odt` | Stable |
| OpenDocument Text | `.odt` | `docx` | `docx`, `markdown`, `plain-text` | Stable |
| Rich Text Format | `.rtf` | `docx` | `docx`, `markdown`, `plain-text` | Stable |
| RTFD bundle (macOS-first) | `.rtfd` | `docx` | `docx`, `markdown`, `plain-text` | Beta |
| macOS text clipping (macOS-first) | `.textClipping` | `docx` | `docx`, `markdown`, `plain-text` | Beta |
| AsciiDoc | `.adoc`, `.asciidoc` | `docx` | `docx`, `markdown`, `plain-text`, `html` | Beta |
| reStructuredText | `.rst` | `docx` | `docx`, `markdown`, `plain-text`, `html` | Beta |
| EPUB book (reflowable, EPUB 2 and 3) | `.epub` | `docx` | `docx`, `markdown`, `plain-text`, `html` | Stable |
| FictionBook 2 | `.fb2`, `.fb2.zip` | `docx` | `docx`, `markdown`, `plain-text` | Stable |
| Jupyter notebook (nbformat 4) | `.ipynb` | `markdown` | `markdown`, `plain-text`, `html` | Stable |
| EML mail message | `.eml` | `markdown` | `markdown`, `plain-text`, `html` | Beta |
| MBOX mailbox | `.mbox` | `markdown` | `markdown`, `plain-text`, `html` | Beta |

The output extension is the target name after a dot, with two exceptions: `markdown` writes `.md` and `plain-text` writes `.txt`.

Document inputs cross into another family only by two beta routes: [PDF tables to XLSX and the other tabular formats](documents/pdf-conversion.md#pdf-tables-to-xlsx-beta) and [PDF to PowerPoint](../beta-routes.md#pdf-to-pptx). No other document route passes through Apache Arrow.

### Tiers

The tier is the maturity of a route, not a promise of a faithful copy: a stable route can still lose layout, as its page says. Each route declares its own. A route is beta when the parse is heuristic, the source is weakly specified, or fidelity cannot yet be verified. PDF to DOCX, Markdown, HTML and plain text are registered as stable although they use the same heuristic PDF import as the beta PDF routes. A beta route becomes stable through the [graduation checklist](../beta-routes.md#graduating-a-route-to-stable). [Beta routes](../beta-routes.md) lists what each beta route keeps and leaves out.

A route whose only implementation fails the [dependency rule](../../engineering/dependency-policy.md#choosing-a-dependency) becomes `unsupported`, with the reason recorded. The rule is never loosened for a route.

## Document conversion matrix

The table above is the whole matrix. A source never converts to its own format, so EPUB to EPUB, for example, is unsupported.

### Conversions that are not registered

| Conversion | Status |
|---|---|
| Any document input to PDF, such as DOCX to PDF | Not registered. PDF output exists for [presentations](presentations.md), [tables](tabular/pdf-print.md), images and comic archives |
| RTF or FictionBook to HTML | Not registered |
| ODT to PDF | Not planned. It would be allowed only through the shared PDF writer |
| Word 97 to 2003 input (`.doc`) | Refused, because no reader for the format meets the [dependency rule](../../engineering/dependency-policy.md#choosing-a-dependency) |
| Pages input | Unsupported and not planned, because Apple publishes no specification or patent statement for the format |
| Any source to Pages | Not planned on purpose |
| Kindle input (MOBI, AZW3) | Not converted, because no published specification or patent statement exists |
| Notebook or mail to DOCX | Not planned on purpose |
| HTML, EPUB or ODT output from any other source that the route table does not list for it | Not planned on purpose |

To convert a Kindle book, convert it to EPUB with another tool, then convert the EPUB with Iqleb.

### Tokens and extensions

A token names a format on the command line, as in `--to html`. This table covers the formats with their own rules. The tokens `docx`, `markdown`, `plain-text` and `pdf` use the extensions of the route table.

| Format | Token | Input extensions | Output extension |
|---|---|---|---|
| HTML | `html` | `.html`, `.htm` | `.html` |
| EPUB | `epub` | `.epub` | `.epub` |
| ODT | `odt` | `.odt` | `.odt` |
| FictionBook | `fb2` | `.fb2`, `.fb2.zip` | none |
| RTF | `rtf` | `.rtf` | none |
| RTFD | `rtfd` | `.rtfd` | none |
| Text clipping | `text-clipping` | `.textClipping` | none |
| Jupyter notebook | `ipynb` | `.ipynb` | none |
| AsciiDoc | `asciidoc` | `.adoc`, `.asciidoc` | none |
| reStructuredText | `rst` | `.rst` | none |
| EML | `eml` | `.eml` | none |
| MBOX | `mbox` | `.mbox` | none |

A format without an output extension is input only. These notes apply to single formats:

- `.htm` is an input extension only.
- `.fb2.zip` is the same `fb2` token, read from a ZIP that holds exactly one `.fb2` entry.
- An RTFD bundle is a folder that holds `TXT.rtf` and its attachments beside it. It is one input, and a flat file with this extension is refused.
- `.textClipping` is matched in any letter case. Property-list clippings are read on every platform, resource-fork clippings on macOS only.

These names are not registered:

| Format | Token | Extensions |
|---|---|---|
| Kindle | `mobi` (reserved) | `.mobi`, `.azw3`, `.azw`, `.prc` |
| Pages | `pages` | `.pages` |
| Word 97 to 2003 | none | `.doc` |
| Outlook and Apple mail messages | none | `.msg`, `.emlx` |
| Other OpenDocument types | none | `.ott`, `.fodt` and the rest |

### How an output name selects a format

`--to` takes a token and decides the format when it is present. Without it, the extension of the `-o` name selects the format: `-o out.html` selects `html`, `-o out.epub` selects `epub` and `-o out.odt` selects `odt`. For a document input, `-o out.txt` selects `plain-text`. Without `--to` and `-o`, the default target applies.

### Extensions that could mean two things

| Extension | How it is read |
|---|---|
| `.html`, `.htm` | As a document, never as a table by extension or by sniffing |
| `.txt` | As a document or a table, by content and target |
| `.ipynb` | As a notebook, never by the JSON reader. `.json` is the tabular JSON input |
| `.rtfd` | As one input, although it is a folder |
| `.mbox` | As one input, however many messages it holds |
| `.fb2.zip` | As FictionBook, not as a ZIP archive |

#### HTML tables

The `html` token reads HTML as a document. To read the tables of a page into the tabular family, name the tabular reader token with `--from html-tables`. It has no extension, so it never claims `.html` or `.htm`. See [HTML Tables](tabular/xml.md#html-tables-html-tables).

#### Plain text files

A `.txt` file follows the [delimiter sniff and the rule that the target selects the reader](documents/word-markdown-and-markup.md#automatic-tabular-vs-document-differentiation). The document targets `html`, `epub` and `odt` do not change how a `.txt` is classified for a tabular target.

#### Bundles and mailboxes

Batch and folder expansion never expands an `.rtfd` folder into its entries. A symbolic link, or an entry that leaves the bundle, is refused.

Batch and folder expansion never splits an `.mbox` file into one output per message. By default the file converts to one output in which every message is a numbered section. `--message all` writes one file per message. See [Mail ingestion](documents/html-ebooks-and-mail.md#mail-ingestion-eml-mbox-beta).

#### Zipped FictionBook names

`.fb2.zip` is one two-part extension. The longer name wins over a bare `.zip`, which resolves to the ZIP archive input. Only the end of the name counts: `book.zip.fb2.zip` is FictionBook, and `book.fb2.zip.zip` is a ZIP archive.

ZIP is never a compression suffix, so `book.fb2.zip.gz` is refused. The default output name drops both parts: `book.fb2.zip` writes `book.docx`.

`iqleb formats` and the `*.fb2.zip` hint for a folder list the extension. It is not registered in the Explorer or desktop-file menus. Those menus use the last suffix, and `.zip` belongs to the archive input.

#### Compressed documents

A compression suffix is read only on tabular text inputs and `.txt`. `book.html.gz` is refused, so extract it first.

### Test to update when a route changes

This section is for contributors who add or change a document route.

The frozen tables in `core-formats/src/matrix_tests.rs` are the single source for what is registered. They hold:

- one line per input, with its family, label, extensions, flags and ordered targets. `*` marks a beta route;
- one line per output, with its family, menu label, extension, token and accepted extensions.

A change that registers a route updates the tables in the same pull request. A route counts as registered only when it is in them. Follow these rules:

1. Change only the lines of the formats that your change covers. A stray route then fails the test instead of shipping.
2. Mark a beta route with `*`. It then cannot be listed as stable without an edit of the table.
3. Keep every target that this page marks as not planned out of the tables. `core-formats/tests/document_conversion_matrix.rs` lists the extensions that stay unread.
4. Update the route table and the tier cells on this page in the same pull request as the test.
5. If you change a cell on this page, add a route that the route table does not list, or change a token or an extension, amend this section in the same pull request and name the decision that you follow. A tier changes only through a new decision of its own.

## Damaged documents: wording and detail tag

A damaged document is refused in Iqleb's own words. The message never contains the text of the XML, ZIP or deflate library.

### Damaged DOCX and other packages

A damaged `.docx` is refused as `document-refused`. The sentence says what is wrong, and for damaged XML it names the part of the package. The other OOXML and ZIP-based document readers that share the package checks do the same.

| Damage | Message |
|---|---|
| An XML attribute | `word/styles.xml: an attribute is damaged` |
| The XML of a part | `word/styles.xml: the XML is damaged` |
| A part with a byte that is not UTF-8 | `<part>: the XML is not valid UTF-8` |
| Compressed data | `a compressed part of the package is damaged and cannot be read` |
| The ZIP structure | `the ZIP package is damaged` |

The UTF-8 message comes from the shared XML reader, so it covers `.docx`, `.pptx`, `.odt`, `.epub` and `.odp`.

A password or a compression method that the reader does not support is a valid feature, not damage. It has its own sentence:

| Cause | Message |
|---|---|
| A password-protected Office document | `document is password-protected; remove the password and try again`, with the code `encrypted` |
| An encrypted ZIP entry | `encrypted ZIP entries are refused`, with the code `encrypted`, or `Password required to decrypt` |
| A compression method | `ZIP compression method N is not Store or Deflate` or `compression method not supported` |

A real read error of the operating system keeps its text and the refusal code `io`.

### Damaged PDF files

The PDF messages are Iqleb's own, from its in-house reader. A damaged dictionary is refused with the code `malformed`, the stage `pdf-dictionary` and a sentence that starts with `the PDF is damaged:`. The rest of the sentence is one of:

- `a dictionary key has no value`
- `a dictionary closes where a value was expected`
- `a dictionary is not closed`
- `a string in a dictionary is not closed`
- `a hex string in a dictionary is not closed`
- `a dictionary key appears twice`

Some readers tolerate an unreadable dictionary value as unsupported content: attachments, image and font streams, `/ToUnicode`, `/DecodeParms` and object streams. They tolerate a damaged dictionary in the same way, so the damage there does not refuse the file.

Two other messages are:

- `a PDF stream holds damaged ASCII85 data`, for a stream with damaged ASCII85 data;
- `PDF end marker was not found in the bounded trailer window`.

### Damaged Markdown files

A Markdown file that is not UTF-8 is refused with `Markdown input is not valid UTF-8: invalid byte ...`.

### Detail tag of a refused document

The error field `errorFields.detailTag` of a `document-refused` error depends on the refusal code. For the code `io` it also depends on the stage:

| Refusal code | Stage | `detailTag` |
|---|---|---|
| `encrypted` | Any | `document-encrypted` |
| `io` | `epub-write` or `odt-write` | `document-refused` |
| `io` | `atomic-output`, when the existing output file cannot be replaced | `output-replace-refused` |
| `io` | Any other | `foreign` |
| Any other | Any | `document-refused` |

The document family uses `foreign` for the code `io` only, and has no tag outside this table.

### Implementation and tests

`core-formats/src/matrix.rs` declares the routes and their tiers.

These tests damage a file byte by byte. They check that no refusal carries `foreign` unless its code is `io`:

| Test file | What it damages |
|---|---|
| `core/tests/docx_damage_library_text.rs` | Every byte flip and every cut of a small `.docx`, and a flip and a cut at every third byte of a multi-entry `.docx` |
| `core/tests/pptx_damage_tags.rs` | Every byte flip and every cut of a small `.pptx`, converted to PDF |
| `core/tests/odt_damage_tags.rs` | Every byte flip and every cut of a small `.odt` |
| `core/tests/epub_damage_tags.rs` | Every byte flip and every cut of a small `.epub` |
| `core/tests/markdown_damage_tags.rs` | Every byte of a small `.md`, replaced by a byte that is not UTF-8 |
| `core/tests/pdf_damage_wording.rs` | Every byte of a small `.pdf`, replaced by each of eight values, and every cut. It also checks the wording of the PDF sentences |

The `.pptx`, `.odt` and `.epub` tests build their package in the test, once deflated and once stored. They share one sweep, `core/tests/common/document_damage_sweep.rs`, which also checks that no refusal carries ZIP, deflate, checksum, attribute or UTF-8 library wording.

Thousands of flips and cuts per reader, across every XML part, reach the UTF-8 message of the shared XML reader. It covers the only class of library text that these three sweeps reach. Without that message, the refusal would show the text of the XML library, `cannot decode input using UTF-8: invalid utf-8 sequence of N bytes from index N`.

The sweep keeps a list of allowed texts, `KEPT_TEXT`: `Password required to decrypt` and `compression method not supported`. Both name valid ZIP features that Iqleb does not read. `ZIP compression method N is not Store or Deflate` is not on the list, because it is Iqleb's own sentence and not library text.
