# Semantic/editable

This page describes the semantic/editable fidelity profile: what a conversion under it preserves, what it does not guarantee, and how the PDF importer reads a PDF into editable content. It is the initial profile.

Two component names appear in messages and in the code. PDF-1 is the PDF importer. PDF-2 is the engine API that combines the importer with the DOCX writer.

## What the profile preserves

The profile preserves supported meaning and editability:

- logical text and reading order
- paragraphs and runs
- headings
- simple tables
- images
- links
- Unicode and right-to-left text
- breaks
- basic metadata
- the supported style properties that the canonical model defines

What can change depends on the kind of document:

| Document | Effect |
|---|---|
| Reflowable document | The destination may recalculate lines, pages and object positions |
| Presentation | Supported objects keep slide order, geometry, stacking and editable semantics. Fonts, theme resolution and viewer-specific metrics may change how they look |
| PDF input | Reading order and table reconstruction are claims that a confidence rule and fixtures must support. Unsafe reconstruction falls back or refuses |

## What the profile does not guarantee

Semantic/editable output does not guarantee identical pagination, line breaks, glyph placement, font substitution, kerning, coordinates, animation, transition timing, embedded-object behavior or pixels. PDF-to-DOCX is therefore described as reflowed/editable, never as a visually identical copy.

## PDF to Word

### Reflow into Word flow

PDF-2 takes local paths from its caller and cannot use the source as the destination. The default output name is deterministic: it replaces only the final `.pdf` extension with `.docx`.

PDF-2 sorts the accepted elements by reading order, moves paragraphs, simple tables and inline JPEG images into Word flow, and inserts page breaks between source pages. It adds a fidelity diagnostic, visible in the API, that declares the output reflowed/editable.

