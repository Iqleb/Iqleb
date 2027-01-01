# PDF conversion routes

This page describes what each conversion from PDF writes: tables, headings, lists, links, Word documents, Markdown, HTML and EPUB. It is part of [Document formats](../documents.md). Two other pages describe the reader that these conversions share:

- [Reading PDF files](pdf-reading.md): which PDF content is read, and what is refused.
- [PDF page layout](pdf-layout.md): lines, columns, reading order and text direction.

| Target | `--to` | Status | Description |
|---|---|---|---|
| Word | `docx` (the default) | Stable | [PDF to Word](#pdf-to-word-reflow-pdf-rightarrow-docx) |
| Markdown | `markdown` | Stable | [PDF to Markdown](#pdf-to-markdown) |
| HTML | `html` | Stable | [PDF to HTML](#pdf-to-html---to-html) |
| Plain text | `plain-text` | Stable | [PDF to plain text](word-markdown-and-markup.md#pdf-to-plain-text) |
| EPUB | `epub` | Beta | [PDF to EPUB](#pdf-to-epub---to-epub-beta) |
| PowerPoint | `pptx` | Beta | [PDF to PowerPoint](../presentations.md#converting-pdf-to-powerpoint-beta) |
| Excel workbook | `xlsx` | Beta | [PDF tables to XLSX](#pdf-tables-to-xlsx-beta) |
| Other table formats | `csv`, `tsv`, `psv`, `json`, `jsonl`, `parquet`, `arrow`, `ods` | Beta | [PDF tables to other table formats](#pdf-tables-to-csv-tsv-psv-json-jsonl-parquet-arrow-and-ods-beta) |

## PDF to Word reflow (`.pdf` $\rightarrow$ `.docx`)

Iqleb turns the supported content of a PDF into an editable Word document. It writes native Word elements: paragraphs, tables and embedded pictures.

A PDF places content at fixed coordinates, and a Word document is flowing text. Iqleb favors editing over appearance: coordinates and printer page layout become Word text flow, not text boxes at absolute positions. The result is not pixel-identical to the PDF. A `PDF fixed-page geometry` note reports this on each conversion.

Two other pages describe what is read and in what order:

- [Reading PDF files](pdf-reading.md) covers the [supported PDF content](pdf-reading.md#supported-pdf-content) and the [work bounds](pdf-reading.md#work-bounds).
- [PDF page layout](pdf-layout.md) covers the [reading order](pdf-layout.md#lines-and-reading-order), [columns](pdf-layout.md#columns) and [page boxes](pdf-layout.md#page-boxes-and-text-direction).

### What becomes editable in Word

| In the PDF | In the DOCX |
|---|---|
| Printed text line | A paragraph of its own. Wrapped lines are not joined into one paragraph, and the font size is not carried over |
| Heading or list item | A heading or list paragraph, inferred by the PDF import for every PDF route that is not a slide route; see [Headings and lists from a PDF](#headings-and-lists-from-a-pdf) |
| Simple data table | A Word table; see [Detection limits](#detection-limits) |
| JPEG image | An embedded picture |
| Page that holds only one full-page JPEG image | A label paragraph and the picture, which cannot be edited; see [Page fallbacks](pdf-layout.md#page-fallbacks) |
| Boundary between pages | A page break |
| `/Link` annotation with a `/URI` action | A hyperlink on the words under its rectangle, as in every PDF route that writes hyperlinks; see [Links from a PDF](#links-from-a-pdf) |

When the import finds no heading and no list item, every text line outside a table is a plain paragraph.

### Document properties from a PDF

The conversion copies four entries of the PDF's Info dictionary into `docProps/core.xml`:

| Info entry | DOCX property |
|---|---|
| `/Title` | `dc:title` |
| `/Subject` | `dc:subject` |
| `/Author` | `dc:creator` (the creator) |
| `/Keywords`, split at commas | `cp:keywords` |

The `/Lang` entry of the catalog becomes `dc:language`.

These properties are not copied: the creation and modification dates, `/Creator`, `/Producer`, custom entries and every XMP property except the title.

A property string is decoded as PDFDocEncoding, as UTF-16BE with a byte order mark or as UTF-8 with a byte order mark.

#### Title from XMP

When the Info dictionary gives no title, Iqleb uses the `dc:title` of the XMP packet in the catalog's `/Metadata` stream. A title in the Info dictionary always wins.

The packet is read only when it is at most 1 MiB, both raw and decoded, and passes the XML checks of the other XML readers: no `DOCTYPE` or entity declarations, and bounded depth, events and text. The title text comes from the first `rdf:li` of an `rdf:Alt`, or from a plain `dc:title` element.

A missing, oversized, undecodable or malformed packet is ignored. It causes no note and no refusal.

#### Where the Info dictionary is found

Iqleb uses the `/Info` of the newest trailer. It starts at the classic trailer or the cross-reference stream dictionary that the last `startxref` names. It then follows `/Prev` until a trailer carries `/Info`, for at most 64 trailers, and stops at a cycle.

A hybrid file uses its classic trailer. A file whose trailer cannot be found uses the last classic `trailer` that has an `/Info`.

#### Indirect and damaged property values

`/Info` can be a reference or a direct dictionary. A property can be a string or a reference to a string object, and Iqleb follows at most 8 references.

A property is left out with a `could not be decoded` note when its value is another kind of object, a stream, a missing object, a cycle or a longer chain of references. A missing `/Info` adds no note. An encrypted file is refused before any property is read.

### DOCX page, table and picture sizes

The DOCX writer uses the same size rules for PDF, Markdown and every other document input. It writes a page size (`w:pgSz`) and margins (`w:pgMar`) into every section, so that nothing it writes runs past the page edge. These rules never change text. Sizes are in twips (1/1440 inch).

#### DOCX page size and margins

| Input | Page size |
|---|---|
| PDF whose first page has every side between 4 and 22 inches | The size of that first page |
| PDF whose first page has any other size | US Letter (12240 × 15840), not A4 |
| Markdown and every other document input | US Letter (12240 × 15840), not A4 |

The margins are always 1 inch (1440) on every side. The text width is therefore the page width minus 2880 twips, which is 9360 on Letter. The text height is the page height minus 2880 twips, which is 12960 on Letter.

#### DOCX table width

A table has a fixed layout (`w:tblLayout` fixed), and its width (`w:tblW`) is the text width. A table inside a list item is indented and narrower by that indent.

The width is split equally across the columns, and the last column takes the remainder. The `w:tcW` of every cell repeats the width of its column. A column is never narrower than 1 twip.

The side margins of a cell are 108 twips, the Word default. They shrink to a quarter of the column width when that is less. A table of 60 or more columns therefore still shows its text, wrapped inside narrow columns.

#### DOCX picture size

A picture wider than the text width or taller than the text height is scaled down to fit both. It keeps its aspect ratio, and its width and height are at least 1 EMU. The size is the same in `wp:extent` and `a:ext`. A smaller picture keeps its size.

A page kept as a picture that is rotated must also leave room for the label paragraph above it, so its limits are smaller.

Image pixels are never resampled.

### Tables that follow each other in DOCX

Word and LibreOffice read two `w:tbl` elements with nothing between them as one table. The DOCX writer therefore puts an empty paragraph (`<w:p/>`) between two tables that follow each other directly, for PDF, Markdown and every other document input. A table followed by anything else gets no extra paragraph.

### DOCX styles

The DOCX writer defines how headings, code, links and tables look, so that a converted file does not read as undifferentiated body text. The styles are the same for PDF, Markdown and every other document input.

| Element | Style |
|---|---|
| Heading | `Heading 1` to `Heading 6`: bold, kept with the next paragraph, 12 pt before and 6 pt after, outline levels 1 to 6 |
| Code | The `code` character style: Courier New with light gray shading (`F2F2F2`) |
| Link | The `Hyperlink` character style: blue `0563C1`, single underline |
| Table | The `Table Grid` table style: single 0.5 pt borders on every edge and between cells |

The heading sizes are:

| Heading | Size | `w:sz` |
|---|---|---|
| `Heading 1` | 16 pt | 32 |
| `Heading 2` | 14 pt | 28 |
| `Heading 3` | 13 pt | 26 |
| `Heading 4` | 12 pt | 24 |
| `Heading 5` | 11 pt | 22 |
| `Heading 6` | 11 pt | 22 |

#### Code blocks in DOCX

A Markdown code block is one paragraph of `code` text, so it is monospace, shaded and has no gaps between its lines. A block of N lines has N-1 line breaks. The newline that ends the last line is not written as a trailing `w:br`, so Word and LibreOffice show no empty line after the block. A block whose last line is empty keeps that line.

#### Hyperlink style in DOCX

Every hyperlink run carries the `Hyperlink` style, unless the run has a character style of its own, which wins. The DOCX reader ignores the `Hyperlink` style on a link, so the style does not change the Markdown or plain text that is read back from the file.

#### Table header row in DOCX

The first row of every table is marked as a header row (`w:tblHeader`), which Word repeats on each page. The table style makes that row bold (`w:tblStylePr` `firstRow` with `w:tblLook`). The writer does this even when the source marks no header row, so the first row is always the header, as in Markdown.

#### Paragraph spacing in DOCX

| Paragraph | Space after |
|---|---|
| Body paragraph from Markdown or plain text | 8 pt (`w:spacing w:after="160"` in the document defaults), with single line spacing |
| Heading | The spacing of its heading style |
| Table cell | None (`w:after="0"` in the `Table Grid` style) |
| Text line from a PDF | None, from the `Iqleb tight` paragraph style |
| Item of a tight Markdown list | None, from the `Iqleb tight` paragraph style |
| Last item of the outermost tight list | 8 pt, which separates the list from the paragraph that follows |
| Item of a loose Markdown list (blank lines between items) | 8 pt |

The `Iqleb tight` style is based on `Normal` and sets `w:after="0"`. It keeps the lines of a converted PDF, and the items of a tight list, at the line pitch of the source.

List items are Word list paragraphs (`w:numPr`) with their bullets and numbers in `word/numbering.xml`. [Lists in DOCX output](markdown.md#lists-in-docx-output) describes how lists are written.

### Output verification

`iqleb convert --verify` accepts PDF and Markdown input with `--to docx`, at a structural level. Before the file is published, Iqleb checks the package for content types, relationship targets and image parts that can be decoded. It compares the sequence of paragraph texts with the text of the document model that the writer received. The check does not claim an identical Word layout. See [DOCX structural verification](../../cli.md#docx-structural-verification-markdown-and-pdf-to-docx).

Markdown output has a structural level too, for PDF, DOCX, ODT, EPUB, FB2, IPYNB, HTML, RTF, RTFD, text clipping and plain text input. The file must be UTF-8 without NUL, have the reported byte length and have balanced code fences. The sequence of blocks, and the letters and digits of each block, must equal those of the document model that the writer received. See [Markdown structural verification](../../cli.md#markdown-structural-verification-document-routes-to-markdown).

### Common exporter outcomes

These are the results of converting PDFs from common exporters to DOCX on Linux. They were measured on 2026-11-24, except the last row, which was measured later. The [document interoperability record](../../../engineering/document-interop.md) holds the commands, versions and hashes.

| Exporter PDF | Outcome |
|---|---|
| LibreOffice 24.2 Writer: default, PDF/A-1b, PDF/A-2b, PDF/UA, untagged | Supported: text, lists, link and Arabic in order |
| LibreOffice 24.2 Writer: a header and two rows between paragraphs | Supported: the paragraph before, a Word table, then the paragraph after |
| LibreOffice 24.2 Draw: one full-page JPEG scan | Supported with a note: kept as a picture that cannot be edited (`image-only page`) |
| LibreOffice 24.2 Draw: one lossless (Flate) scan | Refused: the page has no text and no JPEG image. Iqleb has no OCR |
| LibreOffice 24.2: password-protected | Refused: encrypted |
| Chromium 158 print: headings, lists, links, Arabic, no table | Supported |
| Chromium 158 print: a table with a kerned header word | Supported: becomes a Word table |

In the Writer exports, a table with a header and one data row beside other text stays text lines, such as `Name Value` and `Alpha 42`. A table of three or more rows, header included, becomes a Word table.

### DOCX implementation and tests

The reflow is in `core/src/rich_content/pdf_to_docx/reflow.rs`. The DOCX writer is in `core/src/rich_content/docx_write/`, with the styles in `styles.rs` and the page, table and picture sizes in `plan.rs` and `blocks.rs`. The properties are read in `core/src/rich_content/pdf/metadata.rs`, `xmp.rs` and `structure/trailer.rs`.

`core/tests/pdf_exporter_outcomes.rs` covers the exporter outcomes of the committed fixtures. `core/tests/docx_write_spacing.rs`, `core/tests/docx_write/styles.rs` and `core/tests/docx_write/page_layout.rs` cover spacing, styles, sizes and adjacent tables. `core/tests/docx_write_lists.rs` covers lists. `core/tests/pdf_import_document_info.rs` covers the Info dictionary.

## Headings and lists from a PDF

Iqleb marks headings and list items when it converts PDF to DOCX, Markdown, HTML, EPUB or plain text. PDF to PPTX keeps its positioned boxes and carries the text without these marks.

Iqleb uses the structure tags of the PDF when it has usable ones. Otherwise it infers headings from text size and lists from the glyph or number at the start of a line. Text in a table cell is never inferred to be a heading or a list item, and neither is any line of a PDF to PPTX conversion.

In tagged and untagged PDFs, lists keep up to nine levels, which are an outer level and eight nested ones. Deeper items stay at the ninth level.

### Headings and lists from PDF tags

When the catalog has a `/StructTreeRoot`, the tags decide:

| Tag | Result |
|---|---|
| `H1` to `H6` | Heading levels 1 to 6 |
| `H` | Heading level 1 |
| `L`, `LI`, `Lbl`, `LBody` | List items, nested by the number of enclosing `L` elements |
| `Lbl` | The marker of its item |

Text is matched to the tree through its marked-content ids. A heading or an item that spans several lines becomes one paragraph. Custom roles (`/RoleMap`) are not followed.

A tree is ignored, never refused, when it is cyclic, is deeper than 32 levels, has more than 20,000 elements or is otherwise malformed. A tree that resolves no marked content counts as absent. In these cases, the rules for untagged PDFs apply.

### Headings in an untagged PDF

The body size is the size that carries the most characters in the document. A line is a heading when all of these are true:

- its size is at least 1.2 times the body size;
- it has at most 120 characters;
- it does not end with a period;
- it is not next to a line of its own size that continues it. Such a line is at most twice the line height away. A wrapped heading therefore stays text.

Levels 1 to 3 follow the distinct larger sizes in descending order. A line of a fourth size stays a paragraph. Bold text at body size is not a heading.

### Lists in an untagged PDF

A line is a list item when it starts with a marker and a space, and the line before or after it does too. One such line alone stays a paragraph. These are the markers:

| Marker | Written as |
|---|---|
| Bullet: `•`, `◦`, `▪`, `-`, `–`, `—`, `·` | The marker is kept. Markdown writes a bullet |
| Private-use bullet of the Symbol and Wingdings fonts: U+F0B7, U+F0A7, U+F076, U+F0D8, U+F0FC | `•`. Markdown writes a bullet |
| Number of one to three digits: `1.`, `1)`, `(1)` | The number is kept |
| Lowercase letter: `a.`, `a)` | The marker is kept. Markdown writes a bullet |

The marker is removed from the text and stored as the marker of the item. An item whose left edge is farther in than that of the previous item is nested. Continuation lines of an untagged item stay paragraphs.

### Bullets drawn apart from their text

Some programs draw a bullet as a piece of its own. LibreOffice, for example, writes it in a smaller symbol font a few points left of the item. Iqleb joins such a glyph to the nearest piece to its right on the same baseline, before it forms tables and lines. The marker and its text are then one line and one list item, not a table row with two columns.

Only the bullet glyphs in the table of markers are joined. A PDF to PPTX conversion keeps them apart.

The private-use glyphs of Symbol and Wingdings are joined only in a second pass. It runs for a page that would otherwise be refused, and joins only on a line that holds the glyph and one other piece. This keeps the tables of every page that converts without the second pass. A list that reads as a two-column table of marks and text stays that table.

#### Bullet glyphs that stay in a table cell

A glyph that stands for no value in a table cell stays in that cell. Iqleb does not join a glyph in any of these cases:

- A drawn vertical line stands before the glyph, another stands between it and the piece to its right, and the two lines start or end at the same height.
- Another such glyph is the piece before or after it on the line.
- A row of three or more pieces holds two neighbors in the same two columns, unless the first of the two reads as a list label.
- Another piece stands to its left on the line, and the piece to its right is more than four text heights away.
- Another piece stands to its left on the line, the piece to its right has no letter, and the glyph is a dash.

For the third case, these read as a list label:

- a number, one character or a small Roman numeral, with a dot or bracket;
- a word with a colon;
- a bare number or character, in the first column only.

Also for the third case, the first column of a table counts only for a glyph that is itself in a row of three or more pieces, because a list often starts at the same edge as the table below it.

#### Table glyphs that read as list markers

Without any of these signs, a glyph reads as a marker. Known cases in which a table glyph is taken for a marker are:

- in the first column of an unruled table, when its row has only two pieces;
- in a narrow table without a header, where every such glyph stands before words;
- below a header that reads as a list label;
- beside a divider that starts and ends elsewhere than the border, as with joined cells above and below it.

The opposite also happens: a bullet left of a box whose top or bottom is level with a frame around both reads as a table cell.

### Numbers drawn apart from their text

reportlab `ListFlowable` and fpdf2 draw the number of a list item as a separate piece, even 2 points off the baseline of a larger or smaller item text. Text drawn this way can look like text set side by side, for which a page is refused.

When a page would be refused as side-by-side text and no table is found, Iqleb tries once more. It joins each number marker to the piece on its baseline to its right. A number marker is one to three digits, optionally followed by `.` or `)`. The page converts when no side-by-side text is left. A page that converts without this attempt is not affected.

### Accuracy and implementation of headings and lists

The measured false-positive rate is 0 of 200 seeded PDFs that hold only body text. The other PDF fixtures of the repository give no false heading or list item either. The tests in `core/tests/pdf_outline/` pin both results.

`core/tests/fixtures/pdf-outline/generate.mjs` produces the fixtures in its folder, except `word-bullets.pdf` and `word-bullets-tagged.pdf`. LibreOffice 24.2 exported those two, untagged and tagged, from a DOCX with the five private-use bullets.

The tags are read in `core/src/rich_content/pdf/outline/tags.rs`, and headings and list items are inferred in `outline/infer.rs` beside it. The bullets drawn apart from their text are judged in `core/src/rich_content/pdf/marker_cells.rs`.

## Links from a PDF

A `/Link` annotation with a `/URI` action becomes a hyperlink on the text under it. The DOCX, HTML, EPUB and Markdown writers write the link. Iqleb never opens or fetches the target. PDF to PowerPoint reads no link annotations.

### Link targets that are kept

The target must pass the check that the DOCX, HTML and EPUB readers use, and be at most 2,048 bytes. The check accepts:

- `http` and `https` with a host and no user information;
- `mailto`.

### Links that are dropped

These links are dropped without a note, and their text stays:

- a target that the check does not accept or that is too long;
- an internal destination (`/Dest` or `GoTo`);
- a `Named` action, and every other action that does not refuse the PDF;
- a hidden annotation;
- an annotation without a usable `/Rect`;
- a rectangle that matches no text;
- a link on a line whose text Iqleb rewrites, by bidirectional reordering, by character cleaning or by joining the text of an annotation to the line;
- a link over text that is read only through an annotation, such as `FreeText` or a form field.

A `GoToR`, `Launch`, `JavaScript`, `SubmitForm` or `ImportData` action refuses the PDF.

Links on rewritten lines are dropped because the rewrite moves characters. Mapping every position through it would need an index per character on every cleaned line, for a case that is rare in linked text. Links over annotation text are dropped because that text is synthesized at an approximate width, so a rectangle over it would be a guess.

### How a link is matched to text

A link covers the text under the quadrilaterals of its `/QuadPoints`, or under its `/Rect` when it has none:

1. A line matches when it overlaps the rectangle vertically by at least half its height.
2. A word on that line is linked when the center of its position lies inside the rectangle horizontally.
3. The whitespace between two words of the same link joins them.

When several annotations match a word, the first in `/Annots` order wins.

Iqleb keeps one horizontal extent for each shown string and interpolates the positions of its characters evenly. A link therefore snaps to whole words. Glyph advances are not used, because they would add width tables to every kept extent for a precision below one word.

### Links that wrap over several lines

Each quadrilateral (eight numbers, with the corners in any order) counts as its bounding box. A link that wraps over several lines therefore links only the words inside each quadrilateral. A rotated quadrilateral is matched by its bounding box too.

`/QuadPoints` is ignored, and `/Rect` is used, when it:

- is empty;
- does not hold a multiple of eight numbers;
- has an entry that is not a finite number;
- has more than 512 quadrilaterals.

### Links in headings, lists and tables

A link is kept when tagged lines are merged, when a list marker is cut and when a line becomes a heading. A link that spans two merged lines is one hyperlink. A link inside a detected table cell is kept as a hyperlink in the paragraph of that cell, on the routes that write a document.

### Limits for links

| Resource | Limit |
|---|---|
| `/Annots` entries read per page | 512. The rest are ignored, never refused |
| Link rectangles per page (quadrilaterals, or one `/Rect` per annotation) | 512 |
| Extents per line | 512 |
| Extents per page | 32,768 |
| Target | 2,048 bytes |

This work is reserved through the PDF budget while the page is processed. The extents are kept on every page of a PDF that is read as a document, not only on pages with links, because the table reader uses them to place the words of a joined line. The reservation for extents is 32,768 times 48 bytes, where 48 bytes is the capacity that a growing line can hold per extent. A page without links reserves that part and nothing for link targets.

### Implementation of PDF links

The links are read and matched in `core/src/rich_content/pdf/links.rs`, and the tests are in `core/tests/pdf_links/`. A link is stored in the document model as `Run.link`. The glyph advances that matching does not use are in `FontWidths`.

## PDF to Markdown

`iqleb convert report.pdf --to markdown` reads the PDF with the same semantic import as the Word route and writes it with the same Markdown writer as DOCX to Markdown. The default target of a PDF is `docx`. Choose Markdown with `--to markdown` or a `.md` destination.

| PDF content | In the Markdown |
|---|---|
| Text line | A paragraph |
| [Inferred heading](#headings-and-lists-from-a-pdf) | A `#` heading |
| [Inferred list item](#headings-and-lists-from-a-pdf) | A `-` or `1.` item |
| Simple table | A GFM table |
| `/Link` annotation with a `/URI` action | A Markdown link; see [Links from a PDF](#links-from-a-pdf) |
| Boundary between pages | A `<!-- iqleb:page-break -->` marker |
| Image | Omitted, because the writer has no image export. One `image block` diagnostic gives the number |

A line that the import does not infer as a heading or list item stays a paragraph. The writer escapes it, so it reopens as the same text.

Anything else that the Markdown writer cannot express is omitted with a diagnostic and a count, under the usual construct names of that writer. See also [what the three routes share](#rules-shared-by-the-markdown-html-and-epub-routes).

## PDF to HTML (`--to html`)

`iqleb convert report.pdf --to html` reads the PDF with the semantic import of the Word route and writes it with the HTML writer. The default target of a PDF is `docx`. Choose HTML with `--to html` or a `.html` destination.

| PDF content | In the HTML |
|---|---|
| Text line | A `p` with a `dir` attribute |
| [Inferred heading](#headings-and-lists-from-a-pdf) | `h1` to `h6`. Only tagged PDFs reach below `h3` |
| [Inferred list](#headings-and-lists-from-a-pdf) | Nested `ul` and `ol` |
| Simple table | A table |
| `/Link` annotation with a `/URI` action | An `a` element; see [Links from a PDF](#links-from-a-pdf) |
| JPEG image | A `data:` URI, within the per-image and total size caps of the HTML writer. A note marks an image over the cap |

The output is reflowed. Columns, page numbers, headers, footers, fixed geometry and page breaks are not reproduced. Pixel-faithful HTML is not offered.

The rules of the HTML writer apply: all text is escaped, links are inert, and no script, event handler or external resource is written. What that writer omits, such as images over the cap, link targets and control characters, is reported under its own constructs with a count. See [HTML output](html-ebooks-and-mail.md#html-output---to-html) and [what the three routes share](#rules-shared-by-the-markdown-html-and-epub-routes).

## PDF to EPUB (`--to epub`, beta)

`iqleb convert book.pdf --to epub` reads the PDF with the semantic import of the Word route and writes it with the same EPUB writer as the other document routes. The default target of a PDF is `docx`. Choose EPUB with `--to epub` or an `.epub` destination. The route is beta because the PDF import is heuristic.

The output is always reflowable EPUB 3. Columns, headers, footers, page numbers, coordinates, font sizes and pagination are not reproduced. Fixed-layout EPUB is not offered, because the semantic model does not keep page geometry. Pages are never rasterized.

### EPUB content

The book holds paragraphs with a `dir` attribute each, simple tables and JPEG images. The images are packaged as files under `OEBPS/images/`. PDF link annotations become hyperlinks on the text under them; see [Links from a PDF](#links-from-a-pdf).

The package follows the [EPUB output](html-ebooks-and-mail.md#epub-output---to-epub) rules: one XHTML file per chapter, a navigation document, a stylesheet and a deterministic identifier. Repeated runs therefore write identical bytes.

A document whose paragraphs are mostly right-to-left sets the package `page-progression-direction` to `rtl`.

Anything that the EPUB writer omits is reported under its own constructs with a count.

### EPUB title, language and metadata

| Metadata | Source, in order of preference |
|---|---|
| Title | `/Title` of the PDF Info dictionary, `dc:title` of the XMP packet, the first heading, the file name, or `Document` for standard input |
| Language | `/Lang` of the catalog when it is a valid language tag, otherwise `und` |
| Author, subject and keywords | `/Author`, `/Subject` and `/Keywords` of the Info dictionary |

The XMP title follows the rules of [Title from XMP](#title-from-xmp). There is no option to edit metadata or set a cover.

### EPUB chapters

The chapters come from the [inferred headings](#headings-and-lists-from-a-pdf) and a size bound. The writer also starts a new chapter at a paragraph, table or image boundary when the current chapter reaches 256 KiB. A book has at most 2,000 chapters.

The navigation document has one entry per inferred heading.

Chapters are never built from groups of pages. A PDF with no headings becomes a run of chapters bounded by size, and its navigation document has one entry.

### EPUB validation

A PDF to EPUB book passed EPUBCheck 5.3.0 with no message; see [EPUBCheck results](html-ebooks-and-mail.md#epubcheck-results). The [three-reader check](../../../engineering/independent-readers.md#epub-in-three-readers-checked-by-hand) used books from Markdown and DOCX, not from PDF.

## Rules shared by the Markdown, HTML and EPUB routes

### Omissions and notes of the three routes

The diagnostics name these constructs. The first two also give a count:

| Construct | Meaning |
|---|---|
| `image-only PDF page` | Pages that hold only an image are omitted. The diagnostic lists the page numbers, up to 50 |
| `PDF drawings` | Lines, shapes and shadings are omitted |
| `PDF fixed-page geometry` | Reported as flattened in every conversion, because the output is reflowed. The result is never described as lossless |

### Refusals of the three routes

Nothing is written when a PDF is refused:

| PDF | Code |
|---|---|
| Encrypted | `encrypted` |
| With active content | `active-content` |
| With external content | `external-resource` |
| Without text, where the pages hold only images or drawings | `unsupported-content`, stage `reflow`, with the words "Iqleb does not run OCR" |

### Report fields of the three routes

| Field | Value |
|---|---|
| `document.pages` | The page count |
| `document.fallbackPages` | The number of image-only pages that were omitted |
| `document.fidelity` | `reflowed-editable` |

### Arabic, Hebrew and mixed-script lines

Arabic, Hebrew and mixed-script lines are written as the text that the import read, in the order it produced. The HTML writer assigns the direction of each paragraph. The order and direction rules are those of the PDF import; see [Page boxes and text direction](pdf-layout.md#page-boxes-and-text-direction).

### Implementation and tests of the three routes

The Markdown import is in `core/src/rich_content/pdf_to_markdown.rs`. The HTML and EPUB routes share `core/src/rich_content/pdf_to_html.rs`. The tests are in `core/tests/pdf_to_markdown/`, `core/tests/pdf_to_html/` and `core/tests/pdf_to_epub/`.

## PDF tables to XLSX (beta)

`iqleb convert report.pdf --to xlsx` writes each table that Iqleb detects in the PDF as one sheet of a workbook. It takes the tables from the same PDF import that feeds PDF to DOCX, and reads no other content: text and pictures outside a table are not in the workbook. The workbook is written offline, in process. The [product boundary decision](../../../architecture/decisions/product-boundary-families-and-routes.md) lists PDF to tabular among the beta routes that cross format families.

Each sheet is named by page and by the order of the table on that page, such as `p3-t1`. Sheets follow page order, then top to bottom.

### Cells of a PDF table

Cells are text only, and a cell is byte-identical to the text that the import extracts. Iqleb does not:

- infer types: `007`, `1e3`, `2024-01-31` and `=1+1` stay text and never become numbers, dates or formulas;
- clean up the text;
- add a header row;
- select columns;
- merge cells.

### Right-to-left PDF tables

A table whose cells with letters are mostly right to left keeps the logical column order: the rightmost column on the page is column A. The report then says `right to left, columns in logical order`. Cells made only of digits do not count.

### Notes of the PDF table routes

Two notes describe the detected tables. Neither is a loss note. `--fail-on-loss` still refuses every PDF table route before it starts, whether or not anything would be lost; see [Document conversions](../../notes.md#document-conversions).

| Note | Content |
|---|---|
| `pdfTablesDetected` | Every sheet with its rows, columns, direction and confidence, and how the tables were found |
| `pdfTablesLowConfidence` | The sheets to check |

The `pdfTablesDetected` note names the source of the tables in one of three ways:

| Text | Meaning |
|---|---|
| `from alignment alone` | Every table came from text alignment |
| `from ruling lines` | Every table came from ruling lines |
| `from alignment and ruling lines` | Both occurred. The entry of each ruled table then ends with `from ruling lines` |

The confidence is `low` when the page is rotated or the table has two rows, which are too few to confirm alignment. Otherwise it is `high`. The label is a heuristic, not a measured probability.

### Limits and refusals of the PDF table routes

A file with more than 256 tables, or a table with more than 1,024 columns, is refused with `limit-exceeded` before anything is written.

The PDF import has limits of its own: 4,096 bytes for a string, 50,000 text items for a page, and the [PDF input limits](../../../security/document-processing/02-pinned-limits.md) for the file, such as 512 MiB and 10,000 pages. A cell, a row count or a workbook beyond the XLSX limits therefore cannot be reached.

An encrypted or malformed PDF is refused as in every other PDF route. Cancellation is checked between pages and before the file is committed.

A PDF with no table is refused with `no-table-detected`. The message gives the number of pages that:

- hold text that is not one grid;
- hold only a picture, because a scanned page has no text layer and no text is recognized from pictures;
- hold nothing.

The message also says that a table is detected from text aligned in one rectangular grid or from a grid of ruling lines.

### PDF tables to CSV, TSV, PSV, JSON, JSONL, Parquet, Arrow and ODS (beta)

`iqleb convert report.pdf --to csv` writes one detected table to a file that holds one table. The detection and its limits, the cell text, the right-to-left rule and the confidence labels are those of the XLSX route.

Every column is text. The columns are named `c1`, `c2` and so on, because a PDF table has no header row that Iqleb could trust.

#### Choosing a PDF table

| Selector | Result |
|---|---|
| None | The first table. For ODS, a workbook with every table |
| `--table N` | The table with that index, counted from 0 as for `--sheet` |
| `--table p3-t1` | The table with that name |
| `--table all` | One file per table, beside the input, named `report-p3-t1.csv` |

`--table all` handles name collisions, numbering, `--output-dir`, `--skip-existing` and failures of single items as `--sheet all` does. It cannot be combined with `-o`.

`iqleb inspect report.pdf --list-sheets` does not list PDF tables. `iqleb inspect report.pdf` prints their number, and with `--json` the `pdfTables` list in `pdf` gives the names of the first 32.

The `pdfTablesDetected` note names the written table with its rows, columns, direction and confidence. When the PDF has more tables than were written, it says `of N detected`. A table with low confidence also gets a `pdfTablesLowConfidence` note.

#### PDF tables to ODS

Without a selector, `iqleb convert report.pdf --to ods` writes one workbook with a sheet for each detected table, named like `p3-t1`. The cells are text only, there is no header row, and the notes are those of the XLSX route. With a selector, ODS output holds one table per file, like the other formats in this section.

#### Table formats that PDF does not convert to

PDF tables do not convert to delimited text with a custom delimiter (`--to delimited-text`), MessagePack, BSON or CBOR.

### Detection limits

Iqleb finds tables in two ways: from the alignment of the text, and from the ruling lines drawn on the page. These rules belong to the PDF import, so they also decide which tables the document routes, such as PDF to DOCX, write as tables. The text rule runs first. Ruling lines are a second source, used where the text rule finds no table or joins several ruled tables into one.

A page can hold several tables. In the table routes, each one is a sheet of its own, in reading order.

These layouts are not recognized:

- a table with merged headers;
- a table with another table nested in a cell;
- a table drawn only with horizontal rules, when its text does not align in columns;
- a table that continues on the next page, as one table: the part on each page is a separate sheet, and joining the parts is a non-goal.

No table is found on a scanned page. The table routes refuse a PDF in which no page has a table, such as a PDF that holds only scans. [Page fallbacks](pdf-layout.md#page-fallbacks) describes the scans that refuse every PDF route.

#### Tables from aligned text

A table is a run of consecutive rows of two or more cells whose cells sit on the same column positions.

- A row with fewer cells keeps its column positions and leaves the missing cells empty.
- A new table starts at a gap between rows of at least twice the row pitch, or at cells that do not fit the column positions.
- A table on a page with other text needs at least three rows. Two rows of two cells beside a heading stay side-by-side text.

Any other row of several cells, such as a row inside the width of a table, refuses the page as side by side. Staggered prose columns are the exception; see [Columns](pdf-layout.md#columns).

#### Text around a table

Single full-width lines around a table stay paragraphs. One or two rows of left and right header text above the first table, such as an invoice number and a date, stay paragraphs too.

Lines of a bullet list do not count as text inside the width of a table found from the text, whatever the size of the table, when both of these are true:

- they start more than one text height before the second column of the table;
- they stand wholly above or below every table of the page.

A line belongs to such a list when it starts with a [bullet glyph](#headings-and-lists-from-a-pdf) and a space, or when it follows a line of the list within two line heights and does not start further left. It must also overlap the line directly before it from left to right, so a list beside another list or beside a paragraph still refuses the page.

#### First or last row drawn as one line

A cell can stand so close to the next cell that the two read as one line. Chromium does this with its cell spacing of 2 pt (`Gamma 19`). Without a special rule, such a row would stay a paragraph after a three-row table.

A single line directly above or below a table becomes its first or last row when all of these are true:

- its distance from the table is the row pitch of the table, within half a text height;
- it has as many words as the table has columns;
- each word starts within one text height of a column of the first row of the table;
- the line does not share its row with other text.

Any other line stays a paragraph, such as one with more or fewer words than columns or one further from the table. A line that shares its row with other text is not split.

The words are placed where the PDF draws them. When the line has no kept positions, they are [estimated from the character count](#word-positions), and the line can then hold at most four words.

#### Tables with joined cells in every row

Some programs leave so little space between cells that a whole row reads as one line. WeasyPrint draws such tables: its default cell padding leaves 3 pt between cells (`2414 6993`).

A page that would otherwise be refused as side by side is read as a table when a header row of at least two pieces of text is followed by at least two matching rows. The cells of these rows need no clear gap. A piece is a stretch of text that the program drew in one go. All of these conditions apply:

- each row has as many whitespace-separated words as the header;
- a piece holds at most four words;
- no piece has links or more than one font;
- a line holds at most 16 words;
- each word fits its column by one of the two alignments below.

| Alignment | Condition for a word |
|---|---|
| Left | It starts within one text height of the header word in its column |
| Right | It starts at or after the left edge of its header column, within one text height, and ends before the next header column. The words of at least two such rows share a right edge in the column, within one text height |

Right alignment covers the numbers of LibreOffice Calc, which prints them right-aligned under a left-aligned header. `13` and `1954` start at different places in one column but end together. The table is read in the columns of the header. Each column is judged on its own, so a sheet that mixes left-aligned text columns with right-aligned number columns is one table.

These pages stay refused:

- a header over a single such row;
- a header over rows whose right edges do not line up;
- a header or row with a piece of more than four words, such as two prose columns that match row for row;
- a line with more than 16 words;
- a line of more than four words whose pieces do not cover its text.

A table of at least eight rows read this way can have text above or below it that sits inside its width, such as a centered title or page number. Text between its rows still refuses the page, and a shorter table with such text above or below it is refused too.

#### Word positions

The reader keeps the real start and end of every piece that the program drew, and places a word from them, not from the character count of the line. This is why a line can hold up to 16 words: the 10-column `libreoffice-pdf-calc-small` sheet of the producer corpus converts this way.

Inside one piece, the position of a word is estimated from its character count. A whole line is estimated in the same way when its pieces do not cover its text, or when the page has a link annotation, because the positions are not kept there after the links are placed. Such a line can be split into at most four words.

#### Tables from ruling lines

Ruling lines are read when the text rule finds no table on a page. This finds a ruled table whose text is too ragged to align, with empty cells or short rows, which the text rule refuses or reads as prose.

A ruled grid becomes a table when all of these are true:

- it has at least three vertical and three horizontal lines, which make two columns and two rows;
- the vertical lines have one extent, and the horizontal lines span them within 4 pt;
- at least four cells hold text. Each text item is assigned to a cell by its center;
- no two items stand on one line inside a cell;
- no item crosses a column line;
- no other text is within one line height of the edge of the grid.

The text rule is overridden in one case only. When every row of the tables it found lies inside a ruled grid, and at least one of these tables spans two or more grids, the grids replace the tables. Adjacent ruled tables with the same columns are split this way. The grids do not replace tables found through [joined cells in every row](#tables-with-joined-cells-in-every-row).

A page with rules but without such a grid is read from its text alone. Underlines, a rule under a title, a box around a paragraph, a page border and a single rectangle never make a table.

#### Ruled tables with joined cells or touching text

A page that is still refused as side by side gets one more try with its ruled grids. This try has two different rules:

- A line that crosses a column line of the grid is cut at its word gaps into one piece per column. Each word goes to the column in which it starts. LibreOffice Writer draws cells a few points apart, so the cells of a row first read as one line. On a page with a link annotation the word positions are not kept, and the line is not cut.
- Other text declines the grid only when its vertical center is strictly between the top and bottom lines of the grid. Writer leaves no gap around a bordered table, so a paragraph that touches the table from above or below becomes a paragraph before or after it.

The table is kept only when the text outside it does not sit side by side. A header row of two cells over a grid therefore stays refused. Pages that convert without this try are not affected by it.

#### Ruling lines that are not used

The ruling-line rule ignores or declines these cases, and their text is then read by the text rule alone:

| Case | Reason or limit |
|---|---|
| Slanted lines and curves | Not read as rules |
| Dashed rules | Each dash is a short segment |
| Merged cells | A line of a different length inside the grid declines it |
| Nested tables | Overlapping grids decline both |
| Large grids | More than 16,384 cells |
| Many grids | Only the first 16 on a page are used |
| Tables drawn only with horizontal rules | No vertical lines |
| Tables across pages | Each page is read alone |

At most 4,096 rules are collected per page.

#### Measured detection results

The results below come from a synthetic corpus of 12 pages that the test builds. No real-world PDFs were available. 10 of the 12 pages were detected, and all 10 were detected correctly:

| Page | Result |
|---|---|
| Unruled and ruled statement grids | Detected |
| Arabic (unruled and ruled) and Hebrew statements | Detected, right to left |
| Grid on a rotated page | Detected, low confidence |
| Two grids on one page | Detected as two sheets, `p1-t1` and `p1-t2` |
| Statement under a title line | Detected. The title stays a paragraph and the grid is the table |
| Invoice with a header block and line items | Detected. The header stays paragraphs and the empty cells stay empty |
| Grid with an empty cell | Detected. The missing cell is empty |
| Merged header over two columns | Missed, refused as side by side |
| Nested table inside a cell | Missed, refused as side by side |

The workbook was opened and read back identically in LibreOffice and openpyxl on Linux. Microsoft Excel and other systems were not exercised.

#### Implementation and tests of table detection

The text rule is in `core/src/rich_content/pdf/tables.rs` and the ruling-line rule in `core/src/rich_content/pdf/ruled_tables.rs`. The table routes are in `core/src/rich_content/pdf_tables.rs` and `core/src/convert/pdf_tables.rs`. The corpus is in `core/tests/pdf_tables_xlsx/corpus.rs`. The path collector gathers the ruling lines; see [PDF path collector](../../../engineering/pdf-path-collector.md).
