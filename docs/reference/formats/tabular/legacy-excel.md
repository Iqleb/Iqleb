# Legacy Excel workbooks (.xls and .xlsb)

This page describes how Iqleb reads Excel 5.0/95 and Excel 97-2003 workbooks (`.xls`) and Excel binary workbooks (`.xlsb`): the versions it supports, the values it returns, the records it repairs, the files it refuses and the limits it applies. Rules that all workbook formats share, such as header rows, sheet selection, dates and error cells, are in [Spreadsheets](spreadsheets.md).

Two short names of the Excel binary format appear throughout: BIFF5 is the format of Excel 5.0/95, and BIFF8 is the format of Excel 97-2003.

Iqleb opens both file types with the `calamine` library, version 0.40.0. Before the library opens a workbook, Iqleb checks it and, where a record needs it, hands the library a repaired temporary copy. The source file is never modified.

## Supported versions

| File | Result |
|---|---|
| `.xls`, Excel 97-2003 (BIFF8), inside a compound file | Read |
| `.xls`, Excel 5.0/95 (BIFF5), inside a compound file | Read |
| A compound file whose first `BOF` record carries an Excel 2.x to 4.x version | Read by the rules in [Excel 2.x to 4.x records](#excel-2x-to-4x-records) |
| `.xlsb` | Read |
| A bare Excel 2.x, 3.0 or 4.0 worksheet, or a bare BIFF5 or BIFF8 stream, with no compound file around it | Refused as `invalid-data` |
| A compound file whose first `BOF` record carries an unknown version | Refused as damaged |

A bare Excel 2.x, 3.0 or 4.0 worksheet is a BIFF record stream that starts with a `BOF` record (`09 00`, `09 02` or `09 04`). `calamine` opens only compound files. These streams use record ids and layouts that its reader does not handle, and they carry no `BOUNDSHEET` record to name the sheet. The refusal names the version (`BIFF2`, `BIFF3`, `BIFF4`, `BIFF5` or `BIFF8`), for example `an Excel 4.0 worksheet (BIFF4 without a compound file), which Iqleb can't read; it reads .xls workbooks saved as BIFF5 or BIFF8 inside a compound file, so save it as .xlsx or as .xls in a current Excel`.

The version of the first `BOF` record (id `0x0809`) of the workbook stream must be one of `0x0500`, `0x0600`, `0x0000`, or the early versions `0x0002`, `0x0003`, `0x0004`, `0x0007`, `0x0200`, `0x0300` and `0x0400`. Any other version is refused with the detail tag `workbook-damaged` and the message `the first BOF record of the workbook stream declares version 0x..., which is neither Excel 5.0/95 (0x0500) nor Excel 97-2003 (0x0600) nor an earlier Excel version`. Without this check, `calamine` would read any unknown version as BIFF8.

## Text

A text cell in an `.xls` or `.xlsb` workbook converts to exactly its stored text, including a leading U+FEFF or U+FFFE, in cells and in header cells, as in `.xlsx` and `.ods`. Sheet names that start with either character keep it too, so `inspect`, `--sheet` and the output file name use the stored name. Two sheets whose names differ only by a leading U+FEFF keep their own names, and each can be selected.

`calamine` 0.40 keeps both characters itself, so Iqleb writes nothing extra into an `.xlsb` and does not read the `.xls` shared-string table a second time. Iqleb restores one case in a BIFF8 `.xls`: the text of a `LABEL` or `RSTRING` record, or of a formula result `STRING` record, that starts with either character. Iqleb reads the record with its `CONTINUE` records and puts the whole text back, up to 262,144 bytes of records. Past that limit the cell keeps what the library gives, which is the part before the first `CONTINUE` record. Finding the start costs an 11-byte read for each `LABEL` or `RSTRING` record.

### Code pages in .xls

The text of a BIFF8 `.xls` is always UTF-16 or its 8-bit compression, whatever its `CODEPAGE` record says. Iqleb reads it as UTF-16 whether the record holds 1252, 936, 1251, 437, `0x8000` (Macintosh) or `0x8001`. In the copy it gives to `calamine`, the record names UTF-16, because the library refuses a workbook whose record names a code page it has no table for.

A BIFF5 `.xls` keeps its byte strings in the workbook code page:

| Code page | Result |
|---|---|
| Single-byte pages that `calamine` has a table for, such as 1250-1258, 874 and 866 | Read in that code page |
| `0x8000` | Read as Mac Roman |
| `0x8001` | Read as 1252 |
| 0, 1 or 2, which name no code page | Read as 1252 |
| 437, 500, 708-710, 720, 737, 775, 850, 852, 855, 857, 858, 860-865, 869, 875, 10004-10007, 10010, 10021, 10029, 10079, 10081, 10082 and 20127 | Read when every byte of every cell text, formula string result and sheet name of the workbook is ASCII, which these code pages share with 1252. Refused when the workbook has a byte above 0x7F in one of them |
| The same single-byte pages in a workbook saved by an Excel older than 5.0/95 | Refused |
| Double-byte pages: 932 (Shift-JIS), 936 (GBK), 949 (Korean), 950 (Big5), 1361 (Johab), 10001, 10002, 10003 and 10008 | Refused |

The refusals are `invalid-data` with the detail tag `workbook-damaged`. Their message starts with `unsupported-encoding` and names the code page in decimal, for example `unsupported-encoding: this Excel 5/95 workbook stores its text in GBK code page 936, a double-byte code page that cannot be read without garbling it; re-save it as .xlsx or as an Excel 97-2003 .xls`. To convert such a workbook, re-save it in one of those two formats.

Iqleb carries no code-page tables. The list of single-byte pages that need ASCII text therefore names the pages that `calamine` refuses, and it changes with `calamine`. For a double-byte page, `calamine` 0.40.0 passes the bytes to its decoder, but Iqleb does not test that result and refuses the workbook.

A workbook that passes the [container checks](#container-checks-for-xls), but whose compound file or `Workbook` stream Iqleb cannot parse, goes to `calamine` with its `CODEPAGE` record unchanged.

### Characters outside the basic plane in .xls

A character outside the Basic Multilingual Plane, such as an emoji or a supplementary-plane CJK ideograph, is stored as two UTF-16 halves. It reads whole from an `.xls` shared string table even when a `CONTINUE` record boundary falls between its halves, as in files from LibreOffice and xlwt once the table passes 8,224 bytes. In the temporary copy, Iqleb moves the high surrogate across the boundary.

Strings that are cut elsewhere, including at the byte that switches between 8-bit and UTF-16 storage, read exactly without a change. This repair covers only the shared string table. It does not cover `LABEL` records. The text results of BIFF8 formulas have their own step; see [Long text results](#long-text-results).

## Number formats and dates in .xls

A BIFF8 or BIFF5 `.xls` that declares a number format with a `FORMAT` record reads through that record, whatever its index. A date written with `yyyy-mm-dd` or `yyyy-mm-dd hh:mm:ss` reads as a date or timestamp, and `[h]:mm:ss` reads as a duration, in the 1900 and the 1904 date system. This matters for index numbers below 164, which some writers use for their own formats. SheetJS numbers its custom formats 56, 60 and 61, and Gnumeric numbers its own 50, 51 and 52.

A built-in index that the workbook does not define with a `FORMAT` record keeps the classification of `calamine`:

- 14-22, 27-36, 45, 47 and 50-58 are dates.
- 46 is a duration.
- Of the built-in date ids, only the Thai ids 71-81 read as numbers from `.xls`.

The text of a `FORMAT` record is stored with no checksum and no other copy in the file. A damaged character can turn it into another valid format code, such as `General` into `Gdneral`. The number cells that use the format then read as dates. The reader cannot tell, and it does not refuse the file.

## Formula cells in .xls

Iqleb never reads formula text. A formula cell converts as the result stored beside the formula. The formulas under [Formulas that cannot be parsed](#formulas-that-cannot-be-parsed) therefore convert too. A record with id `0x0206` or `0x0406` that declares more formula bytes than it holds is refused; see [Alternate `FORMULA` record ids](#alternate-formula-record-ids).

### Long text results

A formula cell in a BIFF8 `.xls` reads its whole stored text result, up to Excel's limit of 32,767 characters. The result is in a `STRING` record, which continues in `CONTINUE` records once it passes 8,221 Latin-1 or 4,110 UTF-16 characters. `calamine` decodes only the first record, so Iqleb restores the rest:

1. After `calamine` reads the selected sheet, Iqleb walks the records of that sheet once more.
2. It decodes each `STRING` record that `CONTINUE` records follow. The flag byte that opens each continuation may switch between 8-bit and UTF-16 storage, and a surrogate pair split between records is rejoined.
3. It replaces the cut text in the cell that the preceding `FORMULA` record names. This also covers shared and array formulas.

Strings that fit one record keep the value from `calamine`, apart from the leading U+FEFF or U+FFFE case in [Text](#text). The decoded text is kept only while its total stays within half of the memory budget that the conversion has left. A malformed record leaves the value from `calamine`. A BIFF5 workbook is not covered.

### Formulas that cannot be parsed

These formula cells convert as their stored result, without a note:

- A BIFF8 formula that holds a string literal with a character outside Latin-1, such as an emoji, CJK, Cyrillic or Greek text: `="😀😀"`, `=LEN("é😀🔴中")`, `=IF(A2>5,"🔴 high","🟢 low")`.
- A BIFF5 or BIFF8 formula whose tokens end too early, so a token needs more bytes than the formula holds.
- A BIFF5 or BIFF8 `FORMULA` record with id `0x0006` whose declared token count passes the end of the record. xlrd reads these files too.

Before `calamine` opens the workbook, Iqleb walks every `FORMULA` record and sizes its tokens. For a formula in the list above, it stages a copy in which the token count of that formula is zero. The cached result and any `STRING` record that follows are untouched.

The walk has these limits:

- A wide string literal is found by its flag byte of 1, and only in a BIFF8 workbook. A literal stored as Latin-1, a formula whose tokens Iqleb cannot size, and a record that `CONTINUE` records extend keep their bytes.
- A token that `calamine` does not know ends the walk without a change.
- A truncated operand is not detected in a record other than `FORMULA`, that is, in a `SHRFMLA`, `ARRAY` or `NAME` record.
- A `FORMULA` record shorter than 22 bytes is handled as [short `FORMULA` records](#short-formula-records) describes.
- The same passes cover a workbook whose first `BOF` record carries an Excel 2.x to 4.x version; see [Excel 2.x to 4.x records](#excel-2x-to-4x-records).

### Alternate FORMULA record ids

Excel 3 and 4 give the `FORMULA` record the ids `0x0206` and `0x0406`. Some writers emit these ids with the BIFF8 layout, as in the Apache POI file `WrongFormulaRecordType.xls`. In a BIFF8 or BIFF5 `.xls`, a formula cell with either id converts as the result stored beside it, like one with id `0x0006`.

`calamine` skips a record with either id, which would lose the cell, and a row that holds only such cells, without a note. Iqleb stages a copy in which the high byte of the id is zero, so the record reads as `0x0006`. The other passes accept the same three ids: long formula strings, 1904 dates, wide literals and the allocation pre-flight.

In a BIFF5 or BIFF8 workbook, a record with id `0x0206` or `0x0406` that declares more formula bytes than it holds is refused as `invalid-data`, never dropped. The message names the record id and its offset in the workbook stream. A record of either id that is shorter than 22 bytes follows [short `FORMULA` records](#short-formula-records).

The Excel 2-style cell ids `0x0001` to `0x0005`, `0x0007` and `0x007E` inside a BIFF8 workbook are ignored. Excel and xlrd do not treat them as cells, and LibreOffice reads part of them garbled.

## Repaired records in .xls

An `.xls` can hold records that `calamine` cannot read while the values are stored in the file. Iqleb repairs these records in a private copy of the workbook.

The rule is to repair only what xlrd also reads and to refuse the rest by name. It applies to the records that Iqleb reads, which are `FORMULA` results and cell records, and it also keeps the refusal of the cut records in [`NAME` records](#name-records). The refusal is chosen from the record bytes, never from the panic text of `calamine`. The comparisons with xlrd for short `FORMULA` records, `NAME` records, Excel 2.x to 4.x records and short globals records are with xlrd 2.0.2.

### Short FORMULA records

`calamine` returns an error for a `FORMULA` record of fewer than 20 bytes. xlrd reads one of 16 bytes or more and fails on a shorter one. In a BIFF5 or BIFF8 `.xls`, Iqleb rewrites a `FORMULA` record of 16 to 21 bytes (id `0x0006`, `0x0206` or `0x0406`) in place as the cell that its stored result describes. No formula text is involved. The cached value and the row, column and format of the cell stay the same.

| Stored result | Rewritten as |
|---|---|
| Number | A `NUMBER` record |
| Boolean or error code | A `BOOLERR` record |
| Empty text | An empty `LABEL` record |
| Text, in the `STRING` record that follows | One skipped record and one `LABEL` record that carries the bytes of the `STRING` record in place, with any `CONTINUE` records after it. The cell keeps its position and its whole text |
| A result type that `calamine` does not know | Not rewritten; the workbook is refused as [undecodable](#workbooks-that-cannot-be-decoded) |

Between the `FORMULA` record and its `STRING` record there may be exactly one record of id `0x0221` (`ARRAY`), `0x0021`, `0x04BC` (`SHRFMLA`), `0x0236` (`TABLEOP`), `0x0037` or `0x0036`. These are the six ids that xlrd skips there. These shapes are refused by name, because xlrd fails on them with `Expected STRING record` or `Expected SHRFMLA, ARRAY, TABLEOP* or STRING record`:

- two such records in a row: `ARRAY` and `ARRAY`, `SHRFMLA` and `ARRAY`, or `TABLEOP` and `TABLEOP`;
- a `TABLE` record (`0x0237`);
- another `FORMULA`, `NUMBER` or `LABEL` record.

The refusals are `invalid-data`. The message names the `FORMULA` record, its id, its offset in the workbook stream and its length, for example `the FORMULA record with id 0x0006 at offset 57 of the workbook stream is 15 bytes long, shorter than the 16 bytes that hold a formula cell's position, format and cached result`. They cover:

- a `FORMULA` record of fewer than 16 bytes;
- a text result that no `STRING` record follows;
- a `STRING` record too long to become a `LABEL` record, which is one whose length plus 6 bytes is above 65,535.

xlrd cannot read these files either. Only a record inside a sheet that `calamine` reads is refused this way.

A formula result that is an error code `calamine` does not know, such as 0xFF, is refused as [undecodable](#workbooks-that-cannot-be-decoded), whether the `FORMULA` record is short or full length. xlrd reads the code as an error cell.

### Which sheets are repaired

Iqleb reads the cells that the `BOUNDSHEET` records point at as `calamine` does, from the first record of each sheet to the `EOF` that closes it. A `BOF` after the first one opens a nested substream, such as a chart or a macro sheet. `calamine` skips the records of a nested substream up to its own `EOF`, and so does Iqleb.

- Records after the first `EOF` of the workbook globals, and `FORMULA` records outside every listed sheet, are not read by `calamine`. This repair leaves them alone.
- A globals substream with no `EOF` record is read to the first `EOF` after it, as in `calamine`.
- The sheet offsets are sorted, and repeated ones count once. Two sheets listed at the same offset are two sheets with the same cells, as in `calamine` and xlrd.
- A sheet can start before the end of the records already read, at a place that is not the start of one of those records. This happens when a record of an earlier sheet holds a whole sheet, or when a damaged record length of one sheet runs over the next one. `calamine` reads such a sheet from its own offset. Iqleb does not repair its records, because rewriting the records of one sheet in place would change the bytes that another sheet reads. Iqleb does not refuse the workbook for such a sheet either, unless the sheets overlap by more than the [container checks](#container-checks-for-xls) allow.

The repairs are counted against the memory budget of the conversion before they are stored, at 16 bytes per byte changed and at most 14 bytes changed per record. A workbook with millions of short records is refused with the same `needs-memory` message as other oversized inputs, instead of using many times its own size.

### NAME records

Iqleb never reads defined names. `calamine` uses them only to print formula text and in its metadata, but it returns an error for a `NAME` record it cannot parse. In a BIFF5 or BIFF8 `.xls`, Iqleb skips or refuses such a record. It skips one by giving it an id that `calamine` ignores.

| `NAME` record (id `0x0018`) | xlrd | Iqleb |
|---|---|---|
| A formula byte count above the record | Fails: `IndexError` on BIFF8, `FormulaError` on BIFF5 | Skips the record |
| A BIFF8 name whose character count passes the record | Reads the file | Skips the record |
| A `PtgAreaErr3d` or `PtgRefErr3d` formula shorter than 3 bytes (BIFF8) or 13 bytes (BIFF5) | Reads the file | Skips the record |
| Fewer than 14 bytes, in the workbook globals | Fails | Refuses the file as `invalid-data` |
| A `PtgRef3d` formula shorter than 7 bytes (BIFF8) or 18 bytes (BIFF5), or a `PtgArea3d` formula shorter than 11 bytes (BIFF8) or 21 bytes (BIFF5) | Fails on BIFF8. Reads the BIFF5 test file only because its record starts the formula at a different offset | Refuses the file as `invalid-data` |

Skipping a record changes no cell value. A formula that names a skipped name gets `#REF!` text, which Iqleb does not read.

The refusal names the `NAME` record, its id `0x0018`, its offset and its length, for example `the NAME record with id 0x0018 at offset 20 of the workbook stream is 13 bytes long, shorter than the 14 bytes of a defined name's fixed fields`.

The two groups differ for this reason:

- An oversized formula byte count neither refuses the workbook nor changes a converted byte. The record itself is complete, so `calamine` can be steered past it, and the cached values are untouched. Because a `NAME` record is never read, the rule to repair only what xlrd reads does not apply to this case.
- In the refused records, the record itself is cut short. `calamine` returns an error for them, and xlrd fails on them too, except for the BIFF5 test file in the table, so the rule to repair only what xlrd also reads keeps the refusal. LibreOffice 24.2 opens these files and shows the other cells. The reason for the refusal is the reader, not the cells: converting them as LibreOffice does would need a repair of the truncated record in the staged copy, which Iqleb does not do.

### Excel 2.x to 4.x records

`calamine` takes the layout of a workbook from `BOF` records with id `0x0809` only. Iqleb takes it in the same way for a workbook inside a compound file:

| `BOF` record | Layout |
|---|---|
| Id `0x0809`, version `0x0002`, `0x0200`, `0x0007`, `0x0300`, `0x0400` or `0x0500` | BIFF5 |
| Id `0x0809`, version `0x0000`, when the next two bytes hold `0x1000` | BIFF5 |
| Id `0x0809`, any other version | BIFF8 |
| Id `0x0009`, `0x0209` or `0x0409` | BIFF8 |

In these workbooks `calamine` reads only `FORMULA` id `0x0006` and `NAME` id `0x0018`. It ignores the ids `0x0206`, `0x0406` and `0x0218`, and records with these ids never make it panic.

Iqleb treats a workbook as an early one when its first `BOF` has id `0x0009`, `0x0209` or `0x0409`, or has id `0x0809` and version `0x0002`, `0x0200`, `0x0007`, `0x0300` or `0x0400`. In an early workbook:

- A `FORMULA` record with id `0x0206` or `0x0406` is staged with the high byte of the id zeroed, so its cell is read like one with id `0x0006`. xlrd reads all three ids.
- A `FORMULA` record of 16 to 21 bytes is repaired. One shorter than 16 bytes is refused by name with its own id, as xlrd fails on it.
- A `FORMULA` record that declares tokens past its end keeps its stored result and is not refused, whichever of the three ids it has.
- The length rule for `DIMENSIONS` records does not apply, so an Excel 2.x sheet extent (8 bytes) or any other length is left as it is.

The versions `0x0003` and `0x0004` under id `0x0809`, which xlrd does not open, keep the BIFF8 layout. The ids `0x0206` and `0x0406` stay ignored there, but the rules for short `FORMULA` records and for tokens past the end of the record apply to id `0x0006`.

A `NAME` record that `calamine` cannot parse is skipped in the copy, without a note, when the first `BOF` has any id and version other than id `0x0809` with version `0x0500` or `0x0600`. This covers a record under 14 bytes, a cut 3-D reference, and a formula or name length past the record. It is never refused, because xlrd ignores `NAME` records before Excel 5/95 and Iqleb never reads them. `calamine` reads the formula right after the name, not from the end of the record. Only a first `BOF` with id `0x0809` and version `0x0500` or `0x0600` leads to the refusals in [`NAME` records](#name-records).

### DIMENSIONS records

In a BIFF5 or BIFF8 workbook, the length of a `DIMENSIONS` record decides what happens:

| Length | Result |
|---|---|
| 10 or 14 bytes | Read |
| Longer than 14 bytes, because a writer padded it, as in `61045_govdocs1_626534.xls` of govdocs1 | Staged with its id zeroed. The sheet converts as it does with the 14-byte record, because `calamine` reads the record only to reserve memory and takes the extent of the sheet from its cells |
| Any other length | Refused as `invalid-data`, naming the offset of the record |

### FORMAT records

`calamine` 0.40.0 reads a `FORMAT` record at any index. Iqleb also moves a `FORMAT` record whose index is not 5-8, 23-26, 41-44, 63-66 or 164-382, and every cell format that names it, to the lowest index in 164-382 that the workbook does not use. The move is made in the same temporary copy as the surrogate-pair and code-page rewrites.

One rewrite covers both versions. A BIFF5 `FORMAT` record stores its text as a byte string and a BIFF5 cell format is shorter, but both keep the index in the same place.

These files go to `calamine` without this change:

- a workbook with two `FORMAT` records for one index;
- a workbook with a truncated cell-format record;
- a workbook with no free index in 164-382, whose dates read as dates too, because `calamine` reads the record whatever its index;
- an Excel 4 or earlier workbook;
- a compound file that Iqleb cannot parse.

### Records that are not repaired

A `LABEL`, `STRING`, `NUMBER`, `BOOLERR` or `LABELSST` record that is cut short is not repaired. `calamine` refuses it without a panic, and the file is refused as [undecodable](#workbooks-that-cannot-be-decoded). The records in [Short globals records](#short-globals-records) are refused by name.

## The workbook stream of an .xls

An `.xls` is a compound file, and its workbook is one stream in it. Iqleb finds the stream whatever the letter case of its name, `Workbook` first and then `Book`, as Excel, xlrd and LibreOffice do:

- `WorkBook`, `WORKBOOK` and `workbook` read as the BIFF8 stream, and `BOOK` and `book` as the BIFF5 stream.
- A compound file that holds both a BIFF5 `Book` stream and a BIFF8 stream with a differently cased name reads the BIFF8 stream. An Excel 97 file saved for compatibility with Excel 5.0/95 can hold both.
- When both `Workbook` and a casing variant such as `WorkBook` are present, the exact name wins.
- The workbook stream is the entry of that name that is a child of the root entry. A stream of the same name inside a sub-storage, as an embedded Excel object stores one, is never read, whatever the order of the directory array. A compound file whose only `Workbook` or `Book` stream is nested is refused as having no workbook stream.
- A directory that links no children under its storages has no nested entries, so its streams are read by name.

There is no fallback from the chosen stream to another one. A chosen stream whose chain Iqleb cannot follow is refused with `its workbook stream chain cannot be followed` before `calamine` opens the file.

### Name length of the directory entry

A root stream is refused when its stored name reads `Workbook` or `Book` (in any letter case, up to its first NUL) but its declared name length makes it a different name. The detail tag is `workbook-damaged`, and the message is `its directory entry for the workbook stream declares a name length that does not match its name`. Otherwise the library that opens the workbook after the checks of Iqleb would find the stream by another rule and could read a text cell differently. A length that yields the right name is accepted.

An odd length is refused with the same message. The `cfb` crate, with which `calamine` opens compound files since 0.39.0, refuses a file in which any directory entry declares an odd name length or one over 64 bytes.

### How calamine is led to the same stream

The checks of Iqleb, the allocation pre-flight and `calamine` must all read the same stream. In the copy that `calamine` receives, Iqleb therefore changes the directory:

- It renames the chosen entry to the exact name.
- It renames every other directory entry, root child or not, whose name reads `Workbook` or `Book` in any letter case. The name counts when it reads so through its declared length, or when it reads so from the whole 64-byte name field. That field is decoded as UTF-16LE, or as UTF-8, UTF-16BE or UTF-16LE when it starts with that byte-order mark, and it is cut at the first NUL whatever the declared length says.
- It makes the chosen stream the only child of the root entry when the directory tree does not reach that stream from the root entry, or when the tree loops. Otherwise the `cfb` crate would miss the stream or refuse the file.

`calamine` tries `Book` when it cannot read `Workbook`. With every other entry renamed, that attempt finds no stream or finds the chosen `Book` itself.

## Cell records of an .xlsb

Producers such as SheetJS write most `.xlsb` cells as short records: `BrtShortBlank`, `BrtShortRk`, `BrtShortError`, `BrtShortBool`, `BrtShortReal`, `BrtShortSt` and `BrtShortIsst`. A short record carries no column. Its cell is in the column after the previous cell of its row, and the first cell of a row is in column A. LibreOffice differs for a short record that is the first cell of a row; no known producer writes one.

An error cell whose code is unknown, such as `#SPILL!` or `#7997!`, reads as null like any other error.

A whole-number date or `[h]:mm:ss` duration reads as a date or duration, in the 1900 and the 1904 date system, as it does in `.xlsx`. A number with no date format reads as the same number.

### Rewritten parts

Before it opens a workbook, Iqleb scans every worksheet part. A part that holds one of these records is rewritten into a temporary copy of the workbook:

| Record | Rewritten as |
|---|---|
| A short record | The equivalent full cell record, with the column made explicit and the style index kept, so a date written as a short real reads as a date |
| `BrtFmlaError`, `BrtCellRString` | The equivalent full cell record, with the style index kept |
| A whole-number `BrtCellRk` or `BrtShortRk` cell with a date, time or duration number format | A `BrtCellReal` cell with the same value and style index |
| An error cell with an unknown code | An error cell with a known code |
| A real cell that holds 0 in a 1904 workbook, with a date format that has no time | A cell that reads as `1904-01-01` |

A workbook without these records is opened as it is.

A whole-number RK cell is an RK integer without the divide-by-100 flag. SheetJS writes `BrtShortRk` for every whole number from -1000 to 1000 that is not the first cell of its row. The rewrite of an RK cell depends on its style:

- The date, time and duration formats are the built-in formats and the custom `BrtFmt` codes of `xl/styles.bin`. A custom code is classified by a rule that follows `calamine` and differs from the `.xlsx` rule for a few exotic codes, such as `[mmm]` or `A/P0`.
- A `BrtCellRk` cell with any other style is left as it is, so a workbook of ordinary numbers in full cell records is opened in place.
- An RK float and an RK with the divide-by-100 flag keep their number form. `calamine` applies the format to them.

The scan covers the `.bin` parts under `xl/worksheets/`, except those whose file name starts with `binaryindex`. It also covers the parts that the workbook relationships name in the folders `worksheets`, `macrosheets`, `dialogsheets` and `chartsheets`. Only these parts are rewritten.

### Damaged worksheet parts

The scan counts rows and cells from the start of the sheet data, as `calamine` reads them. These faults mark one part as damaged. That sheet fails as [undecodable](#workbooks-that-cannot-be-decoded), and the other sheets convert:

- a full cell record smaller than the fixed size of its kind;
- a row or dimension record that is too short;
- a text cell whose length runs past its record;
- a part that holds more than one sheet-data block.

These faults refuse the whole workbook as undecodable, so that no cell is dropped: a short cell record smaller than the fixed size of its kind, a cell record larger than 1,048,576 bytes, and a record that the end of the part cuts short before the sheet data ends.

## Workbooks that cannot be decoded

A damaged `.xls` or `.xlsb` workbook that `calamine` cannot read, while it opens the workbook or reads a sheet, is refused as `invalid-data` with the detail tag `excel-undecodable`. The message is `'<file>' isn't valid — expected XLS: the Excel reader could not decode this file; it is probably damaged`, with `expected XLSB` for `.xlsb`. Examples are a compound file whose stream data are damaged and an `.xlsb` with one flipped byte.

- The refusal is the same for `convert`, `inspect` and `--verify`. It is never an internal error.
- It is the same whether the library panics or returns an error. The text of the library is never shown, whether it is panic text or an error such as `Xls error: End of stream`, `Xlsb error: I/O error: ...`, `Cfb error` or `Xlsx error: File not found`.
- An operating-system failure (`(os error N)`) keeps its own `Failed while reading` message.
- In `--sheet all`, when the read of one sheet panics, only that sheet fails and the other sheets convert.
- The desktop app shows the detail in every interface language.
- A truncated file that `calamine` accepts converts.

A panic while an `.xlsx` or `.ods` workbook is read, or after any workbook was read, keeps the internal-error text. A damaged `.xlsx`, `.xlsm` or `.ods` workbook that the reader refuses without panicking is described in [Workbook limits](workbook-limits.md).

## Refused .xls records

### Short globals records

A BIFF5 or BIFF8 `.xls` whose workbook globals hold a record that `calamine` cannot read is refused as `invalid-data`. The message names the record, its id, its offset in the workbook stream and its length. The refusal is chosen from the record bytes, never from the panic text of `calamine`.

| Record | Refused when | xlrd |
|---|---|---|
| `BOUNDSHEET` | It has 0 to 5 bytes: `shorter than the 6 bytes of visibility and sheet type` | Refuses it |
| `BOUNDSHEET` | Its sheet position is past the end of the workbook stream. A position equal to the stream size is not refused, because `calamine` reads an empty sheet there | Refuses it |
| `BOF` | It has 0 or 1 byte, first in the stream or nested in the globals | Refuses the first `BOF`; reads the nested one |
| `CODEPAGE`, `DATEMODE` | It has 0 or 1 byte | Refuses it |
| `EXTERNSHEET` in BIFF8 | It has 0 or 1 byte | Refuses it |
| `SST` or its `CONTINUE` | A string header is cut by the end of the record after its flag byte. The header is the 2-byte count, the flag byte and the 2 or 4 bytes that the flags announce | Reads an `SST` whose first string header is cut |

These cases convert, or are refused differently:

- A BIFF5 `EXTERNSHEET` of 0 or 1 byte converts. `calamine` refuses one since 0.39.0, so Iqleb skips it in the copy. Iqleb does not read the record.
- A string whose header is complete and whose text starts or continues in the next `CONTINUE` record converts.
- A string header cut after its first or second byte is refused as [undecodable](#workbooks-that-cannot-be-decoded).

### Shared strings and sheet names

These refusals have the detail tag `workbook-damaged`. Each prevents a lost cell or a different value.

| Fault | Message |
|---|---|
| A text cell (`LABELSST`) whose shared string index is at or past the number of strings in the shared string table. The cell would be dropped, and in some files its row | `a LABELSST record of sheet 'S' refers to shared string N, but its shared string table holds M` |
| A BIFF8 `.xls` whose shared string table holds a number of strings other than the unique string count in its header. Text cells would convert with different values | `its shared string table declares N unique strings but holds M` |
| A BIFF8 `.xls` whose `BOUNDSHEET` record is not 8 bytes plus the character count of the sheet name times its width (1 or 2 bytes, by the flag byte). The sheet name would be truncated, or a text cell would convert with a different value | `the BOUNDSHEET record at offset N of the workbook stream is L bytes long, but its sheet name of C characters needs E` |

An index that names another string of the table cannot be told from the stored one. The total count in the header of the shared string table, which counts references, is not compared.

## Container checks for .xls

`calamine` sizes its buffers from fields in an `.xls` or `.xlsb`, and it aborts the process when one is absurd. Iqleb checks those fields first, from the bytes of the file, before `calamine` opens the workbook.

An `.xls` that fails a container check is refused with `invalid-data` (`'book.xls' isn't valid — expected XLS: …`). The causes are:

- The compound-file header declares more FAT, mini FAT or DIFAT sectors than the file holds.
- The DIFAT, directory, mini FAT or workbook-stream chain loops.
- A stream is larger than the file.
- The header, DIFAT, FAT, directory, mini FAT or workbook-stream chain cannot be followed to its end inside the file. Examples are a header with nothing after it, a sector cut short by the end of the file, and a chain that revisits a sector, ends early or names a sector beyond the end.
- The chain of the workbook stream runs through the FAT, the DIFAT, the directory, the mini FAT (when a stream uses it) or another stream.
- In a compound file with 4,096-byte sectors, where a stream size is a 64-bit field, a directory entry declares a stream of 4 GiB or more.
- Sheets overlap in the workbook stream so much that reading every listed sheet would cover more than twice the size of the stream plus 64 KiB. The message is `its sheet offsets overlap, so the same records would be read repeatedly`. The refusal keeps the reading time linear. A smaller overlap passes this check, such as two sheets at the same offset; see [Which sheets are repaired](#which-sheets-are-repaired).

The check fails closed. It applies under any workbook name to a file that starts with the compound-file signature, or that holds only the first 4 to 7 bytes of it.

### Short last sector

Apache POI and old Excel store the last sector of a compound file short. Such a file is accepted when the workbook stream, and the mini stream container when the workbook uses it, end inside the bytes of the file. The missing tail of that sector counts as zeros, nothing is added to the file, and the pre-flight sizes its buffers from the real file length.

These shapes are refused:

- a sector that starts at or beyond the end of the file;
- a stream size that needs bytes past the end of the file;
- a short sector in the middle of a chain;
- a short FAT, DIFAT, directory or mini FAT sector.

### Unused mini FAT

A mini FAT sector count or start that no stream uses is not followed and is not a reason to refuse the file. That is the case when the root entry has size 0 and no stream is below the 4,096-byte cutoff, as in `macrodata.xls` of statsmodels, which xlrd and LibreOffice read. `calamine` follows the mini FAT that the header names since 0.39.0, whether or not a stream uses it, and refuses the file when that chain cannot be followed. The copy that Iqleb hands it therefore names no mini FAT when no stream needs one.

A mini FAT that a stream below the cutoff or a non-empty mini stream needs is checked. A count larger than the file holds is refused in either case.

## Limits and memory

`calamine` holds the whole sheet as a dense table, and it holds that table about twice while it converts. Iqleb prices a workbook before `calamine` opens it and compares the price with the memory budget of the conversion; see [conversion memory](parquet-arrow.md#conversion-memory). A workbook that fits converts.

| Limit | Result |
|---|---|
| A `DIMENSIONS` record that declares more than 16,777,216 cells in an `.xls` | Refused with `invalid-data` and the detail tag `excel-sheet-dimensions-damaged` |
| A `DIMENSIONS` record that declares more cells than the memory budget allows | Refused with `needs-memory`, naming the sheet, with the same message as for `.xlsx` |
| The cells of an `.xls` span more than the memory budget allows | Refused with `needs-memory`, naming the sheet, with the same message as for `.xlsx` |
| The worksheet parts of an `.xlsb` need more than the memory budget allows | Refused with `needs-memory`, naming the part, such as `xl/worksheets/sheet1.bin` |
| A cell beyond column 16,384 in an `.xlsb` worksheet part | Refused with `invalid-data`, because such a wide sheet would multiply the per-column buffers of the conversion |
| More than 32,768 `CONTINUE` records after the shared string tables of an `.xls`, counted together | Refused with `invalid-data`, naming the limit |

The `CONTINUE` limit exists because `calamine` takes time proportional to the square of that number to read the table. Excel and LibreOffice write one `CONTINUE` record per 8 KiB of strings. Only a table of roughly 270 MB of text, or one split into thousands of tiny records, reaches the limit. A table near the limit can still be slow to read.

### How a workbook is priced

The workbook stream of an `.xls` is walked once. The span of a sheet is the bounding box of its cells, which `calamine` fills densely. A cell at row 65,535 and column 65,535 of an otherwise tiny sheet is therefore refused. The spans of all sheets are added up, and each sheet name counts once.

| Item | Price |
|---|---|
| A cell of the span in an `.xlsb` | 96 bytes |
| A cell of the span in an `.xls` | 128 bytes |
| Each formula, each text cell, the bytes of the text and each entry of the shared string table in an `.xls` | A charge of its own, on top of the span |
| A cell that a `DIMENSIONS` record declares | 32 bytes, in a check of its own beside the check of the span |
| A cell of an `.xlsx` sheet that [`calamine` reads](workbook-limits.md#how-a-workbook-is-read) | 32 bytes in a first check of the declared and the used range, then 96 bytes for each cell of the span plus a charge for the text |
| The FAT and mini FAT sectors that an `.xls` header makes the library reserve | The sector size for each, read from their own header words |

An `.xlsb` is priced by cell kind:

- every cell of the spanned rectangle at the dense-sheet price;
- a formula cell at the formula price plus its record bytes;
- a text cell by its resolved text, and by the width of the sheet as well when the sheet is wider than one column;
- the shared-string table once.

The text, width and span of every worksheet part of an `.xlsb` are added up and compared with the budget together, once per conversion, not part by part.

### One budget per conversion

An `.xls` or `.xlsb` conversion holds one memory budget. What the pre-flight prices for the workbook and what the `.xls` repair of short records reserves later are added to the same running total. A later stage is compared with what the budget has left, not with the whole budget.

`--sheet all` converts each sheet as its own job, so the total does not span jobs.

## Comparison with LibreOffice

LibreOffice 24.2.7.2 (`soffice --headless --convert-to csv`) was measured on hand-built BIFF5 and BIFF8 workbooks, with one cell per shape beside a `NUMBER` cell and a whole formula cell. xlrd 2.0.2 read the same files. LibreOffice opens every file described here, BIFF5 and BIFF8, and never refuses one.

### FORMULA records

| Shape | LibreOffice | xlrd |
|---|---|---|
| A `FORMULA` record of 16 to 21 bytes with a number, boolean, error, empty text or text result | An empty cell. The text of a `STRING` record after it never appears | The stored number, boolean, error code, empty text or text, with or without a `SHRFMLA` record before the `STRING` record. With an `ARRAY` record there, only when the `ARRAY` record is long enough to unpack: a 12-byte `ARRAY` record fails with `unpack requires a buffer of 14 bytes` |
| A `FORMULA` record of 22 bytes with a token count of zero | An empty cell | |
| A BIFF8 `FORMULA` record of any length from 16 to 22 bytes, with an `ARRAY` record before its `STRING` record | `0` in the first cell of the sheet | For a `FORMULA` record of 16 to 21 bytes, the result in the first row for an `ARRAY` record |

Iqleb keeps the stored value in all of these cases. LibreOffice shows an empty cell in the first two because it computes a formula cell from its tokens and ignores the cached result of a record that holds no tokens.

LibreOffice does not show a `LABEL` record (id `0x0204`) in a BIFF8 sheet, so the first cell of those sheets reads empty there.

### NAME records in LibreOffice

LibreOffice opens every `NAME` shape of the same test files and shows the `NUMBER` cell and the whole formula cell without a change:

- a BIFF8 character count past the record;
- a formula byte count at or past the record;
- a one-byte formula;
- an error-reference token with no operand byte;
- no name text;
- a cut `PtgRefErr3d` or `PtgAreaErr3d`;
- a cut `PtgRef3d` or `PtgArea3d`;
- a record of 0, 3 or 13 bytes.

Iqleb agrees on all of these except the last two, which it refuses by name as [`NAME` records](#name-records) describes. xlrd also fails on a record under 14 bytes. For the cut 3-D reference it fails on BIFF8 and reads the BIFF5 file. The formula in that BIFF5 file starts at a different offset in the record, so the BIFF5 result follows the layout of the test builder.

## Implementation

Iqleb pins `calamine` 0.40. Some steps on this page guard against the behavior of earlier versions and are kept with the pinned one:

| Step | Behavior of `calamine` |
|---|---|
| [Wide string literals](#formulas-that-cannot-be-parsed) | 0.36.1 skips a literal stored as UTF-16 behind a flag byte of 1 by its character count instead of twice that count. It misreads the rest of the formula and can panic. 0.40.0 counts it correctly |
| [Tokens that end too early](#formulas-that-cannot-be-parsed) | 0.36.1 panics. It sizes a string literal as if a flag byte followed its length, which a BIFF5 workbook does not store, so it swallows the next token and reads what is left as a token with too few operand bytes. 0.40.0 sizes the BIFF5 literal correctly and reports an error for the text of a truncated formula |
| [A token count past the record](#formulas-that-cannot-be-parsed) | 0.40.0 reports an error for the text of that formula and does not panic |
| [`FORMAT` records](#format-records) | 0.36.1 ignores a `FORMAT` record whose index is not 5-8, 23-26, 41-44, 63-66 or 164-382 and classifies the index from its built-in table, so a date reads as a serial number such as `45306`. Versions from 0.39.0 read the record at any index |
| [Double-byte code pages](#code-pages-in-xls) | 0.36.1 cannot read multi-byte text. 0.40.0 passes the bytes to its decoder |
| [Stream names](#how-calamine-is-led-to-the-same-stream) | 0.36.1 matches names case-sensitively and reads the older `Book` stream, with text outside Windows-1252 turned into `?` or C1 control characters. 0.38.0 ignores case, decodes the whole 64-byte name field, ignores the entry type and the tree, and takes the first match in directory order. From 0.39.0 the `cfb` crate looks the stream up among the children of the root through the directory tree, without regard to case |
| [Short `.xlsb` records](#rewritten-parts) | Earlier versions skip these records, and they return a whole-number RK cell as a plain integer without consulting its number format. 0.40.0 reads the records and applies the format |

The walk over formula tokens uses the token sizes of `calamine` for `PtgExp`, `PtgRef`, `PtgArea`, `PtgName`, `PtgFunc`, `PtgFuncVar`, strings, numbers, attributes, arrays and the 3-D references. It sizes a string literal with a flag byte in BIFF5 and BIFF8 workbooks alike, as `calamine` 0.36.1 does. The `calamine` test file `ptgexp-truncated-operand.xls` has a shared-formula `PtgExp` with too few operand bytes. xlrd and LibreOffice read its 24 rows.

### Compound-file advisory RUSTSEC-2026-0436

`calamine` 0.37.0 panics on a compound file whose last directory chunk is shorter than 128 bytes. It also allocates without bound on a DIFAT chain that names itself: a 512-byte file asks for gigabytes. `calamine` 0.38.0 fixes both.

- Only the `.xls` reader opens a compound file. `.xlsx`, `.xlsb` and `.ods` are read as ZIP packages, and Iqleb never calls the VBA extraction of `calamine`.
- An `.xls` reaches `calamine` only after the [container checks](#container-checks-for-xls) have followed the header, DIFAT, FAT and directory chains from the bytes of the file. A looping DIFAT or a short directory sector is refused with `invalid-data` before `calamine` runs.
- Panic containment around `calamine` turns any remaining panic into `excel-undecodable`.

`core/tests/calamine_cfb_advisory.rs` feeds both crafted inputs to `calamine` directly, which fails on 0.37.0 and passes on 0.38.0. It also feeds them through `convert` under the names `.xls`, `.xlsb` and `.xlsx`, where they are refused on both versions.

### Tests and probes

- `core/tests/xls_short_records.rs` holds the builders of the workbooks in [Comparison with LibreOffice](#comparison-with-libreoffice).
- `a_name_record_declaring_more_formula_bytes_than_it_holds_keeps_the_cached_values` (`core/tests/xls_formula_overrun.rs`) and `a_name_record_that_calamine_cannot_parse_keeps_the_cached_values` (`core/tests/xls_short_records.rs`) pin the conversion of a `NAME` record with a byte count of 0xFFFF in BIFF5 and BIFF8, so a later refusal is a deliberate edit.
- The memory tests build their hostile workbooks from seeded generators named for the reader (`xls_reader_seeded`, `xlsb_reader_seeded`) and compare the charged figure at N and at 8N. `xlsb_reader_peak` measures the heap peak of the largest workbook that converts.

Two randomized probes cover the record repairs:

- A probe of 25,000 hand-built BIFF5 and BIFF8 workbooks, with `FORMULA`, `NAME`, `SHRFMLA`, `ARRAY`, `STRING` and `LABEL` records of every length from 0 to 40, ends in no panic.
- A probe of 140,000 hand-built workbooks with early or unusual `BOF` records runs seeds 1 to 1,000 for each of 140 families: `BOF` ids `0x0809`, `0x0009`, `0x0209` and `0x0409`, versions `0x0002`, `0x0200`, `0x0003`, `0x0300`, `0x0004`, `0x0400` and `0x0007`, `FORMULA` ids `0x0006`, `0x0206` and `0x0406`, and `NAME` ids `0x0018` and `0x0218`, with short, oversized-count and truncated records. 116,743 workbooks convert, 23,257 are refused by name, and none panics or is refused as probably damaged. Without the repairs for early versions, seeds 1 to 100 of the same families (14,000 workbooks) panic at 25 `calamine` sites, and 4,063 are refused as probably damaged.
