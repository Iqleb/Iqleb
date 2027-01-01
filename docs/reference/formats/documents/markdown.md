# Reading and writing Markdown documents

This page describes how Iqleb reads a Markdown file (`.md`, `.markdown`) as a document, and how it writes Markdown from Word, PDF and other documents.

[Document formats](../documents.md) lists the targets of each format. Markdown tables that hold spreadsheet data are described in [Tables as Markdown](../tabular/markdown-tables.md).

## Supported Markdown

These constructs keep their structure, both when Iqleb reads Markdown and when it writes it:

- headings and paragraphs
- strong text (`**`), emphasis (`*`) and strikethrough (`~~`)
- inline code (`` ` ``)
- bullet and numbered lists
- simple pipe tables
- hyperlinks

### Constructs without a structure of their own

The document model has no place for the structure of these constructs. Reading one gives a note:

| Construct | What is kept | Note |
|---|---|---|
| Block quote | Its text, in order | `block quote` |
| Code block | Its text, as one paragraph in the `code` style | `code block` |
| Task list | The items, with `[x]` or `[ ]` as text | `task-list marker` |
| Footnote reference | The text `[^label]` | `footnote reference` |
| Footnote definition | Its text, as a paragraph at its place in the file | `footnote definition` |
| Image | Its alternative text. The image itself is never read or fetched | `image` |
| Thematic break | Nothing | `thematic break` |
| Column alignment of a table | The table without the alignment | `table alignment` |
| Hard line break | A line break in the paragraph | `hard line break` |

A note of one kind is given once for the file, at the first place. A single line break inside a paragraph is a space and gives no note. [Math](#math), [raw HTML](#raw-html) and [front matter](#front-matter) have their own sections.

### Links in Markdown

A link always keeps its text. It keeps its target and title when the target is a plain `http`, `https` or `mailto` address or a `#fragment` in the same document. Any other target, such as a relative path, is dropped with an `unsafe hyperlink target` note. The same rule holds for writing. [Links are inert](html-ebooks-and-mail.md#links-are-inert) gives the details.

## Reading Markdown

Some of these sections also say how the construct looks in DOCX or plain text output.

### Text encoding

Only UTF-8 is read, with an optional byte order mark. Markdown has no `--input-encoding`.

| File | Result |
|---|---|
| Not valid UTF-8 | Refused with `invalid-utf8`. The message names the first invalid byte, its byte offset and its 1-based line, and advises to re-save the file as UTF-8 |
| UTF-16 or UTF-32 text | Refused in the same way, and named as UTF-16LE, UTF-16BE, UTF-32LE or UTF-32BE text |
| A NUL byte in other text | Refused with `invalid-input` and the byte offset |
| Windows-1252 | Refused at its first byte above 0x7F that does not form UTF-8 |

A file counts as UTF-16 or UTF-32 when it starts with the byte order mark of that encoding. Without one, Iqleb looks at the first 4 KiB in units of two bytes (UTF-16) or four bytes (UTF-32). The high bytes must be NUL in at least two units and in three quarters of them.

### Line endings

A line ends at LF, CRLF or a lone CR. A Markdown file reads the same whichever of the three it uses, also when it mixes them, and with or without a final line ending.

Before parsing, the reader replaces each CR that is not followed by LF with LF, and drops the CR of each CRLF pair. This has these effects:

- A CRLF line ending inside an inline code span is one space, like an LF.
- The text of a code block is separated by LF.
- Code blocks, indented code, block quotes, HTML blocks, front matter, reference definitions, closing ATX sequences, table rows and hard line breaks work the same in a lone-CR file as in an LF file.
- Byte ranges in notes count the text after this conversion, as they do after the removal of control characters.

A file with no CR is not copied for this step.

### Control characters

XML 1.0, and so DOCX, carries only tab, line feed, carriage return, U+0020–U+D7FF, U+E000–U+FFFD and U+10000–U+10FFFF. The Markdown reader removes every other character before parsing, for every output, plain text as well as DOCX. Examples are a form feed (U+000C, which `pdftotext` writes after each page), a vertical tab, an escape, a bell, other C0 controls, U+FFFE and U+FFFF.

Each removed code point gives one `unsupported-content` note, such as `control character U+000C`. The note says how many times the character occurred and gives the line and column of the first one in the input. `iqleb inspect` shows the same notes. Byte ranges in later Markdown notes count the text after the removal.

The characters are removed, not replaced. A form feed does not become a page break; write `<!-- iqleb:page-break -->` for that.

| Character | Result |
|---|---|
| DEL (U+007F) and the C1 controls (U+0080–U+009F) | Kept, because they are valid XML 1.0 |
| A NUL byte | The file is refused; see [Text encoding](#text-encoding) |
| A raw carriage return | Read as a line ending, without a note |

#### Character references to control characters

A reference that decodes to one of the removed characters, such as `&#1;`, `&#x1F;`, `&#xFFFE;` or `&#xFFFF;`, is removed in the same way and counted in the same note as the raw characters. This applies in text, headings, table cells, link titles and HTML blocks. The line and column of a reference count the text after the raw characters are removed. In an HTML block they are those of the first character of the block.

Other references read as follows:

| Reference | Result |
|---|---|
| Any reference inside a code span or code block | Kept, because it is literal text there |
| `&#0;` and references to surrogates | Decoded to U+FFFD, which is valid, and kept |
| `&#13;` and `&#xD;` | A line break |

The line break is used because the DOCX writer refuses a carriage return, although it is valid XML. The file then gets a `control character U+000D` note with the action `normalized`, the count, and the line and column of the first one.

### Front matter

Front matter is a metadata block at the start of the file, as Jekyll, Hugo, MkDocs and Pandoc use it:

- a YAML block, `---` … `---` or `---` … `...`
- a TOML block, `+++` … `+++`

The block must start at the first byte of the file, after an optional byte order mark. Its lines can end with LF, CRLF or a lone CR. Iqleb leaves the block out of the converted text, does not interpret the metadata, and gives one `metadata block` note.

These are ordinary Markdown, read as thematic breaks and setext headings with their usual notes:

- a `---` pair anywhere else
- an empty block
- a `---` on the first line with no closing delimiter

### Headings that end with number signs

An ATX heading can end with a closing sequence of `#` characters. The reader follows the CommonMark rule: the sequence is preceded by a space or tab and followed only by spaces or tabs. It is removed from the heading text, together with any trailing spaces or tabs. Exactly one closing sequence is removed, decided from the source line.

| Source | Heading text |
|---|---|
| `# foo ##<TAB>` | `foo` |
| `# foo<TAB>##` | `foo` |
| `# ##<TAB>` | empty |
| `# foo#` | `foo#` |
| `# foo \##` | `foo ##` |
| `# C# ##` | `C#` |
| `## Rank \# ##` | `Rank #` |
| `# a # #` | `a #` |

A `#` that is escaped, or not preceded by a space or tab, stays text. The content of a code span is never trimmed.

### GitHub alerts

A block quote that starts with `[!NOTE]`, `[!TIP]`, `[!IMPORTANT]`, `[!WARNING]` or `[!CAUTION]` on a line of its own is a GitHub alert. Any letter case is accepted, as on GitHub.

The reader writes the type as a separate paragraph before the content of the alert: `Note:`, `Tip:`, `Important:`, `Warning:` or `Caution:`. The words are English and are not localized. An empty alert gives only that paragraph. An alert inside a list item or another block quote is handled in the same way.

Apart from that paragraph, an alert is an ordinary block quote and gives the single `block quote` note. The type paragraph counts toward the limit of 200,000 nodes of the DOCX model, like any paragraph.

A quote whose marker is followed by text on the same line (`> [!NOTE] title`), or whose marker is not on the first line, is an ordinary block quote.

### Math

`$...$` and `$$...$$` follow the GitHub rules. An opening `$` is not followed by whitespace. A closing `$` is not preceded by whitespace and not followed by a digit. `costs $5 and $10` and `US$5 to US$10` therefore stay ordinary text, and so do an unbalanced `$` and an escaped `\$`. A `$` inside a code span is code, not math.

A math span is kept as plain text exactly as written, with its delimiters. Nothing inside it is read as an escape or as emphasis, so `$\{x\}$`, `$a*b*c$` and `$\\$` convert without a change. A `$$` block keeps its line breaks. The document model cannot hold math, so the formula is not typeset and the conversion gives one `math` note.

#### Dollar pairs that are not math

When a pair does not meet the rules for math, the text between its dollar signs is read as ordinary inline Markdown. `US$5 for *basic* or US$10` keeps its emphasis, and code, links, escapes and entities work as well. A delimiter that starts or ends at one of the dollar signs pairs with its partner outside the pair, so `Was $5, now **$10**` reads a bold `$10`.

The source text between the dollar signs is instead kept as written in these cases:

- The pair spans lines inside a block quote or list.
- The pair is longer than 1 MiB.
- Reading the text would push the document past the limit of 200,000 events or the limit of 32 nesting levels.
- The text is not a single paragraph.

A document is therefore never refused only because it contains such a pair.

### Raw HTML

Inline HTML and HTML blocks (`<p>`, `<div>`, `<details>`, `<summary>`, `<table>`, `<sup>` and similar) are not interpreted. Their tags are ignored and their text is kept in document order. The conversion gives one `raw HTML` note. A `<br>` in a paragraph or table cell reads as a hard line break and gives a `hard line break` note. Attributes, including link and image targets, are never read or fetched. The marker `<!-- iqleb:page-break -->`, standing alone, is a page break.

Code spans and code blocks are literal text and are never read as tags.

#### Words next to HTML tags

Block elements, table rows and table cells of an HTML block start new paragraphs, so that words do not run together. The structure of an HTML table is flattened to text.

A block-level tag in the middle of a paragraph or table cell cannot start a paragraph there. It becomes one space between the neighboring words. The space is left out when there is already whitespace, or when the tag opens or closes the text.

Phrasing tags such as `<b>`, `<span>`, `<sub>` and `<kbd>` add nothing.

| Source | Text |
|---|---|
| `Items: <ul><li>a</li><li>b</li></ul>done` | `Items: a b done` |
| `\| <ul><li>fast</li><li>slow</li></ul> \|` | `fast slow` |
| `un<b>believ</b>able` | `unbelievable` |

#### Character references in HTML

Character references such as `&amp;`, `&nbsp;`, `&eacute;`, `&euro;` and `&#8212;` are decoded with the same table and rules as Markdown text: the full set of HTML5 names, with the semicolon required.

The semicolon must come within the next 33 bytes, so `&amp b` stays literal. This keeps a run of bare `&` linear in the size of the input, because the rest of the text is not scanned again for every one.

#### Omitted HTML content

The content of HTML comments and of `<script>`, `<style>`, `<head>` and `<template>` is omitted.

The same four elements are omitted when they stand inside a paragraph, heading, table cell or list item. The text between the open and close tag is dropped, and the whitespace around it collapses to one space, so `Hello <script>var x = 1;</script> world` reads `Hello world`. A `<script>` inside a code span or a fenced code block is kept as code.

An element that is never closed hides the rest of its HTML block. Inside text it hides the rest of its own paragraph, heading, table cell or list item. It never hides the next Markdown block. HTML has no self-closing form for these elements, so `a <script/> b` is an open `<script>` and reads `a`.

#### Where an HTML tag ends

A tag ends at the first `>` outside a quoted attribute value, as in the HTML5 tokenizer. A quote opens a value only directly after `=`, with optional spaces between. `<a title=don't>`, `<a href=x"y>` and `<b "x>` therefore end at their `>` and keep the text after them, while `<div title="x>y">` keeps its `>` inside the value.

A quoted value that is never closed runs to the end of its HTML block, and never into the next Markdown block.

#### Preformatted HTML

The text of a `<pre>` in an HTML block keeps its line breaks, spaces and tabs. It becomes one code paragraph, like a fenced code block:

- The single newline directly after `<pre>` and the one before `</pre>` are dropped. When a `<code>` or other tag comes right after `<pre>`, the newline after that tag is kept.
- Tags inside are ignored, except `<br>`, which is a line break. Character references are decoded.
- A `<pre>` that is never closed runs to the end of its HTML block, which is the end of the document or container.
- Text before and after the `<pre>` in the same HTML block is collapsed like other HTML text.
- The limits for input, events and model text apply to the content.

Only `<pre>` is preformatted. The text of `<textarea>`, `<listing>` and `<xmp>` is collapsed like other HTML text, and so is a `<pre>` written inline in a paragraph or table cell.

#### MathML with a layout

MathML with a layout, such as a fraction, power, index, root or matrix, is the exception to ignored tags. In a paragraph, heading, list item, table cell or HTML block it is read as linear text, with the rules for [equations in an HTML page](word-markdown-and-markup.md#equations-in-a-page). `Take <math><mfrac><mn>1</mn><mn>2</mn></mfrac></math> tablet.` reads `Take 1/2 tablet.` A layout element without a `<math>` around it, such as a bare `<mfrac>`, is read in the same way.

These limits apply:

- Markdown formatting and links inside such an equation are lost.
- An equation without a layout is ignored like other tags. So is a tag that is never closed in its paragraph or HTML block.
- A blank line ends the paragraph and the HTML block, and the next list item ends them too. A fraction that spans either is not read as one.
- An equation too large or too deeply nested for the HTML reader keeps its text, with a space for each tag.

### Lists

Bullet and numbered lists are read as list paragraphs. Each item keeps its nesting level, up to the nine levels of Word, and its bullet or number. Numbers start at the first number of the list, so `5. a` starts at 5. `- one` and `1. a` read as the list items `one` and `a`.

A list gives no `list` note, except in two cases:

- Nesting deeper than nine levels is written at level nine. The text and the order are kept.
- A page-break marker (`<!-- iqleb:page-break -->`) as the first block of a list item loses the bullet or number of the item, because the marker is a page break and not a paragraph.

#### List items that start with another block

| First block of the item | Where the bullet or number goes |
|---|---|
| A heading | On the heading |
| A table | On an empty list paragraph before the table. The next ordered item keeps its own number |
| An HTML block with text | On the first paragraph of that text |
| An HTML block without text (a comment, an image) | On an empty list paragraph before the next block, without a `list` note |
| A thematic break | On an empty paragraph before the next block |
| An alert (`> [!NOTE]`) | On its title line (`Note:`) |

#### Lists in plain text output

An item is written with its bullet or number and two spaces of indent per level.

### Text direction of Markdown input

Bidirectional text and right-to-left scripts (Arabic, Hebrew) are read with their direction markers. Markdown has no property for the direction, so each paragraph takes the direction of its first strong character. A right-to-left paragraph keeps that direction in DOCX output.

## Lists and emphasis in DOCX output

These rules apply when Iqleb writes a Markdown document to DOCX. The DOCX writer is the same for the other inputs, such as PDF.

### Lists in DOCX output

Each item is a Word list paragraph, with `w:numPr` and a `word/numbering.xml` part. The tight or loose spacing of the list is kept. A table cell or a header never holds a list.

- All bullet lists share one bullet definition, and all ordered lists share one ordered definition.
- Each ordered list has one numbering instance of its own (`w:num`, about 125 bytes). It restarts the numbering at the start number of the list (`w:startOverride`), so each ordered list restarts and keeps its start number.
- A source other than Markdown can have other markers, such as `b)`, `iv.` or `2.1.`. Such a list gets a Word definition with that letter, roman or decimal format and the text around it.
- A marker that the formats of Word cannot count, such as `ab.` for item 28, is written as fixed text.

### Later blocks of a list item in DOCX output

The later paragraphs, headings, code blocks, HTML blocks and alert titles of an item keep their order, also when they are inside a block quote in the item. They are written without a bullet at the text indent of the item, `w:ind` `w:left` of 720 twips per level, so Word shows them under their item. A heading keeps its heading style.

A table inside an item gets the same indent, `w:tblInd` of 720 twips per level, and is narrowed by that indent.

When Iqleb converts such a DOCX file back to Markdown, these blocks are written under their item again, and the item stays one list item. A table that follows such a paragraph or code block stays under its item too. A heading is read back under its item when it sits at the text indent of the item, right after the item.

A paragraph after the list, or after a heading or page break that ends it, is flush left and ends the list. A flush-left heading ends the list too.

### Bold and italic in DOCX output

The DOCX writer writes bold as `w:b` plus `w:bCs` and italic as `w:i` plus `w:iCs`, the pair that Word writes for Ctrl+B and Ctrl+I. Word, LibreOffice and pandoc apply `w:b` and `w:i` to Latin text only, and `w:bCs` and `w:iCs` to text in complex scripts (Hebrew, Arabic, Devanagari, Thai). The pair keeps the emphasis in both.

For the same reason the heading styles and the table header row carry `w:bCs`, and the headings carry `w:szCs`. The `code` style has no such pair. The DOCX reader takes bold and italic from `w:b` and `w:i`, so reading the file back gives the same document.

## Writing Markdown

Lists from a DOCX file keep their markers in Markdown; see [Reading Word documents](docx-reading.md). [PDF conversion routes](pdf-conversion.md) describes what a PDF gives.

### Content that Markdown output leaves out

These parts of a document are not written, and each gives a note:

| Part | Note |
|---|---|
| Picture | `image block` |
| Headers and footers | `headers and footers`, `section header or footer reference` |
| Title, author and other metadata | `metadata` |
| Underline, color, font and size of text | `unsupported run formatting` |
| Paragraph alignment | `paragraph alignment` |
| Empty paragraph | `empty paragraph` |

A line break in a table cell or heading becomes a space, with a `table-cell line break` or `heading line break` note. Several paragraphs in one cell are joined with a space, with a `multiple cell paragraphs` note.

### Backslashes in the output

In ordinary text the writer puts a backslash before each of these characters, so that a Markdown reader takes them as text: `` \ & * _ [ ] ` < > ! # + - ~ $ ``. In a table cell it does the same for `|`. Code spans and code blocks are not escaped in this way, except for a `|` in a table cell.

### Neighboring runs with the same style

A run is a piece of text with one formatting. The writer joins neighboring runs that agree on bold, italic, strikethrough, code style, run direction and link target before it writes delimiters, even when they differ in color, underline, font or size. `**Hel**` and `**lo**` in different colors are written as `**Hello**` and not as `**Hel****lo**`. The dropped formatting is reported once, as `unsupported run formatting`.

### Inline code inside emphasis

Neighboring runs that agree on bold, italic and strikethrough share one pair of delimiters, even when some of them have the `code` style. Bold text with code inside it is written as ``**a `b`, c**``, and not as ``**a** **`b`****, c**``, whose inner `****` reads back as literal asterisks. Runs with other flags, and linked runs, keep their own delimiters.

A delimiter next to a code span cannot open or close emphasis when a letter, digit or CJK character sits on its other side, as in `` word**`code`** `` or `` **`code`**s ``. The writer puts the empty HTML comment `<!---->` between them, which avoids literal asterisks: `` word<!---->**`code`** `` and `` **`code`**<!---->s ``.

### Three touching emphasis runs

Bold, then bold and italic, then italic text (or the reverse) with no whitespace between the runs cannot be written with asterisks alone. CommonMark pairs the `*****` and `****` delimiter runs differently from the runs of the document. No arrangement of `*` reads back correctly, and `_` does not work inside a word.

The writer therefore puts the empty HTML comment `<!---->` before the last run, as in `**foo*****bar***<!---->*baz*`. This also applies when one of the runs has the `code` style.

CommonMark renders the comment as nothing, and reading the text back as plain text gives `foobarbaz`. The Markdown reader of Iqleb ignores the comment and gives a `raw HTML` note.

The comment is also written between two touching strikethrough runs that cannot be joined. Apart from the cases in this section and next to code spans, neighboring styles are written without it.

### Punctuation at the edge of a styled run

A bold or italic run that starts or ends with punctuation next to a letter, digit or CJK character cannot keep that punctuation inside its delimiters. The writer moves the punctuation outside and gives a `styled boundary punctuation` note. Whitespace that the move leaves at the edge of the run moves outside as well.

A run that holds only punctuation and spaces loses its delimiters only when the move takes all of it. That is one or two punctuation characters between letters, digits or CJK characters.

| Document | Markdown |
|---|---|
| Bold `Revenue (` before plain `USD)` | `**Revenue** (USD)` |
| Bold `$ 5 total` after plain `Cost` | `Cost\$ **5 total**` |
| Bold `!!` between `a` and `b` | `a\!\!b` |
| Bold `!!!` between `a` and `b` | `a\!**\!**\!b` |
| Bold `...` between `a` and `b` | `a.**.**.b` |
| A lone bold `...` | `**...**` |

### Spaces at the edge of a line

A CommonMark or GFM reader trims a space or tab at the start or end of a paragraph, heading or table cell. The writer therefore writes it there as `&#32;` or `&#9;`. Paragraphs, headings and table cells follow the same rule:

- A cell that holds only spaces is escaped at both ends, so three spaces are written as `&#32; &#32;`.
- A styled run with whitespace at its edge has that whitespace outside its delimiters, escaped at the edge of the line.
- Text without a space or tab at its edge is written without a change.
- A non-breaking space is written as it is, because readers do not trim it.

### Code blocks

A paragraph is written as a fenced code block, with no info string and no note, when all of these hold:

- It is not in a table cell and is not a heading.
- All its runs have the `code` style and none has a link.
- Its text has a line break before its final characters.

The fence is a run of backticks, one longer than the longest run of backticks in the code and at least three. Code that contains ```` ``` ```` or a line that looks like a closing fence therefore stays inside.

Lines, blank lines, leading spaces and tabs, and leading and trailing blank lines are kept as they are. `\r\n` and `\r` line endings are kept as line breaks and written as `\n`. Inside a list item, every line of the block has the content indent of the item. Bold, italic, font and other formatting of the code runs is not written.

A code cell of a Jupyter notebook is always fenced, with its language as the info string when it is known. Other code is written as an inline code span:

| Code | Result |
|---|---|
| A single line, or text that only ends with a line break | Code span |
| A run with a line break inside a sentence | Code span with line endings as spaces, and a `code-span line ending` note |
| A code paragraph with a line break in a table cell or heading | The same as a run inside a sentence |

CommonMark has no line break inside an inline code span, and GFM tables cannot hold a fenced block.

### Right-to-left text in Markdown output

Bidirectional text and right-to-left scripts keep their characters, including direction markers, and the order of the paragraphs. The writer cannot write a direction setting. When the direction of a paragraph or run in the document differs from the one that its first strong character gives, the writer keeps the text and gives an `explicit paragraph direction` or `explicit run direction` note. A run that is explicitly set to left-to-right gives the run note as well, whatever its text is.

## Empty input

| File without content | Result |
|---|---|
| A zero-byte `.md` or `.markdown` | A valid empty document. It converts to an empty DOCX or text file |
| A `.txt` with no bytes or only a byte order mark | A valid empty plain-text document, for a document target or without `--to`; see [Empty files](word-markdown-and-markup.md#empty-files) |
| A zero-byte `.docx` or `.pdf` | Refused as `empty-input` (`contains no data to convert`), like every zero-byte binary input, and not with an error about the ZIP or PDF envelope |

## Markdown limits

### Size limits

| Limit | Value | Counts |
|---|---|---|
| Input | 64 MiB | Raw Markdown |
| Retained model text | 8 MiB | Text and link metadata |
| Parser events | 200,000 | Every start, text or end token |
| Model nodes | 200,000 | Nodes that can be serialized |
| Nesting | 32 levels | Open constructs inside each other. A list level counts as two, the list and its item |

A file above one of the last four limits is refused with one of these messages:

- `Markdown parsing exceeded the model text bytes limit of 8388608`, also when the file is under the input limit
- `Markdown parsing exceeded the parser event (start, text or end token) count limit of 200000`
- `Markdown parsing exceeded the model node count limit of 200000`
- `Markdown parsing exceeded the nesting depth limit of 32`

A paragraph costs at least 3 events, and so does a table cell. The largest files that read are, for example, about 66,666 paragraphs or list items, about 25,000 rows of a 2-column table, or about 6,250 rows of a 10-column table.

### Large DOCX tables

The DOCX reader admits 200,000 model nodes, which is about 28,500 rows of a 2-column table or about 6,400 rows of a 10-column table. That is more than the limit for Markdown parser events admits. Markdown that Iqleb writes from a large DOCX table may therefore be refused when it is read back. Split the table, or convert the DOCX file to another target.

### Limits on writing

Markdown output is limited to 64 MiB (`Markdown output exceeded the 67108864-byte limit`). The limits for model text and model nodes apply to the document that is written, too.

### Structure bound

Before parsing, the reader counts the non-blank lines and the delimiter-like bytes of the whole file, outside fenced code blocks that it can prove are fences. A file with a count above 3,200,000 is refused, in `convert` and in `inspect`, with `Markdown parsing exceeded the parser event (start, text or end token) count limit of 200000`. The check comes first because the parser builds memory for every such byte before it yields its first event.

Ordinary documents reach the limit of 200,000 events first. The structure bound alone refuses a file only in these cases:

- One code span, math span, link destination or inline HTML run holds more counted bytes than the bound.
- One line has a run of more than that many `|`, `\`, `[`, `]`, `<` or `$` bytes, or of `*` or `_` next to text.
- The inline tags of one HTML block, or of a table cell inside it, add up to more than the bound, however they are split into lines.
- The file has more than about a million link reference definitions.
- An indented code block has very many delimiter bytes on each line.
- A very large fenced block follows front matter, a line that starts an HTML block, or an indented or nested fence.

Memory at the bound peaks at about 490 MB in the worst measured class, and at about 540 MB when the rest of a 64 MiB file is plain text. This was measured on one host and is not a guarantee. The amount does not depend on `IQLEB_MEMORY_BUDGET_MB`.

[Markdown adapter enforcement](../../../security/document-processing/05-markdown-adapter-enforcement.md#structure-bytes-counted-before-parsing) lists the bytes counted, the weights, the fence rules and the measured memory by class.

### Footnote definitions

A file with more than 100,000 lines that look like footnote definitions is refused with `limit-exceeded` before parsing, even when the lines are inside a code block. The cost of the parser grows with the square of the number of consecutive definitions. A line looks like a definition when it has at most three spaces of indentation and then `[^label]:`. It ends at LF, CRLF or a lone CR.

The parser also scans the rest of the file again for some lines. Two sums bound that work. A file above either of them is refused with `limit-exceeded` before parsing, also when the lines are inside a code block.

| Sum | Limit | What is added |
|---|---|---|
| Bytes to the end of the file | 32 GiB | For each line that starts with `[^` but is not such a definition: the bytes from that line to the end of the file. For each footnote definition: the bytes after its run of consecutive definitions |
| Bytes within runs of definitions | 64 GiB | For each footnote definition: the bytes from its line to the end of its run |

Both sums count only a line that follows a non-blank line, because the parser scans again only for such a line. A line counts as starting with `[^` when only spaces, tabs or `>` markers come before it. Lines that are not definitions are, for example, an unterminated label such as `[^`, a reference such as `[^1] text`, and a line that is indented four or more spaces or is inside a block quote.

| File | Result of the two sums |
|---|---|
| 500,000 consecutive lines of `[^` | Refused after about 23,000 of them |
| 20,000 definitions before 32 MiB of text | Refused |
| 99,000 consecutive definition lines of 600 bytes | Refused |
| 99,000 short definitions in a small file | Accepted |
| A few hundred definitions in a 5 MiB book | Accepted |
| Definitions, or other lines that start with `[^`, after a blank line | Accepted |
| A few lines that start with `[^` in a large file | Accepted |
| 30,000 consecutive lines of `[^a-z]+ ...` (1.5 MB) | Accepted, like tens of thousands of such lines in any document of a few megabytes |

A file that passes these sums must still meet the other limits. Each consecutive definition costs five parser events, so the event limit admits 40,000 of them. 99,000 consecutive short definitions pass the sums, and convert only where the parser turns them into few events, such as inside a code block.

[Markdown adapter enforcement](../../../security/document-processing/05-markdown-adapter-enforcement.md#markdown-adapter-enforcement) gives the measurements behind these limits.

## Implementation and tests

The Markdown parser is pulldown-cmark 0.13. Iqleb adds its own code in `core/src/rich_content/markdown.rs` and `core/src/rich_content/markdown/`:

- pulldown-cmark recognizes the closing `#` sequence of an ATX heading, and trims trailing whitespace, only for spaces. CommonMark allows spaces or tabs, so the reader applies the rule itself when a heading ends.
- pulldown-cmark removes the marker line of a GitHub alert, so the reader writes the type paragraph.
- Paragraphs, headings and table cells share one helper that escapes spaces at the edge of a line.

| Area | Tests in `core/tests/` |
|---|---|
| Blocks, headings, alerts and code blocks | `markdown_blocks.rs`, `markdown_to_docx/code_blocks.rs` |
| Lists | `markdown_list_blocks.rs`, `markdown_list_continuations.rs`, `markdown_list_continuation_kinds.rs`, `markdown_to_docx/lists.rs`, `docx_write_numbering.rs` |
| First block of a list item | `markdown_to_docx/list_item_openers.rs`. The test `a_page_break_marker_opening_an_item_still_reports_the_lost_marker` pins the lost marker before a page break |
| Links | `markdown_links.rs`, `markdown_to_docx/links_and_preview.rs` |
| Constructs without a structure of their own, and content left out | `markdown_diagnostics.rs` |
| Encoding and refusals | `markdown_refusals.rs` |
| Line endings | `markdown_line_endings.rs` |
| Control characters | `markdown_diagnostics.rs`, `markdown_to_docx/control_characters.rs`, `pdf_to_docx_text.rs` |
| Front matter and text direction | `markdown_unicode_direction.rs` |
| Math | `markdown_math.rs` |
| Raw HTML and MathML | `markdown_html.rs`, `markdown_inline_hidden_html.rs`, `markdown_mathml.rs` |
| Emphasis, code inside emphasis, punctuation and spaces at the edge | `markdown_emphasis/` |
| Footnote limits | `markdown_scan_limits.rs` |
| Structure bound | `markdown_tree_bound.rs`, `markdown_tree_bound_memory.rs` |
| Empty input | `empty_inputs.rs` |
