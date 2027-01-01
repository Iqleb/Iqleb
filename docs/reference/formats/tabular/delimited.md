# Delimited text and header rows

This page describes how Iqleb reads and writes delimited text (`.csv`, `.tsv`, `.psv` and `.txt`), and how it takes column names from a header row. It is for users who need the exact reading rules, and for contributors who change the reader or the writer.

| To find | Read |
|---|---|
| How column names are chosen | [Header rows](#header-rows) |
| Delimiters, encodings, types, number and date rules | [Sniffing and schema inference](#sniffing-and-schema-inference) |
| Quotes, escapes, comments and ragged rows | [Quoting & parallel scanning](#quoting--parallel-scanning) |
| Files with titles, footers, blank lines or other irregular shapes | [Messy file shapes](#messy-file-shapes) |
| What the writer puts in a text file | [Writing delimited text](#writing-delimited-text) |
| Which spellings change on the way to Parquet and back | [Round trip: CSV to Parquet and back](#round-trip-csv-to-parquet-and-back) |
| Column limits and memory | [Limits and memory](#limits-and-memory) |

## Header rows

CSV, TSV, PSV and TXT files take their column names from a header row. So do XLSX, XLSM, XLS, XLSB and ODS sheets.

A header cell that is empty or holds only whitespace is named `column_N` from its position, counting from 1. `--no-header` gives the same names to every column of a delimited file. The rule is the same for a delimited file and a workbook:

| Header | Column names |
|---|---|
| `,,sales`, which pandas writes for an unnamed two-level index | `column_1`, `column_2`, `sales` |
| `name,,,total` | `name`, `column_2`, `column_3`, `total` |

Column names must be unique. A header that repeats a name is refused with `duplicate-column`. This includes a generated name that repeats a written one, as in `column_2,,x`.

Iqleb never renames or suffixes a repeated name for any format, and has no option for it.

### Formats without a header row

A Parquet, Arrow IPC or ORC file has no header row, so its column names come from the file's schema. A schema that repeats a name is refused with the same `duplicate-column` kind. The message says that the name appears twice in the Parquet, Arrow or ORC schema, and asks for a rename in the program that wrote the file.

An Avro record schema cannot repeat a field name. The Avro reader refuses such a file as not a valid Avro container.

### Blank column names in an output

A Parquet, Arrow IPC, Avro, ORC or JSON table can have a column whose name is empty or only whitespace. In a `.csv`, `.tsv`, `.psv` or delimited `.txt` file written with a header row, or in `.xlsx` or `.ods`, that column reads back as `column_N` from its position. Beside a column literally named `column_N`, the written file would be refused with `duplicate-column`, and `--verify` would fail a correct conversion. The writer therefore renames the blank column when the two names collide:

- The column gets the first name `column_K` that no column of the table already has. K counts up from N+1 and skips the names that other unnamed columns read back as.
- One note, of structured kind `blankHeaderRenamed`, lists each renamed column and the name it was given. `count` holds their number and `columns` the new names.

For example, a table of `column_2`, an empty name and `x` is written with the header `column_2,column_3,x`.

The writer leaves these names as they are:

- A name that only resembles `column_N`. The check is exact and case-sensitive, so `COLUMN_2`, `column_02` and `column_2 ` (with a trailing space) do not collide.
- A blank name that collides with nothing, which is written empty.
- Every table written with `--output-no-header`.
- The empty name in JSON, JSONL, Parquet and Arrow, which keep it.

A table without a collision is written without any change. A file that repeats a name is refused on input, so at most one empty name reaches a writer, plus any number of whitespace-only names.

## Sniffing and schema inference

This section covers how Iqleb finds the delimiter, the encoding and the column types of a delimited file:

- Delimiter: [`.csv`, `.tsv` and `.psv`](#delimiter-of-csv-tsv-and-psv-files), [`.txt`](#delimiter-of-txt-files), [table or prose](#txt-files-table-or-plain-text-document), [the `sep=` line](#the-sep-line)
- Encoding: [input encoding](#input-encoding), [detected code page](#detected-code-page), [what the desktop app reads with](#what-the-desktop-app-reads-with)
- Types: [type inference](#type-inference), [numbers](#numbers), [padded codes](#padded-codes), [padding around numbers](#padding-around-numbers), [dates and timestamps](#dates-and-timestamps), [booleans](#booleans), [missing-value markers](#missing-value-markers), [column widening](#column-widening), [declared column types](#declared-column-types)

The quote character is `"` unless `--quote` sets another. It is never detected.

### Delimiter of `.csv`, `.tsv` and `.psv` files

The extension sets the default field delimiter: comma for `.csv`, tab for `.tsv` and pipe for `.psv`. The file is read with that delimiter unless its first records say otherwise.

Iqleb looks for the candidates comma, tab, semicolon and pipe in the first 10 non-blank records, with the [sniffing rules](#sniffing-rules) below. The extension's delimiter wins whenever it appears in every one of those records. When it is missing from at least one of them while another candidate appears in all of them, the file is read with that candidate, or with the most frequent one if several qualify.

Examples:

- A semicolon-delimited `.csv` saved by a spreadsheet in a decimal-comma locale is read with the semicolon.
- A comma file whose text cells hold semicolons keeps the comma, because the comma is in every record.
- A one-column `.csv` whose every line holds the same other candidate, such as `Smith; John`, is split on it. Pass `--delimiter ','` to keep one column.

When another delimiter is used, `convert` and `inspect` print a note that names it and the `--delimiter` value that restores the extension's split:

`note: 'export.csv' is read with ';' as its delimiter, because ';' recurs in its first lines where ',', the default for its extension, does not — pass --delimiter ',' to split it on ',' instead.`

With `convert --json` the note is also the first entry of the result's `notes`.

Detection and the note are off in these cases:

- `--delimiter` is given.
- The file has a [`sep=` first line](#the-sep-line).
- Standard input is read with `--from csv`, `--from tsv` or `--from psv`. It keeps the named format's delimiter. When detection would have chosen another delimiter, Iqleb prints a warning that names the `--delimiter` value to pass instead.

If the first records cannot be read for the sniff, the extension's delimiter is used and the reader reports the problem.

On the command line the sequential reader, the parallel reader for files of 8 MiB and more, and `inspect` read with the same detected delimiter. `inspect --json` reports the delimiter in use as `delimiter`.

#### Detection in the desktop app and the Explorer menu

The engine detects a delimiter only when its caller sets `CsvOptions::detect_delimiter`, which the command line and the desktop app do. The desktop preview, a single conversion, a batch and the Explorer menu therefore read such a file with the same columns as `iqleb convert`.

- When the desktop app can read the file, a notice names the delimiter it was read with, and its button sets the extension's one as the "Separator".
- A desktop batch shows the advice on the file's row, whether the file converted or failed.
- The Explorer menu cannot set a delimiter. It adds the advice to its [notification](../../../platform/windows-context-menu.md#notifications), with the extension's delimiter to set in "Inspect" after opening the file in Iqleb.
- Setting the extension's delimiter in "Inspect", or in "Settings for this folder", turns detection and the advice off.

#### Why these four candidates

Comma, tab, semicolon and pipe are the separators that the common spreadsheet, database and statistics exports write by default:

- Excel and LibreOffice write a comma, or a semicolon where the decimal mark is a comma.
- "Text" exports use a tab.
- Mainframe and database dumps use a pipe.

Caret, tilde and colon appear as separators only by explicit choice and are common inside text cells. A file that uses one is read with `--delimiter`.

### Delimiter of `.txt` files

A `.txt` has no default delimiter and is sniffed among the same four candidates.

#### Sniffing rules

- Iqleb reads the first 10 non-blank records, from at most the first MiB of the file.
- A candidate qualifies when it appears outside quotes in every one of those records.
- The most frequent qualifying candidate wins. A tie goes to the earlier one in the order comma, tab, semicolon, pipe.
- A record ends at a line feed, CRLF or a lone carriage return, as the reader ends it. A CR-only file is therefore judged like the same text with LF endings.
- The line breaks of a quoted field stay inside its record.
- Lines that start with the `--comment` character are skipped.

Passing `--delimiter` turns the sniff and the not-tabular warning off.

#### The not-tabular warning

A delimited `.txt` file that does not look tabular draws a warning. `inspect` prints it before reading too.

- `convert` prints it on the command line. With `convert --json` it is also the first entry of the result's `notes`.
- The desktop app shows it before converting the file on its own, and on the file's row in a batch.
- The Explorer menu refuses the file.

#### A delimiter that does not recur

When no `--delimiter` is given and no candidate recurs in the first lines, a later line with a comma where the first line has none is refused. The message names the line and the field counts and suggests `--delimiter`, without the parser's `Csv error:` prefix. This is the case that draws the not-tabular warning, for a file or for standard input with or without `--from txt`.

An explicit `--delimiter` gives the ordinary ragged-row sentence: `line 2 has 2 fields where 1 expected; every row must have as many fields as the first row, so remove the extra values from line 2, or put double quotes around a value that holds the delimiter`.

### `.txt` files: table or plain-text document

The target selects the reader of a `.txt` file:

| Command | How the `.txt` is read |
|---|---|
| `convert` to a tabular target (`--to parquet`, `csv`, `jsonl`, `xlsx`, or an `-o` path with a tabular extension) | As delimited text. A single-column list converts, with the not-tabular warning |
| `convert` to a document target (`--to docx`, `markdown`, `html`, `epub` or `odt`, or an `-o` path with that extension) | As a plain-text document, whatever the sniff finds |
| `convert` without `--to`, and without an `-o` extension that sets the target | As delimited text when a candidate qualifies, written as Parquet. As a plain-text document when no candidate qualifies, written as DOCX |
| `inspect` | By its content, as described below |

The sniff decides only for a tabular target, for `convert` without a target and for `inspect`. For a document target, a short prose note with a comma on every line converts, and a CSV saved as `.txt` is read as the prose it contains. A `.txt` with no qualifying candidate is detected as a plain-text document (`Family::Document`) for the document targets `.docx`, `.md`, `.html`, `.epub` and `.odt`.

An explicit `.csv`, `.tsv` or `.psv` extension, `--from csv` or `--delimiter` is never overridden, and is refused for a document target. Markdown is the exception: a `.csv`, `.tsv` or `.psv` file, or input read with `--from csv`, converts to a [Markdown table](markdown-tables.md), with or without `--delimiter`. A `.txt` read with `--delimiter` stays refused for Markdown.

`inspect` has no target. When no candidate qualifies, it reports one of two results:

- A single-column table, with the not-tabular warning, when none of the first 10 non-blank lines has white space or one of the four candidates outside double quotes. Comment lines are skipped, and the limit of the first MiB applies. A one-word file, ids, numbers and dates are lists.
- A plain-text document otherwise. `Dear team` is one.

When no candidate qualifies, pass `--delimiter` to read the file as a table with another delimiter, for example `--delimiter '|'`.

### The `sep=` line

A first line that is `sep=` followed by exactly one ASCII character, after any byte order mark, is an Excel delimiter directive. It is skipped, and the next line is the header. Its character is the field delimiter in a `.csv`, `.tsv`, `.psv` or `.txt` file, without sniffing and without the delimiter warning. It does not apply to a `.txt` read with `--fixed-widths`.

An explicit delimiter setting still wins, and the line is skipped either way.

The first line is read as data when it has:

- more than one character after `sep=`;
- no line break after the character;
- a quote or a line break as the character.

### Input encoding

Delimited input without a declared encoding is read as UTF-8, except in the cases that the table below lists. `--input-encoding` on `convert` and `inspect`, and the "Text encoding" choice in the desktop app, accept the same 28 encodings: `utf-8`, `utf-16le`, `utf-16be`, `windows-1252`, and the other code pages that the [command-line reference](../../cli.md) lists. Latin-1 is not treated as Windows-1252.

| File without a declared encoding | Result |
|---|---|
| Starts with a UTF-8 byte order mark | Read as UTF-8; the mark is stripped |
| Starts with a UTF-16LE or UTF-16BE byte order mark, as in Excel's "Unicode Text" export | Read as that encoding |
| Starts with a UTF-32 byte order mark | Refused; the message names the encoding and the line, and advises re-saving the file as UTF-8 |
| Looks like UTF-16 without a mark | Refused, see [UTF-16 without a byte order mark](#utf-16-without-a-byte-order-mark) |
| Holds bytes that are not valid UTF-8 | Read with a [detected code page](#detected-code-page) when the bytes show which, otherwise [refused](#bytes-that-are-not-valid-utf-8) |

JSON, JSONL, and the binary and workbook formats ignore the setting. They still require UTF-8 where they read text. The JSON and JSONL refusal (`detailTag` `not-utf8`) only advises re-saving.

#### What the encoding applies to

The encoding is decoded to text before the `sep=` line, delimiter sniffing, previews, type inference, and the text-first and declared-type readers. Every one of them sees the same decoded fields. Quoting, delimiters and line breaks work as in UTF-8.

Decoding is a bounded stream that runs after decompression. Compressed delimited inputs, batch and fan-out conversions, and standard input (`--from csv --input-encoding utf-16le`) therefore behave the same. The decompression ceiling, cancellation and the handling of non-seekable input are the same as for UTF-8 input.

A file that needs decoding is read on one thread instead of the parallel range scan, which depends on UTF-8 byte offsets.

Outputs keep their documented encoding. The delimited writers emit UTF-8, so the source's encoding is not preserved, only its characters.

#### Byte order marks

- A UTF-8 byte order mark is stripped only at the start of the file. A U+FEFF anywhere else is data and stays in the cell, such as the start of a cell in a file made by joining two exports that each begin with one. This holds whether the sequential or the parallel reader reads the file, and wherever a parallel chunk begins.
- A file that starts with the mark twice, in UTF-8 or UTF-16, loses one and keeps the second in the first header name (`U+FEFF a`, as `--no-header` shows it in the first data cell). A third is kept as well.
- UTF-32 is refused.

#### UTF-16 without a byte order mark

A file with no byte order mark is refused when its first 1,024 bytes have the NUL pattern of UTF-16. The file must hold at least two NUL bytes there, all at odd offsets (UTF-16LE) or all at even offsets (UTF-16BE), and one of these must hold:

- The NUL bytes make up at least a quarter of the first 1,024 bytes.
- At least three quarters of the bytes at those offsets are control bytes other than tab, line breaks, vertical tab and form feed.

The refusal has `errorKind` `invalid-data` and `errorFields.detailTag` `not-utf8`. It names the encoding and `--input-encoding utf-16le` or `utf-16be`. The pattern is ASCII text, or text of a script such as Cyrillic, Greek, Hebrew or Arabic, written as UTF-16. It would otherwise convert into cells full of control characters.

The check applies to a file with no declaration, and with the same advice to one declared as `utf-8` or `windows-1252`.

It also covers scripts such as Devanagari, Tamil and Malayalam. When the sample holds a UTF-16 line feed and at least two code units with a high byte from 9 to 13 and a low byte other than tab, line feed or carriage return, the three-quarter threshold counts all control bytes. This extra check skips:

- samples with CR LF starting at a low byte position;
- tab-separated samples with at least two rows, consistent column counts and no bare CR, and with either CR LF line endings, or a cell that contains only a NUL while some tab or line feed byte shares its two-byte unit with a byte of 32 or more. In UTF-16 a tab and a line feed pair with NUL, so the NUL between two of them is not a cell.

At the 1,024-byte limit, the last partial row can have fewer columns or end between CR and LF.

Limits of the check:

- A UTF-8 file with a stray NUL in a cell is not affected.
- A UTF-8 file whose NULs do fit the pattern cannot be told from UTF-16 and is refused as well. Iqleb's own output for a short-named column of two or more single-NUL values is an example.
- UTF-16 text with no ASCII characters, or with NULs at both parities in its first 1,024 bytes, is not recognized.

#### Bytes that are not valid UTF-8

A byte that is not valid UTF-8 in a file with no declaration is refused with `detailTag` `not-utf8-delimited`, unless a [code page is detected](#detected-code-page). The error names the encoding and the line. Its advice is chosen from the bytes only, and never converts the file. The first row that matches applies:

| Bytes | Advice | `errorFields.legacy` |
|---|---|---|
| Every run of bytes above `0x7F` in the first 64 KiB is whole GB2312-range pairs (GBK Chinese) | `--input-encoding gbk` or `big5`, or "GBK" or "Big5" under "Text encoding" in the desktop app, and otherwise re-saving as UTF-8 | `double-byte` |
| The first 64 KiB hold a run of three or more bytes in the `0xC0` to `0xFF` range: Arabic, Hebrew, Cyrillic or Greek letters in Windows-1256, Windows-1255, ISO-8859-6, Windows-1251 or Windows-1253 | Lists those five pages and says that Iqleb does not guess | `non-latin` |
| Any other | For a legacy Excel "CSV (Comma delimited)" export, `--input-encoding windows-1252` for Western European text, `windows-1250` for Central European text (Czech, Polish, Croatian, Romanian) or `windows-1254` for Turkish text, or the same page under "Text encoding" in the desktop app, and otherwise re-saving the file as UTF-8 | not set |

#### Declared encodings

A declared encoding never guesses, and no replacement character is ever substituted. A declaration is refused in these cases:

| Case | `detailTag` |
|---|---|
| The declared encoding contradicts the file's byte order mark, such as `utf-8` for a file that starts with a UTF-16LE mark, or `windows-1252` for one that starts with a UTF-8 mark. A matching mark is stripped | `encoding-conflict` |
| An invalid UTF-16 sequence (an unpaired surrogate or a dangling final byte), or a byte that Windows-1252 leaves undefined (0x81, 0x8D, 0x8F, 0x90, 0x9D). The message names the line, the byte offset in the decompressed input, and the byte where there is one | `invalid-encoded-text` |
| `utf-16le` or `utf-16be` is declared on single-byte text, by the test below. The message gives line 1 and byte offset 0, and names the declared encoding and the first byte | `invalid-encoded-text` |
| `utf-8` or `windows-1252` is declared on a file with the NUL pattern of [UTF-16 without a byte order mark](#utf-16-without-a-byte-order-mark) | `not-utf8` |

A file with no byte order mark that is declared as UTF-16 counts as single-byte text when all of these hold for its first 1,024 bytes:

- At least 90% are printable ASCII (0x20 to 0x7E), tab, line feed or carriage return bytes.
- At most a quarter are control bytes (0x01 to 0x1F).
- They hold a line feed, comma, semicolon, tab or `|` byte.
- Neither byte lane (the even offsets, the odd offsets) has one byte value that fills 90% or more of that lane.

UTF-16 text with any ASCII character, delimiter or line break is about half NUL bytes. The pattern is therefore single-byte text (ASCII, UTF-8 or Windows-1252), which would otherwise convert to a zero-row table with a garbage column name.

Two kinds of real UTF-16 text are not affected:

- Text with no ASCII characters, such as a single cell of CJK, Cyrillic, Greek, Hebrew, Arabic, Thai or an Indic script, whose high byte is a control character such as tab.
- Text made of the symbol and kana blocks whose code units are pairs of printable ASCII bytes (Roman numerals, circled digits, math symbols, box-drawing, hiragana). The high byte of every code unit of one script block is the same, which fills one lane.

One case remains ambiguous: ASCII text with a lane that is one repeated byte. The single-character cells `a,b,c,d,e` are bit-identical to a block of Latin Extended-C, and `a\tb\tc\td\t` to Devanagari UTF-16LE. Such a file is converted as UTF-16.

### Detected code page

`convert` and `inspect` read some files that are not UTF-8 as Windows-1252 or Windows-1256 instead of refusing them, when the bytes show which. The file must meet all of these conditions:

- It is a `.csv`, `.tsv`, `.psv` or `.txt` file.
- It has no byte order mark, no `--input-encoding` and no compression suffix.
- Its first 64 KiB (65,536 bytes) are not valid UTF-8.

Standard input and a compressed file are not detected and keep the [refusal](#bytes-that-are-not-valid-utf-8).

A valid UTF-8 file is never read as another encoding. Detection runs only when those first 64 KiB hold a byte sequence that is not UTF-8:

- A multi-byte character cut by the 64 KiB boundary counts as valid.
- A file whose first invalid byte comes later is read as UTF-8 and refused at that byte.
- A file whose only invalid bytes are a multi-byte character cut by its end is also read as UTF-8 and refused at that byte. It is truncated UTF-8 rather than another encoding.

#### How the bytes are judged

Detection is Iqleb's own and uses only the bytes. The sample is cut back to its last ASCII byte when the file is longer. In it, every run of bytes above `0x7F` is judged with the ASCII byte on each side of it:

| Run | Counts as |
|---|---|
| Next to an ASCII letter, and every byte is a letter in Windows-1252 other than `ƒ`, `ð`, `Ð`, `ý`, `Ý`, `þ` and `Þ`, as in `Müller` or `São` | Latin |
| A run that starts with `Ž` (byte `0x8E`) after a lower-case ASCII letter, as in `JosŽ`, whatever the other rows say | Foreign |
| Two or more bytes with no ASCII letter on either side, and every byte is a character of the Arabic block (U+0600 to U+06FF) in Windows-1256 | Arabic |
| Any other run of two or more bytes, or a single byte between two ASCII letters | Foreign |
| A single byte elsewhere, such as `£` before a price or `°` in `25°C` | None of these |

- The file is read as Windows-1252 when the sample has a Latin run, no Arabic or foreign run, and no byte that Windows-1252 leaves undefined.
- The file is read as Windows-1256 when the sample has an Arabic run, no Latin or foreign run, and an Arabic run that holds the article `ال` (bytes `0xC7 0xE1`).

#### Files that stay refused

Every other file keeps the refusal, which names the `--input-encoding` values to try. Files that stay refused include:

- Cyrillic, Greek and Hebrew text. A letter such as `а`, `ι` or `א` is a Latin letter in Windows-1256, so its words are foreign.
- All-capital Cyrillic or Greek words, and Arabic text without the article. Their bytes are Arabic letters in Windows-1256, so the article is required before Iqleb reads a file as Arabic.
- Polish text with `ł` or `ż` inside a word.
- Turkish text with `ı`, `ş` or `ğ`. Windows-1252 reads them as `ý`, `þ` and `ð`, which is why those three letters are not counted as Latin.
- Persian text with a zero-width non-joiner.
- Shift-JIS text with katakana next to ASCII letters or next to each other. Windows-1252 reads the first byte of most katakana as `ƒ`.
- Mac Roman text with `é` after a lower-case letter, which Windows-1252 reads as `Ž`. A Windows-1252 or Windows-1250 file with a capital `Ž` after a lower-case letter is refused too, and `--input-encoding windows-1252` or `windows-1250` reads it.
- A file whose only non-ASCII bytes are single symbols such as `£`.
- A file that mixes Latin and Arabic words.

Some files in an encoding that Iqleb does not support cannot be told apart from Windows-1252 and are read with wrong letters, with the note that names the encoding. Examples are Mac Roman text whose only accents are other Windows-1252 letters, such as `ü` read as `Ÿ`, and a Shift-JIS file whose only non-ASCII text is a single kanji such as `子`, read as `Žq`. Convert such a file to UTF-8 in another program first.

#### Windows-1252 or Windows-1250

A Central European (Windows-1250) file whose accented letters all read as Windows-1252 letters, such as Czech text without `ý`, is read as Windows-1252. `--input-encoding windows-1250` reads it correctly.

The note names Windows-1250 as well, and the desktop app offers both readings, when the sample holds no byte that Windows-1250 leaves undefined and holds one of these:

- A byte that is a letter in both pages but not the same letter, such as `0xF5` (`õ` or `ő`) in Hungarian `Győr`.
- A symbol before an ASCII letter that Windows-1250 reads as a letter, such as `0xA3` (`£` or `Ł`) in Polish `Łukasz`. `¡` and `¿` do not count, because they start Spanish sentences. A symbol at the end of a word does not count, because `Michał` has the bytes of `Micha³` and looks like `m³`.

The bytes alone cannot decide. French, Spanish or Portuguese text with letters such as `è`, `ñ` or `ã` therefore gets the same choice. German text, whose letters are the same in both pages, does not.

#### The note of a detected code page

Both commands print the note before reading:

`note: 'export.csv' is read as Windows-1256, because it is not UTF-8 and its non-ASCII text reads as Arabic in Windows-1256 — if its text looks wrong, pass --input-encoding with the code page that wrote it.`

When the letters also fit Windows-1250, the note ends with `— its letters also fit Windows-1250, so if its text looks wrong, pass --input-encoding windows-1250, or the code page that wrote it.`

With `convert --json` the note is the first entry of `notes`. `inspect --json` reports the encoding in use as `encoding`.

The engine detects a code page only when its caller sets `CsvOptions::detect_encoding`, which the command line and the desktop app both do.

### What the desktop app reads with

When the desktop app opens a `.csv`, `.tsv`, `.psv` or `.txt` file, its settings in "Inspect" show the delimiter and the text encoding that the read used. Each one says where it came from:

| Shown as | Delimiter | Text encoding |
|---|---|---|
| *chosen by you* | Typed or picked there | Typed or picked there |
| *declared by the file* | A `sep=` first line, even one that repeats the extension's own delimiter | A UTF-16 byte order mark |
| *detected* | A delimiter found in the first lines that differs from the extension's, or any delimiter found in a `.txt` | A code page that the engine detected |
| *the default* | The extension's delimiter | UTF-8 |

A fixed-width layout shows at most the encoding in use, and so does a caption, lyrics or plain-text file. Their choices differ:

- A subtitle or lyrics file always has the encoding choice. It shows *detected* when the file was read in a detected code page, or *chosen by you* once another encoding is picked.
- A prose `.txt` always has the encoding, "Separator" and fixed-width layout choices. A delimiter or a layout reads it as a table.

The values come from the same options that the conversion uses, so the preview and the written file agree. Changing the encoding, delimiter, quote, escape, comment or "First row is data" reads the preview again through the same read-only inspection, without converting.

A delimited file that reads as one column, with no other delimiter found and not flagged as non-tabular, shows a hint. The hint names the delimiter in use and points at "Separator" in "Inspect". The "This may not be a table" hint points there too. A refusal for bytes that are not valid in a chosen encoding points at "Text encoding".

#### Detected code pages in the desktop app

The desktop app sets `CsvOptions::detect_encoding` for every file it opens from disk. A `.csv`, `.tsv`, `.psv` or `.txt` in Windows-1252 or Windows-1256 with no byte order mark therefore opens with the text that `iqleb convert` reads, and shows *detected* for its encoding.

- A notice above the preview, repeated when the conversion is done, names the code page ("Read as Windows-1256") and points at the encoding in "Inspect". Picking one there reads the file again with it and shows *chosen by you*. "Detect" goes back to the detected one.
- When the letters fit [two code pages](#windows-1252-or-windows-1250), the notice before the conversion asks "Windows-1252 or Windows-1250?" instead. It shows the same line of the file read both ways, and reads the file again the way that is picked.
- A row of a folder run names the code page without that choice.
- The Explorer menu has no options. It adds a note that names the code page and says to open the file in Iqleb to pick another.
- A file that the detection rule cannot decide keeps the refusal, with its text settings open in "Inspect".

#### A refused read that a setting can fix

A delimited file whose first read is refused stays open when one of its text settings fixes the reason. The reasons are:

- `not-utf8-delimited`;
- an unmarked UTF-16 `not-utf8`;
- `duplicate-column`, which "First row is data" fixes;
- `quoted-field-not-closed`;
- `text-after-closing-quote`.

The app then stays on the file name, with the error on the bar at the bottom, the text options open in "Inspect", and no "Convert". The option is thus reachable after a refused first read. Changing a choice reads the file again, and a failure that no choice can fix returns to the drop zone.

A text setting that the engine refuses on an open file likewise leaves the file name with the error, the text options in "Inspect" with the refused value kept, and no "Convert". The preview read with the previous options is not shown.

### Type inference

Type inference samples the first 10,000 rows. One grammar applies to the sample, to cells first seen after it and to the parallel reader, so a cell has the same type wherever it sits in the file.

| Type | Cells |
|---|---|
| Integer | An optional `-` and digits with no padding zeros, within int64 |
| Float | The same with a decimal point or exponent, or a non-finite spelling |
| Boolean | `true` or `false` in any letter case |
| Date | `YYYY-MM-DD` |
| Timestamp | A date, `T` or one space, and a time |
| Text | Everything else |

Only empty cells are null.

Where a contradicting cell sits decides what happens:

- In a date, timestamp or integer column the whole sample decides, whatever the row width. A cell that the grammar rejects anywhere in the first 10,000 rows makes the column text with no note, in a file and on standard output alike. Examples are `abc` in a date column, or a text cell in an integer column that holds a value past 2^53.
- Only a value after row 10,000 takes the path of [column widening](#column-widening).

A blank line is skipped and is not a row. `v`, `1`, a blank line and `3` are 2 rows, and the null of a one-column file does not appear.

To read every column as text, pass `--all-strings`, or use the [settings of the desktop app](#every-column-as-text-in-the-desktop-app).

### Numbers

An integer is an optional `-` and digits with no padding zeros.

A float is the same with a decimal point or exponent (`1.5`, `.5`, `5.`, `1e3`), or one of the non-finite spellings `inf`, `infinity` and `nan` in any letter case. A float may also start with `+` when the sign is followed by a decimal point, an exponent or a non-finite spelling (`+2.5`, `+.5`, `+1e3`, `+inf`).

These stay text:

- A `+` before whole digits only (`+7`, `+15551234567`, `+007`). It is a code, such as an E.164 phone number. `+007` and `+00.5` keep their zeros like `007` and `00.5`.
- Hexadecimal such as `0x1F`, and `+`, `-` or `inf.` alone.
- Digits other than ASCII digits, such as `١.٥` (Arabic-Indic), `１.５` (fullwidth) or `१.५` (Devanagari). In the sample such a cell makes its whole column text, with no note, as a zero-padded number does. After the sample it takes the [widening](#column-widening) path.

A text column whose non-empty cells all follow this grammar, such as one starting with `+2.5` or `Infinity`, is read as a float.

A numeric column that contains `NA`, `N/A` or `null` reads as text, because those markers can be real text such as the country code `NA` for Namibia, and turning them into null would change data. See [missing-value markers](#missing-value-markers).

#### Large and out-of-range numbers

A column is text, so that no digit is rounded, when it holds one of these:

- an integer outside int64 (`9223372036854775808`, `18446744073709551615`);
- a float that overflows to infinity or underflows to zero (`1e309`, `1.7976931348623159e308`, `2e-324`, `1e-400`);
- an integer past 2^53 beside decimals (`1.5` with `9007199254740993`). `1.5` with `9007199254740992` is a float column.

#### Decimals with more than 15 significant digits

A float column is not retyped when a decimal cell has more than 15 significant digits that a double cannot hold exactly. `99999999999999.99` is read as the double `99999999999999.98`. Every output keeps the nearest double.

The outcome carries a `decimalPrecision` note, so `--fail-on-loss` refuses it. The note names the column and counts the cells whose digits changed, across the whole file and the parallel reader. A cell is counted when its digits, without sign, point, exponent and leading or trailing zeros, differ from the shortest digits that identify its double. `12345678901234.56`, `0.1`, `1e5`, `-0.0` and `0.30000000000000004` therefore add no note.

`inspect` lists the note for exactly the rows it reports as scanned, with the same count on every run and with any number of workers. `convert` counts the whole file.

A delimited file in which every cell is a 16 or 17 digit decimal converts to Parquet about 25% slower, because each such cell is checked against the digits written. Files of short decimals are not affected.

### Padded codes

A zero-padded whole number in the sample, such as the ZIP code `02134` or the SKU `000042`, makes its whole column text, so the zeros are kept. `0` and numbers such as `-3` stay integers.

The same holds for a decimal code such as the tariff code `0101.21`, and for a zero-padded value that shares a column with `NaN` or `inf`. Floats such as `0.5`, `-0.25`, `0e5` and `1.50` stay floats.

A zero-padded whole number first seen after the sample in an integer column widens that column to text with a note, as [column widening](#column-widening) describes, so `02134` keeps its zero. A zero-padded value first seen after the sample in a decimal column widens that column to text in the same way, with the note and the zeros kept.

To keep such codes from the start, pass `--all-strings`, or read every column as text in the desktop app.

#### Every column as text in the desktop app

Choose "Every column as text" under "Column types" in "Inspect" or in "Settings for this folder". That choice changes only the current file or batch.

"Column types" in "Settings" saves the choice across restarts. It applies to each new file, batch and reset of `.csv`, `.tsv`, `.psv` and `.txt` inputs, and the open file keeps its own choice. A saved default never changes how Parquet, Arrow, Avro, ORC, workbooks, SQLite or JSON are read, and empty cells and destination limits still apply.

A desktop preset saved for a target that a `.csv` input can convert to stores this default, and choosing the preset restores it. A preset that holds no such default, or one for another target, leaves it unchanged.

### Padding around numbers

Spaces and tabs around an unquoted delimited cell are padding, not data, when the cell is a number. Hand-written files such as `7, .01138` and fixed-width exports such as `2  ` give an integer or float column, as pandas, pyarrow and DuckDB read them, and the cell holds the number. The rule applies to the sample and to cells first seen after it.

These keep the column text:

- A cell padded with anything but ASCII space and tab, such as a non-breaking space (U+00A0) or an em space.
- A cell that is only padding.
- A padded `007` or `+7`.
- A padded boolean, date or timestamp. Readers disagree on those, and a date has no surrounding spaces.

A text column keeps every cell byte for byte, padding included. A padded header name keeps its spaces.

Padding inside quotes is data. A quoted cell such as `" 1"`, `"2 "` or `"\t3.5"` is never trimmed for type inference. A column that holds one is text exactly like a column that holds any other non-numeric cell, and every cell in it keeps its bytes. In the sample the column is text with no note. First seen after the sample, such a cell takes the [widening](#column-widening) path.

A quoted number without padding (`"1"`) is read as a number, and an empty quoted cell (`""`) as an empty cell. The quote character is the one set with `--quote`.

The writer quotes padded numbers so that they read back as text; see [padded numbers in text columns](#padded-numbers-in-text-columns).

### Dates and timestamps

A date is exactly `YYYY-MM-DD`: four digits, `-`, two digits, `-`, two digits, with no sign, padding or surrounding spaces.

A timestamp is such a date, then `T` (upper case) or one space, then one of these:

- `hh:mm:ss`, optionally with a fraction (`.` and at least one digit) or a non-digit suffix such as `Z` or an offset.
- `hh:mm` alone, read as seconds `00`, as DuckDB and pyarrow read it. `2024-01-31 13:45` is `2024-01-31T13:45:00`. A fraction, zone or any other suffix after `hh:mm` keeps the column text.

A time of day alone (`12:34:56`) stays text.

#### Mixed columns

- A column that mixes `hh:mm` and `hh:mm:ss` cells is one timestamp column.
- A column that mixes dates and timestamps is one timestamp column too, in either cell order, whatever the file size. A date cell is midnight: `2024-01-01` beside `2024-01-03 10:00:00` reads as `2024-01-01T00:00:00`, as DuckDB and pyarrow read a column that starts with a timestamp.
- A column whose sample holds only dates stays a date column, so a timestamp first seen after the sample takes the [widening](#column-widening) path.

#### Precision, zones and range of timestamps

Naive and UTC (`Z`, `+00:00`) timestamps are read to the microsecond. A lower-case `z` after a timestamp is read as UTC like `Z`.

That holds for any year from 0001 to 9999, the range that the text writers can spell, not only for the nanosecond range 1677-09-21 to 2262-04-11. `0001-01-01T00:00:00` and `9999-12-31T23:59:59.999999` are timestamps, in Parquet and Arrow as `timestamp[us]`, and `inspect` and the conversion agree. `.xlsx` output refuses a timestamp outside 1900-01-01 to 9999-12-31; see [spreadsheet output](spreadsheet-output.md).

#### Dates and timestamps that stay text

One of these cells in the sample makes its whole column text, with no note, in a file and on standard output alike:

| Cell | Examples |
|---|---|
| Other spellings | `24-01-01`, `2024-1-1`, `+2024-01-01`, ` 2024-01-01`, `2024-03-15t12:34:56`, `2024-03-15 123456` |
| A date that does not exist | MySQL's zero date `0000-00-00`, `2024-02-30`, `2024-02-30 10:00` |
| A year of `0000`, in a date or a timestamp | `0000-01-01`. A date must fall in years 0001 to 9999, the range that the text writers can spell and Excel can hold |
| A time that does not exist, with or without seconds | `2024-01-01 25:61:00`, and times of `24:00` or `13:60` |
| Seconds of `60`, because a timestamp cannot hold a leap second | `2024-01-31 13:45:60` |
| A timestamp with a zone name or a non-zero UTC offset | `America/New_York`, `+05:00`, `-0330` |
| A timestamp with more than six fractional-second digits | A fraction of seven digits |

When such a cell first appears after the sample, it takes the [widening](#column-widening) path: the column becomes text, the original text is kept, and the outcome carries the widening note.

### Booleans

A boolean is `true` or `false` in any letter case (`FALSE`, `tRuE`). `t`/`f`, `yes`/`no`, `on`/`off` and `y`/`n` stay text, and `1`/`0` are integers.

### Missing-value markers

Iqleb never reads a marker as null. A cell such as `NA` is text, and the column stays text. DuckDB and polars also keep the column as text, while pandas and pyarrow read some of these spellings as nulls.

The markers are `NA`, `N/A`, `n/a`, `NULL`, `null`, `#N/A`, `#NA`, `#N/A N/A` and `1.#QNAN`, matched exactly, in that letter case, on the whole cell. `NaN`, `nan`, `inf`, `-inf`, `-nan` and `-NaN` are floats and never count.

#### The note about markers

`inspect` and `convert` add one note for a column that is text only because of such cells. This means that its other non-empty cells in the sample would all have been one integer, float, boolean, date or timestamp type, and at least one cell is a marker. The note does not change the output.

The note's structured kind is `missingMarkersAsText`. It contains:

- the column;
- the markers found, up to five distinct, in the order first seen, followed by "and others" when more exist;
- the statement that the column was read as text because of them, and that emptying those cells, or removing the markers, in the program that wrote the file gives a typed column.

The first five affected columns get their own note. When more columns are affected, one summary note follows. It gives the true count of the rest in `count` and every one of their names in `columns`. Its sentence names the first 12, each cut to 40 characters with `…`, then `and N more`. A file with thousands of such columns therefore adds six notes, not thousands.

The command line prints the note as `note:` on standard error, and `--json` lists it in `notes`. The desktop app does not show it.

These get no note:

- a column of only markers;
- a text column that holds a marker among words (`NA`, `abc`);
- a column whose other cells mix types;
- any column with `--all-strings`, which infers nothing;
- a column declared with `--column-type` or `--schema-file`, whatever its declared type. This includes one declared `Text`. A declared column that fails to parse keeps only its `declaredTypeFallback` note. An undeclared column of the same file keeps its note, and the summary counts only undeclared columns.

Only the first 10,000 rows decide the type, so the note is computed from that sample. Compressed files, the parallel and the sequential reader, and `--jobs` fan-out report the same note.

A marker that first appears after the sample, in a column that the sample typed as numbers, booleans, dates or timestamps, is covered by the [widening](#column-widening) note. That note then also names the marker, so the column never gets two notes.

### Column widening

A value deeper in the file can contradict the inferred type (integer, float, boolean, date or timestamp). A zero-padded whole number such as `02134` in an integer column is one case. The conversion does not fail. The affected column is promoted to text, and the outcome notes the widened columns.

Standard output that cannot be rewound is the exception. Promotion cannot recall bytes that are already emitted, so the conversion stops with an error that names the column and the line that holds the value. Use `--all-strings` when you stream unexpected formats to standard output.

The note lists the widened columns in the order they appear in the file, whichever rows rejected them. When a rejected value is a [missing-value marker](#missing-value-markers), the note names the marker of every such column, including every column of one row that holds a marker. The markers are in the order the rows are met and, within a row, in file order.

#### Passes over the input

A conversion reads the input at most four times, however many columns fail late:

1. The first value that contradicts a column ends the attempt. The file is read again with that column, and any other column that fails on the same row, as text.
2. A second contradicting value does the same.
3. After the second, one scan pass over the file parses every remaining non-text value but writes nothing. It finds every other column that fails later, along with the first row where each fails.
4. The final read writes the output with all of them as text.

The notes, the line numbers reported for declared types and the output bytes are the same as when each column is found by its own re-read.

The scan is sequential. It is abandoned in favor of finding columns one re-read at a time when it meets a boolean value that fails the column's type, a malformed record or any other read error, because the order in which those are met depends on how the file is cut into batches.

### Declared column types

Columns can be named by header and declared as a type instead of being inferred:

- On the command line, with `--column-type` and `--schema-file`; see [Declared column types](../../cli.md#declared-column-types---column-type-and---schema-file) in the command-line reference.
- In the desktop app, with the type button of a column header and the "Column types" setting; see ["Read as"](../../../design/components-data-and-previews.md).
- In the engine, with `CsvOptions.column_types`.

The types are `Text`, `Int64`, `Float64`, `Boolean`, `Date32` and `Timestamp` (microseconds, no zone). A declared type replaces inference and `--all-strings` for that column. The source field is parsed with the same grammar that the sample uses, so `Text` keeps `00123` and `9007199254740993` exactly. Empty cells stay null, as for every other column.

A name that is not a column of the file, or that is declared twice, is refused before any output is written. The message names the column, and an existing destination is untouched.

When any value of a declared column does not fit its type, wherever it sits in the file, the whole column is read again as the text in the file. No row is dropped, and no value becomes null or is rounded. The outcome carries a note of kind `declaredTypeFallback`, with the requested type in `key`, the column in `columns` and the first mismatching line of the file in `count`.

`inspect` and `convert` share this reader, so `inspect` reports the same fallback for the rows it scans.

Streaming to standard output reads the input once first, writing nothing, to find the declared columns that fall back, so the fallback holds there too. An inferred column that turns out wrong still stops a standard output stream with the error that [column widening](#column-widening) describes.

## Quoting & parallel scanning

### Quoted fields

Quotes follow RFC 4180 double-quote escaping: `"field with ""escaped"" quotes"`.

- A quote opens a quoted field only at the start of a value. A value that begins with a quote meant as text is written `"""x"` for the text `"x`.
- A quote character inside an unquoted field (`5" pipe`) stays part of the value.
- A quoted field must close before the end of the file.
- Only a delimiter, a line break, the end of the file or a doubled quote may follow the closing quote.

A file that breaks one of the last two rules is refused with the line where the quoted field starts. Otherwise every row after a stray quote would merge into one cell, or text after a closing quote would be kept. For example: `'data.csv' isn't valid — expected CSV: the quoted field starting on line 2 is not closed before the end of the file, so add the closing quote where the value ends, or, if the quote is part of the text, double it and put quotes around the whole value`

The line numbers of this refusal count line feeds, including those inside quoted fields. Custom quote, escape and comment characters follow the same rule.

### Rows with the wrong number of fields

A row with more or fewer fields than the header is refused. The detail tag is `csv-row-field-count`, and the message holds no library text:

`line N has F fields where E expected; every row must have as many fields as the first row, so ...`

| Row | End of the sentence |
|---|---|
| Short | `add the missing values to line N, or delete the line if it is a note such as a footer` |
| Long | `remove the extra values from line N, or put double quotes around a value that holds the delimiter` |

One field reads `1 field`. For a `.txt` with no recurring delimiter the sentence also suggests `--delimiter`.

N is the file line on which the offending record starts, so jumping to line N in an editor lands on the bad row. It counts blank lines, `--comment` lines, a leading `sep=` line and the extra lines of quoted fields with line breaks. For a file with line feed or CRLF endings and none of those, it is the record number.

The desktop app shows this sentence, its advice and the singular `1 field` included, in every language.

### The `--escape` character

A file that escapes quotes with a backslash (`"say \"hi\""`) breaks the quoting rules under the default dialect. Convert it with `--escape '\'`.

`--escape` applies inside quoted fields only, and to every character there, not only to a quote. The escape character is removed and the character after it is kept as is. Python's `csv` and pyarrow remove the escape by the same rule. With `--escape '\'`:

| Quoted cell | Reads as |
|---|---|
| `"C:\temp\new"` | `C:tempnew` |
| `"a\nb"` | `anb` |
| `"a\\b"` | `a\b` |
| `"a\,b"` | `a,b` |

Outside quotes the escape character is an ordinary byte. `x\,y` is split at the comma, and a row that gains a field is refused as a field-count error. Quote the cell (`"x\,y"`) instead. Python's `csv` and pyarrow differ here: they honor the escape in unquoted fields, and Iqleb does not.

### Comment lines

A line that starts with the `--comment` character is skipped, whether or not a line break follows it. A final `# EOF` footer with no trailing newline is not read as a record.

A comment line ends at the same terminators as a record: a line feed, CRLF or a lone carriage return. A CR-only or mixed-terminator file therefore keeps the records after a comment. Comment overrides always use the sequential reader, so this applies to files of every size.

### Empty fields

Empty fields (`a,,b` or `a,"",b`) are read as null.

### Parallel reading

Seekable files of 8 MiB or more are read by a worker pool inside the file, which scans chunk boundaries for valid record terminators. [Parallel scanning and Arrow IPC output](#parallel-scanning-and-arrow-ipc-output) lists the conditions. The sequential reader is used in these cases:

- Conversion of delimited text to Parquet, for which the sequential reader is faster.
- Custom quote, escape or comment overrides.

Each chunk applies the same quoting rule, so a quoting refusal names the same line whichever reader runs. A row with the wrong number of fields is also refused at the same file line by both readers.

A value that does not fit its column on a stream to standard output names the line that holds it, whichever reader runs. That line number counts records rather than line feeds, so blank lines are skipped and a record with a quoted line break counts once.

## Messy file shapes

Each shape below has one outcome when it is converted to `.xlsx`: the table that Iqleb writes, or the refusal that it gives. The shapes marked "every delimiter" have the same outcome in a `.csv` with commas, a `.tsv` with tabs, a `.csv` with semicolons under `--delimiter ';'` and a `.psv` with pipes. A refusal tagged `csv-row-field-count` names the file line on which the record starts; see [Rows with the wrong number of fields](#rows-with-the-wrong-number-of-fields).

| Shape | Outcome |
| --- | --- |
| Byte order mark, or none | Converts; the mark is not part of the first header name |
| LF, CRLF, CR-only or mixed endings in one file | Converts; every ending ends a record, and a CR inside a quoted field stays in the cell |
| Trailing delimiter on every line (every delimiter) | Converts with one more column, `column_3`, all empty |
| Row with fewer fields than the header (every delimiter) | Refused: `line 3 has 2 fields where 3 expected; every row must have as many fields as the first row, so add the missing values to line 3, or delete the line if it is a note such as a footer` |
| Row with more fields than the header (every delimiter) | Refused: `line 3 has 3 fields where 2 expected; every row must have as many fields as the first row, so remove the extra values from line 3, or put double quotes around a value that holds the delimiter` |
| Quoted field holding a line break, the delimiter and doubled quotes (every delimiter) | Converts; the cell keeps the line break and the delimiter, and `""` becomes `"` |
| Unclosed quote (every delimiter) | Refused: `the quoted field starting on line 2 is not closed before the end of the file, so add the closing quote where the value ends, or, if the quote is part of the text, double it and put quotes around the whole value` |
| Quote at the start of a value that is part of the text, doubled and the value quoted (`"""x"`, every delimiter) | Converts; the cell is `"x` |
| Blank lines at the start, in the middle and at the end (every delimiter) | Converts; blank lines are skipped and add no row |
| Header row only (every delimiter) | Converts to a header row and no data rows |
| Empty file, a byte order mark only, or blank lines only | Refused: `contains no data to convert — no header row found.` |
| Duplicate header names | Refused: `Column 'a' appears twice — fix the header row and try again.` |
| Empty header name | Converts; the column is named `column_N` by its position (`column_2`) |
| Fields padded with spaces around the delimiter (every delimiter) | Converts; header names keep their spaces (`a `, ` b`), a padded number is read as the number, and padded text keeps its spaces |
| A space before an opening quote (`a, "b"`) | Converts; the quote is part of the value (` "b"`) |
| `sep=` first line | Converts; the line is skipped and its character is the delimiter. A ragged row below it is refused at its file line, counting the `sep=` line |
| Semicolon-separated file named `.csv` | On the command line and in the desktop app, converts to two columns with a note that names `;`; through the engine without `CsvOptions::detect_delimiter`, as the test of this table reads it, converts to one column (`a;b`) |
| Single column with no delimiter | Converts to one column |
| Title or report line above the header (every delimiter) | Refused: `line 3 has 2 fields and line 1 has 1, so the lines above line 3 look like a title, not the header row; delete every line above line 3 in a text editor, or, if line 1 is the header row, make it name all 2 columns`. See [Title lines](#title-lines) |
| Title above semicolon-separated rows in a `.csv` | Refused with the title sentence of the row above, adding `to keep one column, set the delimiter to a comma (--delimiter ',' on the command line)` |
| Title line padded to the table width (`Sales report,,`) | Converts with the title as the header row and a `titleLineAsHeader` note naming the line that looks like the header |
| Footer line such as `End of report` (every delimiter) | Refused: `line 3 has 1 field where 2 expected; every row must have as many fields as the first row, so add the missing values to line 3, or delete the line if it is a note such as a footer` |
| NUL byte or other control character in a cell or header name | Converts; the character is kept and reads back from the workbook unchanged |
| A line with a 32,767-character cell | Converts |
| A cell longer than 32,767 characters | Refused for `.xlsx`: `holds 32,768 characters on line 2. Shorten the value or convert to CSV, JSONL, or Parquet instead.`. The line is the file line on which the record starts, counting blank lines, as in the refusal of a row with the wrong number of fields |
| 16,384 columns | Converts |
| 16,385 columns | Refused for `.xlsx`: `Excel format supports up to 16,384 columns; this file has 16,385 columns. Convert to CSV or Parquet instead.` |

### Title lines

Iqleb never skips a title or footer line on its own. It looks for a title only with a header row, in the first 50 non-blank records, and refuses the file when the widest record meets all of these conditions:

- It has at least two fields.
- It is not the first record.
- It is followed by a record of the same width.
- Records of that width outnumber the records above it.

A `.csv` read with the default comma is also checked with tab, semicolon and pipe. These count only when the comma leaves their header line in one field, and every field of that line and the next holds text. A one-column list that looks like this (a `tags` header over rows such as `a;b`) is refused too; `--delimiter ','` converts it.

A padded title gets its note only when the line that looks like the header names every column and holds no number.

A title as wide as the table cannot be told from a header row and converts as the header.

## Writing delimited text

### Cells that start like formulas

Iqleb writes a text cell exactly as it holds it. It does not prefix or escape one, because that would change the data. A CSV, TSV, PSV or delimited text cell that starts with `=`, `+`, `-` or `@` (or with a tab or carriage return followed by one) is written as it is, quoted only where the format requires it. A spreadsheet application that opens the file may therefore evaluate it as a formula. Converting `=1+1`, `+1`, `-1` and `@SUM(A1)` from Parquet or JSONL writes those four texts unchanged.

Iqleb has no option to prefix such cells. To open untrusted data in a spreadsheet, convert it to `.xlsx`, or prefix the cells before converting.

`.xlsx` output stores the same text as a string cell (`t="inlineStr"`, no `<f>` element), which `openpyxl` reads as a string. A leading carriage return is stored as `_x000D_`, which Iqleb reads back as a carriage return. The one formula that `.xlsx` output writes is `=""`, in a row whose values are all null, and Iqleb reads it back as null; see [Spreadsheets](spreadsheets.md). JSON, JSONL, Parquet and Arrow IPC keep the text.

### Padded numbers in text columns

The delimited writer quotes a text cell for its padding exactly when both of these hold:

- The cell has a leading or trailing ASCII space or tab.
- With that padding removed, it is an integer or float by the [number grammar](#numbers).

Reading the file back then gives the same text column. Without the quotes, a column of such cells reads as numbers with the spaces dropped; see [padding around numbers](#padding-around-numbers). The rule holds for CSV, TSV, PSV and delimited text, with any `--output-delimiter`, line ending or header setting.

Padded text that is not a number is written unquoted, because the reader keeps its bytes. Examples are ` a`, ` true`, ` 2024-01-02`, ` 007`, `+7 `, a cell of only spaces, and a cell padded with a non-breaking space. A numeric cell is never quoted for padding, and the rule does not touch a cell without edge spaces or tabs.

### `.txt` output

A `.txt` file is written with the comma, or with `--output-delimiter`. Iqleb reads `.txt` by [sniffing](#delimiter-of-txt-files), so the writer quotes every header and cell that contains one of the other sniff candidates (comma, tab, semicolon and pipe, except the output delimiter). A quoted occurrence does not count in the sniff. The output delimiter is then the only candidate left outside quotes, and a table of two or more columns reads back with its own columns.

- Tables without those characters, and `.csv`, `.tsv` and `.psv` output, get no such quotes.
- A table with a single column has no delimiter to find. It is read as comma-delimited, as any `.txt` without a qualifying candidate is, and draws the [not-tabular warning](#the-not-tabular-warning).
- An `--output-delimiter` that is not one of the four candidates, for example `:`, cannot be sniffed back. Read that file with `--delimiter`.
- `--verify` re-reads a `.txt` output with sniffing unless `--output-delimiter` is set, so it reports a file whose default read differs.

### A first record that looks like a `sep=` line

The delimited writer quotes a first record that would read as a [`sep=` line](#the-sep-line), so its own output reads back unchanged. This is a single column whose header, or first value without a header, is `sep=` and one character. It is quoted whole, as `"sep=;"`.

When that character is the output delimiter, the line is two cells, `sep=` and an empty one. Only `sep=` is then quoted (`"sep=",`), and the delimiter stays a field separator.

### Empty strings and nulls

Delimited text and `.xlsx` cannot keep an empty string apart from a null, because both become an empty cell. The outcome carries one note, of structured kind `emptyStringsAsNull`, when a conversion to `.csv`, `.tsv`, `.psv`, delimited `.txt` or `.xlsx`, to a file or to standard output, writes one or more non-null empty strings in a top-level column.

The note names each affected column with its count (the first 12 columns, then a count of the rest). It gives the total in `count` and the full column list in `columns`. The count covers the whole input, including empty strings first seen after the first batch.

Null-only columns, ordinary text, whitespace-only text and empty strings inside a nested value written as JSON text add no note. JSON, JSONL, Arrow and Parquet keep the distinction and add none.

### Date range of text outputs

CSV, TSV, PSV, JSON and JSONL write a date or timestamp as `YYYY-MM-DD` or `YYYY-MM-DDTHH:MM:SS[.ffffff]`, which holds only years 0001 through 9999.

A non-null value in any other year, such as 10000-01-01 or 0000-12-31, fails the conversion with `temporal-out-of-range`. The message names the column and the stored value, and an existing destination is preserved. The unrefused spellings would be `+10000-01-01`, which DuckDB, pandas and RFC 3339 reject, or `0000-12-31`, which DuckDB reads as 0001 BC.

The same applies inside a nested column that falls back to JSON text. This includes a timestamp with a time zone there, whose local year and UTC year are both checked.

Parquet and Arrow IPC keep such values. The [limit of Excel output](spreadsheet-output.md) is narrower still.

## Round trip: CSV to Parquet and back

Iqleb reads a delimited column as the narrowest type that holds every value, writes that type to Parquet, and writes the value back as the text of its type. The value survives, but its spelling may not.

The table shows which inputs change spelling when the Parquet file is read back to CSV with default inference. Each row is a column that holds two such cells, converted with `iqleb convert in.csv --to parquet` and then `iqleb convert in.parquet --to csv`. The Parquet type is the `arrowType` that `iqleb inspect --json` reports.

| Input text | Parquet type | Output text | Result |
|---|---|---|---|
| `2024-03-15T12:34:56Z` | `Timestamp(µs)`, no zone | `2024-03-15T12:34:56` | Value equal, text changed: the `Z` is dropped and the column is a naive timestamp; the conversion adds a `timestampZoneDropped` note naming the column |
| `2024-03-15T12:34:56z`, `2024-03-15 12:34:56Z`, `2024-03-15T12:34:56+00:00` | `Timestamp(µs)`, no zone | `2024-03-15T12:34:56` | Value equal, text changed: UTC marker dropped |
| `2024-03-15 12:34:56` | `Timestamp(µs)` | `2024-03-15T12:34:56` | Value equal, text changed: `T` replaces the space |
| `2024-03-15 12:34` | `Timestamp(µs)` | `2024-03-15T12:34:00` | Value equal, text changed: seconds added |
| `2024-03-15T12:34:56.500Z` | `Timestamp(µs)` | `2024-03-15T12:34:56.500` | Value equal, text changed: `Z` dropped, fraction kept |
| `2024-03-15` beside `2024-03-16 10:00:00` | `Timestamp(µs)` | `2024-03-15T00:00:00` | Value equal, text changed: a date becomes midnight |
| `2024-03-15T12:34:56`, `2024-03-15T12:34:56.123456`, `2024-03-15T12:34:56.500` | `Timestamp(µs)` | unchanged | Text kept |
| `2024-03-15` | `Date32` | unchanged | Text kept |
| `2024-03-15T12:34:56+02:00`, `2024-03-15T12:34:56[America/New_York]`, a fraction of seven digits or more, or `Z` beside `+02:00` in one column | `Utf8` | unchanged | Text kept: the column is text |
| `9278.40`, `1.50`, `0.50` | `Float64` | `9278.4`, `1.5`, `0.5` | Value equal, text changed: trailing zeros dropped |
| `5.`, `.5` | `Float64` | `5.0`, `0.5` | Value equal, text changed |
| `1e3`, `1E3`, `1e+3`, `1.5e-3` | `Float64` | `1000.0`, `1000.0`, `1000.0`, `0.0015` | Value equal, text changed: written in positional form |
| `1e22`, `1e-7` | `Float64` | unchanged | Text kept: the shortest form that reads back as the same double |
| `+2.5` | `Float64` | `2.5` | Value equal, text changed: the sign is dropped |
| `1` beside `2.50` | `Float64` | `1.0`, `2.5` | Value equal, text changed: an integer cell in a decimal column gains `.0` |
| `-0` | `Int64` | `0` | Value equal, text changed |
| `-0.0` | `Float64` | unchanged | Text kept |
| `TRUE`, `True` | `Boolean` | `true` | Value equal, text changed: lower case |
| `true`, `false` | `Boolean` | unchanged | Text kept |
| `yes`, `t` | `Utf8` | unchanged | Text kept: not a boolean |
| `NaN`, `nan`, `NAN` | `Float64` | `NaN` | Value equal, text changed for `nan` and `NAN` |
| `inf`, `INF`, `Infinity` | `Float64` | `inf` | Value equal, text changed for `INF` and `Infinity` |
| `-inf` | `Float64` | unchanged | Text kept |
| `007`, `+5`, `+007`, `00.5` | `Utf8` | unchanged | Text kept: a code, not a number |
| `"007"` | `Utf8` | `007` | Text kept: a code, not a number; the quotes are not part of the value |
| `9223372036854775807`, `9007199254740993`, `123456789012345678` | `Int64` | unchanged | Text kept |
| `9223372036854775808`, `18446744073709551616` | `Utf8` | unchanged | Text kept: past int64 |
| `"1,234"`, `"1,234.50"` | `Utf8` | unchanged | Text kept: a thousands separator is not a number |
| `"5"` | `Int64` | `5` | Text kept: the quotes are not part of the value |
| `"9278.40"` | `Float64` | `9278.4` | Value equal, text changed: a quoted number is a number |
| `"2024-03-15T12:34:56Z"` | `Timestamp(µs)` | `2024-03-15T12:34:56` | Value equal, text changed |
| an empty cell, or `""`, in a typed or text column | null | an empty cell (`""` when it is the only column, so the line is not blank) | Text kept: empty and null read back the same |
| `NA`, `N/A`, `null` | `Utf8` | unchanged | Text kept: never read as null |
| `99999999999999.99`, `0.1000000000000000055511151231257827` | `Float64` | `99999999999999.98`, `0.1` | Value changed: a double holds about 15 significant digits; the conversion adds a `decimalPrecision` note naming the column |

Only the last row changes a value, and it always adds the note. The other changes keep the number or the instant and change its spelling. The rows that drop `Z` or `+00:00` also lose the zone marker, and each of them adds a `timestampZoneDropped` note; see [Time zones](#time-zones).

### Time zones

The `Z` and `+00:00` rows lose more than spelling for a reader that wants the zone. The Parquet column carries no zone, so a downstream tool reads the instant as a wall-clock time. Every conversion that drops that marker, to any typed output, adds a `timestampZoneDropped` note naming each column and its cell count, and `--fail-on-loss` refuses it; see [Conversion notes](../../notes.md).

A column whose timestamps carry a non-UTC offset or a zone name stays text, so those values are never converted.

### Keeping the exact text

To keep the exact text of every cell, convert with `--all-strings`, which is "Every column as text" under ["Column types"](#every-column-as-text-in-the-desktop-app), or the "Read every column as text" box under the table, in the desktop app; see [Text options](../../cli.md#text--delimited-overrides). Every column is read as text, written to Parquet as `Utf8`, and every cell is written back with the same text. `9278.40`, `1E3`, `TRUE`, `+2.5` and `2024-03-15T12:34:56Z` all return unchanged.

Quotes are not part of a cell. A file whose cells are quoted only where the format requires it comes back byte for byte, while `"5"` comes back as `5`.

To keep a single column as text, use `--column-type NAME=text`; see [Declared column types](../../cli.md#declared-column-types---column-type-and---schema-file).

The cost of `--all-strings` is that a typed reader of the Parquet file sees only text.

## Parallel scanning and Arrow IPC output

A delimited-text or JSONL file of 8 MiB or more is read by a pool of workers when both of these hold. Otherwise one reader reads it.

- The process has more than three CPUs available. JSONL to Parquet needs more than four.
- The [memory budget](parquet-arrow.md#conversion-memory), by default a quarter of the free memory when the run starts, admits the plan.

One reader, not the pool, always reads a file under 8 MiB, a compressed or re-encoded input, delimited text converted to Parquet, delimited text with a custom quote, escape or comment character, a delimited file [too wide for the pool](#time-and-memory-of-very-wide-files), and every other input format.

The rows and values are the same either way. Every output format is byte-identical across the two readers except Arrow IPC.

### Record batches of an Arrow IPC file

An Arrow IPC file (`.arrow`, `.feather`) has one record batch per batch that the reader hands over. Its record-batch boundaries, and therefore its bytes and hash, depend on the reader that ran:

- The sequential reader writes batches of at most 8,192 rows.
- The parallel reader closes a batch at the end of each worker range.

The same 12 MiB CSV is 83 batches on one CPU or under `IQLEB_MEMORY_BUDGET_MB=512`, and 96 on four CPUs. Do not use the hash of an `.arrow` file written from such an input as a cache key across machines, or across runs with different free memory.

The layout is not made uniform for two reasons. The sequential reader's own batches are not a fixed row count: a batch also closes after 8 MiB of input, so a 24 MiB CSV of 2 KiB rows has 4,155-row batches. Re-batching would also change the bytes of the files that the sequential reader writes.

## Limits and memory

### Column limit

A delimited file holds at most 104,857 columns, against 4,096 for JSON and JSONL. Its columns are charged against the [memory budget](parquet-arrow.md#conversion-memory) at 5 KiB each. The budget that a header may use is the memory budget or 512 MiB (104,857 columns), whichever is smaller. `IQLEB_MEMORY_BUDGET_MB` can lower the limit but not raise it above 104,857 columns.

The header is counted before the per-column state is allocated. A header whose columns times 5 KiB exceed that budget is refused with `needs-memory`, for `convert` and `inspect` alike. The message names the file and the column count, for example `'wide.csv' needs more memory to convert than is safe to use — 104,858 delimited-text columns requires 513 MiB; limit is 512 MiB`.

These outputs take fewer columns than the limit:

| Output | Columns it converts |
|---|---|
| Parquet | Up to about 55,500 |
| Arrow IPC | 70,000, for a one-row table |
| `.xlsx` and `.ods` | 16,384 |
| JSON and JSONL | 4,096 |

Delimited text output has no column ceiling of its own.

### Bytes of column names

The bytes of the column names are charged on top of the per-column amount, by their real size. Each name byte, not counting the delimiters, the enclosing quotes or the line end, is charged nine times.

The per-column amount plus that charge must fit the memory budget. A header of a few columns with very long names is therefore refused with `needs-memory`, for `convert` and `inspect` alike, before any copy is allocated. The message names the file and the bytes of names. For a header of many short names, the charge for the name bytes is small beside the per-column amount.

### Outputs with a column ceiling

For a target with a fixed column ceiling, a delimited input is checked from the header's column count, before the body is read or its types are sampled. A file of any size that the target cannot hold is therefore refused at once:

- JSON and JSONL above their field ceiling.
- `.xlsx` and `.ods` above their column ceiling.
- Parquet above the columns that its encoders admit within the writer's memory allowance. A lowered `IQLEB_MEMORY_BUDGET_MB` lowers that number.

The sentences are those that the writers print. A file that is both too wide and has a repeated header name or a ragged row gets the column sentence first. A target without a ceiling reports the repeated name or the ragged row. `--dry-run` plans without checking a header, so it does not make this check.

### Time and memory of very wide files

A wide delimited file is decoded in batches with a floor of rows, so the set-up cost per column of a batch is not paid again for every few rows. The reader's peak memory per column stays at the 5 KiB charge up to the column limit. A file too wide for a chunk of the worker pool to hold that floor is read by one sequential decoder instead, which is also faster for it.

The time per cell of a very wide file still grows mildly with the number of columns, because part of the decoding cost is per column and is not batch set-up.

## Implementation

### The reader

The reader is in `core/src/read/csv.rs` and `core/src/read/csv/`.

- The desktop app takes the delimiter and encoding that it shows from `iqleb_core::delimiter_in_use` and `iqleb_core::encoding_in_use`. It recognizes a `sep=` line by reading the file once as `.csv` and once as `.tsv` with detection off: only a declaration gives both the same delimiter.
- The Arrow CSV decoder strips a leading byte order mark from every decoder it starts. Iqleb feeds each one a line break first, so that a mark at the start of a parallel chunk stays data.
- The CSV tokenizer ends a comment only at a line feed. The reader therefore rewrites a lone carriage return that ends a comment line to a line feed in the bytes that it hands to the tokenizer, without copying the file.
- Every sequential read of the file ends an unfinished comment line with a line feed before the CSV tokenizer sees the end of the input, because the tokenizer otherwise emits that line as a record.
- The reader and the writer share one predicate for [padded numbers](#padded-numbers-in-text-columns), so they cannot disagree.

### The check of decimal digits

The check behind the `decimalPrecision` note is exact integer arithmetic for a plain `digits.digits` cell of at most 19 digits and 22 decimal places. A 20-digit mantissa would overflow the 64-bit digit accumulator, and 22 places keep the 128-bit products in range. Longer cells, exponent forms, padded cells and exact ties are checked against the digits that arrow prints, with the same result.

### The memory charge per column

The 5 KiB charge covers the 3.5 KB per column that the reader holds for names, the Arrow schema, the type sample and the decoders, and the 4.8 KB per column that a Parquet conversion peaks at. The structures behind the cost per column are:

- the name list;
- the inferred, rebuilt and output Arrow schemas;
- the type sample;
- the per-column decoders;
- the `inspect` column list and sample;
- each writer's own state: the header row, the Parquet column writers and metadata, the `.xlsx` and `.ods` shared strings and column records, and the JSON key table.

`core/tests/csv_header_columns_memory.rs` measures the peak heap per column of `inspect` and of `convert` with a counting allocator. The header has short names (`c0`, `c1`, ...) over one row of `1`, at each writer's reachable width. The test asserts that each peak stays at or below the 5 KiB charge. It reads delimited text at the limit of 104,857 columns. The measured peaks are:

| Output | Columns | `inspect`, per column | `convert`, per column |
|---|---|---|---|
| Delimited text (TSV) | 131,072, measured above the column limit | about 2.1 KB | about 1.9 KB |
| Arrow IPC | 70,000 | about 2.1 KB | about 1.9 KB |
| `.xlsx` | 16,384 | about 2.3 KB | about 2.5 KB |
| `.ods` | 16,384 | about 2.3 KB | about 2.3 KB |
| JSON and JSONL | 4,096 | about 3.2 KB | about 2.9 KB |
| Parquet | 55,512 | 2.1 KB | 4.8 KB |

Parquet needs more for `convert` because the writer's encoders, page buffers and metadata sit on top of the reader's state. The charge is 5 KiB so that it covers this peak.

### The charge for name bytes

The nine charges per name byte stand for the copies kept at once:

- of the names read from the header: the inferred schema, the rebuilt schema, the output schema and the precision tally;
- of the `inspect` column list and sample;
- of the writers: the header row, the rounding and non-finite notes, the values verification, JSON keys, and the `.xlsx` and `.ods` shared strings.

A counting-allocator test converts a header of a few long names to each text and sheet writer and runs `inspect`, at one size and at eight times it. It holds the retained bytes per name byte at or below that count. The most that any format kept was 7 copies for CSV, TSV, JSON, JSONL, Arrow, `.xlsx` and `inspect`, 6 for `.ods` and 9 for Parquet, which is why the count is nine.

### Tests

| Test | What it pins |
|---|---|
| `core/tests/delimited_messy_corpus.rs` | Every row of [Messy file shapes](#messy-file-shapes), by converting a small hand-written fixture to `.xlsx` and reading the workbook back |
| `core/tests/csv_parquet_round_trip_table.rs` | Every row of the [round trip](#round-trip-csv-to-parquet-and-back) table (the Parquet type, the text written back and the notes), the `--all-strings` and `--column-type NAME=text` sentences, and an unquoted empty cell in a typed and a text column. The table was measured with `iqleb convert` and `iqleb inspect` |
| `core/tests/csv_header_columns_memory.rs` | The peak memory per column against the 5 KiB charge |
| `core/tests/wide_csv_batch_cost.rs` | The memory per column of wide files against the charge |
| `core/src/read/csv/wide_batch_cost_tests.rs` | That batch set-up is spread over the rows, by counting decoder set-ups and rows per batch instead of comparing two wall-clock timings |
