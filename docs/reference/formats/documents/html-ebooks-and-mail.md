# HTML, EPUB, FictionBook, ODT, notebooks and mail

This page describes the HTML, EPUB and ODT files that Iqleb writes, how it reads EPUB, FictionBook, ODT, Jupyter notebook, EML and MBOX files, and the safety and reporting rules of these routes. It is part of the [document formats](../documents.md) reference.

These rules hold for every input format on this page:

- `iqleb inspect` shows a read-only semantic summary of the file and the notes of its reader.
- Markdown and plain-text output can go to standard output (`-o -`). HTML output can too, except from EPUB.

## HTML output (`--to html`)

`--to html` writes one self-contained `.html` file.

| Source | Tier | Fidelity tag in the report |
|---|---|---|
| DOCX, Markdown, plain text, EPUB, Jupyter notebook | Stable | `html-semantic-readable` |
| PDF ([PDF to HTML](pdf-conversion.md)) | Stable | `reflowed-editable` |
| EML, MBOX, AsciiDoc, reStructuredText | Beta | `html-semantic-readable` |

The default output extension is `.html`. The extension `.htm`, as in `-o out.htm`, does not select HTML output.

`html` is also an [input format](word-markdown-and-markup.md), so HTML is not marked as input-only. HTML to HTML is not supported.

All sources go through the document model, Iqleb's common form for documents. Markdown has no second renderer of its own, so the [Markdown](markdown.md) rule for raw HTML applies: tags in the source are ignored and never copied to the output, and their visible text is kept.

### HTML elements

| Content | HTML |
|---|---|
| Heading | `h1` to `h6` |
| Paragraph | `p` |
| Code cell or text output of a Jupyter notebook | `pre` with a `code` element |
| Bullet list, numbered list | Nested `ul` and `ol` |
| Table | `table` with one `td` per cell |
| Bold, italic, underline, strikethrough | `strong`, `em`, `u`, `s` |
| Code span | `code` |
| Line break | `br` |
| Page break | A visible `hr class="page-break"` |

Sections are written in order, with no element at their boundary. A block quote has no element of its own, because the document model does not carry block quotes. Only notebook sources have code blocks.

A numbered list keeps its start number and any skipped number. Letter and roman markers are written as the `type` of the `ol`. A change of marker format starts a new `ol` that keeps counting. Brackets around a marker become a period.

The first row of a table is a `thead` of `th` cells in a Markdown or notebook table, and in a Word table whose first row has `w:tblHeader`. Header rows of other sources are not carried.

### HTML document head

The title is the first of these that exists: the title of the document, the first heading, the input file name, `Document`. Standard input has no file name, so its last choice is `Document`.

`lang` is written only when the language of the document is a well-formed tag. Authors, description and keywords become `meta` elements. The subject has no HTML equivalent and is reported.

### Text direction in HTML

Every paragraph, heading and list item outside a table carries `dir="ltr"` or `dir="rtl"` from the document model. Arabic and Hebrew paragraphs therefore render right to left, and the default alignment follows the direction.

A right-to-left table carries `dir="rtl"`. When a table cell holds several paragraphs, each carries its own `dir`. When it holds a single paragraph, the text is written directly into the cell. The cell carries the `dir` and the alignment class of that paragraph when its direction differs from the table or it is not aligned to the start.

A run whose direction differs from its paragraph is wrapped in a `span` with its own `dir`. Centered, end-aligned and justified paragraphs use the `center`, `end` and `justify` classes.

### Images in HTML

A PNG, JPEG, GIF, WebP or BMP block image is embedded as a `data:` URI, up to 8 MiB per image and 32 MiB for all images in the file.

An image is omitted, and a note paragraph (`[image omitted: alt text]`) takes its place, in these cases:

- it has any other media type; SVG is never embedded;
- it has no bytes;
- its leading bytes are not the signature of its declared type;
- it is larger than the limit for one image;
- it comes after the total for all images is spent.

The signature check reads only the start of the bytes:

| Type | Signature |
|---|---|
| PNG | `\x89PNG\r\n\x1a\n` |
| JPEG | `FF D8 FF` |
| GIF | `GIF87a` or `GIF89a` |
| WebP | `RIFF`, with `WEBP` at offset 8 |
| BMP | `BM` |

The check does not decode the image, so a file with a valid header and damaged pixel data is still embedded.

An inline image has no pixel data in the document model, so its description is written as text. A flip or rotation is not applied.

### Active content and links in HTML

The file has no script, event handler, external stylesheet, font, image or frame, and no `url()` or `@import`. A `Content-Security-Policy` meta element allows only `data:` images and the inline stylesheet.

All text, attribute values and metadata are escaped. Characters that HTML cannot carry are removed: noncharacters, and the C0 and C1 controls other than tab, line feed and carriage return.

A link is written only when its target uses `http`, `https` or `mailto`, is at most 2,048 bytes long, and has no whitespace or control characters. It gets `rel="noopener noreferrer"`. Every other target, including `javascript:`, `data:`, `file:`, relative and fragment targets, is written as its link text only.

### HTML style

A small inline stylesheet gives readable defaults and follows the light or dark scheme of the viewer. There are no theme options. Font, size and color settings of the source are not written.

### HTML notes in the report

Each kind of omitted or changed content is one note. The notes of the source reader come first, then these in this order:

| Note | Meaning |
|---|---|
| `headers and footers` | Headers and footers of the document are not written |
| `metadata` | The subject is not written |
| `fixed pages` | Fixed-page geometry is not written |
| `image` | Images of another type or over a limit for one image or for all images |
| `empty image` | Images with no bytes |
| `damaged image` | Images whose bytes are not their declared type |
| `inline image` | Inline images written as text |
| `image transform` | Flips or rotations not applied |
| `hyperlink target` | Links written as their text only |
| `control characters` | Removed characters |
| `text style` | Fonts, sizes or colors not written |
| `list marker` | Markers that `ol` cannot show, such as `2.1` or the `bb` that Word writes for item 28. Each is written as the number of the item |

The first three apply to the whole document. Each of the others gives its count. A document with nothing omitted or changed has no notes about HTML.

### HTML output limits and writing

The output limit is 64 MiB. The bytes are deterministic for one input, and standard output (`-o -`) gets the same bytes as a file.

`-o -` works for every HTML source except EPUB and PDF, for which it is refused.

The file is staged privately and committed atomically. An existing destination survives a refused conversion.

### HTML output implementation

In the document model, a code block is a paragraph with the `Iqleb code` style. The HTML writer and the EPUB writer share one body writer. The code is in `core/src/rich_content/html_write.rs` and `core/src/rich_content/html_write/`, and the tests are in `core/tests/html_output/`.

## EPUB output (`--to epub`)

`--to epub` writes one reflowable EPUB 3 book.

| Source | Tier | Fidelity tag in the report |
|---|---|---|
| DOCX, Markdown, plain text | Stable | `epub-semantic-readable` |
| PDF ([PDF to EPUB](pdf-conversion.md)) | Beta | `reflowed-editable` |

