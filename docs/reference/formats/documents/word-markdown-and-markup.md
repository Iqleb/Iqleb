# RTF, HTML, plain text and markup documents

This page describes how Iqleb reads RTF files, RTFD bundles, macOS text clippings, HTML pages, plain text, AsciiDoc and reStructuredText, and how it writes plain text. Word input is described in [Reading Word documents](docx-reading.md), and Markdown in [Markdown documents](markdown.md). [Document formats](../documents.md#supported-formats--conversion-directions) lists the targets, the default and the stability of every route.

## Rich Text Format (`.rtf`)

RTF is an input only. An `.rtf` file converts to DOCX (the default), Markdown and `plain-text`. There is no route from RTF to HTML.

Iqleb reads the structure and text of the file, not the appearance of its pages. Nothing is fetched, and embedded objects are never run.

### RTF structure

| Structure | Source in the file |
|---|---|
| Paragraphs | `\par`. `\sect` also reads as a paragraph break |
| Line breaks | `\line`. `\column` also reads as a line break |
| Page breaks | `\page` |
| Headings, levels 1 to 6 | `\outlinelevelN`, or a paragraph style named `heading N` |
| Bold, italic, underline, font size | The character properties of the text |
| Strikethrough | `\strike` and `\striked` |
| Lists | `\listtable` and `\listoverridetable`, or the older `\pn` group |
| Tables | `\trowd`, `\intbl`, `\cell` and `\row` |
| Hyperlinks | `\field` with a `HYPERLINK` instruction, including `\l` bookmarks |
| Pictures | `\pict` with PNG or JPEG data |
| Title, author, subject and keywords | `\info` |

Merged table cells are read as separate cells. Short rows are padded with empty cells. The cells of a nested table (`\nestcell`) become paragraphs of the cell that holds it.

### RTF lists

Bullet and numbered lists come from `\listtable` and `\listoverridetable`, through `\ls`, `\ilvl` and `\levelnfc`, or from the older `\pn` group. A level with no number, `\levelnfc255`, makes no list item.

Each level counts from its start value, or from 1 when it has none. The start value is a number from 0 to 32,767 and comes from one of these:

- `\levelstartat` of the list;
- `\levelstartat` of a list override;
- `\pnstart` of an older `\pn` list. Such a list starts again when its `\pnstart` changes.

Letters and roman numbers are kept (`\levelnfc1` to `\levelnfc4`, `\pnucltr`, `\pnlcltr`, `\pnucrm` and `\pnlcrm`) and are always followed by a period. Any other number format is written with digits.

### RTF pictures

Iqleb reads PNG (`\pngblip`) and JPEG (`\jpegblip`) pictures outside tables, stored as hexadecimal text or as `\bin` data. The `\picwgoal` and `\pichgoal` values give the size.

A picture in the `pib` property of a shape is read too: `{\shp{\*\shpinst ... {\sp{\sn pib}{\sv {\pict ...}}}}}`. It is read once, also when the `\shprslt` of the shape repeats it. Any other shape property, such as `fillBlip`, adds no picture or text.

Text in `\shprslt`, such as the caption of a grouped picture, is kept as paragraphs of its own after the picture. When the shape interrupts a list item or a heading, the rest of that item or heading continues as a plain paragraph. The item is therefore counted once, and the heading is not repeated.

### RTF characters and code pages

Text is read in the code page that `\ansicpg`, `\ansi`, `\pc` or `\pca` sets, or in the one that `\fcharset` or `\cpg` gives for the font. Text that names no font uses the `\deff` font. Iqleb reads these pages:

- Windows-1250 to Windows-1257, and Windows-874;
- CP437, CP720, CP737, CP850, CP852, CP857 and CP860 to CP866;
- ISO-8859-6 and UTF-8.

Iqleb also reads `\u` escapes with surrogate pairs, and these special characters: `\emdash`, `\endash`, `\bullet`, the quote controls, `\~`, `\_`, `\tab` and `\line`. Of an `\upr` group, the Unicode half is read.

A character that XML 1.0 cannot carry is removed, with the same `control character` note as for [plain text](#encoding-of-a-plain-text-document).

#### Fallback text after a Unicode escape

The fallback after `\u` is skipped, for the number of characters that `\uc` gives. A control word or symbol in the fallback counts as one character, as the RTF specification says:

- One that stands for a character, such as `\endash` or `\~`, is dropped with the fallback.
- Any other, such as `\par`, `\tab` or `\b`, still takes effect.

A brace ends the fallback.

#### Symbol and Wingdings text

Text in a font that the font table names Symbol or Wingdings is read as the characters that the font shows. This holds for a plain byte, `\'xx`, `\{`, `\}`, `\\` and a `\u` code from `F020` to `F0FF`. For example, `5 {\f1 m}g` reads as 5 μg.

A code with no character is left out and counted in a note. A `\u` code outside that range is already Unicode and is kept.

### RTF text direction

Text keeps its logical order. `\rtlpar` and `\ltrpar` set the direction of the paragraph, and `\rtlch` and `\ltrch` the direction of a run. `\qr` and `\ql` read as the logical start or end, by the direction of the paragraph.

### RTF links

Only `http`, `https`, `mailto` and in-document (`#bookmark`) targets are kept, with the same policy for inert links as in DOCX. For any other target, Iqleb keeps the link text, drops the link and counts it. A target with a character that Iqleb cannot read is dropped and counted in the same way.

### Content left out of an RTF document

Each kind of content below gives one `unsupported-content` or `unsafe-content` note with its count:

| Content | What happens |
|---|---|
| Headers and footers | Left out |
| Embedded OLE objects (`\object`) | Left out, never read or run |
| Fields other than hyperlinks | The stored result text is kept and the instruction is not evaluated, except for a `SYMBOL` field without a result |
| Pictures of other types (EMF, WMF, Mac PICT, DIB) | Left out |
| Pictures in a table, also from the `pib` property of a shape | Left out |
| Footnotes and endnotes | Left out |
| Fonts, colors and highlight | The text is kept. The note counts the text spans |
| Hidden text (`\v`) | Left out |
| Text deleted or moved away with tracked changes (`\deleted`, `\mvf`) | Left out |

[Reading Word documents](docx-reading.md) describes `SYMBOL` fields for both formats.

#### Groups that Iqleb does not know

A `{\*\...}` group that Iqleb does not know is never interpreted. Its content is read only to find where the group ends.

When such a group stands in the body and holds text or binary data, a `content-left-out` note names it and counts it. `--fail-on-loss` then refuses the conversion. See `contentLeftOut` in [Conversion notes](../../notes.md).

An unknown `{\*\...}` group that stands outside the body or holds no content gives no note. Neither does a group that is known to hold only document settings or bookkeeping.

A group in the body that Iqleb does not know and that does not start with `\*` is read as ordinary body text.

### RTF limits and refusals

A file that is refused leaves an existing output file as it is. The refusals are:

| Code | Cause |
|---|---|
| `malformed` | The file does not start with `{\rtf`, or it ends before every group and `\bin` payload closes |
| `unsupported-feature` | Text needs a code page that Iqleb cannot read |
| `limit-exceeded` | The file is over one of the limits below |
| `needs-memory` | The text and tables that the reader holds do not fit in the memory budget of the conversion |

The code page can be named by `\ansicpg` or by the `\fcharset` of a font. Shift JIS, GBK, Big5, Windows-1258 and Mac Roman are examples of pages that Iqleb cannot read. An escape that appears only in the skipped fallback of a `\u` does not count.

| Resource | Limit |
|---|---|
| Input size | 64 MiB |
| Group nesting depth | 100 |
| Control word length | 32 letters |
| Control word parameter | 10 digits |
| Text | 8 MiB |
| Text runs | 500,000 |
| Paragraphs, tables and pictures as blocks | 200,000 |
| Table cells | 200,000 |
| Fields and links | 100,000 |
| Pictures | 1,024, each 16 MiB, 64 MiB together |

A `\bin` payload outside a picture is skipped by its declared length and counted against the input. A length past the end of the file is `malformed`. The time to read a file is linear in its size.

### Fidelity

An RTF conversion keeps meaning and editable structure, never page appearance. The [RTF fidelity profile](../../../architecture/document-formats/4-fidelity-profiles/3-matrix-v2-formats.md#rtf-rtf) gives the contract.

Output of WordPad and Word has not been checked yet. Most of the RTF test files are written by hand in the shapes that these programs emit (groups, `\fonttbl`, `\listtable`, `\field`, `\pict`, `\rtlpar`).

#### Checked LibreOffice output

One test file is real output of LibreOffice Writer 24.2.7.2. It holds headings, a bullet list and a numbered list, a table, PNG and JPEG pictures, an `https` and a `mailto` link, and an Arabic and a Hebrew paragraph. This is what Iqleb reads from it:

| Content | Kept | Not kept |
|---|---|---|
| Headings | The level and the font size | The bold, because headings carry their own weight |
| Lists | The bullets (`\levelnfc23`) and the numbers `1.`, `2.` | The indents (`\fi`, `\li`) and the `\listtext` label that Writer repeats before each item |
| Table | Rows and cell text | Column widths (`\cellx`) and cell padding |
| Links | The `HYPERLINK` targets and the text | The link color. Writer writes the color and underline of a link as a color span, which the `text formatting` note counts |
| Arabic and Hebrew | The text in its logical order, and the right-to-left paragraph | A direction on the runs |

Writer gives each heading `\outlinelevelN` and also the outline list `\ls1`, whose levels are `\levelnfc255` (no number). Iqleb keeps the heading level and does not make the heading a list item.

Writer stores pictures in two ways, and Iqleb keeps both with the same size rules:

- A picture anchored as a character is `{\pict ... \picscalex2400 ... \picwgoal30 ...}`. It keeps its bytes and its scaled size (0.5 inch), and stands as an image block after an empty paragraph.
- A picture anchored to a character or paragraph, the default of Writer for an inserted image, is written only inside a shape: `{\shp{\*\shpinst ... {\sv {\pict ...}}}}`. Iqleb reads it from the `pib` property of the shape as an image block.

The Arabic and Hebrew text is read from `\u`, with its `?` fallback skipped. `\rtlpar` makes the paragraph right-to-left, and `\qr` reads as its start. The runs have no direction of their own, because Writer closes the properties of each run with `\ltrch`.

These parts of the file are dropped without a note: the style sheet, the default font (`\deff`, `\fonttbl`), the page size and margins, `\generator`, and the empty `\info` dates.

### RTF implementation and tests

The reader is `core/src/rich_content/rtf.rs`, with its parts in `core/src/rich_content/rtf/`. The parser is Iqleb's own, is bounded and adds no dependency. It builds the document model that all document routes share, so every writer for that model works with RTF.

The fuzz target is `rtf_import` (`core/fuzz/fuzz_targets/rtf_import.rs`). The tests are in `core/tests/rtf_*`.

The LibreOffice file is `core/fuzz/corpus/rtf_import/libreoffice-24.2.rtf`. It was converted without a user interface from the flat ODT source in [`core/tests/fixtures/rtf-libreoffice/`](../../../../core/tests/fixtures/rtf-libreoffice/README.md), which records the command.

## RTFD bundles (`.rtfd`)

An `.rtfd` bundle is a macOS folder that holds an RTF file and its attachments. It converts to DOCX (the default), Markdown (`--to markdown`) or plain text (`--to plain-text`). These routes are beta and macOS-first.

Iqleb treats an `.rtfd` folder as one input and never looks inside it for separate files. This holds for the glob patterns of the command line, `iqleb inspect`, `iqleb convert` and the folder planner of the desktop app.

### Text and attachments of a bundle

The text comes from `TXT.rtf`, read by the rules for RTF above. An exact match of that name is preferred. Otherwise, a name that differs only in the case of ASCII letters is used.

A `\NeXTGraphic <name>` reference is resolved against the regular files directly inside the bundle. The name is read as UTF-8, whatever the code page of the document is, or in that code page when its bytes are not valid UTF-8. It also matches a file whose name differs only in Unicode normalization. `.DS_Store` is ignored.

The placeholder after `\NeXTGraphic` is dropped, so that no stray character reaches the output. It is either the byte `0xAC` that TextEdit writes directly after the attachment group ([Cocoa RTF](https://developer.apple.com/library/mac/documentation/Cocoa/Conceptual/AttributedStrings/Tasks/RTFAndAttrStrings.html)), or an object replacement character (`U+FFFC`).

PNG and JPEG attachments outside tables are embedded when their header is valid. These attachments are left out and counted in one `rtf-attachment-omitted` note:

- a missing attachment;
- a file of another type;
- an image with dimensions over the limit of the image reader;
- an attachment inside a table cell.

### RTFD refusals

A bundle is refused in these cases:

| Code | Cause |
|---|---|
| `unsafe-path` | A symbolic link, as the bundle itself or as an entry in it |
| `unsafe-path` | A nested folder |
| `unsafe-path` | An unsafe attachment name, even inside a table cell. An unsafe name contains `/`, `\` or `\0`, or is `.` or `..` |
| `malformed` | A plain file with the extension `.rtfd`, not a folder |
| `malformed` | No `TXT.rtf` in the bundle |
| `limit-exceeded` | More than 1,024 entries |
| `limit-exceeded` | A `TXT.rtf` over 64 MiB |
| `limit-exceeded` | An attachment over 16 MiB |
| `limit-exceeded` | More than 64 MiB in total |

The [RTF limits and refusals](#rtf-limits-and-refusals) also apply to the content of `TXT.rtf`.

### RTFD implementation and tests

The reader is `core/src/rich_content/rtfd.rs`, and the tests are in `core/tests/rtfd_and_text_clipping.rs`. The `rtf-attachment-omitted` note is defined in `core/src/rich_content/reasons/rtf.rs`. The fuzz target is `rtfd_import` (`core/fuzz/fuzz_targets/rtfd_import.rs`). It tests bundles in memory through `read_rtfd_entries`, without touching the disk.

## macOS text clippings (`.textClipping`)

A `.textClipping` file converts to DOCX (the default), Markdown (`--to markdown`) or plain text (`--to plain-text`). These routes are beta and macOS-first.

A clipping stores the same content in several forms, called flavors. Iqleb reads one text flavor. Flavors without text and the metadata of the source application are left out and counted in one note.

### Property-list clippings

Clippings stored as a binary (`bplist00`) or XML property list are read on every operating system. Iqleb looks for flavors in `UTI-Data` and among the top-level keys, and uses the first one in this order:

1. `public.rtf`
2. `public.html`
3. `public.utf8-plain-text`
4. `public.utf16-plain-text`, then `public.utf16-external-plain-text`
5. `public.plain-text`
6. `com.apple.traditional-mac-plain-text`, decoded with a built-in MacRoman table

A binary property list can hold ASCII (`0x05`), UTF-16BE (`0x06`), UTF-8 (`0x07`) and raw data (`0x04`) values. In an XML property list, Iqleb reads `<string>` values and base64 `<data>` values, whose padding must be correct. It ignores `<array>` and other values that are not text.

The limits are 64 MiB for the file, 4,096 objects, a nesting depth of 8 and 32 MiB of extracted content.

### Resource-fork clippings

Some clippings have an empty data fork and keep their content in the macOS resource fork. On macOS, Iqleb reads it from `..namedfork/rsrc` and looks for `RTF `, `HTML`, `utf8`, `utxt` and `TEXT` (MacRoman), in this order. It ignores `drag` and counts the other types. The limit for the resource fork is 32 MiB.

On any other operating system, an empty `.textClipping` is refused as `unsupported-feature`. The message explains that clippings with a resource fork need macOS. Such a file is never reported as an empty input.

### Text clipping refusals

A file with content that is not a valid binary or XML property list is refused as `malformed`. A clipping without any of the supported flavors is refused as `unsupported-feature`, and one over a limit as `limit-exceeded`.

### Text clipping implementation and tests

The reader is `core/src/rich_content/text_clipping.rs`, with `plist_extract.rs` and `resource_fork.rs` beside it. The tests are in `core/tests/rtfd_and_text_clipping.rs`. The fuzz target is `text_clipping_import` (`core/fuzz/fuzz_targets/text_clipping_import.rs`). It covers the parsing of property lists and resource forks.

## HTML ingestion (`.html`, `.htm`)

An HTML page converts to DOCX (the default), Markdown (`--to markdown`) or plain text (`--to plain-text`). There is no route from HTML to HTML. HTML is an output for other sources, see [HTML Output](html-ebooks-and-mail.md#html-output---to-html).

Reading is offline. Nothing that the page names is fetched, run or followed. The page is never rendered, so CSS and JavaScript have no effect.

The tables of a page are read as tabular data only on request, never because of the extension. Use `--from html-tables` on the command line, or "Read the tables on the page" in the desktop app. See [HTML tables](../tabular/xml.md#html-tables-html-tables).

A page with an added compression layer (`.html.gz`) is refused. The same rule applies to every document input except a [plain-text document](#encoding-of-a-plain-text-document).

### HTML parsing

Iqleb parses the page as a browser does. Unclosed, misnested and stray markup is repaired by the standard algorithms: implied end tags, the adoption agency and foster parenting. The content of `<noscript>` is read as ordinary content, because scripts never run.

### HTML encoding

Iqleb chooses the encoding in this order:

1. A byte order mark for UTF-8, UTF-16LE or UTF-16BE.
2. A declaration in the first 1,024 bytes: `<meta charset>` or `<meta http-equiv="Content-Type" content="…; charset=…">`. A `content` attribute without that `http-equiv` is ignored.
3. UTF-8, when the page has no declaration and its bytes are valid UTF-8.
4. Windows-1252 otherwise, with a `text encoding` note.

| Encoding or label | Read as |
|---|---|
| UTF-8, UTF-16 | The same encoding |
| `<meta>` declaration of UTF-16 | UTF-8, as in the HTML specification |
| Windows-1250 to Windows-1257, including Windows-1255 (Hebrew) and Windows-1256 (Arabic), and Windows-874 | The same encoding |
| Latin-1 and ASCII labels | Windows-1252, as browsers do |
| `iso-8859-9`, `latin5` | Windows-1254 |
| `iso-8859-11`, `tis-620` | Windows-874 |
| Known encodings that Iqleb does not decode, such as Shift_JIS, GBK, KOI8-R and ISO-8859-2 | Refused as `unsupported-encoding`, naming the label, so that the page never silently becomes unreadable text |

Bytes that are not valid in the encoding in use become U+FFFD, with an `invalid bytes` note that counts them. Characters that XML cannot carry are removed, with one `control character U+XXXX` note for each code point, as for Markdown and plain text.

### What is read

Iqleb reads the content of the page in document order, after the repairs of the parser. Only the rows of a `tfoot` move, see [Tables in a page](#tables-in-a-page).

| Content | Result |
|---|---|
| `h1` to `h6` | Headings |
| Paragraphs, and generic blocks such as `div`, `section`, `article`, `nav`, `header`, `footer` and `aside` | Ordinary content. No boilerplate is removed |
| Line breaks | Line breaks |
| `b`, `strong` | Bold |
| `i`, `em`, `cite`, `dfn`, `var` | Italic |
| `u`, `ins` | Underline |
| `code`, `kbd`, `samp`, `tt`, `<pre>` | The code style |
| Strikethrough, subscript, superscript | Plain text, with one `text formatting` note |
| Block quote | Its text in order, with one `block quote` note |
| Definition list | `dt` terms in bold, each followed by its `dd` descriptions, with one `definition list` note |
| `<pre>` | One paragraph of code-styled text, with one `preformatted block` note |
| Horizontal rule | Left out, with a note |

Block quotes, definition lists and preformatted blocks are flattened in the same way as from Markdown.

Runs of HTML whitespace become one space, except in `<pre>`, `<textarea>` and `<listing>`. Non-breaking spaces are kept. Character references are decoded with the HTML5 table.

Colors, fonts, sizes and every other style are ignored. Elements that the `hidden` attribute, `aria-hidden` or CSS hides are read like any other element. CSS is not rendered, and removing these elements would be an edit.

#### Lists in a page

Iqleb reads `ul` and `ol` lists, nested up to Word's nine levels. It reads `start` and `reversed`, the `value` of an `li`, and the `type` values `a`, `A`, `i` and `I` on `ol` or `li`. A list style set by CSS is not read.

#### Tables in a page

Each top-level `<table>` becomes one rectangular table:

- `th` cells are bold.
- A `caption` becomes a paragraph before the table.
- The rows of a `tfoot` come after all other rows, also when it is written before `tbody`.
- `colspan` and `rowspan` are written as empty cells in the spanned positions. These and the missing cells of short rows are counted (`merged table cells`).
- A cell holds paragraphs and list items. An image in a cell is dropped.
- A table inside a cell is flattened into the text of that cell, in written order, and counted (`nested tables`).

#### Equations in a page

Equations (`math`, MathML) are read as linear text in place, in the form that the DOCX reader uses. A prefixed `mml:math` is read in the same way.

| Equation part | Text |
|---|---|
| Fraction | `1/2` |
| Power | `10^3` |
| Subscript | `x_1` |
| Sum | `∑_(i=1)^n` |
| Root | `√(x)` or `8^(1/3)` |
| Prescripts | Before their base: `_6^14 C` |
| Matrix | `, ` between cells and `; ` between rows |
| Part of several terms | In parentheses: `(a+b)/2` |
| Number beside a fraction or power | Kept apart by a space: one and a half is `1 1/2`, never `11/2` |
| Layout element with no linear form here, such as `mstack` | Its parts with spaces between them |

Each equation with any layout is counted in one `equation` note, and `--fail-on-loss` refuses the conversion. An equation of plain symbols, such as `2x=4`, loses nothing and is not counted.

An annotation, which often holds the LaTeX source, and the content of `mphantom` are not read, because a browser does not show them.

#### Links in a page

Links keep their text. These targets are kept, under the same policy for inert links as in Markdown:

- absolute `http`, `https` and `mailto` targets;
- `#fragment` links within the page.

Every other target is dropped and counted as `unsafe hyperlink target`: for example `javascript:`, `data:`, `file:`, and a relative or scheme-relative URL. `<base>` is ignored, and no link is ever resolved or fetched.

#### Images in a page

An `<img>` is kept when its `src` is a well-formed base64 `data:image/png` or `data:image/jpeg` URI with a valid header. It becomes a DOCX image in a block of its own, between the paragraphs around it. Its size is its pixel size at 96 dpi, and its `alt` text is its description.

Every other image is dropped and counted (`images`), and its `alt` text stays as text. This covers remote and relative images, other types, damaged images, images inside a table cell, and images beyond the limits of 1,000 images or 64 MiB of media.

#### Direction of a page

A `dir="rtl"` or `dir="ltr"` attribute on an element sets the direction of the paragraphs inside it. With `dir="auto"` or no attribute, the first strong character decides, as for Markdown and plain text. Arabic and Hebrew pages with `dir="rtl"` therefore read right to left.

An inline `dir` on a `span`, `bdi` or `bdo` is not read. The `dir` of a table does not reverse its columns.

#### Metadata of a page

The title of the document comes from the first `<title>` in `<head>`. The author, description and keywords come from the `<meta>` elements with the names `author`, `description` and `keywords`. The language comes from the `lang` of `<html>`.

### HTML content that is removed

These parts are removed and counted, and never run:

| Removed | Counted as | Text that is kept |
|---|---|---|
| Scripts | `scripts` | None |
| Style elements | `style sheets` | None |
| Templates | `templates` | None |
| `iframe`, `frame`, `frameset`, `noframes`, `noembed`, `embed`, `applet`, inline `svg` | `embedded content` | None |
| `object`, `audio`, `video`, `canvas` | `embedded content` | The fallback text |
| Event handler attributes, such as `onclick` | `event attributes` | The text of the element |
| `form`, `input`, `select`, `textarea`, `button` | `forms` | Text, labels, options and typed content |
| Attributes longer than 64 KiB, or 16 MiB for `src` | `oversized attributes` | The text of the element |

`<meta http-equiv="refresh">`, stylesheet and preload links, and the `srcset`, `srcdoc` and `formaction` attributes are never read.

### HTML limits

A page over one of these limits is refused with `limit-exceeded`, which names the resource. An existing output file stays as it is.

| Resource | Limit |
|---|---|
| Input size | 64 MiB |
| Nodes | 500,000 |
| Different element names | 1,000 |
| Formatting steps: work that the parser does to keep formatting open across elements | 1,000,000,000 |
| Attributes of one tag, checked after every 4 KiB of the tag | 1,024 |
| Nesting depth | 256 elements |
| Text | 8 MiB |
| Attribute values | 32 MiB |
| Link targets and titles, once each piece of linked text holds its own | 64 MiB |
| Table cells, including the empty cells that spans and short rows add | 250,000 |

The page is parsed in steps of 64 KiB. The limits are checked after each step, and within a step after each tag or 4 KiB. A hostile page is therefore refused before its whole tree is built. Cancellation is checked at each step.

[HTML reader enforcement](../../../security/document-processing/12-html-reader-enforcement.md) has the full table.

### Inspecting an HTML page

`iqleb inspect page.html` reports a bounded summary of the content and the same notes as the conversion, without converting. Its output says `mode: bounded semantic HTML inspection`.

### HTML implementation and tests

The reader is `core/src/rich_content/html.rs`, with its parts in `core/src/rich_content/html/`. The tokenizer and tree builder come from the `html5ever` crate. Iqleb supplies its own bounded tree.

Every note has a translatable reason with its count, in `core/src/rich_content/reasons/html.rs` and `src/locales/<language>/reasons/html.json`.

The test pages are in `core/tests/fixtures/html/`: a news article, a documentation page, a page generated by an email program, a malformed page, Arabic pages in UTF-8 and Windows-1256, and a Hebrew page in Windows-1255. The tests are in `core/tests/html_input/`. The fuzz target `html_import` in `core/fuzz` starts from them.

## Plain text document ingestion (`.txt`)

A `.txt` file holds either a table or prose. Iqleb reads it as delimited text or as a plain-text document, without a setting to choose between them. A plain-text document converts to Word (`.docx`, the default), Markdown (`.md`), HTML, EPUB and ODT.

### Automatic tabular vs. document differentiation

The target selects the reader. The sniff for a delimiter chooses the reader only when there is no target:

| Command | How the `.txt` is read |
|---|---|
| `convert` to a document target: `--to docx`, `markdown`, `html`, `epub` or `odt`, or `-o` with that extension | As a plain-text document, whatever the sniff finds |
| `convert` to a tabular target, such as `--to jsonl`, `--to parquet` or `-o out.parquet` | As delimited text. As a single column when the sniff finds no delimiter |
| `convert` with no target | As delimited text when the sniff finds a delimiter. Otherwise as a plain-text document, written as a Word document |
| `inspect`, which has no target | As delimited text when the sniff finds a delimiter or the file is a [single-column list](#single-column-lists). Otherwise as a plain-text document |

The same choice applies to a single file, a batch, `--output-dir`, `--dry-run`, standard input with `--from txt` and the desktop app.

The sniff finds a delimiter when a comma, tab, semicolon or pipe recurs consistently across the opening non-blank lines. An Excel `sep=` line also counts as one. [Delimiter of `.txt` files](../tabular/delimited.md#delimiter-of-txt-files) gives the exact rules.

#### Document targets

The sniff does not apply to a document target. A short note such as `Dear Bob,` / `Thanks, see you soon.` has a comma in every line and still converts as prose. A real CSV saved as `.txt` is read as prose too.

An explicit `.csv`, `.tsv` or `.psv` extension, `--from csv` or `--delimiter` always names a table, and a table is refused for a document target. Markdown is the exception: a `.csv`, `.tsv` or `.psv` file, or input read with `--from csv`, converts to a [Markdown table](../tabular/markdown-tables.md). A `.txt` read with `--delimiter` stays refused for Markdown.

#### Tabular targets

Prose converted to a tabular target is not refused, because the target chose the reader. When the sniff finds no delimiter, the file is read as a single column, with a note that it does not look like tabular data. A single-column list converts the same way.

#### Single-column lists

`inspect` reports a list as the table that a tabular target reads, so `inspect ids.txt` and `convert ids.txt --to csv` describe the same one-column table, with the same note.

A file is a list when none of its first ten non-blank lines has white space, a comma, a tab, a semicolon or a pipe outside double quotes. An id, a number, a date or one word on each line makes a list. Any other file without a delimiter is a plain-text document.

`convert` without a target still writes a list as a Word document.

#### Empty files

A `.txt` with no bytes, or with only a byte order mark, is an empty plain-text document, as an empty `.md` is:

- It converts to an empty DOCX or Markdown file with exit code 0 for `--to docx`, for `--to markdown`, for an output name with a document extension, and without `--to`.
- Without `--to` the default is `docx`. `--dry-run` plans the same `.docx` that the real run writes.
- `inspect` reports a plain-text document with 0 characters.
- A tabular target is refused with `no header row found`, as for every empty delimited text file.

A `.txt` that holds only white space is not empty. It keeps its one-row table for tabular targets, for `inspect` and for the default target.

### Paragraphs and line breaks

A paragraph is a run of consecutive non-blank lines. One or more blank lines end it, and a line of only white space counts as blank. CR, CRLF and LF all end a line, and trailing white space on a line is dropped.

The single line breaks inside a paragraph are kept and become line breaks in the DOCX and Markdown output. A hard-wrapped paragraph is therefore not joined into one line.

The Markdown output reports no `hard line break` note for these breaks, because a line ending in plain text has no other meaning. A DOCX `w:br` converted to Markdown does report it.

The memory of the paragraphs is charged to the [memory budget](../tabular/parquet-arrow.md#conversion-memory) of the conversion before they are built. A file that needs more is refused with `plain text paragraphs` as the stage. A plain-text document over 64 MiB of text, counted as UTF-8 after decompression and decoding, is refused as `limit-exceeded`.

### Direction of a paragraph

Each paragraph is left-to-right or right-to-left. The first strong bidirectional character decides, and a paragraph with no strong character is left-to-right. Markdown, plain text and the literal text of a PDF share this rule.

| Characters | Effect |
|---|---|
| Any code point of Unicode 15.1 bidi class R or AL (`unicodedata.bidirectional`) | Strong right-to-left |
| An alphabetic character newer than Unicode 15.1 in a right-to-left block, unless it is a non-spacing mark of that table | Strong right-to-left |
| U+200E LRM, and any other alphabetic character | Strong left-to-right |
| Digits, punctuation, symbols, spaces, and non-alphabetic characters of bidi class L, such as the Gujarati digit U+0AE9 | Neutral, skipped |
| Non-spacing marks of right-to-left scripts | Skipped |
| Text inside an isolate (U+2066-U+2069) | Skipped |

- Classes R and AL include the marks U+200F RLM and U+061C ALM, the right-to-left punctuation and signs, and right-to-left scripts outside the BMP such as Adlam, Hanifi Rohingya and Phoenician.
- The right-to-left blocks are U+0590-U+08FF, U+FB1D-U+FDFF, U+FE70-U+FEFF, U+10800-U+10FFF and U+1E800-U+1EFFF.
- Alphabetic means the Unicode Alphabetic property. It covers a letter of any script, an alphabetic combining mark such as U+036F and a modifier such as U+02B9.

### Encoding of a plain-text document

A plain-text document is read as UTF-8 after an optional byte order mark. A UTF-16 byte order mark selects UTF-16. `--input-encoding` names another code page to read it in. A compressed file such as `.txt.gz` is decompressed and read in the same way.

A control character that XML 1.0 cannot carry is removed, with one `control character U+XXXX` note for each code point, as for [Markdown](markdown.md).

`convert` and `inspect` can also detect Windows-1252 or Windows-1256 from the bytes of a file, by the rule for [delimited text](../tabular/delimited.md#detected-code-page). The file must meet all of these conditions:

- It has no byte order mark, no `--input-encoding` and no compression suffix.
- Its first 64 KiB (65,536 bytes) are not valid UTF-8.
- Its bytes show which of the two code pages it uses.

The command line then prints a note that names the encoding before it reads the file. The note also names Windows-1250 when the letters fit that code page too. The desktop app and the Explorer menu detect by the same rule and name the code page in a notice, in a batch row or in the Explorer note.

A valid UTF-8 file is never read as another encoding. Any other file that is not valid UTF-8 is refused, with its line and the `--input-encoding` values to try. Code page detection does not run on standard input.

### Plain text implementation and tests

The reader is `core/src/rich_content/plain_text_read.rs`, and the choice between a table and a document is made in `core/src/sniff.rs`. The tests are in `core/tests/plain_text_*.rs`, `empty_txt_document.rs` and `inspect_single_column_txt.rs`.

Delimited text is `Family::Tabular` with `InputFormat::Txt`. A plain-text document is `Family::Document` with `InputFormat::PlainText`. Code page detection is Iqleb's own byte rule and uses no library.

## Plain text output (`--to plain-text`)

Every document input except a plain-text document exports to flat text. Request it with `--to plain-text`, which writes a `.txt` file, or with a `.txt` output name such as `-o notes.txt`. It is never the default. `--to txt` is not an alias, because `.txt` is the tabular input format of Iqleb.

The text is laid out by these rules:

- A single blank line separates headings, paragraphs, list items and tables.
- A list item starts with its bullet or number, indented by two spaces for each level.
- ` | ` separates table cells, and ` / ` separates the paragraphs of one cell.
- Code blocks keep their indentation and line breaks.
- An image becomes `[image: description]`, or `[image]` when it has no description. Images of a PDF are [left out instead](#pages-without-text).
- A page break writes nothing. Headers and footers are left out with a note.
- Every line ending is LF (`\n`).

A `fidelity-loss` note records that layout and font styling were flattened. Output over 64 MiB is refused as `limit-exceeded`.

The writer is `core/src/rich_content/plain_text.rs`. Its tests are `docx_to_plain_text.rs`, `markdown_to_plain_text.rs` and `pdf_to_plain_text.rs` in `core/tests/`.

### PDF to plain text

`--to plain-text` on a `.pdf` reads the PDF as the other document targets do and writes it by the rules above. The output bytes are deterministic.

#### Reading order and blocks

Text follows the reading order of the PDF import, page after page, as one flow with no page markers. Each printed text line is its own paragraph, as in PDF to DOCX, so a blank line separates the lines. Rectangular tables become rows separated by ` | `.

An inferred heading is written as an ordinary paragraph. An inferred list item keeps its marker. See [Headings and lists from a PDF](pdf-conversion.md#headings-and-lists-from-a-pdf).

Characters and their order are exactly those of PDF to DOCX, including the Arabic and Hebrew cases. Direction metadata is flattened away like the rest of the formatting.

#### Pages without text

- An image-only or scanned page contributes nothing. One `unsupported-content` note with the reason `pdf-image-only-page-omitted` counts these pages and lists their numbers, as for PDF to Markdown, HTML and EPUB. `fallbackPages` counts them too.
- Any other page without text gets a note of its own, `page without text`, with its page number.
- Images on the other pages are left out and counted in one note, and [drawings](pdf-layout.md#vector-drawings) in another. No placeholder such as `[image]` is written into the text.

#### PDF files refused for plain text

When no page has text, the conversion is refused with a message that says Iqleb does not offer OCR, and no output file is created.

Encrypted, active-content and malformed PDFs are refused with the same codes and messages as for PDF to DOCX. The import limits and the cancellation checkpoints are shared too.

## AsciiDoc and reStructuredText (beta)

`.adoc`, `.asciidoc` and `.rst` files are read as documents and convert to `docx`, `markdown`, `plain-text` and `html`. Every one of these routes is beta. [Beta routes](../../beta-routes.md#asciidoc-to-docx) lists them.

Iqleb has its own reader for each format. Both parse a bounded subset with heuristics. They are not Asciidoctor or Docutils and do not claim full conformance, which is why the routes are beta.

The readers evaluate nothing. They never open another file, never run a macro, directive or extension, never read an environment variable and never fetch a URL.

HTML output uses the shared [HTML writer](html-ebooks-and-mail.md#html-output---to-html) and the same readers. It writes the same bytes to a file and to standard output, and it reports every construct the readers drop or flatten through the same counted notes as the other targets.

A compressed `.adoc.gz` or `.rst.zst` is refused.

### Encoding, line endings and direction

Only UTF-8 is read, with or without a byte order mark:

| Input | Result |
|---|---|
| Invalid UTF-8 | Refused as `invalid-utf8`, with the byte, its offset and its line |
| A file that starts with a UTF-16 or UTF-32 byte order mark, or is mostly NUL bytes | Refused, and the message names the encoding it looks like |
| Any other NUL byte | Refused as `invalid-input` |
| LF, CRLF and lone CR line endings | Read the same |
| Control characters that XML 1.0 cannot carry | Dropped with a `control character` note, as in Markdown and plain text |

Text keeps its logical order. Each paragraph, heading, list item and table cell takes its direction from its first strong character. A run of right-to-left text inside it carries its own direction. An Arabic document therefore converts with right-to-left paragraphs, and an English sentence inside keeps its place.

### Constructs read

| Construct | AsciiDoc | reStructuredText |
|---|---|---|
| [Section titles](#section-titles) | `=` to `======`, and `#` to `######` | Underlined or over-and-underlined titles |
| [Emphasis and code spans](#emphasis-code-spans-and-scripts) | `*bold*`, `_italic_`, `` `code` ``, `**un**constrained`, ` +` for a hard break | `*emphasis*`, `**strong**`, ` ``code`` `, `` `title reference` `` |
| [Superscript and subscript](#emphasis-code-spans-and-scripts) | Not read | `:sup:`, `:superscript:`, `:sub:`, `:subscript:` |
| [Lists](#lists-in-markup) | `*`, `-`, `.`, `1.`, with nesting by marker count | `-`, `*`, `+`, `•`, `1.`, `#.`, with nesting by indentation |
| [Definition and field lists](#lists-in-markup) | `term:: text` | `term` over an indented definition; `:field: body` |
| Tables | [AsciiDoc tables](#asciidoc-tables) | [reStructuredText tables](#restructuredtext-tables) |
| [Code and literal blocks](#code-math-and-diagrams) | `----`, `....`, fenced backticks, indented literal paragraphs, `[source]` | `::` literal blocks, `>>>` doctests, `.. code::`, `.. code-block::`, `.. sourcecode::` |
| [Math, diagrams and callouts](#code-math-and-diagrams) | `[stem]`, `stem:[]`, `[plantuml]`, `[mermaid]`, `<1>` | `.. math::`, `:math:`, `.. uml::`, `.. graphviz::` |
| [Block quotes and admonitions](#quotes-admonitions-and-sidebars) | `____` quotes, `NOTE:`, `[NOTE]` and `====` blocks | Indented quotes, `.. note::` and the other admonitions, `.. admonition::` |
| [Sidebars, examples and topics](#quotes-admonitions-and-sidebars) | `****` and `====` | `.. topic::`, `.. sidebar::` |
| [Links](#links-and-references) | `https://...[text]`, `link:`, `mailto:`, `<<id,text>>`, `xref:` | `` `text <url>`_ ``, named targets, bare URLs, `` :pep:`287` `` and `` :rfc:`2822` `` |
| [Images](#images-in-markup) | `image::` and `image:` | `.. image::`, `.. figure::` |
| [Page and thematic breaks](#page-breaks-comments-and-anchors) | `<<<`, `'''` | Transitions |
| [Block attribute lines](#asciidoc-attribute-lines) | `[source,ruby]`, `[NOTE]`, `[.role]` | None |
| [Comments and anchors](#page-breaks-comments-and-anchors) | `//`, `////`, `[[id]]` | `..` comments, hyperlink targets |

reStructuredText directive names are read without regard to case, so `.. Warning::` is the same as `.. warning::`.

A tab in reStructuredText expands to the next multiple of eight columns.

#### Section titles

Titles become heading levels 1 to 6. In reStructuredText the order in which the title styles first appear sets the levels. Deeper levels are written at level 6 with a `section level` note.

A title before any other text also sets the document title. In AsciiDoc this is a title with a single `=`. The AsciiDoc author and revision lines stay as paragraphs.

#### Emphasis, code spans and scripts

Emphasis and code spans become runs with bold, italic and code styles. A backslash escapes a marker. In reStructuredText a marker counts next to white space, quotes, brackets, dashes and other punctuation, as in Docutils, and a quoted marker such as `"*"` is text.

The reStructuredText superscript and subscript roles become plain text with a `script formatting` note, so 10³ becomes `103`. In AsciiDoc, `^3^` and `~2~` stay as written.

#### Lists in markup

Lists become list paragraphs with a level and a bullet or number.

In AsciiDoc:

- A `+` line attaches the next block to the item. The next `+` or list marker ends an attached paragraph.
- Each further dot changes the number format as in Asciidoctor: `1.`, `a.`, `i.`, `A.`, `I.`.
- A list style (`[loweralpha]`, `[upperroman]`, `[arabic]` and so on) and `start` are followed.
- The `%reversed` option is not read. The items are numbered upwards.
- A line of attributes after a blank line starts a new list.

In reStructuredText only arabic and `#` enumerators are read.

Definition lists and field lists are flattened. The term or field name is written in bold, followed by its text, with a `definition list` or `field list` note.

#### AsciiDoc tables

These forms are read:

- `|===` tables with `cols`, `format` (`csv`, `tsv`, `dsv`) and `separator`;
- `,===` and `:===` tables.

Tables become simple tables of plain cells. Spans, alignment and nested content are flattened with a `table` note.

- A `3*` specifier repeats its cell.
- In a `|===` table, text before the first separator of a line goes on the open cell. When no cell is open, it starts the first cell. Asciidoctor recovers such text in the same way.
- In a `csv` or `tsv` table, `,===` included, a quoted value may span lines. The lines are joined with a space and stay one cell. A quote with no closing quote before a separator or a line end closes at the end of its own line.
- In a `dsv` table, `:===` included, a backslash before the delimiter keeps the delimiter in its cell.

#### reStructuredText tables

Grid tables, simple tables and `.. csv-table::` with inline rows are read as simple tables of plain cells. Spans, alignment and nested content are flattened with a `table` note:

- The text of a cell that spans rows or columns stands in its first row and column.
- Each paragraph or list item of a cell becomes a paragraph. An item keeps `•` or its number.
- A table in a cell becomes one paragraph per row, with `; ` between the cells.

Columns are measured by shown width. An East Asian wide character takes two columns of a table, as in Docutils. A combining mark, such as an Arabic short vowel or a combining accent, takes none and stays with its letter. A table row that lines up only when every character counts as one column is read that way.

A `.. csv-table::` follows these rules:

- Its title and its `:header:` row are kept.
- It is split at its `:delim:` and quoted with its `:quote:`.
- `:escape:`, `:keepspace:`, a tab as `:delim:` and an option that names no single character give a `table` note.
- A doubled quote in a quoted cell is one quote. A quote inside an unquoted cell stays.
- A quoted field may run over several lines. The lines are joined with a space and stay one cell.
- A quote with no closing quote before a delimiter or a line end closes at the end of its own line.

#### Code, math and diagrams

A code or literal block becomes a paragraph of code-styled text with a `code block` note.

Math and diagrams are kept as code-styled source text, with a `math` or `diagram` note. A block becomes a paragraph, and inline math stays in its line.

AsciiDoc callouts are kept as written, with a `callout` note. A marker such as `<1>` stays in its code block, and a line of the callout list becomes an ordinary paragraph.

The `:caption:` of a reStructuredText code block or diagram is kept as a bold paragraph.

#### Quotes, admonitions and sidebars

Block quotes and admonitions are flattened in order, with a `block quote` note. An admonition is a bold label (`Note:`) followed by its text. In reStructuredText the options `:class:`, `:name:` and `:collapsible:` of an admonition are not text.

An AsciiDoc quote attribution is written as `— author, source`. It is read in these places:

- a `____` block;
- a paragraph or a `--` block under `[quote, author, source]` or `[verse, ...]`;
- the named settings `attribution=` and `citetitle=`, which may come in either order and need no style on a `____` block.

Sidebars, examples and topics are flattened with a `sidebar or example` note. The `:subtitle:` of a reStructuredText sidebar is kept as a bold paragraph.

#### Links and references

Only inert `http`, `https`, simple `mailto` and same-document `#fragment` links keep their target. Any other target keeps the link text and is counted as an `unsafe hyperlink target`.

Cross-references keep their text. In reStructuredText `name_`, `[1]_` and `` _`name` `` lose their markers when the document defines the name as a target, a section title or a note. A name that nothing defines stays as typed.

#### Images in markup

Images are never fetched or read. A `[image: description]` placeholder is written and the image is counted.

#### Page breaks, comments and anchors

An AsciiDoc page break (`<<<`) is kept. A thematic break is omitted with a `thematic break` note.

Comments and anchors are dropped without a note, because they carry no content. In reStructuredText a `..` line followed by a blank line is an empty comment, and the indented block after it is kept.

#### AsciiDoc attribute lines

A line such as `[source,ruby]` is read for the style, table and attribution settings described above. The rest of the line is dropped without a note. `cols` is a column count, such as `cols=3`, or a list of column specifiers.

Several lines above one block add up. A later line replaces only what it names.

After text, a bracketed line is an attribute line only in these cases:

- It names a paragraph or diagram style, a role, an ID, an option or another setting such as `cols=`.
- A block follows it. Comments and attribute entries between the two are skipped.

Otherwise the line stays as text, as `[optional]` does. A line such as `[--verbose]` or `[1]` is text everywhere.

### Constructs that are not evaluated

These constructs are not evaluated. Each one gives a note:

| Construct | What happens | Note |
|---|---|---|
| `include::` and `.. include::` | The line is dropped and the named file is never opened. An include inside a listing block is dropped from the listing | `include directive` |
| `++++` blocks, `+++x+++`, `pass:[]`, `.. raw::` | Dropped. Raw output is never passed on | `raw output block` |
| [Macros and directives](#macros-and-directives) | Dropped with their bodies | `macro or directive` |
| Attribute entries (`:name: value`), `.. role::`, `.. replace::`, `.. meta::`, `.. contents::` and similar definitions | Dropped, not applied | `attribute or definition` |
| `{name}` attribute references | Kept as written, never evaluated, so `{env-HOME}` and `{sys:...}` read nothing | `attribute reference` |
| `ifdef::`, `ifndef::`, `ifeval::`, `endif::` | The directive lines are dropped. The content between them is kept, because the condition is not evaluated | `conditional directive` |

Each note is one entry in the conversion report, with a count of what it covered, in every interface language. For DOCX and Markdown output, `--fail-on-loss` judges these notes like any other. With plain-text or HTML output, it refuses the conversion before it starts; see [Document conversions](../../notes.md#document-conversions).

#### Macros and directives

The `macro or directive` note counts these constructs:

- in AsciiDoc, `video::`, `audio::`, `toc::` and other block macros;
- in reStructuredText, `.. literalinclude::`, `.. automodule::`, `.. program-output::`, `.. toctree::` and every directive the reader does not know;
- `.. csv-table::` with `:file:`. Its title is kept and the named file is not read.

A directive that carries prose, such as `.. function::` or `.. versionadded::`, keeps its signature and its body.

### Limits

Every limit refuses the file as `limit-exceeded`, and the message names what was exceeded:

| Limit | Value | Named in the message |
|---|---|---|
| Input size | 16 MiB | The size of the input |
| Nesting depth of blocks, quotes and lists | 16 | `nesting depth` |
| Blocks (paragraphs, headings, list items, tables) | 200,000 | `block count` |
| Text in the document | 8 MiB | `text bytes` |
| Lines visited across all nesting | 8,000,000 | `line visits` |
| Inline scanning work: the scanned text and the link targets that each piece of linked text holds | 256 MiB | `inline scan work` |
| Cells of all tables, empty ones included | 4,000,000 | `table cells` |

The cell limit is checked before a table is built, from its lines and separators.

A refusal writes no output and leaves the source untouched. The reader checks for cancellation every 4,096 lines.

A markup span, a link or a code span is recognized only when its closing marker lies within 2 KiB of its opening one. A longer span is kept as literal text and is not refused.

### What converted markup keeps

The output is semantic and editable, not a rendering:

- Kept: headings, paragraphs, lists, tables, bold, italic, code-styled runs and links.
- Not kept: layout, themes, numbering styles other than the [number formats of lists](#lists-in-markup), cell spans, and the structure of quotes, sidebars and definition lists.

### Markup implementation and tests

The readers are in `core/src/rich_content/markup.rs` and `core/src/rich_content/markup/`: `adoc.rs` for AsciiDoc and `rst.rs` for reStructuredText. The tests are in `core/tests/markup_read/`, and the fuzz targets are `asciidoc_import` and `rst_import`.

`core/tests/fixtures/markup/` holds the fixtures that the tests convert to DOCX, Markdown, plain text and HTML:

- a Sphinx-style Python project page with directives, roles, tables and an include;
- an AsciiDoc book chapter with attributes, callouts, sidebars, tables and conditionals;
- Arabic guides in both formats.

They are written in the style of real documentation trees, not copied from one.
