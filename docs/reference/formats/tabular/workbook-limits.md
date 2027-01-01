# Workbook limits and refusals

This page lists the size and memory limits that Iqleb applies to `.xlsx` workbooks and their variants and to `.ods` workbooks, and the refusals for encrypted, damaged or unusual packages. It also covers the rules that they share with `.xls` and `.xlsb`.

For types, sheets, cells and dates, see [Spreadsheets](spreadsheets.md). For the other rules of `.xls` and `.xlsb`, see [Legacy Excel](legacy-excel.md).

## How a workbook is read

| Format | Reader | Memory |
|---|---|---|
| `.xlsx`, `.xlsm` | Iqleb's own streaming reader, which reads the worksheet XML sequentially | Constant relative to the row count |
| `.ods`, `.xls`, `.xlsb` | The `calamine` library, which reads the workbook whole | The entire worksheet is loaded into memory during conversion |

Some `.xlsx` and `.xlsm` workbooks, such as one with a sheet whose relationship the streaming reader cannot resolve, are handed to `calamine` instead.

A `.xltx`, `.xltm` or `.xlam` workbook is read like an `.xlsx`. Every rule on this page for `.xlsx` and `.xlsm` applies to it too.

## Size and memory limits of XLSX

These limits apply to `.xlsx` and `.xlsm` workbooks.