The default output extension is `.epub`. `epub` is also an [input format](#epub-ingestion-epub). EPUB to EPUB is not supported.

The chapters come from the same body writer as [HTML output](#html-output---to-html), in its XHTML mode. The rules for structure, direction, links and escaping are the same, except where this section says otherwise.

Fixed-layout books, cover images, DRM, audio, video and user stylesheets are out of scope. There is no option to edit the author or the cover.

### EPUB package

The ZIP file holds these parts, in this order:

1. `mimetype`, stored, with no extra field
2. `META-INF/container.xml`
3. `OEBPS/content.opf`
4. `OEBPS/nav.xhtml`
5. `OEBPS/toc.ncx`
6. `OEBPS/style.css`
7. `OEBPS/chapter-0001.xhtml` onward
8. `OEBPS/images/image-0001.<ext>` onward

`mimetype` and the images are stored without compression. Every other part is deflated. Every part carries the ZIP timestamp 1980-01-01 00:00:00, so nothing depends on the clock.

### EPUB chapters

The document is split before every top-level heading. The top level is the shallowest heading level that appears outside a list or table, so a book written with `##` headings splits at `##`.

A chapter that reaches 256 KiB is also split before the next block that is not inside a list: a heading of any level, a paragraph, a table, an image or a page break. A document without headings is one chapter until this size bound splits it.

At most 2,000 chapters are written. A document that needs more is refused with `limit-exceeded`.

### EPUB tables of contents

`nav.xhtml` is a nested `toc` list. It is built from the headings that stand alone, not from those inside a list item, and each entry links to the anchor of its heading. Heading levels nest by order, so a skipped level nests one step.

- A document without headings has one entry, which links to the first chapter and carries the book title.
- Text before the first heading gets a leading entry for the first chapter, so that it stays reachable.

The navigation document is in the manifest, not in the reading order.

Every book also carries `toc.ncx`, the EPUB 2 table of contents, for readers that do not read `nav.xhtml`. It has the same entries, labels, targets and nesting. The spine names it in its `toc` attribute, and its `dtb:uid` is the book identifier.

### EPUB metadata

| Element | Value |
|---|---|
| `dc:title` | The first that exists of the document title, the first heading, the input file name and `Document`. Standard input has no file name |
| `dc:language` | The document language when it is a well-formed tag, otherwise `und` |
| `dc:creator` | Each author |
| `dc:subject` | The subject and the keywords |
| `dc:description` | The description |
| `dc:identifier` | A `urn:uuid:` value formed from a SHA-256 of the title, the language, every chapter and every image |
| `dcterms:modified` | Always `2000-01-01T00:00:00Z` |

The same content gets the same identifier, and changed content gets a new one. Repeated runs on the same input produce identical bytes.

### Text direction in EPUB

When more than half of the paragraphs that hold text are right to left, the package, every XHTML document and both tables of contents (`nav.xhtml` and `toc.ncx`) get `dir="rtl"`, and the spine gets `page-progression-direction="rtl"`.

Paragraphs still carry their own `dir` under the same rules as in [HTML](#text-direction-in-html), so a mixed document keeps the direction of each paragraph that has one.

### Images in EPUB

A PNG, JPEG, GIF or WebP block image is stored once per distinct image under `images/` and declared in the manifest with its media type. The limits are 8 MiB per image and 32 MiB for all images.

A BMP image is omitted with a note paragraph, because EPUB 3 does not list BMP as a core media type. An image is omitted the same way when it has any other type, has no bytes, does not start with the signature of its type, is over a limit, or comes after the total is spent. The `empty image` and `damaged image` notes count the empty and mismatched ones, as in HTML.

Inline images, flips and rotations behave as in HTML.

### Active content and links in EPUB

The book has no script, event handler, frame, external stylesheet, font, image or other external resource. Links are written only for `http`, `https` and `mailto`. Every text and attribute value is escaped. Characters that XML cannot carry are removed and counted.

The package declares no `scripted`, `remote-resources` or `svg` property, because it can use none of them.

### EPUB notes in the report

The notes are those of HTML output, under the `epub-write-*` reason ids. Their wording names EPUB and lists the four image types. There is no note for the subject, because EPUB carries it as `dc:subject`.

### EPUB output limits and writing

| Limit | Value |
|---|---|
| Chapters | 2,000 |
| One image | 8 MiB |
| All images | 32 MiB |
| Package | 64 MiB |

Cancellation stops the writer between parts and leaves no output. The file is staged privately and committed atomically, and an existing destination survives a refused conversion. `-o -` is refused, because the output is binary.

### EPUBCheck results

EPUBCheck reported no message for any of these books, written by a debug build with `iqleb convert <input> --to epub`. The images book was checked on 2026-12-17 and the others on 2026-12-16. Each input mirrors a case of `core/tests/epub_output/`.

Two versions were run on OpenJDK 21.0.13.1, and both reported the same messages:

- EPUBCheck 5.3.0 (EPUB 3.3 rules): the Maven Central jar `org.w3c:epubcheck:5.3.0`, SHA-256 `0e9e8bc2eb47a58c1254016d7f360646bfe04397b137cac2f4e53e361ed1415b` as published, with the `lib/` folder of the GitHub release.
- EPUBCheck 4.2.6: the Ubuntu package `epubcheck` 4.2.6-2.

| Book | Input | Fatal | Error | Warning | Info |
|---|---|---|---|---|---|
| Long book (1,200 paragraphs, no headings, split under the chapter bound) | Markdown | 0 | 0 | 0 | 0 |
| Nested headings (preface, levels 1 to 3, list, quote, code, link) | Markdown | 0 | 0 | 0 | 0 |
| Tables | Markdown | 0 | 0 | 0 | 0 |
| Tables | DOCX | 0 | 0 | 0 | 0 |
| Images (PNG, JPEG, GIF, BMP, a repeated PNG) | DOCX | 0 | 0 | 0 | 0 |
| Arabic and Hebrew | Markdown | 0 | 0 | 0 | 0 |
| Arabic and Hebrew (`w:bidi` paragraphs) | DOCX | 0 | 0 | 0 | 0 |
| No headings | plain text | 0 | 0 | 0 | 0 |
| Text page (LibreOffice export of the images DOCX; its images were not JPEG and were omitted) | PDF (beta) | 0 | 0 | 0 | 0 |

In the images book, the 104-byte PNG, 653-byte JPEG and 97-byte GIF are stored with their source sizes as `OEBPS/images/image-0001.png`, `image-0002.jpg` and `image-0003.gif`. The BMP is omitted with its note and causes no message.

For an image part with no bytes, EPUBCheck reports two errors: `MED-004` (`Image file header may be corrupted.`) and `PKG-021` (`Corrupted image file encountered.`). Both writers omit an image with no bytes, or whose bytes do not start with the signature of its declared type, so neither error can come from an empty or mistyped image part. For the same reason, HTML output has no empty `data:` URI.

Books from Markdown and DOCX were also [opened in three independent readers](../../../engineering/independent-readers.md#epub-in-three-readers-checked-by-hand).

### EPUB output implementation and tests

The EPUB writer is in `core/src/rich_content/epub_write.rs` and `core/src/rich_content/epub_write/`.

The tests in `core/tests/epub_output/` check:

- a first, stored `mimetype`;
- well-formed XML in every part;
- a manifest and a spine that resolve;
- navigation targets that exist;
- a round trip through the EPUB reader that keeps headings and text;
- identical bytes from repeated runs (`repeated_conversions_produce_identical_bytes` in `core/tests/epub_output/routes.rs`).

EPUBCheck is a Java tool. It is not shipped with Iqleb, and neither the build nor the ordinary tests run it. `cargo xtask independent-readers` runs it on small books where it is installed. To check one produced book, run EPUBCheck on that book by hand.

## EPUB ingestion (`.epub`)

EPUB 2 and EPUB 3 reflowable books convert to DOCX (the default), Markdown, plain text and HTML. Every target uses the same reader and gives the same reading notes.

EPUB to EPUB is not offered and not planned. Iqleb writes EPUB from DOCX, Markdown, plain text and, as a beta route, PDF; see [EPUB output](#epub-output---to-epub).

Content documents are read as XHTML. No network is used, and nothing in the book is run.

### EPUB package and reading order

`META-INF/container.xml` names the OPF package document. Iqleb uses its first `rootfile` of type `application/oebps-package+xml`. A `mimetype` entry, when present, must read `application/epub+zip`. Package versions 2.x and 3.x are read.

The OPF manifest and spine decide the order. Content documents are read in spine order, including `linear="no"` items. One page break separates consecutive documents that produced content, so a content document with no text or image adds none.

The navigation document and the NCX are tables of contents, not content, so they are not read. A spine that lists a navigation document reads it like any other XHTML document.

Some items are skipped and counted:

| Item | Note |
|---|---|
| A spine item that is an SVG file, such as an SVG cover | `svg` |
| Any other spine item whose media type is not XHTML | `non-text spine item` |
| A manifest item stored outside the package, which is never fetched | `remote resource` |

A spine entry stored outside the package is refused.

### Metadata read from EPUB

Title, creators and language come from the OPF `dc:` metadata. The first title and the first language are kept. All creators are kept as authors. DOCX has one author field, so several authors are written there separated by `; `.

### EPUB text direction

The direction of a paragraph comes from the first of these that applies:

1. The nearest `dir` attribute (or CSS `direction`), or right-to-left for an RTL `lang`: `ar`, `he`, `fa`, `ur`, `yi`, `ps`, `sd`, `ug`, `dv`, `syr` or `ckb`.
2. The first strong character of the paragraph.
3. The default direction of the book, which the language and the `page-progression-direction` of the spine set.

### Supported XHTML in EPUB

| XHTML | Result |
|---|---|
| `h1` to `h6` | Headings of the same level |
| `p`, `div`, `section`, `article`, `figure`, `figcaption`, `dl`, `dt`, `dd`, `caption`, `aside`, `nav`, `header`, `footer` | Paragraphs, one per block of text |
| `aside epub:type="footnote"` | Ordinary paragraphs, in document order |
| `blockquote` | Ordinary paragraphs, counted under `block quote` |
| `ul`, `ol`, `li` | List paragraphs; see [Lists in EPUB](#lists-in-epub) |
| `table`, `tr`, `td`, `th` | A table; see [Tables in EPUB](#tables-in-epub) |
| `em`, `i`, `cite`, `dfn`, `var` | Italic |
| `strong`, `b` | Bold |
| `u`, `ins` | Underline |
| `s`, `strike`, `del`, `sup`, `sub` | Plain text, counted under `text formatting` |
| `code`, `kbd`, `samp`, `tt` | Runs with the `code` style |
| `pre` | Runs with the `code` style that keep their spaces and line breaks |
| `br` | A line break inside the paragraph |
| `rt` | The annotation text in parentheses; `rp` is dropped |
| `img` | A PNG or JPEG image, recognized by its signature, embedded once per package path with its `alt` text |
| `a` | `http`, `https` and `mailto` links keep their target as inert links. Internal anchors and links to other content documents keep only their text |

Whitespace collapses as in a browser, except inside `pre`. No-break spaces stay. Unknown elements are transparent: their text is kept.

#### Lists in EPUB

Lists have up to nine levels. A list paragraph has a bullet, a number, a letter or a roman numeral. Later paragraphs of an item have no marker.

Iqleb reads `start`, `reversed` and `type` on `ol`, and `type` and `value` on `li`:

- An ordered list accepts a signed `start`.
- A `reversed` list counts down from its `start` or, by default, from the number of its direct items.
- The `value` of an item resets the count without changing its direction.
- The displayed number is limited to 0 through 4,294,967,295, as in HTML input.

#### Tables in EPUB

Short rows are padded. A `colspan` adds empty cells and is counted under `table cell span`. The rows of a `tfoot` come after all other rows, also when it is written before `tbody`.

A nested table is flattened into the paragraphs of its cell, in written order, and counted under `nested table`.

### What an EPUB conversion leaves out

Iqleb gives one note per kind, with a count. The location of the note names the first part that contains the construct.

| Note | What is dropped |
|---|---|
| `script` | Script elements; the script is never run |
| `svg`, `mathml`, `audio or video` | The elements of that kind |
| `embedded object` | `iframe`, `object`, `embed`, `applet` and `canvas` |
| `form` | The form controls; the text is kept |
| `styles` | Style sheets, which are not applied |
| `remote image` | Any image that is not a package path, including `data:` URIs. They are never fetched or decoded |
| `image format` | GIF, WebP, BMP and TIFF images, and unreadable image files |
| `missing image` | A reference to an image that the package does not hold |
| `image size` | Images beyond the cap of 64 MiB for the PNG and JPEG data of the book |
| `image in table cell` | An image in a table cell, because a cell carries text only |
| `link target` | The target of a link other than `http`, `https` or `mailto`, such as `javascript:` or `file:` |

Every note from the EPUB reader carries a translatable `reason` (`epub-*` identifiers, translated in every locale), so the desktop app shows it in the interface language.

### EPUB package safety

A book must stay within these limits:

| Limit | Value |
|---|---|
| Input file | 512 MiB |
| Entries in the package | 10,000 |
| Expanded size of the package | 2 GiB |
| Expanded size of each entry | 256 MiB |
| Expansion ratio | 500 to 1, with a floor of 64 MiB |
| XML depth | 32 |
| XML events | 1,000,000 |
| Attributes per XML element | 128 |

The XML text caps apply too.

Every XML part is checked with the XML limits: `.xml`, `.opf`, `.ncx`, `.xhtml`, `.html` and `.htm` entries, except those under `__MACOSX/`. A book is refused when any of these parts is malformed. A broken file that the spine never reaches therefore also refuses the book, and the message names the part.

XML declarations and references are handled like this:

- A DOCTYPE with no internal subset (the XHTML 1.1 and NCX public identifiers) is accepted, and its external identifiers are never fetched.
- The named character references of HTML (`&nbsp;`, `&mdash;`, `&eacute;`) are decoded.
- Processing instructions are ignored.
- A DOCTYPE with an internal subset (`<!ENTITY ...>`), an entity that the HTML table does not define and external entities are refused.

Script files (`.js`) are allowed in the archive and never read or run.

### EPUB refusals

Each refusal names its stage and part:

| Condition | Code | Stage |
|---|---|---|
| DRM; see [DRM and font obfuscation](#drm-and-font-obfuscation) | `encrypted` | `epub-drm` |
| A spine document or image listed as obfuscated | `encrypted` | `epub-drm` |
| Fixed layout; see [Fixed-layout books](#fixed-layout-books) | `unsupported-feature` | `epub-fixed-layout` |
| No `container.xml`, no package document, no `package` element, a wrong `mimetype`, an empty spine, a spine entry that the manifest or the archive lacks, or malformed XML | `malformed` | `epub-container`, `epub-package`, `epub-spine`, `xml` |
| A package version other than 2.x and 3.x | `unsupported-feature` | `epub-package` |
| A refused DOCTYPE or entity | `unsupported-feature` | `xml` |
| A spine entry stored outside the package | `external-resource` | `epub-spine` |
| An entry name with `..`, a root, a drive, a backslash or a colon | `unsafe-path` | `zip-preflight` |
| A package document path in `container.xml` that leaves the archive | `unsafe-path` | `epub-path` |
| An `.exe`, `.dll`, `.bat` or similar entry | `active-content` | `zip-preflight` |
| A nested package, such as a `.zip` or `.docx` entry | `unsupported-feature` | `zip-preflight` |
| No text or image in the whole spine | `unsupported-content` | `epub-content` |
| Package, depth, event or model limits (more than 500,000 model nodes) | `limit-exceeded` | `zip-preflight`, `xml`, `epub-content` |
| A converted book whose text, link targets, image references and image descriptions together exceed 64 MiB | `limit-exceeded` | `epub-content` |

#### DRM and font obfuscation

A book counts as protected by DRM when it holds `META-INF/rights.xml` or `sinf.xml`, or when `encryption.xml` names any method other than the IDPF and Adobe font obfuscation. Iqleb never circumvents DRM.

Font obfuscation declared in `encryption.xml` alone is ignored.

#### Fixed-layout books

A book counts as fixed layout when it has any of these:

- `rendition:layout` of `pre-paginated`;
- an `itemref` with `rendition:layout-pre-paginated`;
- a `fixed-layout` meta;
- an iBooks display-options file that sets `fixed-layout`.

### EPUB reader implementation and tests

The EPUB reader uses the same package and XML safety layer as the other document readers. Its code is in `core/src/rich_content/epub.rs` and `core/src/rich_content/epub/`, and its tests are in `core/tests/epub_import/`.

## FictionBook ingestion (`.fb2`)

FictionBook 2 books convert to DOCX (the default), Markdown and plain text. FictionBook to HTML is not offered. A zipped `.fb2.zip` book converts to the same targets as `.fb2`. Kindle files are unsupported.

No network is used, and nothing in the book is run.

### FictionBook encoding

The XML declaration picks the encoding:

- UTF-8, the default, with or without a byte order mark;
- UTF-16 with a byte order mark;
- ISO-8859-1 and ISO-8859-6;
- the Windows code pages `windows-1250`, `windows-1251`, `windows-1253` to `windows-1257` and `windows-874`. `cp1251` is read as `windows-1251`;
- the DOS code pages `cp437`, `cp866` and the other `cp8xx` pages that Iqleb knows.

Any other declared encoding, such as `koi8-r`, is refused, and the message names the encoding. A byte that is not valid in the declared encoding is refused too.

### Supported FictionBook elements

| FictionBook | Result |
|---|---|
| `description/title-info` | Metadata; see [FictionBook metadata](#fictionbook-metadata) |
| `coverpage/image` | The cover image, first in the document |
| `body/title` | A level 1 heading. The paragraphs of one `title` join into one heading |
| `section/title` | A heading at the depth of the section (level 1 to 6) |
| `p` | A paragraph |
| `subtitle` | A bold paragraph |
| `empty-line` | Nothing; it only separates paragraphs |
| `poem`, `stanza`, `v`, `epigraph`, `cite`, `annotation`, `date` | Paragraphs with the `Quote` paragraph style. The `title` of a poem is a bold paragraph |
| `text-author` | An italic paragraph with the `Quote` paragraph style |
| `emphasis`, `strong`, `code` | Italic, bold, runs with the `code` style |
| `a` | `http`, `https` and `mailto` links keep their target as inert links. Note references and other `#` anchors keep only their text |
| `table`, `tr`, `td` | A table. Short rows are padded, and `colspan` adds empty cells, counted under `table cell span` |
| `th` | A table cell with bold text |
| `image` | A PNG or JPEG `binary`, recognized by its signature, embedded once however often it is used. An image inside a paragraph splits it |
| A second `body`, or one named `notes`, `comments` or `footnotes` | The note bodies, after a page break at the end of the main text, counted under `footnote` |

Whitespace collapses as in a browser. No-break spaces stay. Unknown elements are transparent: their text is kept.

DOCX keeps the `Quote` style. The Markdown writer reports it as a named paragraph style that it cannot carry.

### FictionBook metadata

These parts of `description/title-info` are kept:

| Element | Metadata |
|---|---|
| `book-title` | The title |
| Each `author` | An author: the first, middle and last name, or the nickname. DOCX separates several authors with `; ` |
| `lang` | The language |
| `keywords` | The keywords, split on commas |
| `annotation` | Its paragraphs are the description |

### FictionBook text direction

A paragraph follows its first strong character. A paragraph with no strong character takes the direction of the book, which is right-to-left when `lang` is an RTL language: `ar`, `he`, `fa`, `ur` and the others listed for [EPUB](#epub-text-direction).

### What a FictionBook conversion leaves out

Iqleb gives one note per kind, with a count:

| Note | What is dropped or flattened |
|---|---|
| `footnote` | Note bodies are written as text after the main body, without note links |
| `text formatting` | `strikethrough`, `sub` and `sup` are written as plain text |
| `table cell span` | Merged cells are written as separate cells |
| `image format` | A binary that is not PNG or JPEG, or is not valid base64 |
| `missing image` | A reference to an `id` with no `binary` |
| `remote image` | An `href` that is not a `#` reference; it is never fetched |
| `image in table cell` | An image in a table cell |
| `image size` | Images beyond 4,096 binaries or beyond 64 MiB of retained PNG and JPEG data |
| `link target` | The target of a link other than `http`, `https` or `mailto`, such as `javascript:` or `file:` |

Notes from the FictionBook reader carry no translatable `reason`, so the desktop app shows their English text.

### FictionBook refusals

| Condition | Code | Stage |
|---|---|---|
| An `.fb2` file over 64 MiB, before it is read | `limit-exceeded` | `fb2-input` |
| A DOCTYPE with an internal subset (`<!ENTITY ...>`), any external entity, or an entity that the HTML table does not define | `unsupported-feature` | `xml` |
| An unsupported declared encoding | `unsupported-feature` | `fb2-encoding` |
| Bytes that are invalid in the declared encoding, or in UTF-8 when none is declared | `malformed` | `fb2-encoding` |
| Malformed or truncated XML, or a root element other than `FictionBook` | `malformed` | `xml`, `fb2-root` |
| No text or image in any body | `unsupported-content` | `fb2-content` |
| The depth (32), event (1,000,000) or text limits of the XML layer, more than 500,000 model nodes, or more than 64 MiB of link targets held in memory | `limit-exceeded` | `xml`, `fb2-content` |

Cancellation is checked at every XML event of the book.

### Zipped FictionBook files

A `.fb2.zip` must hold exactly one `.fb2` entry. Its folder and the case of its name do not matter, and `__MACOSX/` entries do not count. Other entries are not read.

| Condition | Code | Stage |
|---|---|---|
| No `.fb2` entry, or more than one | `unsupported-content` | `zip-entry` |
| Over the package limits: 512 MiB of input, 10,000 entries, the expansion ratio, or 64 MiB for the book | `limit-exceeded` | `zip-preflight`, `zip-stream`, `zip-archive` |
| An unsafe, encrypted, executable or nested-package entry, or a file that is not a ZIP | `unsafe-path`, `encrypted`, `active-content`, `unsupported-feature`, `malformed` | `zip-preflight`, `zip-stream`, `zip-archive` |

### FictionBook reader implementation and tests

The FictionBook reader is Iqleb's own and uses the shared XML safety layer. The format is defined by the schema that its author published (`FictionBook.xsd`, BSD-2-Clause). The code is in `core/src/rich_content/fb2.rs` and `core/src/rich_content/fb2/`, and the tests are in `core/tests/fb2_import/`.

## ODT ingestion (`.odt`)

An OpenDocument Text package converts to DOCX (the default), Markdown and plain text. The route is stable. It is a semantic conversion, not office rendering or editing. PDF output from ODT is not offered; see [Document Formats](../documents.md).

`iqleb inspect` shows the same semantic summary as for DOCX, read-only.

### What Iqleb reads from ODT

| Content | How it is read |
|---|---|
| Headings | `text:h`, or a paragraph style with an outline level, to levels 1 to 6 |
| Heading numbers | Kept as text; see [Chapter numbers in ODT](#chapter-numbers-in-odt) |
| Paragraphs | With alignment and direction (`style:writing-mode`), and a page break before the paragraph |
| Text formatting | Bold, italic, underline, strikethrough, font family, size and color, from automatic and named styles with parent inheritance |
| Spaces | `text:s`, tabs and line breaks. Other whitespace follows the OpenDocument collapsing rules |
| Lists | Bullet and numbered lists to nine levels, with start values, continued numbering and nested restarts |
| Tables | With repeated rows and cells |
| Images | Embedded PNG and JPEG, as a `Pictures/` part or inline binary data, with size, title and description |
| Links | `http`, `https`, `mailto` and in-document (`#name`) targets, kept as inert links |
| Document properties | From `meta.xml` |
| Headers and footers | The default, first-page and even-page ones of each master page that the body uses; see [Sections and master pages in ODT](#sections-and-master-pages-in-odt) |

Text inside sections and index bodies is kept. Arabic, Hebrew, CJK and emoji text is kept as written. The direction of a paragraph is that of its style or, without one, that of its first strong character.

DOCX keeps all keywords in one list separated by commas, so a keyword that holds a comma reads there as separate keywords.

In any list, an item that only wraps a nested list does not count when a numbered item comes before it. A bullet, and the text before and after a number, are cut at 64 characters.

### Sections and master pages in ODT

A paragraph or table whose style names a `style:master-page-name` starts a new section with the headers and footers of that master page. Two cases differ:

- The name of the page style already in use gives a page break.
- A name that is not a master page changes nothing.

A master page that no paragraph or table uses adds no section.

The first 64 master pages are read. Later ones are skipped with a `section header or footer` note.

### Chapter numbers in ODT

A heading numbered by the outline style (`text:outline-style`) keeps its number as text in front of the heading, such as `1.1 Scope`, in every output. A reference to a chapter therefore still finds it. The number is fixed text: Word does not renumber it.

The count follows these rules:

- A level that is skipped counts as started.
- A restart (`text:restart-numbering`, or `text:start-value` on the list item) takes its start value.
- A combined number shows each level in the format of that level, joined by dots.
- A heading inside another numbered list takes the number of that list and does not count as a chapter.
- Formats other than `1`, `a`, `A`, `i` and `I` are written with the digits 0 to 9 and counted as `chapter number format`.

These have no number and are not counted:

- a heading marked `text:is-list-header`;
- a heading in a `text:list-header`;
- a second heading in the same list item;
- a heading whose style names an empty list style;
- a heading in a footnote or text box;
- a paragraph (`text:p`) whose own named style has no `style:default-outline-level`.

### What an ODT conversion leaves out

Iqleb gives one note per kind, with its count:

| Note | What happens |
|---|---|
| `footnote` | Note bodies are written after the main body, without note links |
| `comment` | Dropped |
| `tracked change` | Read as accepted |
| `drawing or embedded object` | Shapes, charts, formulas and OLE objects are dropped |
| `form control` | Form controls are dropped |
| `text box` | Written as paragraphs |
| `image format` | Dropped; only PNG and JPEG are carried |
| `missing image` | The reference is dropped |
| `remote image` | A linked image is dropped and never fetched |
| `image size` | Images over the [image limits](#odt-input-limits) are dropped |
| `image in table cell` | Dropped |
| `link target` | Every target other than the supported ones is dropped |
| `table cell span` | Merged cells are written as separate cells |
| `nested table` | Written as paragraphs of the enclosing cell |
| `repeated table cells` | Repeats above 256 are dropped |
| `header or footer table` | Its text is written as paragraphs of the header or footer |
| `section header or footer` | Master pages after the first 64 are skipped |
| `chapter number format` | The number is written with the digits 0 to 9 |
| `text formatting` | Superscript and subscript are written as plain text |
| `heading level` | A heading deeper than level 6 is written as level 6 |

### ODT input limits

A document over one of these limits is refused. The limits on the input file, entries, expansion and entry size are the package limits of DOCX:

| Limit | Value |
|---|---|
| Input file | 512 MiB |
| Entries | 10,000 |
| Expansion ratio | 500 to 1, with a floor of 64 MiB |
| Expanded total | 2 GiB |
| Each entry | 256 MiB |
| XML depth | 32 |
| XML events | 1,000,000 |
| Model nodes | 500,000 |

The memory of repeated table cells is bounded too. The memory held for text, links and style names counts against the memory share of the conversion, and a document that would pass the share is refused as `limit-exceeded`.

Images over a limit are dropped with the `image size` note, and the document still converts:

- an image part over 32 MiB, or an inline image with more than 48 MiB of base64 text;
- images beyond 64 MiB in total;
- images beyond 4,096.

The work can be canceled between XML events.

### ODT refusals

Nothing in the package is executed or fetched. These packages are refused:

| Condition | Code |
|---|---|
| A `manifest:encryption-data` entry, checked before any other part is read, or an encrypted ZIP entry | `encrypted` |
| A `Basic/` or `Scripts/` part, or a `script:event-listener` element | `active-content` |
| A macro, ActiveX, embedded-object or executable part, such as `oleObject.bin` or an `.exe` file | `active-content` |
| No `mimetype` entry | `malformed` |
| A `mimetype` entry that does not name an OpenDocument text document (`text`, `text-web` or `text-template`), such as that of a spreadsheet or presentation | `unsupported-content` |
| A DOCTYPE or a custom entity in an XML part. Every XML part is checked before it is read | `unsupported-feature` |
| An entry name that is not a normalized relative path | `unsafe-path` |
| A nested package, such as `.zip`, `.docx`, `.ods` or `.odp` | `unsupported-feature` |

### ODT reader implementation and tests

The ODT reader is Iqleb's own. It uses the same bounded ZIP and XML safety layer as DOCX and PPTX, with no added dependency and no external office program. The code is in `core/src/rich_content/odt.rs` and `core/src/rich_content/odt/`, and the tests are in `core/tests/odt_import/`.

## ODT output (`--to odt`)

Iqleb writes one OpenDocument Text file from a DOCX, Markdown or plain-text source. The default output extension is `.odt`. The route is stable, and the fidelity tag in the report is `reflowed-editable`.

### What ODT output contains

| Content | How it is written |
|---|---|
| Headings | Named `Heading 1` to `Heading 6` styles with outline levels |
| Paragraphs | With alignment and direction |
| Inline formatting | Bold, italic, underline, strikethrough, font family, size and color |
| Inline code and code blocks | In Courier New, unless the run names its own font |
| Lists | Nested bullet and numbered lists with start values |
| Tables | With a grid border style |
| Images | Block images, PNG and JPEG, stored once per distinct image, with size, title and description |
| Page breaks | As page breaks |
| Links | `http`, `https`, `mailto` and in-document targets of at most 2,048 bytes |
| Metadata | In `meta.xml`. Several authors are written as one name, joined with `; ` |
| Headers and footers | The default, first-page and even-page ones of every section |

Spaces, tabs and line breaks are encoded so that they survive reading. The header row of a table is written as an ordinary row, because pandoc 3.1.3 drops the text of an ODT header row.

An image larger than the text area of the A4 page, 17 × 25.7 cm, is scaled down to fit it, and its aspect ratio is kept.

### Sections in ODT output

Each distinct set of headers and footers is one master page: `Standard`, `Section2`, `Section3` and so on, at most 64. A section whose set differs from the section before it starts with `style:master-page-name` on its first paragraph, as LibreOffice writes a converted section break.

A section that starts with a table, an image or no block starts with an empty paragraph that carries the name. It reads back as an empty paragraph.

### Links inside an ODT document

A `#name` link is written, but the writer writes no bookmark for it to land on. A DOCX table of contents, a DOCX internal hyperlink and a Markdown heading link therefore lead nowhere. They are counted as `link bookmark`.

### ODT output notes

Notes from the source reader come first. The writer adds these:

| Note | Condition |
|---|---|
| `link target` | A target that is not supported or is over 2,048 bytes is dropped |
| `link bookmark` | An in-document link is written but leads nowhere |
| `image format` | An image of another media type, with a header that does not match its type, over 32 MiB or beyond 4,096 images is dropped |
| `list marker format` | A numbered marker is written as a decimal number with a period; see [List markers in ODT output](#list-markers-in-odt-output) |
| `section header or footer` | The document has more than 64 distinct sets of headers and footers. Later sections are written with the set of the section before |

Control characters that XML cannot carry are removed and counted.

### List markers in ODT output

A numbered marker keeps its form when it is a decimal, letter or roman number with a prefix and a suffix of at most 8 characters each, such as `a)`, `(i)` or `IV.`. It is written as a per-level list style, up to 64 distinct styles. Any other marker, or one beyond that limit, is written as a decimal number with a period.

### ODT output limits

More than any of these is refused with `limit-exceeded`:

| Limit | Value |
|---|---|
| `content.xml` | 48 MiB |
| Model nodes | 450,000 |
| All images | 64 MiB |
| Package | 128 MiB |

Cancellation stops the writer between parts and leaves no output. The file is staged privately and committed atomically, and an existing destination survives a refused conversion. `-o -` is refused because the output is binary.

### ODT package layout

The package holds these parts:

1. `mimetype`, first and stored without compression
2. `content.xml`
3. `styles.xml`
4. `meta.xml`
5. `META-INF/manifest.xml`
6. `Pictures/image<N>.<ext>`

Every part carries the ZIP timestamp 1980-01-01, so the same input always produces the same bytes. The file has no script, macro, event listener, external reference or embedded object.

### ODT output implementation and tests

The ODT writer is in `core/src/rich_content/odt_write.rs` and `core/src/rich_content/odt_write/`, and its tests are in `core/tests/odt_output/`.

Tests read every written package back with the ODT reader. The fixtures in `core/tests/fixtures/odt/` are real LibreOffice and pandoc files.

`cargo xtask independent-readers` also opens written files with LibreOffice (`soffice`) and pandoc when they are installed, and prints a visible `SKIP` when they are not; see [Independent readers](../../../engineering/independent-readers.md). These tools are for development only. They are never shipped and never run by the build or the product.

Open a produced file in Word for a full check.

## Jupyter Notebook ingestion (`.ipynb`)

Jupyter notebooks in nbformat 4 convert to Markdown (the default), HTML and plain text. DOCX, PDF and notebook output are not planned.

The reader is Iqleb's own. It treats the file as bounded JSON data, never runs it, and uses no network. `.ipynb` is always a notebook: the tabular JSON reader never sees it.

### Notebook versions

| File | Result |
|---|---|
| `nbformat` 4 with any minor version | Read. A leading UTF-8 byte order mark is accepted |
| `nbformat` 1, 2 or 3, or a major version above 4 | Refused as `unsupported-feature` with the version named: `nbformat 3 is not supported; only nbformat 4 notebooks are read` |
| JSON without an integer `nbformat`, or without a `cells` list | Refused as `malformed` |

### How cells and outputs convert

| Notebook | Result |
|---|---|
| Markdown cell | The blocks that the Markdown reader makes, with its subset and its notes. Raw HTML keeps its text without its tags, scripts are dropped, and only `http`, `https` and `mailto` links keep their target |
| Code cell | One code block: fenced in Markdown, `pre` with `code` in HTML, the lines themselves in plain text |
| Raw cell | Plain paragraphs, one per run of text between blank lines |
| `stream` output | A bold `Output` (`stdout`) or `Errors` (`stderr`) paragraph, then a code block |
| `error` output | A bold `Error` paragraph, then the traceback without its terminal color and link escape sequences, or `ename: evalue` when there is no traceback |
| `execute_result` and `display_data` output | One form of the result, chosen as described below |
| `attachments` of a Markdown or raw cell | Each `image/png` or `image/jpeg` attachment as an image after the cell, named by its attachment name |

An `execute_result` or `display_data` output is shown in the first of these forms that it holds:

1. the first `image/png` or `image/jpeg`, as an image with the first line of `text/plain` as its alt text;
2. `text/markdown`, through the Markdown reader;
3. `text/plain`, under a bold `Result` paragraph (`execute_result`) or `Output` paragraph (`display_data`).

An image that is dropped and counted, for example because its data is not valid, leaves the place to the next form in the list.

The Markdown fence of a code cell carries the kernel language from `metadata.language_info.name` or, without that, `metadata.kernelspec.language`. The name is used when it is up to 32 letters, digits, `+`, `#`, `-`, `_` or `.`. Any other name leaves the fence untagged.

Execution counts, cell ids, tags and other metadata are not shown. The labels `Output`, `Errors`, `Error` and `Result` are fixed English text.

### Notebook title, language and direction

The title is the first heading, else the file name, else `Document` for standard input.

The kernel language is not the document language, so no `lang` is written. A paragraph follows its first strong character, so Arabic and Hebrew cells, sources and outputs keep logical order and render right to left.

### Notebook images

An image is kept only when its bytes are PNG or JPEG data by signature, whatever type the notebook declares. The base64 text may be split over a list of lines. The reader keeps at most 500 images.

| Target | Images |
|---|---|
| HTML | Embedded as `data:` URIs under the caps of the HTML writer: 8 MiB per image and 32 MiB in total |
| Markdown | Omitted and reported |
| Plain text | Replaced by `[image: alt text]` |

### What a notebook conversion leaves out

Nothing in a notebook is executed, fetched, evaluated or rendered as markup. Every target writes cell text as escaped text, and the HTML target carries no script, handler, frame or external reference.

Each kind of dropped content gives one note with a count:

| Note | Content |
|---|---|
| `active output` | `text/html`, `image/svg+xml`, JavaScript (any type naming `javascript`) and Jupyter widget outputs (`application/vnd.jupyter.widget-*`). They are dropped because they can carry active content, and counted even when `text/plain` is kept beside them |
| `output type` | Other types, such as `application/json`, `application/pdf`, `text/latex` and vendor types, and unknown output types |
| `cell type` | Cells of an unknown type |
| `image` | An image that is not valid base64 PNG or JPEG data, or that exceeds a cap |
| `cell attachment` | An attachment of a Markdown or raw cell that is not a PNG or JPEG image |

These notes carry no translatable `reason`, so the desktop app shows their English text.

### Notebook limits and refusals

| Condition | Code | Stage |
|---|---|---|
| A file over 64 MiB, before it is read | `limit-exceeded` | `notebook-input` |
| Invalid JSON | `malformed` | `notebook-json` |
| An object that holds the same key twice | `malformed` | `notebook-json` |
| A file that is not a notebook object | `malformed` | `notebook-format` |
| No `cells` list | `malformed` | `notebook-cells` |
| `nbformat` other than 4 | `unsupported-feature` | `notebook-format` |
| JSON nested deeper than 64 levels, or more than 2,000,000 values (checked before parsing) | `limit-exceeded` | `notebook-json` |
| More than 10,000 cells | `limit-exceeded` | `notebook-cells` |
| More than 100,000 outputs | `limit-exceeded` | `notebook-outputs` |
| More than 16 MiB of cell and output text in total | `limit-exceeded` | `notebook-text` |
| A Markdown cell over the limits of the Markdown reader | `limit-exceeded`, `malformed` | `notebook-markdown` |
| No text or image in any cell | `unsupported-content` | `notebook-content` |

The refusal of invalid JSON says `the JSON is damaged or not valid at line L, col C`, never the wording of the JSON parser. The refusal of a repeated key names the key and its place.

Cancellation is checked every 64 KiB of the JSON scan and at every cell and output.

### Notebook reader implementation and tests

The code is in `core/src/rich_content/notebook.rs` and `core/src/rich_content/notebook/`. The tests are in `core/tests/notebook_import/`, and their fixtures in `core/tests/fixtures/notebook/`.

## Mail ingestion (`.eml`, `.mbox`) (beta)

`.eml` messages and `.mbox` mailboxes are read as documents and convert to `markdown` (the default), `plain-text` and `html`. Every one of these routes is beta; see [Beta routes](../../beta-routes.md#eml-to-markdown).

There is no DOCX route, and a compressed `inbox.mbox.gz` is refused like any other document. Outlook `.msg` files (OLE containers), sending, threading, search and attachment extraction are out of scope.

Mail is untrusted input: nothing is fetched, no script runs, links are inert, and attachments are listed, never extracted.

### Layout of a message

Each message becomes, in this order:

1. a heading with its subject, or `(no subject)` when there is none;
2. one header paragraph with the `From`, `To`, `Cc` and `Date` fields that are present, their labels in bold;
3. the body;
4. when the message has attachments, an `Attachments (n)` heading with one list item per attachment;
5. when the message has inline images, an `Inline images: n` line.

For an EML file the subject and sender also become the document title and author.

Output is semantic and readable, not a rendering of the mail client's view. Headings, paragraphs, lists, tables, links within the inert policy and PNG or JPEG images carry over from HTML bodies. Message styling, remote images, reply threading and the structure of quoted history do not.

### Layout of a mailbox

A mailbox converts to one output by default. Each message has the layout above with its heading numbered `Message 3 of 12: subject`, and a page break (a rule in HTML) separates messages. `--message all` writes one output per message instead; see [One output per message](#one-output-per-message).

No message is dropped silently. A message that cannot be read, because of a hostile structure, encryption or a limit, is marked in place as `This message could not be read (<code>): <reason>` and counted as `unreadable messages`, while the rest of the mailbox converts.

An EML file with such a problem is refused instead. So is a mailbox in which no message can be read, with the reason of its first message. A mailbox saved as UTF-16 is one example.

### Header fields

Header values are decoded, their control characters are replaced by a space and Unicode direction overrides are removed, so a value cannot add a field or reorder the text around it.

A display name or a group name in `From`, `To` or `Cc` that comes from encoded words stands in double quotes when it holds a character with a meaning in an address (`()<>[]:;@\,.` or `"`), with `"` and `\` escaped: `"Doe, Jé" <a@example.org>`. Other names, comments and plain addresses stay as they are written.

The addresses of repeated `To:` and `Cc:` lines are joined with a comma. Of any other repeated field, the first line is read.

### Which parts form the body

A message whose type is `text/plain` or `text/html` is read as one body, also when it has a `name`, unless it has a `Content-Disposition` that makes it an attachment. The default type is `text/plain`. Inside a multipart message, a text part with a name is an attachment unless its disposition is `inline`.

| Multipart type | Body |
|---|---|
| `multipart/alternative` | The first alternative with non-blank plain text, else the first with HTML. The other alternatives are not shown |
| `multipart/mixed`, `related`, `report`, `parallel`, `digest` and unknown types | The text parts in order. Other parts are attachments or inline images |
| `multipart/signed` | The first part, with a `signature` note that signatures are not verified. The signature part is not listed |

White space in any charset, such as a no-break space, and zero-width characters count as blank. A clear-signed text body is plain text and reads as written. `format=flowed` is read as written: soft line breaks are not joined again.

A multipart message must end with a closing line (`--boundary--`). When that line is missing, as in a download that was cut off, the parts that are there are read and an `end of message` note counts the missing lines. A message that is not multipart has no such line, so a cut in it cannot be seen.

### HTML bodies and inline images

An HTML body is read through the [HTML reader](word-markdown-and-markup.md#html-ingestion-html-htm), so scripts, styles, forms, frames, remote images and unsafe links are removed and counted as they are for a page.

A `cid:` reference to a PNG or JPEG inline image of the message is replaced by a data URI before reading, so HTML output embeds those images under the [same caps as other routes](#images-in-html): 8 MiB per image and 32 MiB for all images. No other inline image is embedded.

The `Inline images: n` line and the `inline images` note count every inline image, the embedded ones included.

### Transfer encodings

`7bit`, `8bit`, `binary`, `base64`, `quoted-printable` and uuencode (`x-uuencode`, `x-uue`, `uuencode`, `x-uu`) are decoded. These deviations are accepted:

- the misspellings `7-bit`, `7 bit`, `7bits`, `8-bit`, `8 bit` and `8bits`;
- `quoted printable` with a space, read as `quoted-printable`;
- a base64 body made of several padded chunks;
- spaces after the `=` of a quoted-printable soft line break;
- a comment or a semicolon after the encoding, or a comment after the charset.

A text part that names any other encoding is shown as it is written and counted in a `transfer encoding` note.

A uuencoded block without its `end` line is decoded. A uuencoded text part that is not one well-formed block is listed as an attachment. That is the case when it has:

- words before `begin` or after `end`;
- a line of more than 45 bytes;
- a character outside the uuencode alphabet;
- a line that is longer than its length says, or more than four characters shorter.

### Encoded header words and file names

Header words in RFC 2047 form (`=?charset?B?...?=` and `?Q?`) are decoded, the space between adjacent encoded words is dropped, and a malformed word stays as written.

Attachment and part names also read RFC 2231 forms (`filename*=utf-8''...` and continuations). When a part has both `filename*` and `filename`, `filename*` is listed, whatever their order. The plain `filename` is listed instead when it can be read and `filename*` is blank, lacks one of its numbered pieces or is in a charset that is not decoded.

### Mail charsets

Header words, attachment names and bodies whose part header declares a charset can use the same set of charsets:

| Decoder | Charsets |
|---|---|
| The tables of the HTML reader | UTF-8, UTF-16, US-ASCII, ISO-8859-1 (read as Windows-1252), Windows-1250, 1251 and 1253 to 1257 (including Windows-1255 and Windows-1256), Windows-874 |
| The Arabic and Windows-1255 tables | ISO-8859-6 and ISO-8859-8 |
| The `encoding_rs` library | The other charsets of the WHATWG Encoding Standard, among them `koi8-r`, `koi8-u`, ISO-8859-2, `gb2312`, `gbk`, `gb18030`, `big5`, `shift_jis`, `euc-jp`, `iso-2022-jp` and `euc-kr` |

These other names are accepted:

| Name | Read as |
|---|---|
| `cp874` | `windows-874` |
| `cp932` | `windows-31j` |
| `cp936` | `gbk` |
| `cp949`, `uhc` | `windows-949` |
| `cp950` | `big5` |

A numbered variant such as `iso-2022-jp-2` is decoded when its text stays within `iso-2022-jp`. Otherwise it is a charset that the reader does not decode.

An HTML body that declares its charset only in a `<meta>` tag follows the [HTML reader](word-markdown-and-markup.md#html-ingestion-html-htm), which refuses ISO-8859-6, ISO-8859-8 and the charsets named in the `encoding_rs` row.

Text keeps its logical order, and each paragraph takes its direction from its first strong character.

#### Missing, wrong and unknown charsets

- A part with no charset, or a plain text part that names `us-ascii` but holds other bytes, is read as UTF-8 when valid and otherwise as Windows-1252, with a `text encoding` note.
- Invalid bytes in a declared charset are replaced and counted in an `invalid bytes` note.
- A charset that the reader does not decode, for example `iso-2022-kr`, keeps its ASCII characters, loses its escape sequences and has the rest replaced with U+FFFD. A `text encoding` note names it wherever it occurs: a shown header field, a listed attachment name or a body.

#### Raw bytes in a header

A header may hold raw 8-bit bytes, which RFC 5322 does not allow. A subject, an address field or a parameter such as `filename` is then read as the first of these that fits:

1. UTF-8, when the bytes are valid;
2. the charset of the first shown text that declares one, if the bytes are valid in that charset;
3. Windows-1252, with a `text encoding` note.

Raw bytes inside an encoded word are read in the charset that the word names, also when they are valid UTF-8, and bytes that are not valid in it are replaced and counted. The exception is a word that names `utf-8` but holds other bytes: it is read like the rest of the header.

### Attachments, signatures and encryption

Attachments are listed with name, media type and decoded size (`report.pdf — application/pdf — 12.3 KiB`) and counted in one `attachments` note. Their content is never written or executed. An attachment in an encoding that is not decoded is listed with its coded size.

A nested `message/rfc822` is an attachment and is not opened. Opaque S/MIME signed data (`smime.p7m`) is listed, not unwrapped.

Encrypted messages are refused by name with code `encrypted`:

- PGP/MIME (`multipart/encrypted`);
- S/MIME enveloped data (`application/pkcs7-mime` with `smime-type` `enveloped-data` or without an `smime-type`);
- an inline PGP message, which is a plain or HTML body part with the line `-----BEGIN PGP MESSAGE-----` on its own. [Mail reader enforcement](../../../security/document-processing/13-mail-reader-enforcement.md) gives the exact rule.

### One output per message

`iqleb convert inbox.mbox --message all --to markdown` writes one file per message. `--message` is the same option as `--sheet`, `--table`, `--record` and `--page`.

The file name is the mailbox name, a dash, the message number padded with zeros to at least four digits (wider when the mailbox has 10,000 messages) and the target extension: `inbox-0001.md`, `inbox-0002.md` and so on. Each file holds one message in the layout above, its heading numbered `Message 3 of 12: subject`, with the subject and sender as document title and author.

The rules are those for writing one output per sheet, table or frame:

- `-o` cannot be combined with `all`.
- Existing files are protected (`--overwrite`, `--skip-existing`).
- Two outputs that would share a name are refused before anything is written.
- `--dry-run` plans the files.
- A count above the output ceiling is refused before anything is written. The reader already refuses a mailbox of more than 10,000 messages.

With `--message all`, a message that cannot be read (encrypted, malformed or over a limit) is refused for its own output with its code and reported in the batch summary. It is never replaced by a marker file or skipped silently. The other messages still convert, and the exit code is 1.

#### One selected message

`--message N` converts one message to the normal output name. `N` is a name as listed (`0003` is the third message) or a zero-based index (`2` is the third message), as `--page` takes a zero-based number for the frames named `anim-1.png`. A value made of digits is matched against the names first. A selector that matches no message is refused with `selector-out-of-range` before any output is written.

`iqleb inspect inbox.mbox --list-sheets` (alias `--list-tables`) lists the names and indices. `inspect --message` is refused, because inspection reports the whole mailbox. An `.eml` file has one message and nothing to select.

### Mailbox variants

Messages start at a line that begins `From ` after a blank line, or at the start of the file.

| Variant | Handling |
|---|---|
| mboxo, mboxrd | One level of `>From ` quoting is removed, so `>>From ` becomes `>From ` |
| mboxcl, mboxcl2 | A valid `Content-Length` frames the message, so unquoted `From ` lines inside it stay in the body and no quoting is removed |
| `Content-Length` that does not land on a message boundary | It is ignored, and the message ends at the next separator line |
| No envelope line | The file reads as one message |
| No messages | Refused |

Boundary detection is heuristic: a writer that omits the blank line before `From `, or leaves a body line starting with `From ` unquoted, can split or merge messages.

### Inspecting mail

`iqleb inspect message.eml` reports the bounded semantic summary and the same notes as the conversion (`mode: bounded semantic mail inspection`). Every mail note carries a translatable reason, with its count when the note counts something.

### Mail notes in the report

The mail reader adds these notes. An HTML body also gives the notes of the HTML reader.

| Note | Meaning |
|---|---|
| `attachments` | Attachments are listed and never extracted |
| `inline images` | The message has inline images, embedded or not |
| `signature` | Signed content is shown, and signatures are not verified |
| `unreadable messages` | Messages of a mailbox that are marked in place |
| `end of message` | The closing line of a multipart message is missing |
| `header lines` | Header lines that are not valid fields are skipped |
| `transfer encoding` | Text parts in an unknown transfer encoding are shown as written |
| `text encoding` | Text is read as Windows-1252, or its charset is not decoded |
| `invalid bytes` | Bytes that are not valid in the charset are replaced with U+FFFD |

### Mail limits and refusals

| Limit | Value | Refusal |
|---|---|---|
| Input file | 64 MiB | `limit-exceeded`, `mail bytes`, before the file is read |
| Messages in a mailbox | 10,000 | `limit-exceeded`, `mailbox messages` |
| Header block of one message or part | 256 KiB, 1,000 fields | `limit-exceeded`, `header block bytes`, `header fields` |
| One header field after unfolding | 64 KiB | `limit-exceeded`, `header field bytes` when a folded field grows past it. A single-line field over it is skipped and counted in the `header lines` note |
| MIME nesting depth | 16 | `limit-exceeded`, `MIME nesting depth` |
| MIME parts in a message | 1,000 | `limit-exceeded`, `MIME parts` |
| One decoded text part | 16 MiB | `limit-exceeded`, `decoded part bytes` |
| Decoded text and inline images of a message | 64 MiB | `limit-exceeded`, `decoded body bytes` |
| Decoded text of a mailbox | 64 MiB | `limit-exceeded`, `decoded body bytes` |
| Embedded images of a mailbox | 64 MiB | `limit-exceeded`, `embedded image bytes` |
| Memory of the paragraphs of the plain-text parts and of the blocks and images of the HTML parts | The [memory budget](../tabular/parquet-arrow.md#conversion-memory) of the conversion | `limit-exceeded`, `memory bytes`, for the whole file |
| Boundary parameter | 200 bytes | `malformed` |
| Attachments listed | 1,000 | None: the rest are counted in the heading and one line |

These are refused as `malformed`, `limit-exceeded` or `unsupported-content`, with the stage and resource named:

- a message with no header field;
- a multipart with no boundary, or whose boundary never occurs;
- an HTML part that the HTML reader refuses.

A refusal writes no output and leaves an existing destination and the source untouched. Cancellation is checked for every message and every part, and between the 64 KiB steps of the HTML reader.

[Mail reader enforcement](../../../security/document-processing/13-mail-reader-enforcement.md) holds the enforcement table.

### Mail implementation and tests

The reader is a bounded RFC 5322 and MIME parser of Iqleb's own, built on the code page tables, the HTML reader and `encoding_rs`. Its code is in `core/src/rich_content/mail.rs` and `core/src/rich_content/mail/`, and its tests are in `core/tests/mail_input/`. The caps on embedded images are `MAX_HTML_IMAGE_BYTES` and `MAX_HTML_IMAGES_TOTAL_BYTES`. One output per message uses the fan-out code that also serves sheets, tables and frames. The mailbox is read once and its message index is kept in memory for the outputs of that run, so a 64 MiB mailbox is not split again for every file. A mailbox that changes between files is read again.

The translatable reasons are in `core/src/rich_content/reasons/mail.rs` and `src/locales/<language>/reasons/mail.json`.

`core/tests/fixtures/mail/` holds fixtures written to follow the structures that mail programs write:

| Fixture | Content |
|---|---|
| Thunderbird | Multipart with a PDF attachment and `format=flowed` |
| Apple Mail | An alternative with an inline image, and an HTML-only message with an inline image |
| Gmail | An alternative with quoted-printable HTML and encoded names |
| Outlook | An HTML-only Windows-1252 message with a script and Word styles |
| Arabic | One message in Windows-1256 and one in UTF-8 |
| Hebrew | One message in Windows-1255 |
| Mailboxes | One mboxrd and one mboxcl2 |

The fixtures are authored for the tests and are not copies of anyone's mail. The tests generate a mailbox of 5,000 messages.

`core/fuzz` has the targets `eml_import` and `mbox_import`. They are seeded from these fixtures and from hostile cases: deep nesting, boundary bombs, oversized and injected headers, malformed encoded words, encrypted bodies and lying `Content-Length` values.

## Safety and diagnostics of the document readers

This section covers several document readers, not only those on this page. Each rule names the formats it applies to.

### Links are inert

URLs in PDF, Markdown, HTML, AsciiDoc, reStructuredText and DOCX are stored as literal text data. They are never resolved, fetched or verified over the network.

| Link | Result |
|---|---|
| PDF link annotation with a plain `http`, `https` or simple `mailto` target | A link on the page text; see [Links from a PDF](pdf-conversion.md#links-from-a-pdf) for the exact rule |
| Any other PDF link annotation that does not refuse the PDF | The page text is kept and the target is dropped without a note |
| Markdown or DOCX link that is plain `http`, `https` or simple `mailto` | Text and target are kept |
| Markdown or DOCX link to a place in the same document | Text and target are kept without a note |
| Any other Markdown or DOCX link, such as one to a local file or network share | The text is kept and the target is dropped with a note |

The scheme is matched case-insensitively: `HTTP://EXAMPLE.COM/A`, `Https://` and `MAILTO:` keep their targets. The target is written unchanged, without lower-casing the scheme. Every other check applies to those forms as to lower-case ones.

### Links inside the same document

A same-document link is `#fragment` in Markdown and `w:hyperlink w:anchor` in DOCX, as in every table-of-contents entry.

| Conversion | Result |
|---|---|
| Markdown output from Markdown | The `#fragment` target is kept |
| DOCX to Markdown | The bookmark name becomes the `#bookmark` target |
| Markdown to DOCX | `w:hyperlink w:anchor="fragment"` is written |

The place that a link points to is not written. The DOCX writer adds no `w:bookmarkStart`, because a heading is not a reliable slug for a bookmark name. A Markdown link whose target is `#install` therefore opens Word at no place until a bookmark of that name exists.

These fragments are dropped with the note:

- an empty fragment. A DOCX `w:hyperlink` with an empty `w:anchor` is refused as `malformed` instead;
- a fragment with whitespace, control characters, markup delimiters or a second `#`;
- a fragment that makes the whole link target, `#` included, longer than 2,048 bytes. A fragment of 2,047 bytes is the longest kept.

### Bounds on document packages

Strict ceilings on XML entity recursion, decompression ratios and nested element depths protect against document bombs.

The element depth ceiling of 32 applies to every XML part of an Office package that the reader opens, including the relationship parts. A refusal names the part.

A DOCX part that the converter never reads is not scanned for depth, so Word's deeply nested web settings do not block a conversion. Examples are `word/webSettings.xml`, `word/settings.xml`, the font table, the theme, `customXml/` and `docProps/app.xml`. Every other bound still applies to such a part, among them its size, the compression ratio, the entry count, the package totals, and the refusal of DTDs and processing instructions.

### DOCX package entries that are not XML

An `.xml` entry of a DOCX package that is not XML does not refuse the document when no relationship chain from `_rels/.rels` reaches it. Examples are a binary `customXml/item1.xml` and an AppleDouble `__MACOSX/word/._document.xml` that macOS tools add when they zip a folder again. An AppleDouble file is also accepted under the names `._[Content_Types].xml` and `._*.rels`, because it is never read as structure.

These parts always need a balanced root element and are refused as `malformed` without one:

- `[Content_Types].xml`;
- every `.rels` part, including `__MACOSX/_rels/.rels`, and `__MACOSX/[Content_Types].xml`;
- `docProps/core.xml`, `word/document.xml`, `word/styles.xml` and `word/numbering.xml`;
- every part that a relationship reaches, a `__MACOSX/` entry included.

Only the root-element check and the text decoding checks (UTF-8 and UTF-16) are waived, and only for an entry that no relationship reaches or an AppleDouble file:

| Entry | No relationship reaches it | A relationship reaches it |
|---|---|---|
| Not valid UTF-8, such as real AppleDouble bytes or a PNG stored as `customXml/item1.xml` | Converts | Refused with `the XML is not valid UTF-8` |
| Starts with a UTF-16 byte order mark but is not valid UTF-16, such as `FF FE FD` | Converts | Refused with its `UTF-16 part` refusal |

The scan of an unreferenced entry stops at its first byte that does not decode:

- An unreferenced entry that is well-formed but holds a DOCTYPE or an entity is refused. So is one that holds a DOCTYPE or an entity before that byte. One that holds it after that byte converts.
- The depth, event and text limits apply to the part before that byte.
- The size, ratio, package and entry-count limits and the entry-name checks apply to every byte of every entry.

A package with both a relationship cycle and an entry that does not decode, reached or not, is refused with the sentence about the cycle, not the one about decoding. Whether Word opens such a package is not verified.

### Structured notes

Conversions record structured notes with the fields `code`, `severity`, `location`, `construct`, `action`, `fidelityImpact` and `message`.

### Files that are refused

These files are refused without creating empty or corrupt output files:

- encrypted PDFs;
- PDFs with Launch, GoToR, SubmitForm, ImportData, JavaScript or external file specifications;
- password-protected DOCX and ODT files;
- corrupt ZIP packages;
- DOCX, PPTX, ODT and EPUB packages with macro, ActiveX or embedded-object parts;
- DOCX and PPTX files that load content from outside the package, such as a linked picture. A hyperlink to a local file or network share does not refuse the file: its text is kept and its target is dropped.

The data workbook of a chart and an attached template, in a DOCX or PPTX file, and the document-library metadata of a DOCX file are not read and do not cause a refusal.

An encrypted PDF is refused with one wording, whether it needs a password to open or carries only an owner password that restricts printing or copying: "this PDF is encrypted (password or permission protection) and Iqleb does not read encrypted PDFs; save an unprotected copy, for example by printing it to PDF, and convert that".

A file specification counts as external when it has one of these:

- a `/FS`, `/Win`, `/Mac`, `/Unix` or `/DOS` key;
- no `/EF` entry that holds an indirect reference;
- a non-name token where a key belongs;
- a dictionary that never closes;
- a reference to it from an action.

### Files embedded in a PDF

A PDF embedded file attachment is a `/Filespec` whose `/EF` holds an indirect reference. It is never read or decoded and does not cause a refusal. The conversion keeps the page text and adds one `unsupported-content` note that gives the "embedded file attachment" count.

The reference is not resolved, so a target that is missing or not a stream still counts. The `/F` and `/UF` entries are labels that are never opened, whatever text they hold.

All of these count the same:

- an attachment listed in the `/Names /EmbeddedFiles` tree of the catalog or in its `/AF` array;
- an attachment made by a `/FileAttachment` annotation, also when the annotation itself is written inline in the `/Annots` array of the page;
- an attachment written as its own object, or inline as a direct dictionary in a `/Names` array, the `/AF` array or the `/FS` entry of the annotation.

For architecture and security boundaries, see [Document Formats Architecture](../../../architecture/document-formats.md) and [Document Processing Security](../../../security/document-processing.md).