- Each text line becomes its own paragraph, so wrapped body lines are not joined.
- Headings and list items are inferred from tags, font size and list glyphs. See [Headings and lists from a PDF](../../../reference/formats/documents/pdf-conversion.md#headings-and-lists-from-a-pdf).
- Coordinates, glyph placement, font metrics and rendered pagination are deliberately flattened rather than emulated.
- Page size and rotation are flattened too, with two exceptions: the Word page takes the size of the first PDF page when that size is supported, and a kept full-page JPEG image is turned by the page's `/Rotate`. See [DOCX page size and margins](../../../reference/formats/documents/pdf-conversion.md#docx-page-size-and-margins) and [Page rotation](../../../reference/formats/documents/pdf-layout.md#page-rotation).

### Text direction

The first strong character sets the logical direction of a paragraph and its run, with the same rule as Markdown (UAX #9 P2/P3):

| Character | Effect |
|---|---|
| A Hebrew, Arabic or other right-to-left letter, in or outside the BMP; a strong right-to-left punctuation mark; the mark U+200F or U+061C | The line is right-to-left |
| A letter of any other script; the mark U+200E | The line is left-to-right |
| Digits (Western, Arabic-Indic and Extended Arabic-Indic), commas, points, Hebrew points and other combining marks, and every other weak or neutral character | Skipped. These never decide the direction |

A line of only weak or neutral characters keeps the default left-to-right direction.

Many producers draw right-to-left text in visual order. The importer puts such a line back into logical order before it decides the direction, and a right-aligned line that holds right-to-left letters can then be right-to-left whatever its first letter is. [Page boxes and text direction](../../../reference/formats/documents/pdf-layout.md#page-boxes-and-text-direction) has the full rules. This is not a renderer-grade reconstruction of bidirectional text or layout.

### Pages that cannot be reconstructed

When a page or slide cannot be reconstructed safely, the importer may keep an existing supported full-page image as an ordered image fallback. The result must warn that the fallback is not editable and identify the affected page or slide.

- Only an image-only page with one full-page JPEG can become a fallback in PDF-2.
- The image is inserted in page order, with visible text and image metadata that say that it is not editable. Its page-specific rasterization diagnostic is returned in the report.
- A complex page without such a JPEG refuses. PDF-2 does not silently rasterize it or invoke a renderer, helper, OCR engine or network service.

General page rasterization is not built. It requires a local renderer that can produce the image within the same security limits.

### Progress and cancellation

The product surfaces expose coarse, truthful stages:

1. PDF reading is indeterminate.
2. Reflow reports completed source pages.
3. DOCX writing covers staging, validation, independent reopen and atomic commit.

The desktop app correlates events with a bounded operation identifier and can request cooperative cancellation. Cancellation is checked at the existing checkpoints of PDF-2 and the DOCX writer, and is reported as a structured refusal. An interrupt on the command line (Ctrl+C) cancels through the same checkpoints, so it removes the staged DOCX and leaves no partial final one.

## The PDF subset

The importer accepts a deliberately narrow subset:

- deterministic reading order: one column, or unambiguous prose columns (the prose-column rule, under [Columns](../../../reference/formats/documents/pdf-layout.md#columns))
- positioned text, read through the font's encoding
- rectangular simple tables
- JPEG images

Rendering, OCR, arbitrary page rasterization and ambiguous semantic reconstruction are out of scope. They refuse or warn without fetching any resource.

The sections below give the rules in the order in which a file is read. "Refuses" means that the whole conversion stops with a typed error before any destination is replaced. The code of the error is given where it matters.

[Pinned limits](../../../security/document-processing/02-pinned-limits.md) gives the values of the limits and budgets that these sections name without a number: objects, decoded streams, expansion ratio, reference traversals and chain, and content tokens per page. A file that exceeds one refuses with `limit-exceeded`.

## Objects and streams

### Tokens and line ends

Objects are framed and dictionary entries are read by PDF token, not by spacing. Compact and re-spaced spellings such as `/Type/Catalog`, `1 0 obj <<` on one line, `>> stream`, and LF, CRLF or CR line ends import like the spaced form.

### Where a stream ends

Stream data starts after the end-of-line that follows `stream`. The first rule that applies sets its end:

1. `/Length` is a direct non-negative integer, and `endstream`, after optional whitespace, sits exactly that many bytes later. The stream is those bytes, so data that contains `endstream` or a line starting with `endobj` stays intact.
2. Otherwise, because there is no `/Length`, it is an indirect reference, or it does not land on `endstream`, the data ends before the first `endstream` that is followed, after optional whitespace, by `endobj`. That `endstream` may sit anywhere on its line. The stream refuses when a line of the data before it begins with `endobj`.

When `/Length` is an indirect reference to an integer object, the data that the second rule found is then cut to that length, if at most one end-of-line marker lies between the cut and `endstream`. An unusable value is ignored.

The second rule has these consequences:

- Writers that put `endstream` directly after the data, such as reportlab, import like those that do not. ISO 32000-1 §7.3.8.1 says that there should be an end-of-line.
- The scan stays linear across a file of many streams.
- A stream that needs this rule and has no `endstream` followed by `endobj` refuses.

A `/Length` that overshoots and ends exactly at a later stream's `endstream` is trusted, so the stream swallows the objects in between.

### Incremental updates

A PDF saved with an incremental update (ISO 32000-1 §7.5.6) imports when every revision uses a plain cross-reference table or a cross-reference stream.

- The scanner frames every `N G obj` in file order. A later definition of the same number and generation replaces the earlier one, so the last revision wins. Every framed object still consumes the object budget.
- The newest trailer's `/Root` names the catalog. The `/Prev` chain is followed only when that trailer lacks `/Root`. The highest-numbered catalog object is used when no trailer's `/Root` names one.
- The `xref` sections are walked only to reach the trailer. Their per-object offsets and free flags are not consulted, so an object that an update deleted can remain visible.

### Encryption and actions

An encrypted PDF refuses with `encrypted`. The check looks for an `/Encrypt` entry in every `trailer` dictionary of the file, in all revisions, and in every cross-reference stream whose definition is in use.

A PDF refuses when one of these names occurs anywhere in an object outside its stream data. The check does not test whether anything uses the action:

| Entry | Code |
|---|---|
| `Launch`, `JavaScript`, `JS` | `active-content` |
| `GoToR`, `SubmitForm`, `ImportData`, or a file specification that is not an embedded attachment | `external-resource` |

The action check covers the definitions in use, including the objects inside object streams. A definition that a later one replaces is not checked. Embedded file attachments are omitted with a warning.

### Object streams

Each `/Type /ObjStm` stream (PDF 1.5) is inflated once, when the object table is built, and is charged to the decoded-stream and total budgets before its objects are parsed. The size limits are:

| What | Limit |
|---|---|
| One object stream | A sixteenth of the per-stream limit, which is 16 MiB |
| All object streams together | 8 times the file plus 1 MiB, and at most 32 MiB |
| One object inside a stream | 256 KiB |

The objects, all of generation 0, join the object table and are counted against the object budget as the header is read. File order decides which definition wins against top-level objects and other object streams. A freed object still resolves from its old member.

An object stream must meet these conditions, or the file refuses:

- The header holds `/N` number and offset pairs inside `/First` bytes. `/N` times 4 is at most `/First` plus 1.
- Offsets strictly increase and stay inside the data.
- Each object is one complete value. No stream object and no repeated number is allowed.
- The stream has generation 0 and does not list its own number.
- It has no `/Extends` entry. The refusal names a cycle when the chain returns within 8 links.
- No `/DecodeParms` entry points into another object stream.

When the file holds an object stream, every type-2 entry of a cross-reference stream must name an object stream whose entry at that index holds the object number. Entries that name a stream defined later in the file are not checked for the index and the number.

| Problem | Code |
|---|---|
| A condition above, other than `/Extends`, or a cross-reference entry fails | `malformed` |
| `/Extends` that forms a cycle within 8 links | `malformed` |
| A limit is exceeded, including the compressed entries counted across all cross-reference streams and the size of their `/Index` and `/W` arrays | `limit-exceeded` |
| Any other `/Extends` | `unsupported-feature` |

## Pages

### Page contents

`/Contents` accepts a stream reference, a direct array of stream references, or an indirect reference to such an array. Raw and compressed streams can be mixed. The accepted filters are `/FlateDecode`, `/ASCII85Decode` and `/ASCIIHexDecode`, alone or as an array of up to four. Any other filter, such as `/LZWDecode`, refuses with `unsupported-content`. Streams are decoded in array order and parsed as one content sequence, so text and graphics state continues across boundaries.

Absent contents and an empty array represent an empty page. Other unsupported values, missing or non-stream references and invalid stream encodings refuse with `unsupported-content`.

### Inherited entries

A page without its own `/MediaBox`, `/CropBox`, `/Rotate` or `/Resources` takes the entry from its nearest `/Pages` ancestor (ISO 32000-1 §7.7.3.4). fpdf2 and similar generators write the page size once in that place.

- A page's own `/Resources` replaces its ancestors' rather than merging with them.
- An inherited `/Rotate` is checked like the page's own.
- A page whose tree supplies no page box refuses as `malformed`.

The top-level entries of each node are read once, while the tree is walked from the catalog through `/Kids`, rather than once for every page below the node. A flat tree therefore does not re-read its root's `/Kids` array for each of its pages.

### Page box

The page box is `/CropBox`, or else `/MediaBox`. It may be a direct array or an indirect reference to one, on the page or inherited, and each of its four numbers may be an indirect reference to a number.

The corners may be given in any order, as ISO 32000-1 §7.9.5 allows. The box is normalized to its lower-left and upper-right corners, so `[612 792 0 0]` reads as `[0 0 612 792]`.

Every reference followed spends the reference-traversal and reference-chain budgets.

| Box | Result |
|---|---|
| A `/CropBox` that is absent, non-numeric, not four numbers, a reference to a missing object or a cycle of references | The `/MediaBox` is used |
| The `/MediaBox` has one of these faults too, and neither box holds a cycle | Refused as `malformed` with `page has no valid CropBox or MediaBox` |
| The `/MediaBox` has one of these faults too, and one of the boxes holds a cycle | Refused as a cyclic object reference. A cycle in the `/MediaBox` is reported first, then a cycle in the `/CropBox` |
| The box in use has zero width or height | Refused with `page box has non-positive dimensions`. A `/CropBox` of zero size does not fall back to the `/MediaBox` |

### Page rotation

A page `/Rotate` that is a multiple of 90 is normalized into 0-270: -90 becomes 270, 360 becomes 0, and 450 becomes 90. Any other value refuses as `unsupported-feature`, and so does an indirect or non-integer one.

The rotation turns only the kept full-page JPEG image of a page. It is flattened for text. [Page rotation](../../../reference/formats/documents/pdf-layout.md#page-rotation) describes the result in the Word file.

## Marked content and layers

### Marked-content sections

These forms are accepted:

- `BMC`
- `BDC` with a property-list name. `/OC /MC0 BDC` keeps its [optional-content handling](#optional-content).
- `BDC` with an inline dictionary that holds only the keys below, none repeated

| Key | Accepted value |
|---|---|
| `/MCID` | A plain non-negative integer that fits 32 bits |
| `/ActualText`, `/Alt`, `/E`, `/Lang` | A literal or hex string |
| `/Type`, `/Subtype` | Any name of at most 64 characters. Chromium writes `/Artifact <</Type /Pagination /Subtype /Header>> BDC` for page headers and footers |
| `/BBox` | An array of at most 8 numbers |
| `/Attached` | An array of at most 8 names of at most 64 characters |

Any other key refuses as an `unsupported-feature` that names the key, rather than as malformed input. A dictionary anywhere but directly before `BDC`, or inside an array, refuses too.

The dictionary does not change how the text inside the section is read, apart from two uses:

- `/MCID` matches text to the structure tree of a tagged PDF.
- `/ActualText` that holds exactly one mirrored bracket restores the logical bracket of right-to-left text, as Chromium marks it.

Nesting and `EMC` balance are the same as for `BMC`.

`/ActualText` is a replacement hint for accessibility and for copy and paste. The text drawn inside the sequence is what a DOCX reader sees on the page, so, apart from that single bracket, the drawn text is read and the hint is dropped. Reading both would duplicate the text, and reading only the hint would replace visible text with text that is not drawn. `pdftotext` and other poppler-based tools print the hint where Iqleb reads the drawn text, so their output differs on a file whose hint differs from its glyphs. A sequence whose drawn glyphs have no Unicode mapping follows the font rules unchanged.

The classification keys are read and ignored. The text inside an `/Artifact` (a page header, footer or page number) is read once, like any other drawn text, and Iqleb does not tell it from body text.

### Optional content

Optional content (layers, ISO 32000-1 §8.11) is resolved once per document from the catalog's `/OCProperties /D` default configuration.

A group is off when it is listed in `/OFF`, or when `/BaseState` is `/OFF` and the group is not in `/ON`. `/Unchanged` counts as on.

An `/OC /Name BDC` section is hidden when its property is an off group, or an `/OCMD` that evaluates as hidden. The property is looked up in the page's `/Resources /Properties`, and the lookup is memoized per page. An `/OCMD` is evaluated by its `/P` policy: `/AllOn`, `/AnyOn` (the default), `/AnyOff` or `/AllOff`. Its `/OCGs` is one group or an array, and no groups means shown.

- A hidden section suppresses text and images up to its matching `EMC`, including every nested sequence.
- Operators inside it still run, so positions after the sequence stay correct. An inline image inside it is still consumed.
- A `Do` whose XObject has an `/OC` entry that is off is skipped.
- A stray `EMC` or an unclosed sequence changes nothing. Opening a 65th nested section refuses as `limit-exceeded`.

The content is kept when its visibility cannot be evaluated: a `/VE` expression, an unknown policy, a missing or dangling property, a property that is not an `/OCG` or `/OCMD`, or an unreadable `/OFF` or `/ON` list.

Uses that were omitted and uses that were kept without evaluation are each reported by one `optional content` warning per document, with their count and first page. State is memoized per object, so the cost is linear in the content and the groups.

### Form XObjects

A `Do` whose name resolves, in the current resources, to a stream with `/Subtype /Form` reads the decoded form stream as page content instead of using it as an image. A name that is not a form, or a form without a stream, keeps the image path.

- The form starts from the caller's transform composed with the form `/Matrix`, which must be an axis-aligned scale and translation, as for `cm`.
- It uses its own `/Resources`, or else the page's, with a font decoder and a property lookup built for those resources. The fonts that the form uses are checked against its own `/Font` dictionary before the caller's set is restored.
- An image painted inside a form is resolved against the form's resources at the `Do`. It carries the form's name so that its omission warning can name it.
- Forms are not clipped to `/BBox`.

These limits bound the work:

- Nesting is capped at four.
- A form that is already being read is refused as a cyclic reference, so self-reference and cycles end there.
- Form streams share the filter allow-list, the decoded-size budget and the expansion ratio of page contents.
- Every nested stream shares a single token counter per page. It bounds a wide tree of forms at the content-token limit of a page, however the tree fans out.

## Strings and fonts

### String forms

Literal strings and hex strings are read. Both give the same byte string, which the font decodes. In a hex string:

- whitespace between digits is skipped
- a last unpaired digit is padded with a zero
- a non-hexadecimal character or a missing closing `>` is malformed

In a font with neither `/Encoding` nor `/ToUnicode`, the form decides the result:

- A hex string refuses and names the font, because such codes are usually glyph numbers.
- A literal string of ASCII bytes reads as written. A byte above 0x7E refuses and names the font.

The exceptions are the standard text fonts (Helvetica, Times, Courier and their Arial, Times New Roman and Courier New aliases), which read through StandardEncoding, and Symbol and ZapfDingbats, which read through their built-in encodings.

### Fonts that are decoded

| Font | Decoded through |
|---|---|
| Simple font | A one-byte `/ToUnicode` map when the font has one, whatever its `/Encoding`. Otherwise `/Encoding` |
| Type0 (composite) font | `/Identity-H` with a two-byte `/ToUnicode` map and one `/CIDFontType0` or `/CIDFontType2` descendant |

A code with no mapping refuses the conversion rather than being guessed. The one exception: a two-byte code is skipped while the font has had fewer such codes than mapped ones.

### Composite fonts that are refused

Vertical writing, predefined or embedded CMaps, composite fonts without `/ToUnicode`, and every other Type0 form are not supported in v0.1 and keep a named refusal. Reading one needs a bounded CMap parser and an embedded copy of the Adobe CID-to-Unicode tables. That is a feature with its own producer corpus, and a missing mapping must keep refusing rather than guessing.

Each refusal reads `PDF text in font <font> uses an encoding Iqleb does not decode (<cause>)`. The `/Encoding` causes name the font without its subset prefix, and the `/ToUnicode` causes name it with the prefix.

| Form | Cause in the refusal |
|---|---|
| Predefined CMap `/Encoding` (`UniJIS-UCS2-H`, `UniGB-UTF16-H`, `90ms-RKSJ-H`) | `a Type0 composite font with /Encoding /<name>` |
| Embedded CMap stream as `/Encoding` | `a Type0 composite font with an embedded CMap as its /Encoding` |
| Vertical writing (`Identity-V`, any `-V` name) | `a Type0 composite font in vertical writing mode (/Encoding /<name>)` |
| `/ToUnicode` with `usecmap` | `a /ToUnicode map with a usecmap reference to another CMap` |
| `/ToUnicode` with mixed one- and two-byte codespace ranges | `a /ToUnicode map with codes that are not two bytes long` |
| No `/ToUnicode` | `a Type0 composite font with no /ToUnicode map, whose glyphs Iqleb cannot name` |

`/Encoding` is checked before `/ToUnicode`, so a predefined CMap refuses on the encoding even when the map is missing.

## Images

### Image XObjects

An image XObject is embedded only when its filter is `/DCTDecode`, as a single name or as the last name of an array, after at most four leading `/ASCII85Decode` or `/ASCIIHexDecode` stages. Those stages are undone before the JPEG is embedded.

These images are omitted with a warning:

- an image with any other filter chain
- a JPEG whose dictionary has a `/SMask`, a `/Mask` or a non-zero `/SMaskInData`. The DOCX picture cannot carry the transparency, so the warning names the mask
- a JPEG with a non-default `/Decode` array that remaps its colors. The warning names the array

An indirect or non-integer JPEG `/Width` or `/Height` refuses as `unsupported-feature`.

An omitted image does not stop a page that keeps other content. A page that would end up empty because every painted image was omitted refuses with `unsupported-content` and names the page, so no empty Word file is written. An image-only page with a full-page JPEG is kept as a [labeled, non-editable fallback](#pages-that-cannot-be-reconstructed).

### Image position and mirroring

Images use the transformation matrix set by `cm` and ignore `Tm`.

An image whose net horizontal or vertical scale is negative is mirrored on the page. The canonical `Image` carries `flip_horizontal` and `flip_vertical`, false by default, set from the sign of the composed matrix's `a` and `d`. Two negative factors that multiply to a positive scale set neither.

The DOCX writer turns the flags into `flipH="1"` and `flipV="1"` on the picture's `a:xfrm`. It writes neither attribute for an unmirrored image, so the flags leave the bytes of such an image unchanged. The DOCX reader does not read `a:xfrm`, so a flip does not round-trip through `read_docx`.

### Inline images

An inline image (`BI` dictionary, `ID` data, `EI`) is skipped as data and never tokenized as operators, so bytes inside a well-formed one cannot add text. Well-formed means that the dictionary was parsed and the end was found. The dictionary is read with both abbreviated and full keys (`/W`, `/H`, `/BPC`, `/CS`, `/F`, `/IM`, `/L`).

The data ends at the first of these that applies:

1. The `/L` length (PDF 2.0), or, for an image with no filter and a device or indexed color space, the length implied by `/W`, `/H`, `/BPC` and the component count. Whitespace and `EI` must follow it.
2. The `>` or `~>` terminator, when the first filter is ASCIIHex or ASCII85 and the terminator comes before the next `BI`.
3. The first `EI` that follows whitespace, is followed by whitespace or a delimiter, and is followed by content that looks like a content stream: printable ASCII, whitespace, literal strings of any bytes, or the `ID` of the next inline image. PDF readers use this rule for filtered data of unknown length.

`ID` followed by CR LF starts the data after the line feed, unless an exact length fits the single whitespace byte. A failed search for `EI` is remembered, so the scan stays linear however many inline images follow.

An inline image is embedded only when its filter is exactly `/DCT` or `/DCTDecode`, `/W` and `/H` are present, it is not an image mask, and it has no `/D` or `/Decode` array that remaps its colors. Otherwise it is omitted and counts for the empty-page refusal.

Inline-image warnings are given once per document for each kind, with the count and the first page, so a page of many small images cannot reach the diagnostics limit. The kinds are images that are not JPEG, images whose colors are remapped, and images that could not be read.

A malformed dictionary or a missing `EI` is not a refusal. The `BI` operator is skipped and tokenizing continues, so the bytes after it are read as operators.

## Text position and lines

### Line origin and next-line operators

Line origins are tracked separately from the active text position, which each shown string advances.

| Operator | Effect |
|---|---|
| `BT` | Resets both positions |
| `Tm` | Replaces both positions |
| `Td`, `TD` | Move relative to the line origin |
| `T*`, `'`, `"` | Return to the line origin and advance by the leading before the next line is shown |

`TL` sets the leading, and `TD` sets it to the negated vertical offset. The leading is scaled by the vertical text scale and starts at 0. `q` and `Q` save and restore it together with the character spacing, the word spacing and the horizontal scaling. Where a string ends comes from [real advance widths](#text-widths), not from the line origin.

### Text matrix

Text positions and sizes compose the `Tm` scale with the current transformation matrix set by `cm`, which `q` and `Q` save and restore. A producer that starts a page with `1 0 0 -1 0 H cm` and draws with a mirrored `Tm` therefore reads top to bottom.

A combination whose horizontal scale is negative or zero, or whose vertical scale is zero, refuses as an unsupported feature rather than reading backwards. Text drawn under a `cm` matrix with a rotation or skew term, or with a `Tm` whose second number is not zero, refuses as well. The third number of `Tm`, which slants letters, is ignored.

### Strings shown in sequence

Strings shown without moving the text position in between continue one line that keeps the first string's origin. This covers successive `Tj` strings, the strings of one `TJ` array, and strings after a `Tf` font change. `'` and `"` start a new line.

A finite number in a `TJ` array subtracts that many thousandths of the font size from the text position, scaled by the `Tz` horizontal scaling. A number that is not finite (`nan`, `1e999`, a numeral that overflows a double) refuses as malformed. A huge finite adjustment is not refused: the text that it moves off the page is omitted with a warning.

The gap between two strings of a line decides how they join:

| Gap | Result |
|---|---|
| Up to 0.15 em | No space |
| Wider than 0.15 em and up to 2 em. The lower limit is wider than kerning and narrower than common word spaces | One space |
| Wider than 2 em, as between table cells or across a column gutter | A new line starts at the next string's position |

Only `TJ` numbers leave such gaps, so they are exact rather than estimated.

### Strings positioned separately

`BT`, `Td`, `TD`, `Tm` and `T*` reposition the text. The next string continues the previous one when it starts on the same baseline and its gap from the end of the previous string is between -0.2 em and 1 em. A gap wider than 0.15 em becomes a space, as for strings shown in sequence. fpdf2, Word, LibreOffice, Skia and Cairo draw a sentence with a bold word in this way.

- The lower limit covers the kerning that producers apply between separately placed pieces. Positive character spacing (`Tc`) extends it by one `Tc`, because some producers omit the spacing after the last character of a piece.
- The upper limit is 1 em, not the 2 em of strings shown in sequence, because a cell of a table can start no nearer than one font height to the cell before it (see [Simple tables](#simple-tables)). A gap above 1 em is kept apart, so a table whose cells are positioned separately is still read as a table. Text that stays apart on one line and is not a table, a column or a list marker refuses as side-by-side text.
- A string that overlaps the previous one by more than the lower limit stays a separate part. It refuses the page as side-by-side text when it starts more than a font height from the start of the previous string's line. The exception is a part drawn into a gap of a line, where no two pieces of visible text overlap by more than 0.1 em: such a part is read in place.

A string can also continue one of the last 16 lines when text of another line was drawn in between. [Lines and reading order](../../../reference/formats/documents/pdf-layout.md#lines-and-reading-order) has the full line rules.

### Baseline tolerance

The tolerance depends on the two font sizes. Let `big` and `small` be the larger and the smaller font size of the previous and the added string. For a string that continues the previous one within the same gap limits, the difference between the baselines decides:

| Baseline difference | Result |
|---|---|
| At most the larger of 0.1 em of the string's own size and `0.3 * (big - small) + 0.05 * big` | The string joins the line |
| More than that, but less than `big` | A superscript or subscript. The page is refused as side-by-side text, whatever the distance from the line start, because the top-edge ordering would place the string before or after the line by its rise |
| At least `big` | Another line, with the ordinary ordering |

The second term of the first row is the lift that fpdf2 applies to a piece of another size, so such a line reads in order. A 12 pt line with an 8 pt word is lifted 1.2 pt, and 1.8 pt is accepted.

## Text widths

The end of a string is the sum of its code widths. The font decides where the widths come from:

| Font | Source of a code's width |
|---|---|
| Any simple font with a `/Widths` array | The array (`/FirstChar`, at most 1,024 entries, direct or indirect). For codes outside it, the `/MissingWidth` of the font descriptor, or 500 thousandths of an em without one. Such a font is never measured from the standard-14 tables |
| No `/Widths`, and a `/BaseFont` of Helvetica, Times or Courier, or their Arial, Times New Roman and Courier New aliases, with the bold and italic or oblique styles | The standard-14 tables, for codes 32 to 255 |
| Composite (Type0) font that Iqleb reads | The `/W` array and `/DW` of the descendant |
| Any other font without `/Widths`, including Symbol and ZapfDingbats | 500 thousandths of an em |

Every Type0 font that Iqleb does not read refuses before any width is needed.

### Standard-14 widths

A code from 32 to 126 reads its width directly. The exceptions are codes 0x27 and 0x60 under StandardEncoding, which are the curly quotes and take the width of those.

A code above 126 is looked up through the font's active encoding, the same one that decodes the text: WinAnsi, MacRoman, Standard, PDFDoc, or the encoding of a standard font that declares none. The encoding gives the character, and the table gives that character's AFM width.

A code counts 500 thousandths of an em when it is below 32, when the encoding does not define it, or when its glyph is not in the font's AFM.

### Composite font widths

Each two-byte code is measured from the descendant:

- A `/W` entry `c [w1 w2 ...]` gives consecutive codes from `c`. An entry `c1 c2 w` gives a range.
- At most 16,384 spans are read.
- Where spans overlap, the span with the greatest first code at or below the code decides.
- A code before the first span, or past the end of the span that decides, counts the descendant's `/DW`, or 1000 thousandths of an em when there is none.
- A `/W` array that stops making sense keeps the spans read before that point and leaves `/DW` for every other code.

## Reading order

### Lines

Lines read top to bottom and may start at different horizontal positions, as centered titles, indented first lines and right-aligned page numbers do. [Simple-table detection](#simple-tables) runs on these lines first.

Lines whose boxes overlap vertically by more than an eighth of the lower line's font size, directly or through a chain of such overlaps, form a group. The eighth lets leading slightly tighter than the font size convert. The lines of a group must start within the group's largest font size of each other. A wider spread is side-by-side text, such as:

- columns that fail the prose-column rule (see [Columns](../../../reference/formats/documents/pdf-layout.md#columns))
- a table that is not a rectangular grid
- a header with text at both margins
- separately positioned parts of one line

Side-by-side text refuses the page as `unsupported-feature` and names that reason.

The same text drawn twice at one position forms a group with no spread, so it stays two lines.

Columns whose lines never overlap vertically, such as double-spaced columns whose baselines sit half a line apart, are not grouped. They read line by line across the columns. The exception is a run of six or more successive lines that each lie more than two font sizes to the side of the line before. Such a page counts as side-by-side text: it reads column by column when the prose-column rule accepts it, and refuses otherwise.

### Simple tables

Detection of rectangular simple tables reads a title line before the grid and a note after it as paragraphs around one table.

It refuses a grid in which a cell in a column other than the last reaches to within one font height of the next cell's start, because lines that fill their column are prose rather than table values.

Text between the rows of a grid splits the grid. This detection then finds no table on the page when a part below the first table is not a table on its own, or when the text lies inside the grid's width and does not start at its left edge. The page refuses as side-by-side text unless a later step can read it.

The one-font-height rule uses real widths, by design. A table whose widest cell would look narrower under an estimate can therefore fail to be a table. Two fpdf2 tables in Courier 12 pt with a 2 mm cell margin measured a gap of 0.945 em, because Courier is 600 thousandths wide and not 500, and refused as side-by-side text.

The later steps try other ways to read a page that this detection leaves side by side, such as ruling lines and cells split at their words. [Detection limits](../../../reference/formats/documents/pdf-conversion.md#detection-limits) lists them.

## Implementation

Form XObjects are read by calling `parse_content` again on the decoded form stream. `budget.resolve` guards the form's reference, `decode_stream` decodes it, and `MAX_CONTENT_TOKENS` is the shared token limit.

The CLI, desktop and generic adapters call PDF-2 directly.

### Width tables

The standard-14 widths are in `core/src/rich_content/pdf/standard_widths.rs`. They are the Adobe Core 14 AFM glyph widths (Adobe Systems; the AFM files may be used, copied, and distributed for any purpose and without charge provided their copyright notices are retained).

- The 95 ASCII widths per font come from the copy bundled with ReportLab and were checked against fpdf2's core-font tables.
- The widths for characters above 126 cover every character that the four encodings can produce and that the AFM defines. These are 142 glyphs: the Latin-1 letters and symbols, WinAnsi punctuation such as the curly quotes, dashes, bullet, euro, ellipsis and trademark, the Latin Extended letters of WinAnsi, and the MacRoman and PDFDoc accents and ligatures.
- Bold and italic variants of Helvetica and Courier share the widths of their upright or regular face, as in the AFM files.

A throwaway script kept out of the repository generated the widths above 126. For each of the seven font files, the recipe is:

1. Read the glyph widths from `pdfminer.six` (pdfminer's `fontmetrics.py`, keyed by character) and from ReportLab (`reportlab/pdfbase/_fontdata_widths_*.py`, keyed by glyph name, mapped to Unicode with the Adobe glyph list).
2. Take the union, and fail on any glyph where the two disagree. None did. pdfminer.six lacks the euro glyph, so its width comes from ReportLab.
3. Write the characters sorted by Unicode value in `HIGH_CHARS`, with one parallel width array per font.

To regenerate the widths, rerun the same recipe with the encodings in `core/src/rich_content/pdf/encodings.rs` and check that the ASCII widths are unchanged.

## Tests

### Composite font refusals

The tests are in `core/src/rich_content/pdf/composite_refusals_tests.rs`. They are built in code with no binary fixture. `composite_fonts_tests.rs` also pins the causes.

| Form | Test |
|---|---|
| Predefined CMap `/Encoding` | `predefined_cmap_encodings_refuse_naming_the_font_and_the_encoding` |
| Embedded CMap stream as `/Encoding` | `an_embedded_cmap_encoding_refuses_naming_the_font` |
| Vertical writing | `vertical_writing_refuses_naming_the_font_and_the_encoding` |
| `/ToUnicode` with `usecmap` | `a_usecmap_in_the_to_unicode_map_refuses_naming_the_font` |
| `/ToUnicode` with mixed one- and two-byte codespace ranges | `mixed_one_and_two_byte_codespace_ranges_refuse_naming_the_font` |
| No `/ToUnicode` | `a_composite_font_without_a_to_unicode_map_refuses_naming_the_font` |

### Page contents fixtures

The scalar and array fixtures in `core/tests/fixtures/pdf/contents-*.pdf` cover ordering, mixed compression, text and graphics state, and repeated references.

`scripts/fixtures/pdf_contents.py` compares PDF operations and text against independent extraction and against the text in the generated DOCX files. It needs pypdf. Run it after `cargo build -p iqleb-cli --locked`, and append `.exe` to the program path on Windows:

```sh
python scripts/fixtures/pdf_contents.py --iqleb target/debug/iqleb
```

The script's `--generate` mode regenerates those fixtures using Pillow.
