# PDF page layout: lines, columns and direction

A PDF draws text as pieces at positions, without lines or paragraphs. This page describes how Iqleb turns those pieces into lines, paragraphs and a reading order, for every route that reads document content from a PDF.

## Lines and reading order

A page is read in one column, from the top down. Lines keep that order whether they are left-aligned, indented, centered or right-aligned.

Text that sits side by side has no single-column reading order. It converts as a [table](#tables-among-the-text), as clear [prose columns](#columns), or as a [list marker](pdf-conversion.md#headings-and-lists-from-a-pdf) that is joined to its text. Otherwise the page is [refused](#side-by-side-text-that-is-refused).

PDF to PPTX is the exception. It keeps text at its position, so the side-by-side refusals on this page, including the one for superscripts, do not apply to it.

### Pieces that form one line

A PDF often draws one line in several pieces: separate strings, a kerned `TJ` array, a font change partway along, or pieces positioned separately with `Td`, `Tm` or a new text object. A sentence with a bold word is a common example. Iqleb reads these pieces as one line.

The gap between two pieces on a line decides what stands between them:

| Gap | Result |
|---|---|
| Up to 15% of the font size | No space. `H` then `2O` reads `H2O` |
| Wider than 15% of the font size, up to the limit in the next row | A space |
| Wider than twice the font size, or wider than one font size for pieces positioned separately | The pieces are separate, as between table cells |

A piece positioned separately can also start a little before the end of the previous one, by up to 0.2 font sizes. Producers do this for kerning: Chromium splits a line into pieces where it kerns, such as between `W` and `o`, or between `V` and `a` in Liberation Serif, where the kerning is 0.111 em. The value 0.2 covers the largest pairs of the standard fonts, such as `AV` in Times at 0.135 em.

Pieces are joined before tables are detected. A header cell that Chromium draws as `V` and then `alue`, placed with `Td`, is therefore the one cell `Value` of a 4 by 2 table, not two pieces side by side.

### Baselines and superscripts

A piece that starts where the previous one ends joins its line when the two baselines differ by at most the larger of these values:

- 0.1 times the font size of the piece;
- 0.3 times the difference between the two font sizes, plus 0.05 times the larger size.

The second value allows for the lift that fpdf2 gives a word of another size. In a 12 pt line, fpdf2 lifts an 8 pt word by 1.2 pt, and up to 1.8 pt is accepted.

A piece that continues the line on a baseline further away than that, but by less than the larger font size, is a superscript or subscript. The page is refused, however far the piece is from the start of the line.

### Pieces drawn out of order

A piece positioned separately can continue an earlier line even when text of another line was drawn in between. For example, `Hello`, then a larger `Big` placed lower, then `world` back on the first line reads `Hello world` and `Big`.

The piece joins the earlier line when it is on the same baseline, has the same font size, and starts from 0.2 font sizes before to one font size after the end of that line. Iqleb looks back over the last 16 lines and takes the nearest one that fits. Text that stays beside the line still refuses the page as side by side.

A piece can also be drawn after a later piece of its line. LibreOffice does this for a Latin line whose middle is set in a fallback font: the fallback-font piece is drawn last, after the two Latin pieces around it. Such a piece joins the line. The later piece then joins too, when it meets the same conditions against the end of the joined line.

### Pieces drawn into a gap

A producer can draw a run in a fallback font into a gap of a line that it has already drawn, so that the pieces overlap on one baseline. LibreOffice does this for a Latin line with a Greek, Cyrillic or CJK word in it.

Iqleb merges such pieces into one line, in left-to-right order of their extents and at any mix of font sizes, when they overlap only in whitespace. Two pieces whose visible text overlaps stay separate, and the page is refused as side by side.

A piece that holds only whitespace, such as a space drawn on its own between runs in different fonts, keeps its text but does not count as side-by-side text. It cannot cause a refusal.

### Where a piece ends

Iqleb measures each piece to find its end. The glyph widths come from the first source that applies:

| Font | Width of a character |
|---|---|
| Composite (Type0) font | The `/W` and `/DW` widths of its descendant font |
| Font with `/Widths` | Its entry in `/Widths`. A code outside the array uses `/MissingWidth`, or half the font size without one. For a Type3 font the widths are scaled by the horizontal term of `/FontMatrix` |
| Helvetica, Times or Courier, or the alias Arial, Times New Roman or Courier New, without `/Widths` | The standard-14 metrics for codes 0x20 to 0xFF under the encoding of the font (WinAnsi, MacRoman, Standard or PDFDoc). A code that the encoding does not define counts as half the font size |
| Any other font | Half the font size |

For a Type3 font, `/Widths [2048]` with `/FontMatrix [0.00048828125 0 0 0.00048828125 0 0]` is one em, as ISO 32000-1 9.6.5 states. The widths stay thousandths of an em when the matrix is missing, has a rotation or skew term, or has a horizontal term that is not positive.

The measure includes the text state that moves the pen:

| Operator | Effect |
|---|---|
| `Tc` | Character spacing, added to every character |
| `Tw` | Word spacing, added only to the single-byte space code 32 |
| `Tz` | Horizontal scaling of the glyph widths, both spacings and the `TJ` adjustments |
| `"` | Its spacing operands set `Tw` and `Tc` |

Some producers leave out the spacing after the last character of a piece, as fpdf2 does with `Tc`. A piece that starts at most one `Tc` before the end that the specification gives therefore does not count as overlapping.

### Text state across a page

The spacing, scaling, leading, font, font size and text rendering mode belong to the graphics state, as ISO 32000-1 9.3 defines. They persist across `BT` and `ET`. `q` saves them and `Q` restores them, so a `Tf` inside a `q` ... `Q` block does not change the size of text drawn after the `Q`. This applies in a page stream, across the `/Contents` streams of a page and inside a Form XObject.

Each page and each Form XObject starts at `Tc 0`, `Tw 0`, `Tz 100`, leading 0 and text rendering mode 0.

The `/Contents` of a page is a stream, an array of stream references, or an indirect reference to such an array. The streams of an array are concatenated, and both forms of array spend the same reference-traversal budget. An indirect reference to anything else refuses the page: a dictionary, an array that holds a non-stream, or a loop.

The text rise operator `Ts` is not applied.

### Line spacing

`TL` sets the leading. `TD` moves like `Td` and sets the leading to the negated vertical offset. `T*`, `'` and `"` move to the next line by the leading, multiplied by the vertical scale of the text matrix as the font size is. A block written with `14.4 TL` and `T*` therefore lies where the page shows it, and reads in the right order against text drawn between its lines. A negative leading moves the next line up.

A line shown by `T*`, `'` or `"` with no `TL` or `TD` before it stays on the baseline of the previous line, as in poppler. What follows depends on where the lines start:

- Overlapping text with different start positions is refused as side by side.
- Text drawn at the same start position stays separate lines in reading order, without a refusal.

### Text state values that are refused

| Value | Result |
|---|---|
| `Tf` size that is negative, not finite or above 1,000 | Refused at the `Tf`. The message names the size |
| `Tf` size 0 | Accepted when it is read. An empty or whitespace string shown at size 0 is skipped and does not move the pen. A string with a visible character refuses the conversion with `unsupported-feature`, and the message names the size and the page |
| `Tz` of zero or less | Refused, like a font size out of range |
| `Tr` operand that is missing, not a number, not a whole number or outside 0 to 7 | Refused, like a `Tf` size or `Tz` out of range |
| Missing operand, or an operand that is not a number, for `Tc`, `Tw`, `Tz`, `TL` or the spacing of `"` | Refused as malformed |

Size 0 is accepted at the `Tf` because a font selected at size 0 draws nothing when it is replaced before any text is shown, or used only for an empty or whitespace string.

### Slanted text

A text matrix with only a horizontal shear (`b` = 0, `c` != 0), as LibreOffice writes for a synthetic italic, is read as upright text. A horizontal shear moves no baseline and no advance along it, so the reading order is that of the unsheared matrix. The slant is not kept.

A matrix with `b` != 0, which is rotated or sheared vertically, is refused. So is a mirrored or degenerate scale.

### Pictures among the text

Pictures are ordered by position, whatever order the page paints them in. A picture sorts by the top edge of its bounds, higher first and then further left. It goes before the first text line or table whose top edge is below its own.

When the top edge of a picture is within one text-line height of the top edge of a line, the picture is beside the text. It goes before that line if its left edge is left of the left edge of the line, and after it otherwise.

The result for common layouts is:

- a letterhead comes before the text;
- a figure between a caption and a paragraph stays between them;
- stacked or side-by-side pictures read top to bottom, then left to right;
- a picture that covers the whole page and sits with text on it comes first.

A page that holds nothing but one picture has nothing to order, and this rule does not affect the [full-page-image fallback](#page-fallbacks).

### Tables among the text

A table is a run of consecutive rows of two or more cells on shared column positions, where the cells stay clear of the next column. A row can have fewer cells than the table has columns; the missing cells are empty. A table found from text alignment alone needs at least three rows, or two when they are the only rows on the page. A page can hold several tables.

A single full-width line before or after a table is a paragraph in flow order. A title, a caption or a heading above a table therefore converts, and so does one above a column of numbers or bullets that reads as a table.

Two columns of full-width prose are not turned into a table. Another row of two or more cells outside the table normally refuses the page as side by side.

[PDF conversion routes](pdf-conversion.md) gives the complete detection rules, including ruling lines, header rows above a table and lists beside one.

### Side-by-side text that is refused

The refusal says `text sits side by side (columns, a table that is not a rectangular grid, or parts of one line placed separately), so the page has no single-column reading order in PDF-1`.

These layouts refuse the conversion when the text is neither a table nor accepted as [prose columns](#columns):

- two columns of text;
- a header with text at both margins. Labels at both margins of a page are refused whatever the `/Rotate` of the page;
- a bullet or number placed more than one font size before its text, when it is not joined to the text as a [list marker](pdf-conversion.md#headings-and-lists-from-a-pdf);
- pieces on slightly different baselines. A [superscript or subscript](#baselines-and-superscripts) refuses the page with the same message, before tables and columns are considered;
- pieces whose visible text overlaps.

Columns whose lines never share a row also count as side by side, such as a right column drawn one line height below the left one, so that every line of one falls between two lines of the other. The test is six lines in a row, from top to bottom, that each sit in a band more than twice the line height away from the previous one. These columns are read in column order when they qualify as prose columns, and refused otherwise.

A `/CropBox` that excludes one of the labels at the margins drops that label with a `content outside the page` note, and the rest of the page converts.

### Invisible text

Text in rendering mode 3 (neither filled nor stroked) or mode 7 (clip only), set with `Tr`, is left out. No viewer paints it, and OCR software adds exactly such a layer over a scanned page, so keeping it would show the page content twice. Modes 0, 1, 2, 4, 5 and 6 keep their text.

Invisible text is skipped before it is decoded, positioned or measured. It never changes a line, a column decision or a side-by-side refusal of the visible text, and a font used only by invisible text is never refused for its encoding. The pen still advances over it, as the specification says.

A mode 7 text object also adds to the clip of the page in a viewer. Iqleb does not apply that clip, as it ignores every other clip.

The result depends on what else the page holds:

| Page | Invisible text |
|---|---|
| Has visible text | Left out |
| Has no visible text, and an image on it is embedded | Left out. The page converts with its image |
| Has no visible text and no image at all | Left out. A viewer shows such a page blank |
| Has no visible text, and every image on it was omitted because it cannot be embedded, such as a Flate-compressed scan or a JPEG with a `/Decode` remapping | Kept as ordinary paragraphs |

In the last case the text is all that the page can give, and a refusal would lose it. The font check that invisible text otherwise skips applies to this kept text.

Two `unsupported-content` notes for `invisible text` can appear, each at most once for the document. Both give the number of text runs (strings shown), the number of pages and the first page:

- One counts the text runs that were left out.
- The other counts the text runs that were kept. It says that the text was kept because the page image could not be embedded, so the page is only its recognized text. These runs are not counted in the first note.

### Content outside the page

Text and pictures that lie entirely outside the [visible box of the page](#visible-box-of-a-page) are not converted, whether the page draws them directly or through a Form XObject. No viewer shows them, and poppler and MuPDF leave them out of the text that they extract.

| Content | Outside when |
|---|---|
| A piece of text | The box from its baseline up one font size lies more than one font size beyond an edge. Text a few points past an edge stays |
| A picture | Its bounds do not overlap the visible box |

Text that starts on the page and runs past an edge is kept whole, and its characters are never clipped. A piece that starts outside but is joined to a line that starts on the page stays with that line.

Dropped content does not count toward the limit of 50,000 positioned text elements on a page and cannot cause a side-by-side refusal. A file with a string parked far off the page converts like the same file without it. A page whose content is all outside converts to an empty page.

The conversion reports one `unsupported-content` note for the document, for `content outside the page`. It gives the number of text pieces and pictures left out, the number of pages and the first page.

## Columns

Text that sits side by side reads in column order only when the page clearly holds prose columns: the left column from top to bottom, then the next. The conversion then reports a `column reading order` note (`pdf-column-reading-order`) with a minor fidelity impact, because the order is a guess from the layout.

PDF to DOCX, plain text, Markdown, HTML and EPUB share this rule. PDF to PPTX keeps its own positioned column order, described in [Presentations](../presentations.md).

### When a page reads as columns

A line wider than half the page is a full-width line. Full-width lines read in place, so a heading above the columns reads first. They divide the page into blocks.

Every block must either be one column or split into columns at vertical gutters wider than two font sizes. Each column of a split block must:

- hold at least four lines;
- average at least four font sizes in width;
- share one left edge for more than half of its lines;
- have one line pitch, with no gap above four times the median and no two lines on one baseline.

Neighboring columns must share at least half of the vertical extent of the shorter one. Fewer than half of the lines of the column with fewer lines can sit on the same row as a line of its neighbor.

### Column layouts that do not qualify

These pages are not read as columns:

- columns whose lines match row for row. They become a table when they meet the [table rules](#tables-among-the-text), and are refused otherwise;
- a column of fewer than four lines;
- a page number or another line inside the gutter;
- a table beside text, or columns on a page where Iqleb also finds a table;
- a line that shares a row with a full-width line;
- any other side-by-side layout that the rule does not accept.

Apart from columns that become a table, these pages are refused as side by side.

## Form fields and annotations

Iqleb reads the text of two kinds of annotation:

| Annotation | Text that is read |
|---|---|
| Text or choice form field | Its `/V` value, also when the parent of the field holds it |
| FreeText annotation | Its `/Contents` |

The `/Rect` of the annotation gives its place. A value that sits on a line of page text joins that line. Any other value is a line of its own.

No action or URI in an annotation is followed.

### Accepted form values

| Form of the value | Result |
|---|---|
| A string written directly | Read as a text string |
| An indirect reference to a string object | Resolved and read. The lookup counts against the reference-traversal budget |
| An array as `/V`, the value of a multi-select list box | Its string elements, each direct or indirect, are joined with `, `. Elements that are not strings are ignored |
| A name, a dictionary, a loop or any other form | Dropped without a note |

### Annotations that are not read

The text of these annotations is not read:

- a hidden or no-view annotation. The `/F` flags may be an indirect reference to an integer. An `/F` that is not an integer is read as no flags;
- an annotation with an empty `/Rect`;
- an annotation with a `/Rect` outside the [visible box of the page](#visible-box-of-a-page);
- a password field;
- a checkbox, radio button or button value.

Two kinds of text are dropped without a note:

- text that exists only in an appearance stream (`/AP`), because appearance streams are not interpreted;
- the contents of every other annotation type, such as sticky notes, highlights and stamps.

### Damaged characters in form values

A value is never dropped for its encoding. U+FFFD replaces each bad byte or unit in these cases:

- a byte that PDFDocEncoding leaves undefined (0x7F, 0x9F or 0xAD);
- a UTF-16 string with an odd length or a lone surrogate;
- invalid UTF-8 after a UTF-8 byte order mark.

The page then gets one `unsupported-content` note with the construct `annotation text`. It gives the number of repaired values on the page.

Control characters in a value are removed and reported as in page text, and counted together with the page's own text. See [Control characters in PDF text](pdf-reading.md#control-characters-in-pdf-text).

## Page fallbacks

Pages are never rasterized. Content that Iqleb cannot convert is kept as an image, left out with a note, or refused:

| Page content | Result |
|---|---|
| Only one full-page JPEG image | Kept as a labeled image that cannot be edited, with an `image-only page` note |
| Vector drawings | Left out. [Vector drawings](#vector-drawings) describes the note |
| An image that is not a JPEG, on a page with other content that is kept | Left out, with a note |
| No text, and only images that are not JPEG | The conversion is refused and the message names the page |
| Any other content outside the supported subset | The conversion is refused and the message names the reason |

A refused conversion writes no output file.

An image counts as full-page when it starts within 5% of the page size from the left and top edges, and covers at least 90% of the width and of the height. DOCX output keeps an image-only page as a picture. Markdown, HTML and EPUB output omit it. [PDF conversion routes](pdf-conversion.md) describes each output format.

### Vector drawings

Lines, shapes and charts are left out, including those inside a Form XObject. For Word, plain text, Markdown, HTML and EPUB output, one `PDF drawings` note gives the number of pages with drawings and the first of them.

These count as drawings:

- a stroked curve;
- a stroked slanted line;
- a filled area that is wider than 2 points in both directions and not white;
- a shading that covers more than 2 points in both directions.

Horizontal and vertical lines are not drawings, because tables and underlines are made of them. On a page with no text they do count.

An area is known to be white only when its color is given as gray, RGB, CMYK or ICC. Nothing outside the page, or outside the rectangle around its clipping path, counts.

### Images that are not JPEG

Only JPEG images are kept. An image stored in another way, such as Flate, CCITT, JBIG2, JPEG 2000, LZW or RunLength, is not. Each painted image that is not a JPEG is left out with a note of its own. The construct of the note is `painted XObject`, or `Form XObject image` for an image inside a Form XObject.

A page with no text that holds only such images, such as a scan, refuses the whole conversion, because converting it would lose everything on it. [Invisible text](#invisible-text) describes the exception for a scan with an invisible text layer.

### Inline images

An inline image (`BI`/`ID`/`EI`) follows the same rule as an image XObject:

| Inline image | Result |
|---|---|
| The filter is exactly `/DCT` or `/DCTDecode` | Embedded like a JPEG XObject |
| It is such a JPEG with a `/D` or `/Decode` array that is not the identity, by the same test as for an XObject | Left out, with a note about the array |
| Any other, including an image mask | Left out, with one `unsupported-content` note for the document that gives the count and the first page |
| It cannot be read, because its dictionary is malformed or it has no `EI` | Left out, with a note of its own. The bytes after its `BI` are then read as ordinary page content |

The note about the array is `This PDF inline image has a non-default /D or /Decode array that remaps its colours and was omitted.` For more than one image, it gives the count and the first page. It does not print the array.

Each inline image that is left out counts as an omitted image, so a page with no text whose only images are omitted inline images refuses the conversion too.

Only a well-formed inline image is guaranteed never to add text to the output.

### Documents with many notes

Reading a PDF gives at most 1,024 notes. A document below this limit keeps one note for each construct and page, or for each image. When the notes would reach the limit, the notes of each of these constructs become one summary note:

| Construct | The summary gives |
|---|---|
| `annotation text` and every `control character U+00xx` | The number of affected values or occurrences, the number of pages and the first page |
| `image-only page` | The number of pages and the first page |
| `painted XObject` | The number of images, the number of pages and the first page |
| `Form XObject image` | The number of images, the number of pages, the first page and the first Form XObject |

The same happens when a note for the whole document would be the 1,025th note. Examples are the notes about inline images, optional content and embedded file attachments. Such a note therefore never refuses a document that has only page notes.

With these summaries, a document with any number of pages or omitted images converts with a bounded set of notes.

The `image-only page` summary has no page location. It stands for every image-only page, because the document model requires each of these pages to have a note at its page or a note with no page.

## Page boxes and text direction

### Visible box of a page

The visible box of a page is its `/CropBox`, else its `/MediaBox`. It decides which [text and pictures](#content-outside-the-page) and which [annotations](#annotations-that-are-not-read) are read. A box that does not start at 0,0 is respected.

The box can be:

- a direct array or an indirect reference to one;
- set on the page or inherited from `/Pages`;
- written with indirect numbers inside;
- written with its corners in any order. `[612 792 0 0]` converts like `[0 0 612 792]`.

A `/CropBox` that is missing, is not exactly four numbers or refers to itself is skipped, and the `/MediaBox` is used. The conversion is refused in these cases:

| Case | Message |
|---|---|
| No valid `/CropBox` or `/MediaBox` | `page has no valid CropBox or MediaBox` |
| The box has zero width or height | `page box has non-positive dimensions` |
| A cyclic chain of references, with no other valid box | `cyclic PDF object reference` |
| A chain of references that is too deep | Names the limit `reference chain depth` |

### Paragraph direction

The first strong character decides the direction of a PDF paragraph, as in Markdown. A paragraph is right-to-left when that character is one of these:

- a right-to-left letter, in the Basic Multilingual Plane or outside it, such as Adlam or Phoenician;
- a strong right-to-left punctuation mark;
- the mark U+200F (RLM) or U+061C (ALM). U+200E (LRM) is strong left-to-right.

Digits (including Arabic-Indic digits), commas, points, Hebrew points and other weak characters never decide the direction. A line of only weak characters is left-to-right. So `١ Report` is left-to-right, and `1,234.56 مرحبا` is right-to-left.

Three rules in the next sections change this result: right-aligned lines, lines with a single right-to-left letter, and lines with isolates.

### Visual order of right-to-left text

PDF producers such as Chromium and LibreOffice draw right-to-left text in visual order, from left to right on the page. Iqleb puts each text line and each table cell that holds a strong right-to-left letter, such as a Hebrew or Arabic letter, back in logical order. It uses a bounded form of the Unicode bidirectional algorithm ([UAX #9](https://www.unicode.org/reports/tr9/)). The paragraph direction is decided after that, on the reordered text.

The reordering resolves letters, European and Arabic-Indic digits, number separators and signs, neutral punctuation, spaces, combining marks and mirrored brackets.

It reads a line as right-to-left when the first and the last strong letters are both right-to-left, or when the line is right-aligned on the page. It reads every other line as left-to-right. U+200E, U+200F and U+061C count as strong here.

These lines are left as written:

- a line with no strong right-to-left letter;
- a line longer than 65,536 characters.

### Right-aligned lines

A line with a right-to-left letter is also read as right-to-left, whatever its other letters, when it is right-aligned:

- its right edge is shared by at least one other line on the page and its left edge is not; or
- its edges decide nothing, because both or neither are shared, and its gap to the right edge of the page is under a third of its gap to the left edge.

| Text as drawn | At the right margin | At the left margin |
|---|---|---|
| `hello םלוע םולש` | `שלום עולם hello`, right-to-left paragraph | Stays left-to-right |
| `(test) םלוע םולש` | `שלום עולם (test)`, right-to-left paragraph | Stays left-to-right |

The letters decide the direction of centered, full-width and justified lines, whose two gaps are equal, and of table cells.

### Lines with a single right-to-left letter

A line whose only strong character is one right-to-left letter is kept as written, as a left-to-right paragraph, when another character that is not a space or a combining mark stands beside it. Right alignment does not change this. Examples are `3 א`, `1. א`, `ב.`, `5 = א`, `10: א`, `- א`, `(א) 3` and `1א`.

Two forms are still right-to-left:

- the letter alone, such as `ש`;
- the letter as the first character, followed by a space, such as `א 1`.

The cost of this rule is a right-to-left list marker. When a producer draws the marker `.א` in visual order for a right-to-left paragraph, it converts as `.א` in a left-to-right paragraph instead of `א.`. A line cannot tell this marker from `ב.` drawn left to right. A marker with a space after the letter and then a digit (`א 1`) is not affected.

### Mirrored brackets

PDF producers store the brackets of right-to-left text in two ways:

| Storage | Producers | What the PDF holds |
|---|---|---|
| Mirrored | Chromium | The character of the mirrored glyph |
| Logical | LibreOffice, WeasyPrint, fpdf2 | The logical character in the reversed position |

Iqleb handles the pairs `()`, `[]`, `{}`, `<>`, `«»` and `‹›`. For each kind of bracket, it looks at the line after the reordering:

- If the brackets nest only as they are stored, they are kept (logical storage).
- If they nest only after a swap, they are swapped back (mirrored storage).
- If they nest both ways, they are read as mirrored storage, but they do not count as evidence for the page.
- If they nest neither way, they follow the storage that the rest of the page shows. Examples are a lone `)` such as the list marker `1)`, an unmatched `(`, and a pair wrapped over two lines.

The lines of a page vote on its storage:

| Evidence | Vote |
|---|---|
| A pair that nests only as stored | Logical |
| A pair that nests only after a swap | Mirrored |
| A lone `(` in right-to-left text, then a lone `)` of the same kind on the next line | Logical |
| A lone `)` in right-to-left text, then a lone `(` of the same kind on the next line | Mirrored |

Logical storage wins only with more votes than mirrored storage. A page with no evidence or a tie is read as Chromium stores it, and a lone bracket is swapped. On such a page, a lone bracket can therefore come out mirrored for the producers that store logical characters. Table cells, and lines that the reordering does not touch, do not vote.

### Direction of a bracket pair

A bracket pair takes its direction as in rule N0 of UAX #9: the direction of the text that it encloses, or of the text before it when it encloses only the opposite direction. Up to 63 nested pairs are resolved in a line. A pair stored with its closing bracket first in a right-to-left line is a right-to-left pair. A pair that follows a Latin word is read as part of the Latin text.

Chromium marks each bracket that it draws with a mirrored glyph. The `/ActualText` of the marked content holds the logical bracket, as in `/Span <</ActualText (\))>> BDC` around the glyph of `(`. A shown bracket whose `/ActualText` is the opposite bracket is read as the logical character in its reversed position, before the line is reordered. The lines `עולם (hello) world טוב` and `עולם world (hello) טוב`, which Chromium draws with the same characters, therefore each convert in their own order. So does `שלום ((a) b) עולם`.

Iqleb uses an `/ActualText` only when it is exactly one mirrored-pair bracket on a shown string of exactly the opposite bracket. It does not read any other `/ActualText`, or `/ReversedChars`. In a PDF without the marker, such as one from WeasyPrint, fpdf2 or reportlab, the rules above decide alone.

### Arabic presentation forms

A PDF font can map each shaped glyph to an Arabic presentation form, as Chromium does. Iqleb folds the characters U+FB50 to U+FDFF and U+FE70 to U+FEFF to base letters, one character at a time, before it reorders the line. So `ﻣﺮﺣﺒﺎ` converts as `مرحبا`, and the lam-alef ligature U+FEFB as U+0644 U+0627. A few characters expand: U+FDFA becomes 18 characters. The growth counts against the budget for kept text.

The way the text is decoded decides whether it is folded:

| Text | Folded |
|---|---|
| Decoded through the `/ToUnicode` map of a font | Yes |
| Read as UTF-8 because no font dictionary applies: a string shown outside any `/Tf`, or under a `/Tf` that names a font the page does not define | Yes |
| Decoded through the `/Encoding` of a font (a Latin or symbol encoding) | No, because these encodings cannot produce such characters |
| Shown in a font whose dictionary has neither `/Encoding` nor `/ToUnicode` | No. StandardEncoding applies for a standard 14 text font. For any other font, text that is not ASCII is refused |

Latin text, Hebrew (including U+FB1D to U+FB4F), digits and Arabic that is already in base letters are not changed.

A `/ToUnicode` entry that holds several Arabic letters is one glyph written in logical order, so the reordering of the line keeps its letters in that order. Such an entry is a phrase ligature or the lam-alef ligature, whether the map gives U+FEFB or U+0644 U+0627. For example, the Chromium line `لا إله إلا الله` converts with `لا` and `الله`, not `ال` and `هللا`. Entries with other scripts or combining marks do not get this treatment, and neither does text read as UTF-8.

### Embedding, override and isolate characters

A line that holds an embedding, override or isolate character (U+202A to U+202E, U+2066 to U+2069) is reordered with rules X1 to X8 of UAX #9, applied to the line as written:

- The depth is limited to 125, as in the standard. Deeper marks are ignored.
- An unmatched U+202C or U+2069 changes nothing.
- Text around an isolate is resolved as one sequence (an isolating run sequence).
- U+2068 takes the direction of its first strong letter.

These marks have no glyph, so they are dropped from the converted text after their levels are applied.

The direction of a line that holds an isolate comes from the first strong character of the line as written, outside its isolates. A [right-aligned line](#right-aligned-lines) with a right-to-left letter is right-to-left all the same.

The levels are those of the line as written, not of a logical string that the producer never stored. A producer that draws such a line in visual order can therefore still give a result that differs from the original text.

The work is linear in the length of the line, plus at most 126 reversal passes.

### Right-to-left tables

A rectangular table is right-to-left when at least one cell holds a strong letter and every cell that holds one reads as right-to-left. Cells of digits and punctuation do not vote. The rows of such a table are stored in logical order, with the first column at the right edge of the page. A table with one cell of left-to-right letters keeps its columns in page order.

| Output | How a right-to-left table is written |
|---|---|
| DOCX | `<w:bidiVisual/>` in `w:tblPr` |
| HTML and EPUB | `<table dir="rtl">`, so the first column shows at the right edge |
| Markdown and PPTX | No table direction. The columns are in logical order, first column first |

The DOCX reader reads `w:bidiVisual` back, and `w:val="0"` means left-to-right. How Word shows the table has not been checked.

### Text that can convert in the wrong order

Visual order does not always hold enough information to restore the original line:

- `end 123 בית` and `end בית 123` both draw the number to the left of the word. Iqleb reads the number before the word, as `pdftotext` and `pypdf` do.
- A digit group before Latin text, as in `עולם 12 foo (3) שלום א`, can swap its order with that text, because a left-to-right line stores `12 foo (3)` and `foo (3) 12` identically.
- A PDF that stores right-to-left text already in logical order is reordered a second time.
- The groups of a bracket pair that contains another pair, as in `שלום (a (b)) עולם`, can end up out of place. This happens when the brackets are stored without open or close information (WeasyPrint stores all four brackets of that line as `)`) or as logical characters in reversed positions (fpdf2, reportlab). Pairs stored with the closing bracket first are paired side by side, not as one nest. Chromium's mirrored storage is read correctly.

## Page rotation

A page `/Rotate` of 90, 180 or 270 turns only a full-page JPEG image that is kept in DOCX output, as a viewer turns the page. The `/Rotate` can be the page's own or inherited from a `/Pages` ancestor. It is first normalized to 0 to 270, as [the semantic fidelity profile](../../../architecture/document-formats/4-fidelity-profiles/1-semanticeditable.md) describes. A `/Rotate` that is not a multiple of 90 refuses the conversion.

The DOCX picture gets `a:xfrm rot`, in 60,000ths of a degree, clockwise. The JPEG bytes are never decoded or encoded again.

Nothing else is turned. In DOCX, Markdown, HTML, EPUB and plain text output, the text of a page is written in reading order with no rotation, and so are the images on a page with text where the format carries them. A page that mixes text with an image and a page with only text therefore convert as if they had no `/Rotate`.

PPTX output refuses a rotated page with a message such as `page 2 is rotated by 90 degrees; a rotated page is not placed on a slide and nothing is rotated`.

### Size of a rotated picture

The section page of the DOCX takes the size of the first page of the PDF. If the first page is a kept image page with a rotation of 90 or 270, its width and height are swapped, so a landscape scan stays landscape. Later pages share this size, and a page that is turned differently is scaled into it.

| Rotation | Scaled down to fit |
|---|---|
| 90 or 270 | The text area in both directions, with 25 points kept for the page label. The turned picture must fit the page whichever way a program reads the extent |
| 180 | The text width, and the text height with the same 25 points kept |

`wp:extent` and `a:ext` both hold the size of the picture before rotation, which is what LibreOffice reads.

LibreOffice and poppler show the same orientation for 0, 90, 180 and 270. How Word shows `a:xfrm rot` on an inline picture has not been checked.

## Implementation and tests

The PDF reader is in `core/src/rich_content/pdf/`. The paths in this table are relative to that directory, unless they start with `core/`:

| Part | Source | Tests |
|---|---|---|
| Joining of pieces, superscripts, text outside the page | `content/text.rs`, `interleave.rs` | `layout_tests/` |
| Width of a piece | `fonts/widths.rs`, `standard_widths.rs` | `layout_tests/standard_widths.rs`, `type3_widths_tests.rs` |
| Text state operators | `content.rs` | `content_tests/text_state.rs`, `layout_tests/text_state.rs` |
| Order of text, tables and pictures on a page | `layout.rs`, `tables.rs` | `layout_tests/` |
| Prose columns | `prose_columns.rs` | `layout_tests/columns.rs`, `layout_tests/staircase_columns.rs` |
| Form fields and annotations | `annotations.rs` | `annotations_tests.rs` |
| Summaries of many notes | `warnings/` | `warnings_tests.rs` |
| Inline images | `lexer/inline_image.rs` | `images_tests/inline.rs` |
| Visual order, brackets and explicit levels | `visual_order.rs` | `visual_order_tests.rs`, `visual_order_actual_text_tests.rs` |
| Arabic presentation forms | `arabic_fold.rs` | `arabic_fold_tests.rs`, `utf8_fold_tests.rs` |
| Visible box of a page | `structure/page_attrs.rs` | `core/tests/pdf_page_box.rs` |
| Direction of tables | `tables.rs` | `table_direction_tests.rs` |

More tests are in `core/tests/`: `pdf_drawings.rs` for drawings, `pdf_text_rendering/` for invisible text, `pdf_weak_direction.rs` for paragraph direction and `pdf_to_docx_scans.rs` for image-only pages and rotation.

The tests for Arabic presentation forms use PDFs built in code. A real Chromium PDF was not checked.

The four-corner labels of `cropped-rotated-scaled.pdf`, a file of the pypdf project, share baselines. It is the example of a page refused for labels at both margins whatever its `/Rotate`.

### Table of Arabic presentation forms

The table in `core/src/rich_content/pdf/arabic_fold.rs` is the NFKC decomposition of the two blocks, from Unicode 15.1.0 and Python 3.x `unicodedata.normalize('NFKC', ch)`. It holds only the characters whose result differs.

To generate it again, print `(U+XXXX, NFKC string)` pairs over `range(0xFB50, 0xFE00)` and `range(0xFE70, 0xFF00)` with `python3 -I` (`py -3 -I` on Windows).