| What is limited | Limit | Kind |
|---|---|---|
| Expanded size of the shared-string table | The larger of 64 MiB and 500 times its compressed size, and at most 32 GiB | `read-failed` |
| Strings in the shared-string table | 4,194,304 (about 4.2 million) | `read-failed` |
| One `<si>` entry of that table, markup included | 16 MiB (16,777,216 bytes) | `read-failed` |
| The styles part | 16 MiB | `read-failed` |
| The XML of one cell | 16 MiB | `read-failed` |
| Inflated XML of all sheet parts, the shared strings and the styles together | The larger of 1 GiB and 100 times the size of the file on disk | `decompression-bomb` |
| Text that cells copy from shared strings, over all sheets of one conversion | The larger of 1 GiB and 500 times the size of the file on disk | `decompression-bomb` |
| Cells in the used range of a sheet | 1,073,741,824 (2^30) | `needs-memory` |
| Text of the string cells of one row | 64 MiB | `needs-memory` |
| The running charge of the conversion | 64 GiB; see [Conversion charge](#conversion-charge) | `needs-memory` |

The refusals for the shared-string table, the styles part and the XML of one cell carry the detail tag `workbook-over-limit`.

### Shared-string table

The shared-string table of the workbook (`xl/sharedStrings.xml`) is first copied to an anonymous temporary file. A leading UTF-8 byte order mark is left out of the copy, so that the offsets that Iqleb indexes match the bytes that it later reads back.

- A table that expands past its size limit is refused with a message that names the limit. When the ZIP directory already declares a size over the limit, the message names that size too.
- An `<si>` entry over its limit is refused with `shared string entry N exceeds the limit of 16777216 bytes`. The size counts the markup of the entry. `<si><t>` and `</t></si>` add 16 bytes to a plain string, so a string of 16,777,201 characters is refused and one of 16,777,200 is not.
- A table with too many strings is refused with `xl/sharedStrings.xml declares more than 4194304 entries, whose offset index exceeds the limit of 33554432 bytes`.

Every sheet of a workbook whose table is over a limit is refused, including a sheet without text.

### Inflated XML

Iqleb adds up the XML that the workbook makes the reader inflate: every sheet part that it lists, the shared strings and the styles. The sizes are the ones that the ZIP directory declares. A total above the limit is refused before the sheet is read, whichever sheet is selected.

See [inflated parts and resolved cell text](../../../engineering/large-files/3-workbook-cell-ceiling.md#inflated-parts-and-resolved-cell-text-xlsx-xlsm) for the background of this limit and the next one.

### Text copied from shared strings

A shared string is stored once, and each cell that refers to it copies the whole text. Iqleb adds up the text that the cells resolve to, across the sheets of one conversion. Once the total passes the limit, the conversion is refused and the refusal names the sheet.

The message and its `expanded` field also state the size of the file and how many times larger the copied text is: `more than 1.0 GiB of cell text copied from repeated shared strings, 214748 times the size of this 5.0 KiB file in sheet 'Data'`. The factor is the text copied when the limit was crossed, divided by the size of the file in bytes, rounded down.

### Extent of a sheet

The streaming reader writes the whole used range. A sheet whose cells are few but far apart, such as a header in `A1` and one value in `XFD1048576`, would produce one output row per sheet row and one field per column.

The first pass over the sheet therefore multiplies the rows emitted by the columns spanned as it reads. A sheet whose product passes 1,073,741,824 cells is refused with `needs-memory` before any output is produced, for `convert` and `inspect`. The message names the sheet, the extent and the limit in cells:

`'far.xlsx' has a sheet 'S' that spans 17,179,869,184 cells, above the limit of 1,073,741,824 cells. Most of the range is empty; export the populated range.`

- To convert such a sheet, export the populated range, or a copy without the distant cell.
- The limit bounds the output volume, not memory, because the streaming reader does not hold the range. The message makes no memory claim and gives no byte figure. The kind is `needs-memory` so that callers see one kind for every spreadsheet that is too large to read.
- A sheet of 20,000 rows by 16,384 columns is under the limit and converts.
- The `<dimension>` tag plays no part, because a sparse sheet omits or understates it.

### Text of a batch and of a row

A shared string is stored once, but each reference to it becomes a string of its own when a row is read. Without a bound, a batch of 1,000 rows that refer to one string of 1,000,000 characters would hold about 2 GB.

The text of every string cell, whether shared, inline or a formula result, is counted for its row and for its batch. The limit is 64 MiB:

- A batch is closed once its text reaches half the limit, as in the SQLite reader.
- A row whose cells together hold more than the limit is refused with `needs-memory`. The message names the sheet and the row of the worksheet, for example `sheet 'S' row 2 requires 65 MiB; limit is 64 MiB`.

The check runs in the type-inference first pass as well as in the conversion pass, so `inspect` refuses the same row. The bound does not change the output of a workbook with ordinary strings, and does not slow it down.

The example with 1,000,000 characters converts in about 350 MiB of memory. An example with a string of 4,000,000 characters converts in about 150 MiB. Both convert because each row is only 1 MiB or 4 MiB.

### Conversion charge

The streaming reader keeps one running charge for the whole conversion. A single `Budget` holds it and both passes over the sheet share it, so the second pass adds to what the first pass charged.

- Each row adds a price per non-empty cell, per formula, per text cell and per byte of resolved text. The prices come from one table, keyed by reader (`core/src/read/guard/prices.rs`).
- The text of a shared string, an inline string, a formula string result and a date-typed cell all count as text. A date-typed cell is held to the same per-row text bound as a text cell.
- The shared-string table is charged once, by its entries and its cache.

The ceiling is 64 GiB for one conversion. It is a fixed figure and does not depend on the memory budget. The charge is a total of everything that the conversion has read, from which nothing is taken off. It is not the memory in use at one time, so it grows with the rows while the memory of the reader stays constant.

A charge past the ceiling is refused with `needs-memory`, and the refusal names the sheet and the row. When the first pass reaches the ceiling, the refusal comes before any output is produced. When only the second pass reaches it, the refusal comes while rows are being written, and the partial output file is removed.

The limit on text copied from repeated shared strings is a separate check, with the kind `decompression-bomb`. The charge does not change the output of a workbook that fits.

## Size and memory limits of ODS

### Size of the content part

Before `calamine` opens an `.ods` workbook, Iqleb parses the complete `content.xml` as a stream from the file. The part can be as large as half of the [memory budget](parquet-arrow.md#conversion-memory). That ceiling is never below 64 MiB and never above 4 GiB. For example, a LibreOffice sheet of 144,001 rows by 10 columns has a part of 200 MB and converts with a budget of 0.5 GiB.

A larger part is refused with `needs-memory`, and the message names the ceiling in force.

### Memory for cells

An `.ods` worksheet is loaded whole, so Iqleb estimates its memory before `calamine` builds it. This prevents out-of-memory errors on inflated `.ods` files. The estimate covers every cell that a sheet declares or expands, including a repeated numeric or blank cell.

| Part of the charge | Bytes |
|---|---|
| Every cell | 96 |
| Each string that a cell holds, in addition | 64, so a short text cell is charged 160 |
| A formula, in addition | 64 |
| The resolved text of a cell | Three times its size in bytes |

An inline run of spaces is charged for the characters that it expands to, whatever its count attribute holds. A count outside the signed 32-bit range is refused like any other large text, and is never repeated into a string before the charge.

All of these charges are reserved against one conversion `Budget` (`ods_budget`, `charge_ods`) that sums the sheets of the workbook. A total over several sheets is refused even when each sheet alone would pass. The `Budget` is built for each pre-flight and is not shared with later stages.

The refusal is a `needs-memory` sentence, the same one for every part of the charge. The charge does not change the output of a workbook that fits its budget. `.xlsx` and the legacy formats have their own charges per cell.

### Cells beyond the Excel grid

`calamine` keeps an `.ods` sheet to the 16,384 columns and 1,048,576 rows of Excel, and drops what lies beyond without an error. Iqleb measures the extent of each sheet from `content.xml` before `calamine` opens it. The memory pre-flight uses the same extent.

A sheet whose last cell with a value, formula or value type lies beyond column 16,384 or row 1,048,576 is refused with `invalid-data`. The message names the sheet and both limits.

- Empty repeats beyond the grid do not count, such as the `number-rows-repeated="1048570"` tail that LibreOffice writes. Cells there with only formatting do not count either. Files with such cells convert.
- A repeated row that holds data counts for every row that it repeats.
- A row with `table:number-rows-repeated="0"` is refused with `read-failed`, because the ODF schema requires a positive count and `calamine` and the measured extent disagree about it.
- A sheet that also exceeds the memory budget is refused with `needs-memory` first.

## Declared sizes that cannot be true

The ceiling on `content.xml` tests the size that the ZIP directory declares. A declared size that no entry could hold is a sign of damage, not of a large sheet: Deflate expands at most 1032 to 1, and a Stored entry is exactly its compressed size.

A part is refused as damaged, with `invalid-data` and the detail tag `excel-undecodable`, when its declared size is over its limit and one of these is true:

- the entry is Deflate, and the declared size is more than 1032 times the compressed size;
- the entry is Stored, and the declared size differs from the compressed size.

The test applies to these parts:

| Part | Formats | Limit |
|---|---|---|
| `content.xml` | `.ods` | The [ceiling in force](#size-of-the-content-part) |
| `xl/styles.xml` | `.xlsx`, `.xlsm` | 16 MiB |
| `xl/sharedStrings.xml` | `.xlsx`, `.xlsm` | The [size limit of the table](#shared-string-table) |

A real `content.xml` over the ceiling gets the `needs-memory` refusal.

## Structure checks

### XML element depth

XML elements may nest at most 32 levels deep, the same limit as for the parts of a `.docx` file. A part nested deeper is refused as `read-failed` with the detail tag `workbook-over-limit` and the message `<part>: XML element depth is N, above the 32 limit`, for example `content.xml: XML element depth is N, above the 32 limit`. The refusal comes before the open-element bookkeeping of the parser grows with the depth.

Self-closing elements, comments, CDATA sections and processing instructions do not count.

#### Parts checked in XLSX and XLSM

Seven parts are checked. Six of them are streamed once before any parser, dimension scan or sheet walk reads them:

- `[Content_Types].xml`;
- `_rels/.rels`;
- the workbook part, which is the one that `_rels/.rels` names, or else `xl/workbook.xml`;
- the relationships part of the workbook;
- the shared strings part;
- the styles part.

Each is looked up case-insensitively, as the readers look it up.

The seventh is the worksheet being read. It is counted element by element as the sheet pass reads it, including inside elements that the reader only skips, such as an extension list, and inside inline strings.

Other worksheets, drawings, charts, themes, comments and every other part are not read, so they are not checked.

When the streaming reader hands a workbook to `calamine`, every XML part (`.xml` and `.rels`) is streamed through the same depth counter before `calamine` opens it.

Two probes are bounded by byte caps instead. The part scans of the direction probe read a byte-capped head of a part and stop at the first sheet view or at the sheet data. The probe for whether a sheet holds data reads a byte-capped part.

#### Parts checked in ODS

`content.xml` and `META-INF/manifest.xml` are checked. They are the only XML parts that are parsed for an `.ods` workbook: `styles.xml` and `settings.xml` are never read, and `calamine` loads the bytes of `meta.xml` without parsing them.

Each is streamed through the counter once, after a UTF-16 part has been transcoded. This happens before the dimension pre-flight, the prefix rewrite, the indentation strip, the corrections scan or `calamine` reads the part.

Two checks are not covered by the counter:

- The encryption check reads a byte-capped part of the manifest before the counter runs, so that cap bounds its bookkeeping.
- The direction probe turns off end-tag matching, so it keeps no stack of open elements.

### Duplicate cells

A worksheet that gives one coordinate two cells is refused as `invalid-data` in `.xlsx`, `.xlsm` and `.xlsb`:

| Format | Detail tag | Message |
|---|---|---|
| `.xlsx`, `.xlsm` | `workbook-damaged` | `could not parse duplicate cell coordinate in sheet XML` |
| `.xlsb` | `excel-undecodable` | The [damaged-workbook message](#damaged-part-in-a-package) |

Cells of a row convert in any column order, and the same column in different rows is not a repeat.

The `.xlsx` reader checks each `<row>`. The `.xlsb` reader checks the columns of each row before the sheet is read into memory, so memory follows the number of distinct cells, not the number of cell records. Row headers in `.xlsb` follow these rules:

- A row header that repeats the current row does not reset the cells already seen, so the same coordinate cannot be given again behind it.
- A row header that returns to an earlier row that already holds cells is refused, with the detail tag `excel-undecodable`.
- A row header that returns to an earlier row with no cells yet converts.

### Repeated and malformed attributes

These rules apply to `.xlsx`, `.xlsm` and `.ods`. There is no number of attributes above which a tag is refused.

- The walks that stop at the first malformed attribute, such as those over worksheet cells and workbook sheets, refuse a repeated name at once.
- The lookups of relationships, number formats, workbook flags and the `.ods` manifest skip a malformed attribute and keep going. A name that a tag repeats is read from its first occurrence. A relationship that repeats its `Type` or `Id` is classified and resolved by the first, and an `.ods` manifest entry that repeats its `full-path` is judged by the first.

The pre-flight walks of the package parts read the attributes of one start tag in time proportional to the size of the tag, however many attributes it holds and whether or not it repeats a name. The lookups that keep going share one iterator (`unchecked_attributes`), which does not run the duplicate-name check of the XML library. That check compares every repeat with every earlier name.

## Variations that Iqleb reads

This section lists unusual files that Iqleb reads, and the cases that it still refuses. When Iqleb needs a changed version of a part, it writes a temporary copy. The source file is not modified.

### UTF-16 XML parts

An `.xlsx` or `.ods` workbook whose XML parts are UTF-16 with a byte order mark converts and inspects like the same workbook in UTF-8. The parts can use either byte order, and any number of them can be UTF-16. XML parts are `.xml` and `.rels` entries, such as `xl/workbook.xml`, `xl/_rels/workbook.xml.rels`, `xl/sharedStrings.xml`, `xl/styles.xml`, a worksheet or `content.xml`.

Iqleb transcodes those parts into a temporary UTF-8 copy of the package and reads the copy. Errors name the source file.

| Cause | Refusal |
|---|---|
| A part that decodes past its expansion ceiling | `decompression-bomb` |
| An odd byte count, an unpaired surrogate, or UTF-16 text with no byte order mark | `invalid-data`, naming the part and UTF-16 |
| The copy cannot be created or written | `write-failed`; see [Temporary folder](#temporary-folder) |

An `.xls` stores no XML. An `.xlsb` stores its workbook, sheets, shared strings and styles in binary parts, so only the XML parts around them, such as the relationships, are transcoded. DOCX has its own reader; see [document processing](../../../security/document-processing.md).

### Temporary folder

Some steps need the temporary folder, such as these two: the UTF-8 copy of a UTF-16 workbook, and the anonymous temporary file for the shared-strings part of an `.xlsx` workbook that has one. When the folder is missing, is not a folder, is read-only or is full, the conversion is refused as `write-failed` (exit code 1).

The message names the source file and the temporary folder in use. It says to free space there, make it writable, or point `TMPDIR` (`TMP` on Windows) at another folder. Windows reads `TMP` before `TEMP`.

For the UTF-8 copy, the message is printed once, the partial copy is removed, and the `ZipWriter::drop` line of the ZIP library is not shown.

### ODS namespace prefixes

The `content.xml` of an `.ods` workbook is read by namespace, not by prefix. These files convert and list their sheets exactly like the same file with the standard `office:`, `table:`, `text:`, `style:` and `draw:` prefixes, as LibreOffice reads them:

- a file that binds the office, table, text, style or drawing namespace to another prefix (`o:`, `t:`, `x:`);
- a file that uses one of these namespaces as the default namespace;
- a file that redeclares a prefix inside the document.

Other bindings have these effects:

- An element or attribute is ignored, with everything inside it, when it uses one of the standard prefixes, or a prefix that the document binds to one of those namespaces elsewhere, but is bound to another namespace. It is not spreadsheet content.
- A file that binds a standard prefix to a mistyped or other namespace URI lists no sheets, because that URI is not the spreadsheet namespace.
- Elements with no prefix, or with a prefix that the file never declares, are read as they are stored.

Iqleb rewrites a part to the standard prefixes in a temporary copy before the reader sees it, in the same pass that removes [indentation whitespace](#ods-indentation-whitespace). Some parts are not rewritten for their prefixes:

- A part whose declarations are the standard ones, which is the common case: `xmlns` appears only on the root element and binds only the standard prefixes.
- A part that is not well-formed XML. It is left as it is and refused.
- A part whose elements have more than 256 namespace declarations in scope at once. It is read as it is stored, so such a file with non-standard prefixes lists no sheets. This bounds the work for each name, which keeps the total linear in the file size.

Each name lookup in a rewritten part scans the bindings in scope. A file with renamed prefixes, a very large `content.xml` and a few hundred declarations in scope therefore converts in time proportional to its size times that count. Elements that declare no namespace themselves have the same cost for each name.

### ODS indentation whitespace

SheetJS and other tools that indent their XML write whitespace between the elements of an `.ods` sheet. Whitespace-only text anywhere outside a `text:p` paragraph is markup, not data. Examples are text between a `table:table-row` and its cells, between cells, around the paragraphs of a cell, or between the children of `table:named-expressions`.

Before `calamine` opens the workbook, Iqleb removes those text nodes from a temporary copy of `content.xml` and reads that copy. The copy is made when Iqleb finds such whitespace, a non-standard prefix, or text in a cell with no value type.

- Whitespace inside a `text:p` paragraph stays part of the value, as literal text or `text:s`.
- Text between structural elements that is not whitespace, including an entity such as `&#32;`, is kept, and the file is refused.
- A `content.xml` that cannot be parsed goes to `calamine` without a change, and malformed input is refused.
- A UTF-8 byte order mark at the start of `content.xml` is dropped before the whitespace is removed, so it does not shift the cut points.
- A UTF-16 `content.xml` is read through the [UTF-8 copy](#utf-16-xml-parts).
- A `content.xml` that starts with two UTF-8 byte order marks is refused as damaged before the copy is made, with the detail tag `workbook-damaged` and the message `its content.xml starts with two UTF-8 byte-order marks`. The reason is that `calamine` 0.39.0 reads past the second mark.

## Encrypted workbooks

An encrypted `.xls`, `.xlsx` or `.ods` workbook is refused with the kind `document-refused`, the code `encrypted`, the detail tag `document-encrypted` and one message:

`workbook is password-protected; remove the password and try again`

The refusal is the same for `convert`, `inspect` and `inspect --list-sheets`. It comes before the allocation pre-flight and before any content or encoding step. It never names a sheet from an encrypted stream and never claims a memory or encoding problem.

| Workbook | Sign of encryption |
|---|---|
| `.xls` | The record after the workbook-globals `BOF` is a `FILEPASS` record. One optional `WRITEPROTECT` record may stand between them |
| `.ods` | `META-INF/manifest.xml` gives the `file-entry` for `content.xml` an `encryption-data` child |
| An OLE2 container, whatever its extension | It holds an `EncryptedPackage` stream and no `Workbook` stream, which is how Office saves a password-protected `.xlsx` |

No other bytes of an `.xls` are scanned. A cell or string that happens to hold the bytes of a `FILEPASS` header does not make an `.xls` unreadable.

An `.ods` workbook that encrypts only other entries, such as a picture, is not refused by this check. The reader still refuses it as a password-protected workbook, because it declines any manifest with encryption data. That refusal keeps the library's text, with the kind `read-failed` and the detail tag `foreign`.

## Damaged workbooks

Damage is refused as `invalid-data`, and the detail tag names the group of causes. The refusals that keep another kind are listed under [refusals that do not mean damage](#refusals-that-do-not-mean-damage).

| Detail tag | Kind | Cause |
|---|---|---|
| `zip-package-damaged` | `invalid-data` | The [ZIP package cannot be opened](#package-that-cannot-be-opened) |
| `excel-undecodable` | `invalid-data` | A [part of the package is damaged](#damaged-part-in-a-package), or an `.xls` or `.xlsb` cannot be decoded |
| `workbook-damaged` | `invalid-data` | [Iqleb's own reader found the damage](#damage-that-iqleb-describes), or the bytes are not a workbook |
| `ods-output-too-large` | `write-failed` | An `.ods` output has a `content.xml` or a cell over the limits that Iqleb reads back. This is a limit on writing, not damage |

### Package that cannot be opened

An `.xlsx`, `.xlsm`, `.xlsb` or `.ods` workbook whose ZIP package cannot be opened is refused as `invalid-data` with the detail tag `zip-package-damaged`, the same for `convert` and `inspect`. The file was cut short, as by an interrupted download or copy, or its end record or central directory is missing or damaged. The message is:

`'<file>' isn't valid — expected an Excel (.xlsx) workbook: the file is cut short or is not a ZIP package`

The expected name depends on the extension:

| Extension | Expected name |
|---|---|
| `.xlsx` | `an Excel (.xlsx) workbook` |
| `.xlsm` | `an Excel (.xlsm) workbook` |
| `.xlsb` | `an Excel (.xlsb) workbook` |
| `.ods` | `an OpenDocument (.ods) spreadsheet` |
| `.xltx`, `.xltm`, `.xlam` | The `.xlsx` wording with that extension |
| Any other name | `an Excel or ODS workbook` |

The text of the ZIP library, such as `invalid Zip archive: Could not find EOCD` or `Unexpected end of zip::spec::Zip32CDEBlock`, is not shown. The desktop app shows the detail in every interface language.

The check runs only when the file starts with `PK` and no workbook part can be listed. A package that opens does not get this message, and a healthy workbook takes no extra pass. The length of a cut file decides its message:

| Length | Refusal |
|---|---|
| 0 bytes | `empty-input`: the file contains no data |
| 1 byte | `not a workbook` |
| 2 bytes or more, starting with `PK`, and no part can be listed | The cut-short message |

### Damaged part in a package

An `.xlsx`, `.xlsm`, `.xlsb` or `.ods` workbook that has a ZIP package but a damaged part is refused as `invalid-data` with the detail tag `excel-undecodable`, the same for `convert` and `inspect`. One flipped byte is enough, in a compressed part, its checksum, a relationship, the content or workbook XML, or an entry name. The message uses the expected names of the [table of extensions](#package-that-cannot-be-opened):

`'<file>' isn't valid — expected an Excel (.xlsx) workbook: the Excel reader could not decode this file; it is probably damaged`

The message does not contain the text of the ZIP, Deflate or XML library, such as `corrupt deflate stream`, `Invalid checksum`, `File is larger than its declared uncompressed size`, `cannot decode input using UTF-8`, `Xml error`, `Ods error: Parse float error` or `ill-formed document`. Iqleb recognizes the damage by the library's text only, never by a sheet or part name.

In `.xls` and `.xlsb` files, the reader can also refuse a file with a library text that is not recognized as damage. The file then gets the same wording with `expected XLS` or `expected XLSB`, whatever the library's text is, including `Xlsx error: File not found`.

An `.ods` workbook is also refused with this message and tag in these cases:

- a `content.xml` with a byte that is not UTF-8;
- a ZIP header that the library calls an invalid archive;
- a local header that the library reads past the end of the file (`UnexpectedEof`). From version 0.39.0, `calamine` compares the local header of each entry that it opens with the central directory, including the name, the sizes and the checksum.

#### Checks of an OOXML package

These checks apply to every package read as an OOXML workbook, whatever its extension (`.xlsx`, `.xlsm`, `.xltx`, `.xltm` or `.xlam`). `convert` and `inspect` refuse the package with the message and tag for a damaged part when:

- `_rels/.rels`, `xl/workbook.xml` or `xl/_rels/workbook.xml.rels` fails its stored CRC-32 or cannot be inflated. A changed relationship target could otherwise return the cells of another sheet;
- `workbook.xml.rels` names a `styles` or `sharedStrings` part that is not in the package, and the default `xl/styles.xml` or `xl/sharedStrings.xml` is missing too. Without the styles part, every date would print as its serial number;
- the central-directory name of any member differs from the name in the local header of that member;
- two central-directory records carry one name. A damaged name can become the name of a sibling, such as `sheet2.xml` read as `sheet3.xml`, which would drop a sheet. The package format forbids duplicate part names.

A workbook with no `styles` relationship and no styles part is valid and converts. An error from the operating system that looks like damage (`os error N`) keeps `read-failed`.

Iqleb's comparison of entry names does not cover `.ods` and `.docx`. An `.xlsb` package has its own checks.

In an `.ods`, `calamine` refuses a local name that differs on `mimetype`, `META-INF/manifest.xml` or `content.xml`, with the message for a damaged part. A differing name on any other entry does not stop the conversion. When Iqleb hands `calamine` a temporary copy of the package, as for [indentation whitespace](#ods-indentation-whitespace), the copy has new headers that agree, so a differing name in the source is not refused.

#### Checks of an XLSB package

An `.xlsb` package is refused with the message for a damaged part (`expected an Excel (.xlsb) workbook`) when:

- `xl/workbook.bin` or `xl/styles.bin` fails its stored checksum;
- the name in a ZIP directory entry differs from the name in its local header, and either name is one that the reader consumes;
- two directory entries carry the same consumed name, compared without regard to ASCII case. The ZIP library keeps only one of them, so a part renamed to the name of a sibling would drop a sheet.

The names that the reader consumes are `xl/workbook.bin`, `xl/styles.bin`, `xl/sharedStrings.bin` and the worksheet parts under `xl/worksheets/`. Without these checks, a file could convert with sheet names or date formats read from the damaged member, or with a sheet missing.

Iqleb checks only those members, because the reader takes values from nothing else. These files convert:

- a file with a changed checksum on `[Content_Types].xml`, `_rels/.rels`, `xl/_rels/workbook.bin.rels`, a theme, a drawing or the document properties, when the data is intact;
- a file with an uncompressed size that is off by the same amount in the directory entry and the local header, when the data and the checksum are intact;
- a file with a changed local name on `[Content_Types].xml` or `_rels/.rels`.

`calamine`, from version 0.39.0, causes a refusal with the same message in two more cases: a local name on `xl/_rels/workbook.bin.rels` that differs from its directory entry, and two directory entries with the same name on any member.

Iqleb's package check runs once the first requested sheet has been read, which decides the wording when a file has two problems:

- A workbook that the reader refuses while it opens the file or reads that sheet keeps the wording of that refusal. Examples are a library checksum error on a sheet or on `xl/sharedStrings.bin`, and a panic that Iqleb contains.
- A workbook that fails the package check, and that Iqleb would refuse only after the sheet has been read, prints the damaged-workbook message. Examples of the later refusal are `<file> contains no data to convert - sheet 'Sheet1' is empty.` and a duplicate column name. The exit code is the same.

### Damage that Iqleb describes

A sentence that Iqleb writes about a damaged workbook carries the kind `invalid-data` and the detail tag `workbook-damaged`. For the `.xlsx` sentences, the `expected` field names the package.

| Workbook | Cause or sentence |
|---|---|
| `.xls` | A compound-file chain cannot be followed: `its directory chain cannot be followed`, `its FAT sectors cannot be read`, `its header declares N FAT sectors, but the file holds only N sectors` |
| `.xlsx` | A part is damaged: `could not parse ... in sheet XML`, `truncated sheet XML`, or a shared strings or styles part that is cut short |
| `.xlsx` | The worksheet part or the relationship of a sheet is missing, for example `sheet 'X' has no part to read` |
| `.xlsx` | The workbook part is missing: `the package has no xl/workbook.xml part` |
| Any | The bytes are not a workbook: `not a workbook`, `looks like an HTML page`, `looks like a ZIP package that holds no workbook` |

- An XML syntax error that the XML library reports while Iqleb's own sheet, shared-strings or styles reader runs carries `excel-undecodable` instead. The sentences in the first `.xlsx` row are the ones that the reader writes itself, for a number, boolean, attribute or coordinate that it cannot use, or for a part that ends too early. A shared string index that is not a number or is past the end of the table is refused as `read-failed` with the detail tag `foreign`, and the message names the sheet and the cell.
- A file whose first bytes are not a ZIP or OLE signature is `not a workbook`, which is also how a file cut to its first byte reads.
- A ZIP package that holds no workbook is `looks like a ZIP package that holds no workbook`. When the `mimetype` entry of such a package is not UTF-8, the wording is the same.
- An `.xls` that ends inside a record, which `calamine` reports as `Xls error: End of stream 'record length'`, is refused with `the Excel reader could not decode this file; it is probably damaged` and the detail tag `excel-undecodable`.

### ZIP headers that disagree

An entry whose central directory record disagrees with its local header on the encryption bit or the compression method makes the package damaged. A refusal worded by the ZIP library, such as `compression method not supported: N` or `Password required to decrypt file`, then becomes `invalid-data` with `excel-undecodable`.

The check (`core/src/read/excel/central_headers.rs`) reads the bytes of the two headers and runs only after a refusal. An error that carries an operating-system code keeps its sentence.

### Refusals that do not mean damage

These refusals keep their own kind and wording, even when a damaged byte caused them:

| Refusal | Kind and detail tag | Reason |
|---|---|---|
| `unsupported Zip archive: Password required to decrypt file`, when both headers of the entry agree | `read-failed`, `foreign` | A valid ZIP feature that Iqleb does not read. The text is the ZIP library's |
| `compression method not supported: N`, such as `12`, when both headers of the entry agree. In `.ods`, also `CompressionMethodNotSupported(N)` | `read-failed`, `foreign` | A valid ZIP feature that Iqleb does not read. The text is the ZIP library's |
| The declared size is over the bomb ceiling, even when only the central record claims the size | `decompression-bomb` | The guard refuses on the declared size before anything is inflated, and the hostile test files model a bomb that way |
| The `XML element depth` limit | `read-failed`, `workbook-over-limit` | A flipped byte inside the compressed data of a part can reach this limit before the CRC of the part is checked |
| The size limits of `xl/styles.xml` and the shared strings | `read-failed`, `workbook-over-limit` | A limit, not damage |
| The memory budget | `needs-memory` | A limit, not damage |
| A file cut to zero bytes | `empty-input` | The file holds no data |
| `this workbook has 0 sheets` | `sheet-index-out-of-range` | The workbook part lists no sheet |
| An encrypted workbook | See [Encrypted workbooks](#encrypted-workbooks) | A valid file |
| A read failure of the operating system | `read-failed` | See [Read failures of the operating system](#read-failures-of-the-operating-system) |

### Read failures of the operating system

When the operating system cannot read part of an `.xls` while Iqleb checks it, repairs it, or restores its text, dates and sheet direction, the conversion fails with `read-failed`. The message names the input and the system's reason. A file that is only damaged gets the refusals for damage.

The same rule holds when Iqleb checks the sheet direction of an `.xlsx`, `.xlsb` or `.ods` workbook for a table PDF. A direction that is missing or damaged counts as left to right.

## Cost of converting all sheets

`--sheet all` converts each sheet as its own job. A workbook of two sheets or more is opened once and shared read-only by its jobs. How many workbooks a run shares depends on the reader: see [Workbooks that are read whole](#workbooks-that-are-read-whole) and [How many workbooks a run shares](#how-many-workbooks-a-run-shares). A single `--sheet N` runs as one job.

### XLSX and XLSM workbooks

An `.xlsx` or `.xlsm` workbook of two sheets or more is opened once. Every job shares:

- the ZIP index, the detected workbook format, the sheet list (which is not copied for each job), the map from sheets to parts and the workbook flags;
- the one-time check for UTF-16 parts;
- the indexed shared-string table, which is copied to its anonymous temporary file once per run;
- the parsed styles table, which is the classification of number formats and `cellXfs` that tells dates from numbers;
- the verdicts of the package checks that read the whole workbook: the zip-bomb ceiling over the central directory, the agreement of every local entry name with the central directory, and the element-depth limit on the workbook parts.

The set-up time of one sheet job therefore does not depend on the sheet count, and the total time of the run grows linearly with the sheet count. Each job still costs a fixed amount of system time to open the output and probe the memory limit. For a workbook of tiny sheets, the time therefore falls less than the job count when `--jobs` is raised.

A refused package is refused by every job, with the same message. The size and entry limits of the shared-string table and the size limit of the styles part are the same for every sheet job and apply once per workbook.

A UTF-16 package is transcoded into a temporary copy once per run, whatever its sheet count. The copy made while the sheet list is read is kept and shared by every sheet job.

### Workbooks that are read whole

`calamine` reads `.xls`, `.xlsb` and `.ods` workbooks whole, and also an `.xlsx` family file that the streaming reader declines. Such a workbook of two sheets or more is opened once per run, whatever its sheet count.

- The size and decompression checks, the `.ods` dimension pre-flight, the `.xlsb` normalizing rewrite and the `calamine` parse run for the first sheet job. Every later job of that input shares the parsed workbook read-only, with the same refusals and messages.
- The memory budget that those checks use is measured when the first job opens the workbook.
- A run holds only one such workbook. It releases it when it opens the next such workbook of two sheets or more, or when the run ends. Until then the workbook stays in memory beside the other inputs of the run.
- For `.xls`, each output reads only the records of its own sheet, so the cost per sheet does not grow with the number of sheets.
- For `.ods`, the cell corrections that restore text that `calamine` alters are read from `content.xml` once for all sheets.
- A file that starts with the OLE signature (`.xls`) is not probed as a ZIP package, because each probe would scan the whole file.

The sheet list that the plan reads is a separate pass over the workbook.

The ZIP index of an `.xlsb` or `.ods` workbook of two sheets or more is registered for sharing too, but only `.ods` reads its manifest through it. An `.xls` is not a ZIP file and registers nothing. See which formats share the ZIP index in [fan-out, standard input and image ceilings](../../../engineering/large-files/4-fan-out-stdin-and-image-ceilings.md).

### How many workbooks a run shares

A run shares at most 64 workbooks, wider workbooks first. In a run over many large workbooks, each job of the remaining ones opens its workbook itself. The shared temporary copies on disk never number more than 64.

On Linux, the number is lower when the soft open-file limit is low, because each shared workbook can hold two descriptors for the whole run. A run shares at most (limit - jobs - 16) / 2 workbooks, and none when that is below one. The remaining workbooks are opened for each conversion, exactly as without sharing. The outputs are byte-identical whatever the limit.

### Measured times

| Input | Conditions | Time |
|---|---|---|
| `.xlsx`, 63 sheets over a shared-string table of 1,600,000 entries | `--jobs 1` | About 0.6 seconds |
| `.xlsx`, 1,000 sheets over 30,000 cell formats | | About 0.5 seconds |
| `.ods`, 80 sheets of 1,000 rows | 4 CPUs | About 1.3 seconds |
| `.xlsb`, 80 sheets of 1,000 rows | 4 CPUs | About 0.7 seconds |
| `.xls`, 80 sheets of 1,000 rows | 4 CPUs | About 0.3 seconds |
| SQLite, 5,000 tables of one row, `--table all` | 4 CPUs | About 4 seconds |

### All tables of a SQLite database

For `--table all` on a [SQLite](sqlite.md) database with 64 tables or more, the schema is listed once per run and the read-only connections of finished table jobs are kept for the next job. Each connection then parses the schema once, and not once per job.

- A database with fewer than 64 tables, `--table NAME` and the default first table use one connection per conversion.
- The run assumes that no other program changes the database between the listing and the last table job.
- A run keeps the listings and connections of at most 64 databases at a time, those that it used last. They close when the run ends.

## Tests and fixtures

| Subject | Files |
|---|---|
| Conversion charge of `.xlsx` | `core/tests/xlsx_stream_family.rs` (hostile workbooks from a seeded generator), `core/tests/xlsx_stream_peak.rs` (heap peak at N and at 8N rows), `core/src/read/excel/sax/tests/load_charge.rs` (each comparison at the limit and at the limit plus one) |
| Memory charge of `.ods` | `core/tests/ods_reader_budget.rs`, `core/tests/ods_reader_budget_memory.rs`, `core/src/read/dimensions/tests/ods_space_run.rs` |
| Element depth of `.xlsx` | `core/tests/xlsx_element_depth.rs`, `core/tests/xlsx_element_depth_memory.rs`, `core/src/read/excel/part_scan_depth_tests.rs` |
| Element depth of `.ods` | `core/tests/ods_element_depth.rs`, `core/tests/ods_element_depth_memory.rs` |
| Repeated attributes | `xml_attribute_walk` and the `sheet_kinds` unit tests |
| Damage sweeps | `core/tests/xlsx_damage_tags.rs`, `core/tests/ods_damage_tags.rs` |

The measure for the conversion charge is the charged total at N rows and at 8N rows, which grows in proportion. The heap-peak test checks that the peak at 8N rows stays under twice the peak at N rows.

`xml_attribute_walk` builds a tag with many attributes in code. It fails when converting the tag at 16,000 names takes 2 seconds or more. With the duplicate-name check of the XML library, the conversion takes 3.2 seconds there and 0.3 seconds at a quarter of that size.

The `.xlsx` damage sweep flips every byte of a small `.xlsx` and cuts it at every length, deflated and stored, for `convert` and `inspect`. Every refusal must be `invalid-data` with a `detailTag` other than `foreign`, and the only other refusal it accepts is `decompression-bomb`.

The list of [refusals that do not mean damage](#refusals-that-do-not-mean-damage) covers the other workbooks that a flipped byte can reach. It was measured on a 5,424-byte `.xlsx` written by openpyxl and a 2,091-byte `.ods`.

The `.ods` sweep flips and cuts a small `.ods` in the same way, deflated and stored. Besides `invalid-data` with a `detailTag` other than `foreign`, it accepts these refusals: `decompression-bomb`, `sheet-index-out-of-range`, the ZIP library's texts `Password required to decrypt`, `compression method not supported` and `CompressionMethodNotSupported(N)`, and the `XML element depth` sentence. `.xls` and `.xlsb` are not part of these sweeps.
