# Reading PDF files

This page describes which PDF content Iqleb reads, what it leaves out and what it refuses. It applies to every conversion from PDF. [Page layout](pdf-layout.md) describes how the text of a page is put in order, and [PDF conversion](pdf-conversion.md) describes the outputs.

## Supported PDF content

Iqleb reads a deliberately narrow part of PDF. Content outside it refuses the conversion or, where this page says so, is left out with a note.

| Content | What Iqleb reads |
|---|---|
| Text | Literal and hex strings, drawn without [rotation, skew or horizontal mirroring](#rotated-skewed-and-mirrored-drawing), apart from a horizontal shear of the text matrix |
| Fonts | Fonts with a `/ToUnicode` map, a standard Latin encoding or a built-in symbol encoding. In any other font, [ASCII literal strings only](#fonts-without-an-encoding) |
| Composite fonts | Type0 fonts with `/Encoding /Identity-H` and a `/ToUnicode` map |
| Images | JPEG images without masks or color remapping |
| Form XObjects | Text and images, up to four levels deep |
| Layers | The default viewing state of the document |
| File structure | Incremental updates, object streams and cross-reference streams |
| Encrypted files and active content | [Refused](#encrypted-files-and-active-content) |

### Text strings

Text must be stored as literal strings (`(Hello)`) or hex strings (`<48656C6C6F>`). A hex string is the same byte string as a literal one and is read through the same font rules, except in a font that [declares no encoding](#fonts-without-an-encoding). Hex strings work in the operators `Tj`, `TJ`, `'` and `"`.

In a hex string:

- each pair of digits is one byte;
- white space between digits is ignored;
- a last unpaired digit stands for a byte with a zero low digit, so `<4>` is `0x40`;
- a character that is not a hexadecimal digit, or a missing closing `>`, refuses the conversion as malformed.

The [limit of 4,096 bytes in one string](#content-of-one-page) applies to literal and hex strings.

### Control characters in PDF text

XML 1.0, and so DOCX, cannot carry every character; [Control characters](markdown.md#control-characters) gives the ranges. Such a character, as in `(a\000b)`, is removed from the text of a PDF, and the page gets a note with the code point and its count. A NUL is removed like the others and does not refuse the file. A carriage return, as in `(a\rb)`, becomes a line break, and a `\r\n` pair becomes one break. The page then gets a `control character U+000D` note with the action `normalized` and the count.

If the control character notes of all pages would reach the limit of 1,024 notes, the document gets one note per code point instead. That note gives the total count, the number of pages and the first page. Annotation text is summarized in the same way. All of this also holds for form field values and FreeText annotations, including those on a page that has no content stream.

### Which rule decodes a font

The first matching row decides how the bytes of a string become text:

| Font | How its text is read |
|---|---|
| No font is selected yet, or the resources of the page do not define the font | UTF-8. Bytes that are not valid UTF-8 refuse the conversion with a message that names the font |
| Type0 composite font | Through its `/ToUnicode` map, under the [conditions for composite fonts](#composite-fonts) |
| Simple font with a `/ToUnicode` map, whatever its `/Encoding` or `/Differences` | Through [that map](#tounicode-maps), as poppler does |
| Standard Symbol or ZapfDingbats font with no `/Encoding` | Through the built-in encoding of the font, so "5 μm", α and ✔ convert. A code with no Unicode equivalent refuses the conversion |
| Symbol or ZapfDingbats font that names an `/Encoding` | Refused |
| Font with a `/Differences` array | Refused |
| Font with `WinAnsiEncoding`, `MacRomanEncoding`, `StandardEncoding` or `PDFDocEncoding`, or an encoding dictionary with a `/BaseEncoding` of one of them or none | Through that [Latin encoding](#latin-encodings). A dictionary with no `/BaseEncoding` uses `StandardEncoding` |
| Font with any other `/Encoding` | Refused |
| Standard text font with no `/Encoding` | Through `StandardEncoding` |
| Any other font with no `/Encoding` | [ASCII literal strings only](#fonts-without-an-encoding) |

The refusals for symbol fonts with an `/Encoding` and for `/Differences` arrays name the font and the reason. Iqleb does not decode those encodings, and it does not decode glyph names.

The standard text fonts are Helvetica, Times and Courier, their Bold, Italic and Oblique variants, and the aliases Arial, TimesNewRoman and CourierNew with their PostScript names (`ArialMT`, `TimesNewRomanPSMT`, `CourierNewPSMT`).

### Latin encodings

Plain ASCII reads as written in `WinAnsiEncoding`, `MacRomanEncoding` and `PDFDocEncoding`. In `StandardEncoding`, two ASCII codes are different. ISO 32000-1 Annex D gives code 0x27 the glyph `quoteright` and code 0x60 the glyph `quoteleft`, so they read as the curly quotes U+2019 and U+2018, as poppler reads them. `don't` in such a font reads `don’t`.

Bytes above 0x7F are read through the encoding table, never as UTF-8. The result matches what the page shows:

| Bytes | Encoding | Text |
|---|---|---|
| `caf\351` | `WinAnsiEncoding` | `café` |
| `C3 A9` | `WinAnsiEncoding` | `Ã©` |
| `C3 A9` | `StandardEncoding`, in a standard text font with no `/Encoding` | `ˆ'` |
| `co\255op` | `WinAnsiEncoding` | `co-op` |

Some codes need a rule of their own:

| Code | Encoding | Reads as |
|---|---|---|
| 0xAD | `WinAnsiEncoding` | The hyphen `-` (U+002D) |
| 0xA0 | `WinAnsiEncoding` | A plain space |
| 0xCA | `MacRomanEncoding` | A plain space |
| 0x7F, 0x81, 0x8D, 0x8F, 0x90, 0x9D, which the encoding leaves unused | `WinAnsiEncoding` | The bullet `•`, as the PDF specification says and as the `\177` bullet of reportlab needs |
| Any undefined code, including 0x7F | `MacRomanEncoding`, `StandardEncoding`, `PDFDocEncoding` | Refused, with a message that names the font and the encoding |

ISO 32000-1 Annex D gives the glyph `hyphen` to 0xAD and the space to 0xA0 and 0xCA, and poppler and MuPDF extract them that way. Code 0xAD therefore never reads as an invisible soft hyphen. Only a `/Differences` array can name a soft hyphen, and a font that depends on one is refused.

An undefined code is refused because the specification gives it no meaning. Iqleb passes no control character through.

### Fonts without an encoding

This section covers a font that is not a standard text font, a symbol font or a composite font, and that has neither an `/Encoding` nor a `/ToUnicode` map. It is usually an embedded or subset font with a built-in encoding, which Iqleb cannot read. Iqleb does not guess an encoding:

- A literal string of ASCII bytes other than 0x7F reads as written.
- The byte 0x7F and the bytes above it refuse the conversion with a message that names the font.
- A hex string refuses the conversion even when every byte is ASCII, because such codes are usually glyph numbers. The message is `PDF hex string in font X: the font declares neither an /Encoding nor a /ToUnicode map`, followed by the reason.

### ToUnicode maps

A `/ToUnicode` map is a stream that gives each code its UTF-16BE text. The codes have one byte in a simple font and two bytes in a Type0 font. The `bfchar` and `bfrange` entries are read, and a range has either one starting destination or an array of destinations. A later entry replaces an earlier one for the same code.

The codespace of a Type0 font is checked. The codespace of a simple font is not: its entries are read as single bytes whatever its `codespacerange` declares, as poppler and pdfminer.six do. The Type3 font that matplotlib 3.11 writes needs this.

#### Destinations in a map

| Destination | Result |
|---|---|
| Empty (`<0ad6> <>`, or an empty element of a destination array) | The code adds no text. WeasyPrint writes this for a glyph that carries no text of its own, and poppler and pdfminer.six read it the same way |
| Empty starting destination of a range | Refused as `not UTF-16 text` |
| An odd number of bytes, or a lone surrogate | Refused as `not UTF-16 text` |
| An odd digit count, such as the five-digit `<1F600>` that reportlab writes for a code point above U+FFFF | Refused with the same message plus `an odd digit count ... is not UTF-16BE`, because UTF-16BE text is whole four-digit units |
| U+0000, U+0007 and the other control characters, U+FFFE and U+FFFF, which XML 1.0 cannot carry | Removed from the text with one note per character, as for any PDF text. U+000A stays a line feed |

#### Codes without an entry

A code that the map does not define refuses the conversion with the font and the code, even in ASCII text. The exception is a Type0 font. There, a code without an entry adds no text when both conditions hold:

- the font has already shown a code with an entry;
- the font has shown no more codes without an entry than codes with one.

A text shaper needs this exception. For example, fpdf2 with text shaping gives only the first glyph of a cluster an entry, which holds the text of the whole cluster. It places the later glyphs, which carry no text, after the first one or in strings of their own.

A font whose first code has no entry, or that shows more codes without an entry than with one, is refused. A map that defines almost nothing therefore does not convert garbled text.

#### Maps that are refused

A map that Iqleb cannot read refuses the conversion with a message that names the part:

- codes longer than one byte in a simple font, or codes that are not two bytes long in a Type0 font;
- a `usecmap` reference to another CMap;
- a destination that is not UTF-16 text;
- a destination range that runs past U+FFFF;
- a `/ToUnicode` entry in the font dictionary that is not a stream;
- a stream that Iqleb cannot decode, such as one with an unsupported filter;
- an unterminated string or section.

#### Size of a map

A map holds 256 codes, or 65,536 for a Type0 font. Each code holds at most 16 UTF-16 units, however large the ranges are. With all ranges expanded, a map may give at most 1,048,576 entries in total, including entries that a later one replaces. A map that repeats full ranges therefore refuses with a limit error instead of running long.

The map stream counts toward the decoded-stream [budget](#reader-budgets). The table is charged to the retained-bytes budget while the page that uses it is read. The characters that a map adds beyond the bytes of the string count toward the decoded-text budget.

### Composite fonts

Text in a Type0 composite font is read when the font has all of these:

- `/Encoding /Identity-H`, so that each two bytes of a string are one code and one CID;
- a `/ToUnicode` map with two-byte codes;
- exactly one descendant font of type `/CIDFontType0` or `/CIDFontType2`, inline or by reference.

Word, Cairo, Skia and other exporters write this form.

The `/DW` and `/W` widths of the descendant place the text. A missing width is `/DW`, or 1000 when `/DW` is absent. Word spacing (`Tw`) does not apply to two-byte codes.

These cases refuse the conversion. For a refused font, the message names the font and the reason:

- any other `/Encoding`: a predefined CMap such as `UniJIS-UCS2-H`, an embedded CMap stream, or none;
- a vertical encoding, which is `Identity-V` or any name that ends in `-V`;
- no `/ToUnicode` map;
- any other descendant;
- a `/ToUnicode` map that holds a `usecmap`, or one-byte codespace ranges beside two-byte ones;
- a string with an odd number of bytes. The message names the font;
- a code that the map does not define, outside the [exception for codes without an entry](#codes-without-an-entry). The message gives the font and the code.

Iqleb refuses these fonts because it does not decode glyph names or CID collections.

### Marked content

`BMC`, `BDC` and `EMC` are accepted and balanced by nesting depth. An excess `EMC` is ignored. The named-resource form `/Tag /Name BDC` is read for [optional content](#optional-content).

The inline form `/Tag <</MCID n ...>> BDC` is accepted and opens a section like `BMC`. Its `/MCID` only links the text to the tags of the document, which [headings and lists](pdf-conversion.md#headings-and-lists-from-a-pdf) use. The dictionary may hold these keys:

| Key | Accepted value |
|---|---|
| `/MCID` | A plain non-negative integer that fits 32 bits |
| `/ActualText`, `/Alt`, `/E`, `/Lang` | A literal or hex string |
| `/Type`, `/Subtype` | A name of at most 64 characters |
| `/BBox` | An array of at most 8 numbers |
| `/Attached` | An array of at most 8 names of at most 64 characters each |

LibreOffice and Chromium write `/Span <</ActualText <FEFF...>>> BDC` around ligatures and symbols. Chromium writes the page header, footer and page number as `/Artifact` sections, such as `/Artifact <</Type /Pagination /Subtype /Header>> BDC`. Other values of these names include `/Footer`, `/Watermark`, `/Layout` and `/Page`.

The text drawn inside such a sequence is read like any other drawn text. The hints and classification values are never added to it, so text is neither duplicated nor dropped. An `/ActualText` of exactly one bracket can correct a mirrored bracket in the drawn text, as [Page boxes and text direction](pdf-layout.md#page-boxes-and-text-direction) describes. Reading the drawn text has two effects:

- Iqleb does not tell artifact text from body text. A page header or footer converts as the text it draws.
- `pdftotext` and other poppler-based tools print the `/ActualText` hint where Iqleb reads the drawn text. The two outputs differ for a file whose hint differs from its glyphs.

Any other inline dictionary refuses the conversion, and the message names the first offending key. The refused cases are:

- `/OC`, or an unknown key such as `/K`, so `<</MCID 0 /K [1 2]>>` refuses;
- a repeated key;
- an empty dictionary;
- a hint key whose value is not a string;
- a `/Type` or `/Subtype` value that is not a name of at most 64 characters;
- a `/BBox` or `/Attached` value that is not an array of the accepted form, such as an indirect reference, a nested array or an array with a ninth element;
- an `/MCID` value that is negative, signed, real, too large, an indirect reference, a string or nested.

A dictionary anywhere but directly before `BDC` also refuses, for example before `DP` or `BMC`, or inside an array.

### Optional content

Optional content (layers) follows the default viewing state of the document. A layer is off when it is listed in `/OCProperties /D /OFF`, or when `/BaseState` is `/OFF` and the layer is not in `/ON`. A membership dictionary is hidden when its `/P` policy hides it.

This hidden content is not converted:

- text and images inside an `/OC` marked-content sequence whose layer is off;
- an image or form XObject whose `/OC` entry is off.

The conversion reports one `optional content` note with the code `unsupported-content`, their count and the first page.

Visibility expressions (`/VE`) and layers that cannot be resolved, because a property is missing or dangling, are not evaluated. Their content is kept, and one note says so.

### Rotated, skewed and mirrored drawing

A `cm` matrix is unsupported when it rotates, skews, flips across the diagonal or scales an axis to zero. Such a matrix is recorded in the graphics state. It refuses the conversion only when text, an image (an image XObject or an inline image) or a form is painted under it. The message names which one, for example `text drawn with a rotated, skewed, or degenerate matrix is not supported`.

Path construction and painting, clipping and shadings under such a matrix are skipped like any other vector drawing, and the matrix causes no note of its own. The drawing can still count in the [`PDF drawings` note](pdf-layout.md#page-fallbacks) for the document.

A `Q` restores the matrix that was current before its `q`. A matrix that has been rotated stays unsupported until its `Q`, even if later `cm` operators turn it back upright.

A text matrix (`Tm`) that rotates the text or slants its baseline also refuses the conversion. So does text that is mirrored horizontally or scaled to zero on an axis. A text matrix with a horizontal shear only, as for a synthetic italic, is read as upright text.

An image drawn mirrored keeps its mirroring. An image counts as mirrored when its net horizontal or vertical scale is negative after all `cm` operators are composed. In a DOCX or PPTX output, the `a:xfrm` of the picture gets `flipH="1"` for a left-to-right mirror and `flipV="1"` for a top-to-bottom flip. An image with a positive net scale gets neither. Only the stored attributes are checked: how Word displays them has not been tested.

### Form XObjects

Text drawn through a form XObject (`/Subtype /Form`, painted with `Do`) is read like the text of the page:

- The form stream is read with its own `/Resources`, or those of the page when it has none.
- Its `/Matrix` is composed with the current transform, so the text lands where it appears on the page.
- It uses the same filter list as a page stream.
- An `/OC` entry that is off hides the form.
- The `/BBox` clip of a form is not applied, so text that a form draws outside it is still read.
- A form that draws only vector graphics adds no note about the form. Its drawings can still count in the `PDF drawings` note for the document.

An image inside a form follows the image rules below. If it is omitted, a `Form XObject image` note names the form.

These cases refuse the conversion:

- forms nested more than four deep. The fifth level refuses;
- a form that draws itself, or a cycle of forms;
- a painted form whose `/Matrix` rotates, skews or is degenerate. The message names the form.

Every painted form counts toward the same [decoded-size budget, expansion-ratio limit](#reader-budgets) and [content-token limit](#content-of-one-page) as the page. A page that paints forms without end therefore refuses instead of hanging.

### JPEG images

Images are embedded only when they are JPEG. On a page that also has text or a JPEG image, other images are omitted with a note. A page with no text whose images are all non-JPEG refuses the conversion. [Page fallbacks](pdf-layout.md#page-fallbacks) describes these page rules and the rules for inline images. Every image left out for a reason in this section or the next counts as an omitted image in those rules.

The `/Filter` of an image XObject must end in `/DCTDecode`. Up to four `/ASCII85Decode` or `/ASCIIHexDecode` stages may come first: reportlab writes `[/ASCII85Decode /DCTDecode]` for every JPEG it embeds. These stages are undone like those of a content stream, and every stage counts toward the same decoded-size budget and expansion-ratio limit. The JPEG is then embedded as one with only `/DCTDecode` is, and its `/DecodeParms` are ignored.

An image that is not stored this way is omitted, and the note gives the cause:

| Cause | Text in the note |
|---|---|
| An invalid stage | The filter, as in `has an invalid ASCII85Decode stage before its JPEG data` |
| Filters that end in anything else, or no filter | The filters, as in `is stored with ASCII85Decode + FlateDecode, not as a JPEG image in the bounded PDF-1 subset` |

When the number of notes reaches its ceiling, the notes are summarized as [Page fallbacks](pdf-layout.md#page-fallbacks) describes.

### JPEG images with masks or color remapping

The JPEG bytes are never re-encoded. A JPEG whose appearance depends on its image dictionary is therefore omitted when the output picture cannot show it correctly.

#### Masks

A JPEG is omitted when its dictionary has one of these:

- a `/SMask` soft mask;
- a `/Mask`, which is a stencil mask stream or a color-key array;
- a non-zero `/SMaskInData`.

The DOCX picture cannot carry the transparency and would show the background of the JPEG as an opaque rectangle. The note names the mask, as in `has a /SMask soft mask that makes parts of it transparent and was omitted`.

#### Decode arrays

A JPEG whose `/Decode` array is not the identity for its color space is omitted. The DOCX picture cannot carry the remapping, and the viewer would show the inverse, for example for a scan stored as a negative with gray `[1 0]` or RGB `[1 0 1 0 1 0]`. The note names the array, as in `has the non-default /Decode array [1 0] that remaps its colours and was omitted`.

| `/Decode` array | Result |
|---|---|
| Absent or empty, including for a CMYK JPEG | Kept |
| `[0 1]` or `[0.0 1.0]` with `/DeviceGray`, `[0 1 0 1 0 1]` with `/DeviceRGB`, `[0 1 0 1 0 1 0 1]` with `/DeviceCMYK` | Kept |
| `[1 0 1 0 1 0 1 0]` with `/DeviceCMYK` | Kept |
| Longer than the color space needs | Judged by its first pairs, as poppler does |
| Shorter than the color space needs, such as `[0 1]` on RGB | Omitted, because poppler draws nothing for a short array |
| Holds a value that is not a number | Omitted |
| Given as an indirect reference | Omitted, because the reader reads only the image dictionary |
| The color space is not a device space (an `/ICCBased` or `/Indexed` array) | Kept only when the array is made only of `0 1` pairs, so an `/Indexed` image with `[0 255]` is omitted |

Adobe CMYK JPEGs, which reportlab and Pillow write, are stored inverted, and `[1 0 1 0 1 0 1 0]` undoes that. The embedded JPEG already renders as in the viewer (compared with poppler), so omitting it would lose images that convert correctly.

The check reads only the image dictionary, never the image data.

### Encrypted files and active content

An encrypted PDF is refused with the code `encrypted`, whether it has a password or only permission protection. Iqleb takes no password for a PDF: save an unprotected copy and convert that. The refusal comes before any object stream is inflated.

A PDF that names one of these actions in any object is refused too:

| Content | Code |
|---|---|
| `Launch` or `JavaScript` action | `active-content` |
| `GoToR`, `SubmitForm` or `ImportData` action, or a reference to an external file | `external-resource` |

An embedded file attachment does not refuse the conversion. It is not read, and one `embedded file attachment` note gives the count. [Links from a PDF](pdf-conversion.md#links-from-a-pdf) describes the actions that are kept as links.

### Incremental updates

An incremental update, as in an edited, form-filled or signed PDF, is read when its cross-reference is a plain table or a cross-reference stream.

- The later definition of an object replaces the earlier one.
- Free entries are not consulted, so an object that an update deleted can stay visible. This applies to a top-level object and to an object in an object stream.
- The encryption check covers the `trailer` of every revision and every cross-reference stream in use. The action check covers the definitions in use, so a definition that a later one replaces is not checked.

### Catalog and page tree nodes

The catalog is the object that the `/Root` of the newest trailer names. Iqleb finds it this way:

1. It reads the last `startxref` in the final 1,024 bytes.
2. It takes `/Root` from the classic trailer or the cross-reference stream dictionary there.
3. When that trailer lacks the key, it follows `/Prev`. It reads at most 64 trailers and stops at a cycle.

An update that moves `/Root` to a new catalog, page tree or page order therefore converts as its newest revision. Pages that the update removed or reordered convert as the update leaves them.

When the trailer, `startxref` or `/Prev` chain is missing, damaged or past that limit, or `/Root` names no catalog, Iqleb scans for `/Type /Catalog` objects and uses the highest-numbered one.

These objects are accepted without a `/Type`:

| Object | Condition |
|---|---|
| Catalog that `/Root` names | Has `/Pages` |
| Pages node | Has `/Kids` |
| Page | Has `/Parent` and any of `/Contents`, `/MediaBox` or `/Resources` |

Any other node in the page tree without a usable type refuses the conversion.

### Object streams

Object streams (PDF 1.5, `/Type /ObjStm`) are read. Files from Cairo and `pdftocairo`, from pikepdf with `object_stream_mode=generate`, and files re-saved by PyMuPDF with `use_objstms` convert with the text that `pdftotext` reads. Reading object streams does not by itself make the files of every producer convert, because the other rules on this page still apply.

The objects in a stream, such as the catalog, page tree, pages, fonts and resources, join the object table with generation 0. They count against the [object limit](#reader-budgets) as the header of the stream is read.

The later definition of an object wins, as for top-level objects. File order across revisions decides, not the cross-reference. A stale definition that appears after the definition in a newer object stream therefore replaces it. One stream carries many objects, so an update can make this case wider.

#### Sizes of object streams

An object stream is read through the same [filters](#content-stream-filters) as a page content stream. Each one is inflated once, when the object table is built and before its objects are parsed. It counts toward the decoded-stream and total budgets. These limits also apply, so a small file with many or padded streams cannot cost more than they allow:

| Item | Limit |
|---|---|
| One object stream, inflated | 16 MiB, a sixteenth of the per-stream limit |
| All object streams together, inflated | 8 times the file plus 1 MiB, and never more than 32 MiB. Real files measured at about the size of the file |
| One object inside a stream | 256 KiB |

#### Refused object streams

An object stream is refused as malformed when:

- it holds a stream object;
- its `/N` or `/First` is missing or wrong, or `/N` times 4 exceeds `/First` plus 1, because the header cannot hold the pairs;
- its offsets are not strictly increasing, reach beyond its data or point inside another object;
- bytes other than white space come before the first object. The NUL byte is not white space here;
- it holds an object number twice, or lists its own object number;
- it has a generation other than 0;
- its `/DecodeParms` are in an object that is missing or inside an object stream;
- its `/Extends` chain returns to the stream within 8 links. The message names the cycle.

Any other `/Extends` is refused as an unsupported feature: a chain that ends, runs on, or cycles through more than 8 links.

These are refused as `limit-exceeded`:

- an object over 256 KiB;
- an object stream over its size limits;
- more objects than the object limit;
- more compressed cross-reference entries than the object limit, across all cross-reference streams;
- a cross-reference `/Index` with more pairs than the object limit;
- a `/W` with more than three fields.

A stream that cannot be inflated is refused with the same `unsupported-content` sentence as a [damaged content stream](#flate-streams), and the sentence names the object, as in `(6 0 obj)`.

#### Check of cross-reference streams

When the file holds an object stream, Iqleb reads its cross-reference streams (`/W`, `/Index` and `/Size`, with a PNG predictor if one is declared). Every type-2 entry must name an object stream whose entry at that index holds that object number, or the file is refused as malformed.

Entries that name an object stream defined later in the file than the cross-reference stream are not checked. A rewritten stream or a linearized file has such entries. A file with no object stream does not have its cross-reference streams read for this check.

## Content stream filters

The content stream of a page is read when it is unfiltered or uses these filters, alone or as a `/Filter` array of up to four of them in any order, such as the `[/ASCII85Decode /FlateDecode]` that reportlab writes:

| Filter | How it is read |
|---|---|
| `/FlateDecode` | See [Flate streams](#flate-streams) |
| `/ASCII85Decode` | Needs its `~>` terminator, ignores white space and reads `z` as four zero bytes. Refused: an invalid character, a group above 2^32-1, a lone final digit, and the `<~` prefix, which PDF streams do not carry |
| `/ASCIIHexDecode` | Needs its `>` terminator, ignores white space and pads an odd final digit with 0. Refused: any other character |

Any other filter, such as `/LZWDecode`, `/RunLengthDecode`, `/CCITTFaxDecode`, `/DCTDecode` or `/Crypt`, refuses the conversion with a message that names it. A chain of more than four filters is refused too.

Every stage of a chain counts toward the [decoded-size budget and the expansion-ratio limit](#reader-budgets).

### Flate streams

A `/FlateDecode` stage is read to the end of its deflate data. Its zlib Adler-32 trailer is not checked, so a stream whose trailer is missing, cut to one to three bytes, or wrong converts like a valid one, as in poppler and MuPDF. The decoded-size budget and the expansion-ratio limit count every byte that the stage produces. No note is given for the trailer.

| Stream | Result |
|---|---|
| Zero bytes long | An empty stream, not damage. It decodes to nothing, and the page is an empty page |
| Ends at a block boundary after a sync flush, with no final block | Read to its end |
| Ends inside its deflate data, because the file is cut or damage makes the data run out early | Refused as `unsupported-content` (`Flate content stream ends inside its deflate data; the stream is truncated or damaged`) |
| One or more bytes that end inside the zlib header, an invalid deflate block, a zlib header whose check bits do not match or whose method is not deflate, or the preset-dictionary bit set | Refused as `unsupported-content` (`Flate content stream could not be decoded`) |

For the content stream of a page, both refusals name the object of the stream and the page at the end of the message, as `(4 0 obj, page 1)`. The stream of a Form XObject names its own object and the page that reached it first. Any other stream, such as an object stream, names only its object.

pikepdf and QPDF write the zero-byte stream as the content of `add_blank_page()`: `/Length 0` with `/Filter /FlateDecode`. It is read the same way with a one-element `/Filter` array or with `/DecodeParms`. poppler, MuPDF, pdfminer.six and pypdf also read it as empty.

A sync flush leaves the bytes `00 00 ff ff` at the end of the stream. Acrobat Reader writes such an ending for the cross-reference stream that it appends when it saves a form. Iqleb accepts the ending in a page content stream, a Form XObject, an object stream and a cross-reference stream alike. The decoder must have consumed all input without error, and it must accept a final empty block right after it. A stream that is cut inside a block, or followed by bytes that do not decode, is therefore still refused.

### Flate predictors

A `/FlateDecode` stage can have a `/DecodeParms` dictionary. `/DecodeParms` is a dictionary, or an array with one dictionary or `null` per filter. Either one can be direct or an indirect reference, which is resolved. Iqleb then undoes the predictor:

| `/Predictor` | Treatment |
|---|---|
| 1 | The data stays as it is |
| 2 | TIFF predictor, with 8-bit components only |
| 10 to 15 | PNG predictor. The filter type of each row is read from the tag byte of that row |
| Any other value | Refused with a message that names the parameter |

Missing parameters take the defaults of the specification: `/Colors 1`, `/BitsPerComponent 8` and `/Columns 1`.

The data also stays as it is when `/DecodeParms` is missing, or when it is a reference whose target is missing or is not a dictionary or array. `/DecodeParms` on other filters is ignored.

The bytes after prediction are what count toward the decoded-size budget and the ratio limit. A row may hold at most 1 MiB. A longer row refuses the conversion with a `limit-exceeded` error.

These cases also refuse the conversion with a message that names the parameter:

- a `/Columns`, `/Colors` or `/BitsPerComponent` that is not a positive integer;
- a `/BitsPerComponent` that is not 1, 2, 4, 8 or 16, or that is not 8 with the TIFF predictor;
- a PNG row tag above 4;
- data that ends inside a row.

## Object structure

### Header and end marker

The file must hold `%PDF-` with at most 1,024 bytes before it, and `%%EOF` in its last 1 MiB. A file without one of them is refused as malformed.

### Page tree kids

The `/Kids` entry of a `Pages` node is read when it is a direct array of references, or an indirect reference to an object that is an array. This also holds in nested `Pages` nodes.

The conversion is refused as malformed when a `/Kids` reference:

- has no target;
- points to something that is not an array, such as a dictionary, a stream or a number;
- points back into the tree.

The [reference-traversal budget](#reader-budgets) and the cycle check of the page tree apply to an indirect `/Kids` as to a direct array.

### Stream length

The `/Length` of a stream gives its end when `endstream` follows the bytes that it counts:

| `/Length` | What may stand before `endstream` |
|---|---|
| A direct integer | Any amount of white space, or nothing |
| An indirect reference to an integer object | One end-of-line marker, or nothing |

The integer object may be defined before or after the stream. One lookup is made per stream.

When `/Length` is missing, wrong or negative, or refers to an object that is missing, is not an integer or refers to itself, the stream ends at the first `endstream` keyword that is followed by `endobj`, with only white space between them. One end-of-line marker (CRLF, LF or CR) before the keyword is removed.

### Missing endobj

An object can lack its `endobj` keyword. When the scan of such an object meets the header of another object (`N G obj`), the object ends at that header as if the keyword were there, and the next object is registered. A catalog, font or page without `endobj` therefore does not hide the objects after it. No note is added.

The header is recognized as tokens only. Text inside a literal string, a hex string, a comment or a stream body never ends an object.

A stream object that lacks `endobj` after `endstream` ends at a following object header, `xref`, `trailer` or `startxref`. This needs a correct direct integer as its `/Length`, because without one the reader looks for an `endstream` that is followed by `endobj`.

The repair only supplies the keyword. These objects stay refused:

| Object | Message |
|---|---|
| An object that does not end by the end of the file, or a non-stream object followed only by `xref` | `indirect object has no endobj marker` |
| A page dictionary that also lacks its closing `>>` | `the PDF is damaged: a dictionary is not closed` |

## Tolerated damage

This section covers content streams. [Stream length](#stream-length), [Missing endobj](#missing-endobj) and [Flate streams](#flate-streams) describe the damage that Iqleb tolerates in the file structure and in compressed data.

### Content stream defects

Three harmless defects in the content stream of a page or a Form XObject are tolerated, as in poppler and pdfminer. They give no note and add nothing to the output:

| Defect | Treatment |
|---|---|
| A `Q` with no matching `q` | Ignored. The graphics state stays as it is |
| A `q` or `BT` that is still open when the concatenated `/Contents` streams of the page end, or when the stream of a Form XObject ends | Closed implicitly |
| A `Do` of a name that is absent from the `/XObject` resources of the page, or of the Form XObject that paints it | Draws nothing |

A Form XObject starts with its own empty stack, so a surplus `Q` in it never restores the state of the page. A later `/Contents` stream can close a `q` that an earlier one opened.

Other defects are still refused, such as a `Do` of a listed name that is unsupported, and a stream cut off inside an operator or string. Graphics states may nest 32 levels deep.

### Marked-content depth

The content stream of a page or a Form XObject may nest marked-content sections up to 64 levels deep. A section opens with `BMC`, or with `BDC` and a tag name or a property list such as `<</MCID 0>>`.

A section that would open at level 65 is refused as `limit-exceeded` with the resource `marked-content depth` and the message `page content nests marked-content sections deeper than supported`.

Sections that are already closed do not count. An `EMC` with no open section is ignored and does not lower the count below zero.

## Work bounds

### Reader budgets

These limits apply to every PDF. Crossing one refuses the conversion with a `limit-exceeded` error:

| Budget | Limit |
|---|---|
| PDF file | 512 MiB |
| Objects, including those inside object streams | 250,000 |
| Pages | 10,000 |
| Retained bytes, which the reader keeps in memory | 512 MiB |
| One decoded stream, counted at each filter stage (decoded-size budget) | 256 MiB |
| The output of one filter stage (expansion-ratio limit) | 500 times its input, or 64 MiB when that is more |
| All decoded streams together | 1 GiB |
| Decoded text | 64 MiB |
| Reference traversals | 1,000,000, with at most 32 references in one chain |

A conversion also stops at a deadline, which is 30 seconds in a release build. [Pinned limits](../../../security/document-processing/02-pinned-limits.md) lists these limits with those of the other document readers.

### Blocks of a DOCX document

A reflowed DOCX document may hold at most 50,000 blocks. A block is a paragraph, a table, a picture or a page break. A paragraph inside a table cell counts as a block.

The count runs page by page while the PDF is read. A document that will exceed the limit is refused as soon as a page crosses it, with the message `reflowed document blocks reached 50001, above the PDF-to-DOCX limit of 50000`.

`iqleb inspect` reads pages the same way. It applies the 128 MiB limit on [content read across all pages](#content-read-across-all-pages), but no block limit.

### Content read across all pages

The block count bounds only pages that yield blocks. A second limit bounds the work on the rest: the content-stream bytes interpreted across all pages may not exceed 128 MiB. That is roughly twelve seconds of work at the slowest measured speed, about 11 MB/s.

- A stream that many pages share counts once for every page that interprets it. Its decoded bytes are kept for the next page while the kept streams together take no more than 4 MiB, so a shared stream within that size is normally decoded only once.
- Drawing operators count. A 600-page document of vector maps with 56 KB of operators per page, 34 MB in total, converts.

A document that crosses the limit is refused with a `limit-exceeded` error that names the page, even when its pages draw nothing. For example: `interpreted content stream bytes across pages reached 134255280 on page 2142, above the 134217728 limit; drawing operators count, and a smaller file or fewer pages converts`.

### Content of one page

Two limits apply to the content of each page, whatever the page draws:

| Limit | What counts | Message |
|---|---|---|
| 200,000 content tokens | Every operand and every operator of the page and of every form that it paints | `page 2 has more than 200,000 content tokens (operands and operators)` |
| 4,096 bytes in one string | The decoded bytes of a single `( ... )` or hex string, so a text line written as one longer string is refused | `a string on page 2 is longer than 4,096 bytes` |

Exactly 200,000 tokens and exactly 4,096 bytes convert. Each refusal is a `limit-exceeded` error that names the page and what is counted.

The path operators of a vector drawing count as tokens although the drawing is skipped. `x y l` is three tokens, so a line chart of about 67,000 points exceeds the limit.

### Which refusal comes first

Pages are checked in order. When a file breaks both the block limit and the 128 MiB limit, or has an unsupported construct on a later page, the refusal that arrives first wins. A file with more than 50,000 blocks before an unsupported construct therefore reports the block limit.

### Shared resources

Many pages can share one `/Resources` dictionary, which is written once and referenced by each page, or inherited from `/Pages`. Its `/Font`, `/XObject` and `/Properties` name tables are built at most a few times for the document, not once per page: a table is kept across pages only once a later page uses the same dictionary. The time of a conversion and of `inspect` therefore grows with the file size, not with the number of pages multiplied by the entries of a shared dictionary. This holds while the kept tables stay within their bound and no more than 64 shared dictionaries are in use in turn. Beyond that, a table is built again when a page needs it.

A page with its own resources, or a form with its own `/Resources`, is read for those. It never reuses the fonts of another dictionary.

A table that a single page uses repeatedly is kept for that page only. The kept tables stay within a bound that is charged to the PDF retained-bytes limit, and they are dropped with the document. They do not change the output. [PDF resource dictionaries shared by many pages](../../../engineering/large-files/5-size-reads-pdf-and-workarounds.md#pdf-resource-dictionaries-shared-by-many-pages) gives the numbers.

### File-controlled counts

The reader does work proportional to the size of its input. It never does work proportional to a count that the file controls multiplied by the size of a dictionary or object.

- A resource table, a font table, the decision to accept or omit an image object, and the text of a merged annotation line are each built once and reused across pages, form invocations and uses, apart from the repeated builds of name tables that [Shared resources](#shared-resources) describes.
- The annotation merge builds each line in amortized linear time.
- Every loop over a count that the file controls checks the conversion deadline.
- The line, header, word-estimation and marker-joining work of a page is linear in the items of the page. A page whose marker joining does work out of proportion to its items is refused with a limit error.

## Implementation and tests

The reader is in `core/src/rich_content/pdf/`. All paths in this section are relative to that folder, unless they start with `core/`.

| Subject | Code | Tests |
|---|---|---|
| Strings | `lexer/values.rs` | `hex_strings_tests.rs`, `core/tests/pdf_to_docx_hex_strings.rs` |
| Font selection and Latin encodings | `fonts/`, `encodings.rs` | `fonts_tests.rs`, `encodings_tests.rs` |
| `/ToUnicode` maps | `to_unicode.rs` | `to_unicode_tests.rs`, `simple_font_codespace_tests.rs`, `core/tests/pdf_to_docx_to_unicode.rs` |
| Composite fonts | `fonts/undecoded.rs`, `fonts/decoder.rs` | `composite_fonts_tests.rs`, `composite_refusals_tests.rs`, `core/tests/pdf_shaped_clusters.rs` |
| Marked content | `lexer/scan.rs` | `core/tests/pdf_to_docx_marked_content.rs`, `core/tests/pdf_to_docx_actualtext.rs`, `core/tests/pdf_to_docx_artifact_keys.rs` |
| Optional content | `optional_content.rs` | `optional_content_tests.rs` |
| Matrices and forms | `content/matrix.rs`, `content/form.rs` | `content_tests/` |
| Images | `images.rs`, `warnings/omission.rs` | `images_tests/`, `core/tests/pdf_to_docx_images.rs` |
| Catalog and page tree | `structure/trailer.rs`, `structure/page_tree.rs` | `structure_tests/`, `core/tests/pdf_import_revisions.rs` |
| Object and cross-reference streams | `objects/object_streams.rs`, `objects/xref_streams.rs` | `object_streams_tests/` |
| Encryption, actions and attachments | `structure/encryption.rs`, `structure/attachments.rs`, `core/src/document_security/pdf/action.rs` | `core/tests/pdf_import_actions_and_attachments.rs` |
| Reader budgets, header and end marker | `PdfLimits` in `core/src/document_security/mod.rs`, `core/src/document_security/pdf/` | `core/src/document_security/pdf/tests.rs` |
| Filters, Flate streams and predictors | `streams/` | `streams_tests.rs`, `streams_sync_flush_tests.rs`, `streams_truncated_tests.rs`, `object_streams_tests/sync_flush.rs`, `core/tests/pdf_to_docx_empty_flate.rs` |
| Block limit | `core/src/rich_content/pdf_to_docx/budget.rs` | `core/src/rich_content/pdf_to_docx/block_limit_tests.rs` |
| Interpreted content, tokens and strings | `content.rs`, `content/text.rs`, `core/src/document_security/pdf/budget.rs` | `content_tests/page_streams.rs` |
| Page tree kids | `structure/page_tree.rs` | `structure_tests/indirect_pages.rs` |
| Stream length and missing `endobj` | `objects/scan.rs` | `streams_tests.rs`, `structure_tests/missing_endobj.rs`, `core/tests/pdf_import_syntax.rs` |
| Content stream defects | `content.rs` | `content_tests/graphics_state.rs` |
| Marked-content depth | `content.rs` | `content_tests/marked_content_depth.rs` |
| Shared resources | `CategoryCache` in `structure/page_attrs.rs` | `shared_resources_tests.rs`, `core/tests/pdf_shared_resources_memory.rs` |
| File-controlled counts | Throughout the reader | The `pdf_reader_*_work_tests.rs` files |

The regression tests for file-controlled counts compare a step counter at N and at 8N, never wall-clock time.
