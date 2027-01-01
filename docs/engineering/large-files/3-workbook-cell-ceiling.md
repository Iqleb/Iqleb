# Large files: the workbook cell ceiling

This page describes how Iqleb bounds the memory, work and disk that one workbook can claim, and why each bound has its value. It covers the checks before `calamine` reads a whole workbook, the two passes of the streaming `.xlsx` reader, and the writing of very large `.xlsx` sheets.

For the limits and refusals as a user sees them, see [Workbook limits and refusals](../../reference/formats/tabular/workbook-limits.md) and [Legacy Excel workbooks](../../reference/formats/tabular/legacy-excel.md).

## The workbook cell ceiling

`calamine` expands a repeat run of an `.ods` sheet into real cells, and it materializes every `.ods` sheet before one is chosen. A small file could therefore use up the memory of the machine in the middle of a conversion. Iqleb estimates the memory of an `.ods` workbook before it hands the file to `calamine`, and compares the estimate with one budget for all sheets:

- The budget is 25% of the physical memory available when the measurement is taken, and never less than 64 MiB. A machine with 8 GiB available has a budget of 2 GiB.
- On Linux, the memory limit of a cgroup minus its anonymous memory caps the measurement before the 64 MiB floor is applied. Page cache that the kernel can reclaim is left out of that subtraction.
- `IQLEB_MEMORY_BUDGET_MB` replaces the measured budget, and the whole value counts, not a quarter of it.
- One process admits one whole-workbook read at a time, so concurrent conversions cannot each claim the same budget.

For the measurement in a batch and for the admission of reads, see [process resource admission](2-resource-admission-and-expansion-ceiling.md#process-resource-admission) and [admission of whole-sheet workbook reads](2-resource-admission-and-expansion-ceiling.md#admission-of-whole-sheet-workbook-reads).

An estimate above the budget stops the conversion with a message, instead of an out-of-memory crash:

```
'sales.ods' needs more memory to convert than is safe to use — sheet 'Sales'
declares 68,000,000 cells (~6.1 GiB) — above the 2.0 GiB safety limit. Split the
workbook or export a smaller range.
```

The error has the kind `needs-memory`. The command line prints it as a single line, exits with a nonzero code and leaves no partial output. The desktop app shows the notice "File is too large to convert".

This ceiling does not apply to `.xlsx` and `.xlsm` workbooks that the streaming reader reads, because that reader never builds a `Range` of the whole sheet. The streaming reader declines a workbook when it [cannot find the sheet to read](../../reference/formats/tabular/spreadsheets.md#workbooks-that-cannot-be-streamed), and `calamine` then loads it whole. Such a workbook is [checked against the memory budget](#size-of-an-xlsx-or-xlsm).

Other limits hold in the streaming reader:

- An archive whose ZIP central directory declares more than 32 GiB of uncompressed data in total is refused. This fixed limit protects work and disk use. It does not stand in for the memory of a sheet grid.
- Two ratio ceilings bound what a small archive can make the reader [inflate or write](#inflated-parts-and-resolved-cell-text-xlsx-xlsm).
- The [extent of a sheet](../../reference/formats/tabular/workbook-limits.md#extent-of-a-sheet) and the [conversion charge](../../reference/formats/tabular/workbook-limits.md#conversion-charge) have fixed limits that do not depend on the memory budget.

### Cell text that is copied

`calamine` copies the text of a cell into every cell that repeats it or refers to it. A short file can therefore expand into far more memory than its cell count suggests, so the pre-flights charge the expanded text next to the cost of each cell.

| Format | Charge for text | Charge for each cell |
|---|---|---|
| `.ods` | 3 times the expanded bytes: the measured peak of the cell, the Arrow batch and the output text | 96 bytes, and more for a cell that [holds strings](#cost-of-an-ods-cell) |
| `.xls` | By record; see [the per-cell charge](2-resource-admission-and-expansion-ceiling.md#the-xls-and-xlsb-per-cell-charge) | By record, in the same place |
| `.xlsb` | By [weights of its own](#weights-of-an-xlsb-text-cell) | 96 bytes for each cell of the bounding box. A formula adds 96 bytes and 4 times the bytes of its record |
| `.xlsx`, `.xlsm` in the streaming reader | 3 times the resolved bytes, in the [conversion charge](../../reference/formats/tabular/workbook-limits.md#conversion-charge) | 32 bytes for a cell that is not empty, 32 more for a formula and 32 more for a text cell |
| `.xlsx`, `.xlsm` that the streaming reader hands to `calamine` | About 4 times the bytes | 96 bytes for each cell of the bounding box; see [Size of an .xlsx or .xlsm](#size-of-an-xlsx-or-xlsm) |

Except for the streaming reader, the charge is compared with the same budget as the cell count. A refused file converts with a larger `IQLEB_MEMORY_BUDGET_MB`. Otherwise it has to be split, or its repeated or shared text reduced.

The refusal is the same sentence as for the cell count, so its cell count and its size describe the charged estimate:

```
'sales.ods' needs more memory to convert than is safe to use — sheet 'Sales'
declares 2,001 cells (~5.6 GiB) — above the 3.3 GiB safety limit. Split the
workbook or export a smaller range.
```

A sheet whose expanded text fits converts. A short cell repeated 1,048,576 times, empty repeated cells and sparse repeated rows of numbers cost a few megabytes of text charge.

#### What counts as text in an .ods

The text of each cell is multiplied by its `table:number-columns-repeated` and by the `table:number-rows-repeated` of its row, and summed for each sheet and across the workbook. These bytes count:

- the content of `text:p` and its CDATA sections;
- the values of `office:string-value`, `office:date-value`, `office:time-value` and `table:formula`;
- the `text:c` characters of each `text:s` space run, 1 when the attribute is missing. A count that is not an unsigned whole number, such as `-1`, counts as 0;
- 1 byte for each `text:tab` and `text:line-break`;
- 4 bytes for each character or entity reference (`&#x78;`, `&amp;`), which is the largest that a reference can decode to.

Three rules follow what `calamine` does:

- Text inside an `office:annotation`, up to its first closing tag, is not charged, because `calamine` skips exactly that qualified name. An element of any other name or prefix, such as `annotation` or `text:annotation`, is charged.
- The largest single cell of the workbook is charged two more copies, because its string doubles while `calamine` builds it.
- Every attribute is read by its exact qualified name, such as `text:c`, `office:string-value`, `table:number-columns-repeated` or `table:number-rows-repeated`, and the first occurrence wins. An unprefixed `c` or `string-value` in front of the qualified attribute hides nothing and is not read in its place. A tag that repeats an attribute before the scan has found all that it looks for is refused as malformed XML.

The charge is made from the scan of `content.xml`, before `calamine` expands any repeat. It is part of the one cumulative budget, so `--jobs` does not multiply it.

One pass over `content.xml` gives each XML event to both the scan of the sheet extents and the scan of the text. An error of the extents and a refusal for the extent are reported before an error of the text scan, wherever in the part it is.

#### Cost of an .ods cell

| Part of the charge | Bytes | Constant in `core/src/read/dimensions/limits.rs` |
|---|---|---|
| Every expanded cell | 96 | `ODS_CELL_BYTES` |
| The string of a cell, in addition | 64 | `ODS_STRING_CELL_BYTES` |
| A formula, in addition | 64 | `ODS_FORMULA_BYTES` |
| A number cell that may show zero-padded digits, in addition | Three strings, 192 | |

The reasons for these figures:

- The reader stores every cell as a 32-byte `Data` and holds the expanded sheet while the batches are built. A charge of 32 bytes is below the measured peak of a numeric or a blank cell. 96 bytes, three `Data`, cover the measured peak of a repeated numeric cell and of a repeated blank cell. The check of the declared cells uses the same 96 bytes.
- The string of a cell comes from a `text:p`, an `office:string-value`, an `office:date-value` or an `office:time-value`. It is counted once for each cell that it fills. A cell with text and a formula holds two strings.
- A string allocation has a floor of about 32 bytes, whatever the length of the text. A text cell of one byte holds about four times what a flat 32 bytes and the text copies would charge. With 96 plus 64, a text cell is charged 160 bytes, which is above the measured peak of a short text cell, repeated or ordinary.
- A plain number cell that shows zero-padded digits, such as `00123`, converts as that text. The scan of `content.xml` holds a list entry and one copy of the text, and the sheet holds another copy. The list grows by an eighth at a time, and by at most 2^20 entries. A character reference in the text of a number cell counts as such digits.

#### A cell too large for a batch

The pre-flight also refuses a cell whose text cannot fit one 64 MiB pipeline batch, before `calamine` builds it. The largest cell of a sheet, plus a margin of 1 MiB for the offsets and the other columns of its row, may not exceed the batch limit. The refusal uses the same wording and names the 64 MiB limit.

Without this check, one `text:s` run of 200 to 650 million spaces passes the charge and is refused only by the batch limit, after `calamine` has built the string. On a release build without the check, the peak was about 5 times the text: 1,441 MiB for 300 million spaces, which are about 286 MiB.

#### Text in an .xls

The text is the UTF-8 length of the shared string behind each `LABELSST` cell, of each `LABEL` and `RSTRING` cell, and of each `STRING` record with the text result of a formula. It is summed across the sheets of the workbook.

- The shared string table is the last `SST` in the workbook globals, which is the one that `calamine` reads.
- A compressed string counts 2 bytes for each character above U+007F.
- A UTF-16 string counts its UTF-8 length. A surrogate pair is 4 bytes. An unpaired surrogate is 3 bytes, the length of the replacement character that `calamine` writes for it.

#### Text in an .xlsb

Each text cell is charged from its length in UTF-16 units and in UTF-8 bytes, summed across the worksheet parts of the workbook. This holds for a cell that names a shared string (`BrtCellIsst`, `BrtShortIsst`) and for one that stores its own text (`BrtCellSt`, `BrtShortSt`, `BrtFmlaString`, `BrtCellRString`).

- A stored text counts the units that the cell declares and no more.
- An item of the shared-string table that is larger than the 1 MiB record cap is charged at 3 bytes for each UTF-16 unit and keeps its index.
- An unpaired surrogate is 3 bytes.

All of it is counted in the one pass that looks for records to rewrite. A sheet part is therefore decompressed once for the charge, the check for repeated coordinates and the extent.

#### Weights of an .xlsb text cell

A text cell of an `.xlsb` is charged by weights of its own, in addition to the 96 bytes for each cell of the bounding box. The charge of one text is:

`cell + unit × U + byte × B + (knee unit × U + knee byte × B) × min(U, knee) / knee`

`U` is the length in UTF-16 units and `B` the length in UTF-8 bytes. The last term rises with the length of the text up to the knee. Past the knee, its cost for each unit and byte is flat. The division rounds down.

| Text | `cell` | `unit` | `byte` | `knee` | `knee unit` | `knee byte` |
|---|---|---|---|---|---|---|
| A reference to shared text | 104 | 0 | 1 | 512 | 1 | 2 |
| Text stored in the cell record | 120 | 2 | 0 | 256 | 2 | 2 |
| An item of the shared-string table | 32 | 1 | 0 | 128 | 1 | 1 |

The table is charged once to a workbook that names it.

A workbook whose widest sheet has more than one column pays one more term: three quarters of the text charge, times the number of columns beyond the first, divided by the number of text cells. The number of columns in this term is capped at the number of text cells. The weight of the term is above the peaks measured for ASCII, Latin and CJK text across layouts. A workbook whose widest sheet has one column does not pay it.

The charge is compared with the budget in three ways:

- The text charge alone, plus a fixed 64 MiB for the conversion itself when the workbook has text cells.
- The 96 bytes for each cell of the bounding boxes, plus the charge for formulas.
- The sum of the text, the cells and the formulas, without the fixed 64 MiB.

The weights come from measurements of the conversion over record kinds, ASCII and CJK text, and cell lengths from one character to the longest that a cell can hold. They are set above those measurements with a margin. They are in `text_cell_size` and `text_width_size` in `core/src/read/dimensions/limits.rs`; [Tests](#tests) names the tests that pin them.

The charge is therefore an estimate with a margin, not a measurement of the sheet. A sheet whose real peak is below the budget by less than the margin can be refused although it would convert. A larger `IQLEB_MEMORY_BUDGET_MB` converts it.

### Inflated parts and resolved cell text (`.xlsx`, `.xlsm`)

A file of a few megabytes can make the streaming reader do gigabytes of work in two ways. Each has a ceiling of the same shape as the rule for [compressed text](2-resource-admission-and-expansion-ceiling.md#the-expansion-ceiling-on-compressed-text): the larger of a fixed floor and a multiple of the size on disk. Each bounds the whole workbook and not one sheet, so `--sheet all` cannot multiply it by the number of sheets.

| Work | Ceiling | Refusal |
|---|---|---|
| XML that inflates far beyond the file | The larger of 1 GiB and 100 times the size on disk | `decompression-bomb`, naming the largest part |
| Shared strings copied into cells | The larger of 1 GiB and 500 times the size on disk | `decompression-bomb`, naming the sheet |

#### XML that inflates

Before any sheet is inflated, Iqleb adds up the uncompressed sizes that the ZIP directory declares for every sheet part that the workbook lists, its shared-strings part and its styles part.

- The check runs for every selection: `convert` of one sheet, `--sheet all`, `inspect` and `--list-sheets`. `--sheet all` converts the sheets of one file one after another, so a ceiling for each sheet would let each of them pass.
- Parts that are not among those three kinds (`[Content_Types].xml`, `docProps/*`, themes, media) are not counted. A damaged size field on one of them does not refuse a workbook.
- The ZIP reader never produces more bytes than a part declares. The second pass over a sheet checks the declared size of the part that it opens against the same ceiling, so a file that is replaced between the passes cannot slip past.
- Each thread remembers the last file that it checked, by path, length, modified time and ceiling, and skips the check while all four are unchanged. The memory is kept for each thread, so a check of another workbook on another thread cannot make this thread read the workbook part again.

The counted parts of a file therefore hold at most `max(1 GiB, 100 × size)` of XML in total. A plain numeric workbook of 1,048,575 rows × 20 columns (878 MiB of XML) takes about 34 s to convert to CSV on a 4-CPU Linux host, about 40 s per GiB.

The refusal is this sentence:

```
'sales.xlsx' expands to 3.0 GiB of XML parts (the largest is
'xl/worksheets/sheet1.xml', 3.0 GiB) when decompressed, above the 1.0 GiB
safety limit — this can be a corrupt file or a crafted "decompression bomb".
Convert a smaller export instead.
```

#### Shared strings copied into cells

A shared string is stored once and a `<c t="s">` cell is about 25 bytes, but every such cell writes the whole string. Iqleb adds the decoded length of every shared string that a cell resolves to, with entity references and CDATA resolved as the cell is written, to one counter. A string that has to be read from the table again counts its stored length when that is larger.

- The counter belongs to the conversion, and the sheets of a `--sheet all` run share it. Twelve sheets that each repeat one long string stop at the same ceiling as one sheet that repeats it twelve times.
- Sheets that separate commands convert each start their own count. So do the sheets of a run that has more shared inputs than its [open-file allowance](../../reference/formats/tabular/workbook-limits.md#how-many-workbooks-a-run-shares).
- The first pass over a sheet runs before any output of that sheet exists, so a refused sheet writes nothing.
- Inline strings and formula strings are not counted. Their text is in the sheet part, which the first ceiling bounds.

#### Measurements on legitimate files

- The highest compression ratio of any `.xml` part in the 24 repository `.xlsx`, `.ods` and `.docx` fixtures is 6.7.
- In 302 generated workbooks (repeated and unique strings, 32,767-character strings, rich text, sparse rows, 1,048,575 rows of identical numbers), the highest ratio is 163.5, on a 48 KiB shared-strings part. The largest parts (305 MB and 250 MB of sheet XML) compress 14.7:1 and 16.5:1.
- Workbooks of 20 and 30 sheets of 100,000 rows × 16 columns declare 1.49 GB and 2.24 GB of XML in a 368.5 MB and a 552.7 MB file. That is 4.04 times the file size against the ceiling of 100 times, and both convert.
- The resolved text of a workbook with 1,048,575 rows of three repeated categories of 5 to 85 characters is 175 MB from an 11.7 MB file, 14.9 times its size.
- A 7 KB workbook that repeats 32,767-character strings reaches 1,362 times its size, but resolves 9.6 MB, far below the floor.

### Repaired copies for calamine

Iqleb changes some workbooks before `calamine` opens them. It writes the changes into a temporary copy, and the source file is not modified.

#### Staged copy of an .ods

Iqleb scans `content.xml`, up to the [same ceiling as the pre-flight](#the-ods-contentxml-ceiling), for three things:

- whitespace-only text outside `text:p` paragraphs, such as between the elements of a `table:table-row`, which `calamine` refuses;
- a [non-standard namespace prefix](../../reference/formats/tabular/workbook-limits.md#ods-namespace-prefixes);
- text in a cell that has no value type.

Only when it finds one of them does it write a temporary stored ZIP with `mimetype`, `META-INF/manifest.xml` and the changed `content.xml`. The copy uses disk equal to the changed `content.xml`. It is deleted once the sheet is loaded, or, for a workbook that several sheet jobs share, when the run releases the workbook. A file with none of these takes no extra copy.

#### Repairs of an .xls

Iqleb reads the compound-file directory and walks the records of the `Workbook` stream up to the first `EOF`, which ends the globals section. It keeps only the shared string table and its `CONTINUE` records in memory, which the file size bounds.

A temporary copy of the file is written only when a repair is needed, and all repairs share it. A workbook that needs several costs the same disk and time as one that needs one. Each repair overwrites bytes in place, so the stream keeps its size. The copy uses disk equal to the workbook and is deleted once `calamine` has loaded it.

The repairs on this page are the following. [Legacy Excel workbooks](../../reference/formats/tabular/legacy-excel.md) describes the others.

| Repair | Reason | Change |
|---|---|---|
| Surrogate pairs | `calamine` decodes the UTF-16 run of each record on its own, so a surrogate pair cut between two records reads as two U+FFFD | When a high surrogate ends a record and a low surrogate begins the continuation, the high surrogate moves across the boundary and the two record lengths are adjusted |
| Code page of a BIFF8 workbook | BIFF8 strings are UTF-16 whatever the `CODEPAGE` record says | The two data bytes of a record that is not 1200 become 1200 |
| Code page of a BIFF5 workbook | `calamine` can decode 10000 and 1252 | `0x8000` becomes 10000 and `0x8001` becomes 1252. A double-byte code page is refused with a message that names it, instead of being read as garbled text. For the other pages, see [Code pages in .xls](../../reference/formats/tabular/legacy-excel.md#code-pages-in-xls) |
| `FORMAT` index, BIFF8 and BIFF5 | `calamine` 0.36.1 keeps a `FORMAT` record only when its index is 5-8, 23-26, 41-44, 63-66 or 164-382. A date format that SheetJS (56, 60, 61) or Gnumeric (50, 51, 52) declares below 164 then reads as a plain number. Versions from 0.39.0, and so the pinned 0.40, read any index. The repair is kept as a [guard against the behavior of earlier versions](../../reference/formats/tabular/legacy-excel.md#implementation) | Each index outside those ranges moves to the lowest index in 164-382 that no `FORMAT` or `XF` record uses, in that `FORMAT` record and in every `XF` that names it |

The `FORMAT` walk holds one `(index, offset)` pair for each such `FORMAT` or `XF` record, and a 64 KiB flag table. Its memory grows with the record count, and its time is linear in the globals section. The format records stay as they are when the workbook has two such `FORMAT` records for one index, a truncated `XF` record or no free index in 164-382, or when the stream is neither BIFF8 nor BIFF5.

Every record advances a walk by at least its four-byte header, so a crafted chain of records cannot loop.

A `Workbook` stream under 4,096 bytes lives in the mini stream of the compound file. The walk follows the mini FAT and the sector chain of the root entry to read it. Such a stream is too small to hold a split table.

A workbook whose container cannot be followed is refused by the [container checks](../../reference/formats/tabular/legacy-excel.md#container-checks-for-xls) before `calamine` opens it. A globals section that passes those checks and that a repair cannot parse goes to `calamine` without that repair.

#### Limit on CONTINUE records

Iqleb counts the `CONTINUE` records that follow the shared string tables of a workbook, all tables together. A workbook with more than 32,768 of them is refused as `invalid-data`. The walk stops at the first record past the limit, so the check allocates nothing for the records that it refuses. A `CONTINUE` record that does not follow a shared string table, directly or within its run, is not counted.

`calamine` reads the run by removing the front of a list of slices once for each record, so the time grows with the square of the run. No check of byte counts sees this, because empty or tiny records add almost no bytes.

The limit is a trade-off and not a proof of speed:

- The limit bounds only the work that the `CONTINUE` records add. The cost also grows with the number of strings, so the limit does not promise a speed.
- Excel and LibreOffice write one `CONTINUE` for each 8 KiB of strings, about 4 to 8 for a 32,767-character string. A workbook is refused only when its string table holds roughly 270 MB of text, or when a producer splits the table into thousands of tiny records, which no known producer does.
- Raising the limit raises the slowest admitted run with it. Lowering it refuses more valid workbooks.

`calamine` reads the continuation chains in sheet records linearly, so they need no limit.

### The `.ods` content.xml ceiling

The pre-flight streams the whole `content.xml` of an `.ods` through the prefix rewrite once, for the extents and the text together, before it counts cells. The staging copy streams it again. No pass holds the part. Each reads the ZIP entry through a 64 KiB buffer, so the memory that a pass needs depends on the largest single XML event, not on the size of the part.

The accepted size is `max(budget / 2, 64 MiB)`, capped at 4 GiB. The budget is the one that the cell ceiling uses:

| Budget | Ceiling |
|---|---|
| 256 MiB, on a machine with 1 GiB available | 128 MiB |
| 4 GiB, on a machine with 16 GiB available | 2 GiB |
| `IQLEB_MEMORY_BUDGET_MB=2048`, on any machine | 1 GiB |

The cap of 4 GiB, exactly 4,294,967,295 bytes, is the largest `content.xml` that the writer emits without ZIP64.

#### How a part is checked

- The size that the ZIP directory declares is tested against the ceiling before any byte is inflated. A declared size over the ceiling that no stored or Deflate entry could hold is a [damaged-file refusal](../../reference/formats/tabular/workbook-limits.md#declared-sizes-that-cannot-be-true).
- Every pass reads the part through a reader that stops one byte past the ceiling. The ZIP reader stops a part that holds more than it declares as unreadable, and a part that would pass the ceiling is refused. A part is never cut short and read as if it were whole.
- A part over the ceiling is refused with `needs-memory` and `content.xml is larger than the <ceiling> ODS dimension pre-flight limit, so Iqleb can't safely estimate the sheet size`.
- Invalid UTF-8 is detected as the part streams. It is reported as `content.xml: invalid utf-8 sequence of <n> bytes from index <i>`, with the index counted in the renamed bytes.

#### How a part is rewritten

One streaming rewriter (`core/src/read/excel/ods_stream.rs`) renames prefixes, strips indentation and adds the missing value type of a text cell. It reads events from the entry, copies the bytes between events unchanged, and writes the changed tags to its output as it goes. Its buffers hold one XML event and one output chunk. While it looks for text in a cell without a value type, it also holds that cell, up to 1 MiB past the tag.

The pre-flight parses the output of the rewriter, without the strip. The staging copies the output, with the strip, into the staged ZIP entry. It first runs the rewriter with its output discarded and stops at the first change, so a part that needs no change is not copied to disk. Only then does it run the rewriter again into the temporary file.

The output of a rewrite is charged: the part plus its copy must stay within four ceilings. Past that, the refusal is `preparing content.xml (<size>) for the spreadsheet reader would take more than <four ceilings>, so Iqleb can't safely convert it`. The charge stands for the disk that the staged copy would use and bounds hostile growth. It does not stand for memory, so the factor of four does not depend on the divisor of the budget. The size of the allowance in bytes does, because it is a multiple of the ceiling.

The allowance is a multiple of the ceiling and not of the part, because a legitimate rename grows a part by a factor that depends on its tags:

| Change | Growth |
|---|---|
| `<o:a/>` to `<office:a/>` | 1.8 times |
| An unprefixed default-namespace `<a/>` to `<office:a/>` | 2.75 times |
| `<a></a>` to `<office:a></office:a>` | 3 times. The longest prefix is `office`, so this is the most that a valid element grows |
| A `"` inside a single-quoted attribute value, in a tag that the rewriter changes | 6 times, because it is written as `&quot;` |

The part is at most one ceiling. Renamed prefixes alone make its copy at most three more, so a part that grows only by renaming always fits. The growth of 6 times is what the allowance stops: a large part with many such quotes can be refused, although it is valid XML. Dropping indentation alone never grows a part, so the strip-only pass is not charged.

- A staged entry is written as ZIP64 when the largest copy that the allowance permits, four ceilings less the part, passes 4 GiB, whatever the size of the part.
- Staging never falls back to the raw file after a refusal for growth.
- A rewrite that cannot follow the document, because of malformed XML or more than 256 namespace bindings in scope, does not refuse. The pre-flight reads the raw part instead, which it [refuses when it cannot parse it](#size-of-an-ods). Staging falls back to a strip-only pass that does not track namespaces.
- A part that begins with two byte order marks is not staged, and the file is [refused as damaged](../../reference/formats/tabular/workbook-limits.md#ods-indentation-whitespace).
- A file whose manifest or `mimetype` part is over 64 MiB is not staged. The part is never cut at a smaller size.

#### Why the divisor is 2

The divisor rests on a measurement, not on a bound. No pass holds the whole part, so the peak of `iqleb convert x.ods -o x.csv` is what `calamine` and the cells need, plus a few megabytes.

- The measured peak is at most 0.93 times the part, for parts of 128 to 768 MiB under a ceiling of 2 GiB. No part at the ceiling was measured. If the ratio holds up to there, a part at the ceiling peaks under half the budget.
- The divisor is not lower, because the sheet that `calamine` builds is not the part. A sheet of string cells can need more than one byte of memory for each byte of XML. That memory is charged separately against the cell ceiling.
- A divisor of 4 would fit a pre-flight and a staging that each hold the part and a copy of it.
- A fixed ceiling of 64 MiB is too low. LibreOffice reaches it at about 48,000 rows of 10 columns, 3 MB on disk.

The table compares the streaming build with a build whose pre-flight and staging hold the part. Both were measured the same way: peak resident memory of `iqleb convert x.ods -o x.csv`, release build, Linux, `IQLEB_MEMORY_BUDGET_MB=4096`, maximum resident set size of the child, three runs each, files made with the script under the table.

| Input | `content.xml` | Peak, part held | Peak, part streamed | Per byte of part, streamed |
| --- | --- | --- | --- | --- |
| 256 MiB, indented | 256 MiB | 520 MiB | 220 MiB | 0.86x |
| 256 MiB, indented, `t:` for the table namespace | 256 MiB | 550 MiB | 238 MiB | 0.93x |
| 768 MiB, 10 numeric cells a row, LibreOffice tag layout | 768 MiB | 781 MiB | 647 MiB | 0.84x |
| 768 MiB, indented | 768 MiB | 1,524 MiB | 627 MiB | 0.82x |
| 768 MiB, indented, `t:` for the table namespace | 768 MiB | 1,614 MiB | 679 MiB | 0.88x |
| 128 MiB of `<o:a/>`, the densest prefixed rename (1.8x growth) | 128 MiB | 375 MiB | 18 MiB | 0.14x |
| 128 MiB with 4,000 quotes in a single-quoted attribute | 128 MiB | 906 MiB | 16 MiB | 0.12x |

The last two rows end in the refusal of an empty sheet after the passes, which is where their peak is taken. `soffice` was not available on the measuring machine, so the table has no file written by LibreOffice.

A build whose rewrite has no bound and does not free the original peaks higher:

| Input | Peak |
|---|---|
| 768 MiB, indented, renamed prefixes | 2,410 MiB (3.1x) |
| 840 MiB, indented, renamed prefixes | 2,635 MiB |
| 128 MiB with attribute values full of quotes | 904 and 1,665 MiB (7x and 13x) |

The last row has two measured peaks. The record does not say how the two runs differ, so they show only the range.

#### Reproducing the measurement

Make a file with `python3 -I gen_ods.py <shape> <MiB> x.ods`, where `gen_ods.py` is the script below. The shapes are:

- `plain`: LibreOffice tag layout, no whitespace;
- `indented`;
- `renamed`: indented, with `t:` for the table namespace;
- `dense`: `<o:a/>` repeated;
- `quotes`: rows whose attribute holds 4,000 quotes.

Measure the peak under `ulimit -v 8000000` and `IQLEB_MEMORY_BUDGET_MB=4096`:

```sh
python3 -c 'import resource,subprocess,sys;subprocess.run(sys.argv[1:],stdin=subprocess.DEVNULL);print(resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss//1024,"MiB")' iqleb convert x.ods -o x.csv --overwrite
```

Pin the budget as shown. Otherwise it follows the available memory, and a measurement on a busy machine can be refused instead of converted.

```python
import sys, zipfile

shape, mib, out = sys.argv[1], int(sys.argv[2]), sys.argv[3]
O, T, X = (f"urn:oasis:names:tc:opendocument:xmlns:{n}:1.0" for n in ("office", "table", "text"))
t = "t" if shape in ("renamed", "dense", "quotes") else "table"
o = "o" if shape in ("dense", "quotes") else "office"
nl, gap = ("\n", "\n  ") if shape in ("indented", "renamed") else ("", "")
head = (
    f'<{o}:document-content xmlns:{o}="{O}" xmlns:{t}="{T}" xmlns:text="{X}">'
    f'<{o}:body><{o}:spreadsheet><{t}:table {t}:name="Sheet1">'
)
tail = f"</{t}:table></{o}:spreadsheet></{o}:body></{o}:document-content>"


def unit(r):
    if shape == "dense":
        return "<o:a/>"
    if shape == "quotes":
        return f"<t:table-row a='{chr(34) * 4000}'/>"
    cells = "".join(
        f'<{t}:table-cell {o}:value-type="float" {o}:value="{(r * 31 + k) % 100000}">'
        f"<text:p>{(r * 31 + k) % 100000}</text:p></{t}:table-cell>{gap}"
        for k in range(10)
    )
    return f"<{t}:table-row>{gap}{cells}{nl}</{t}:table-row>{nl}"


with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
    z.writestr(
        zipfile.ZipInfo("mimetype"),
        "application/vnd.oasis.opendocument.spreadsheet",
        compress_type=zipfile.ZIP_STORED,
    )
    z.writestr(
        "META-INF/manifest.xml",
        '<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" '
        'manifest:version="1.3"><manifest:file-entry manifest:full-path="/" '
        'manifest:media-type="application/vnd.oasis.opendocument.spreadsheet"/></manifest:manifest>',
    )
    with z.open("content.xml", "w", force_zip64=True) as f:
        f.write(head.encode())
        size, row = len(head), 0
        while size < mib << 20:
            part = unit(row).encode()
            f.write(part)
            size, row = size + len(part), row + 1
        f.write(tail.encode())
print(row)
```

#### What the ceiling covers

The ceiling covers the read of the pre-flight, the reads and rewrites of the staging, and the size that the writer produces.

The writer applies the same ceiling to the `content.xml` that it writes, so the reader accepts a table that the writer accepted when the available memory is the same. Unless `IQLEB_MEMORY_BUDGET_MB` pins the budget, it is measured again for a later read. The ceiling moved between 755 and 854 MiB in one series of measurements on one machine, so a file written near it can be refused later or on another machine.

The ceiling does not cover the allocations of `calamine` while it loads the sheet, the scan for cell corrections, or the Arrow and output buffers. The cell ceiling and the batch limits bound those. Under a tight `ulimit -v` they can still fail where Iqleb has no reservation to refuse.

### How each format declares its size

The workbook formats expose different amounts of cheap size information.

#### Size of an .ods

OpenDocument has no attribute for the bounding box of a sheet, but it has `table:number-rows-repeated`. `calamine` expands a repeat run into real rows, so a file under a kilobyte can demand gigabytes. An 820-byte `.ods` with `number-rows-repeated="500000"` and one data row materializes 500,002 rows. The decompression-bomb guard cannot see this, because the uncompressed XML is under a kilobyte and the growth happens after parsing.

Iqleb therefore sums the repeat runs. It skips the trailing empty run that LibreOffice writes for the unused rest of a sheet, because counting that run would refuse ordinary spreadsheets.

An `.ods` without a `content.xml` passes the pre-flight and goes to the normal reader. A `content.xml` that the pre-flight cannot parse, or a repeat count that is not a whole number, is refused, and the reason in the message starts with `content.xml:`.

#### Size of an .xls or .xlsb

A scan of the cell records bounds the sheet before `calamine` materializes it. For an `.xls`, the scan also reads the declared `DIMENSIONS`. See [the per-cell charge](2-resource-admission-and-expansion-ceiling.md#the-xls-and-xlsb-per-cell-charge).

#### Rewritten records of an .xlsb

Before `calamine` opens an `.xlsb`, `core/src/read/excel/xlsb.rs` scans each worksheet part, such as `xl/worksheets/*.bin`. A part that starts with `BrtBeginSheet` is rewritten when it holds one of these records:

- a short cell record of MS-XLSB (`0x0C`-`0x12`), which `calamine` skips in versions before the pinned 0.40. The pinned version reads these records, and the rewrite is kept as a [guard against the behavior of earlier versions](../../reference/formats/tabular/legacy-excel.md#implementation);
- a `BrtFmlaError` or a `BrtCellRString`;
- a whole-number `BrtCellRk` or `BrtShortRk` whose style is a date, time or duration format. It becomes a `BrtCellReal`, so that the date format of the cell applies. The pinned version applies the format to the original record too, and this rewrite is kept for the same reason;
- an error cell with a code that `calamine` refuses;
- a zero date of a 1904 workbook; see [Rewritten parts](../../reference/formats/tabular/legacy-excel.md#rewritten-parts).

The rewrite streams into a temporary deflated copy of the workbook, and the other parts are copied raw. The scan holds one record at a time and refuses a cell record over 1 MiB, so it adds no memory beyond that record. The temporary file is linear in the sheet part, with 4 bytes of growth for each short record, and honors `TMPDIR`. A workbook with none of these records, and no [damaged worksheet part](../../reference/formats/tabular/legacy-excel.md#damaged-worksheet-parts), is opened in place.

Whole-number RK cells with a general or number style, which Excel writes for every integer, are not rewritten. The comparison is a synthetic sheet of 2,000,000 integer RK cells in 10 columns, a 10 MB workbook, converted to CSV:

| Build | Time | Temporary file |
|---|---|---|
| Rewrites every whole-number RK cell | 3.9 s | 15 MB |
| Rewrites only cells with a date style | 0.5 s | None |

The peak memory of both is 150 MB. A sheet in which 10% of the cells have a date style still takes about 3 s and a temporary file of 14 MB.

The test for custom formats in `core/src/read/excel/styles.rs` is a port of `detect_custom_number_format` in the pinned `calamine`, because the rewrite exists only so that `calamine` classifies the cell. Check the port again when that dependency is upgraded. `core/tests/xlsb_rk_parity.rs` converts each of more than 200 custom codes as an RK and as a real cell, and requires the same output.

#### Size of an .xlsx or .xlsm

The sheet part carries a `<dimension ref="A1:…"/>` near the top, but the streaming reader never reads it. The element is unreliable for the height of a sheet, and the reader has no memory ceiling that it could serve.

A workbook that the streaming reader hands to `calamine` is loaded whole. There, the declared dimension and the measured extent are both checked against the budget, at 32 bytes for each cell. A second check charges 96 bytes for each cell of the bounding box and about 4 times the bytes of the text (`core/src/read/excel/xlsx_legacy.rs`).

The streaming reader hands a workbook over in the cases that [Workbooks that cannot be streamed](../../reference/formats/tabular/spreadsheets.md#workbooks-that-cannot-be-streamed) lists, for example when the relationship of the sheet has no target.

The pre-flights, including the rule for the trailing run, are in `core/src/read/dimensions.rs` and `core/src/read/dimensions/`.

### Writing a sheet past 4 GiB

A standard ZIP entry holds at most 4 GiB, and the ZIP library fails only at the end when an entry grows past it. The `.xlsx` writer stages rows in a temporary file and builds the ZIP at the end, so it knows the row count, the column count and the bytes of text before the container exists (`core/src/write/xlsx.rs`).

It bounds the sheet XML as rows x columns x 128 bytes, plus 8 bytes for each byte of cell and header text. When the bound reaches 4,294,967,295 bytes, it tells the ZIP library to allow ZIP64 entries.

The package is then finished in three steps:

1. The library saves the package to a scratch file beside the destination.
2. The writer sets the host byte of each entry in the central directory of the scratch file to Unix, because the library records the build host there and a raw copy keeps it. This compresses nothing again. It writes one byte for each part, at the header positions that the ZIP library reports, so a ZIP64 directory needs no separate handling.
3. The writer copies every part into the staged output unchanged, except `docProps/app.xml`, in which it names the application `Iqleb` and removes the version.

The copy writes the header of each entry from its real size. Only an entry that really reaches 4,294,967,295 bytes carries the ZIP64 flag. A sparse table whose bound is over the threshold but whose XML is smaller gets a plain header.

Compared with the package that the library saves, the output differs in `docProps/app.xml` and in the data-descriptor bit of each entry header, and on Windows also in the host byte of each entry. Every other part is byte-identical.

The limits of Excel, 1,048,576 rows x 16,384 columns, still apply. The reader streams a large part with 64-bit sizes.

#### The scratch file

The scratch file is about the size of the compressed workbook and exists once, in the folder of the destination. A conversion needs that much extra free space there until it finishes. The file is removed on every error path, and on an interrupt that the process can catch.

A killed process (`SIGKILL`, a crash or a power loss) leaves the scratch file beside the destination:

- The desktop app sweeps its folders and removes such a file when no process holds it. The name is the nonce of the staged output with one more lowercase hexadecimal digit, `.<pid>-<seq>-<nanos>e.iqleb-tmp`, so it keeps the shape that the sweep reclaims. It is one byte longer than the staged name, the same room that the permission probe reserves.
- The command line has no sweep. The file stays until it is deleted by hand.

### One more pass over an `.xlsx` sheet

The streaming reader makes two full passes over the sheet part: one to infer the type of every column, and one to build and emit the batches. Both are needed:

- The schema has to be known before the reader returns anything.
- `convert()` can recover from a type conflict that appears late in a file, but Excel is left out of that recovery because its reader has read every row before it fixes the types. Inference from a bounded sample would make that false.

The memory of the walk does not grow with the size of the sheet body or the row count. The structure of the workbook still matters: the bounded batch channel, the capped styles table and the capped shared-string index all count toward the peak.

An ignored test converts a fixture with a real `<dimension ref>` and explicit references for 68,157,440 cells, under a hard address-space limit of 512 MiB (`core/tests/excel_streaming_memory.rs`).

#### Cost of inspect

`inspect` pays the first of the two passes in full. A sheet of 1,000,000 rows and 10 columns (39 MB) was inspected in 7.1 to 7.7 s and converted in 15 to 16 s, on one thread, at about 740 ns for each cell. The figures come from one measurement host and were not reproduced elsewhere. They are for a build that scans the attributes of each cell three times.

The profile of that build is flat:

| Work | Share of the pass |
|---|---|
| Reading XML events in `quick-xml` | About 46% |
| Three attribute scans for each cell (`r`, `t`, `s`) | About 19% |
| Allocation | About 10% |
| Inflate and CRC | About 7% |

Reading the attributes of a cell once, as the reader does, gave identical output in less time:

| Command | Three scans | One scan | Gain |
|---|---|---|---|
| `inspect` | 7.4 s | 6.0 s | 1.24 times |
| Conversion | 15.5 s | 12.8 s | 1.21 times |

An `inspect` of such a sheet in 0.5 s would have to take the column types from the rows that it scans. That would change the types and the row count that it prints, so `inspect` keeps the full pass. See [what `inspect` of a large `.xlsx` costs](../xlsx-inspect-cost.md).

#### Blank rows

The reader keeps two behaviors of the whole-sheet `Range` of `calamine`:

- Blank rows before the first content are trimmed, so the first row that holds a value is the header.
- A blank row in the middle is kept as a row of nulls and not dropped.

In both passes, the sheet ends at the last row with content in the XML: a `<v>`, an `<is>` or an `<f>` in any cell, so error cells and boolean cells count. These trailing rows are not records, which is also how `.xls`, `.ods`, pandas and LibreOffice read them:

- a row with no cells;
- a row with only cells that have none of those children, such as the formatted but empty `<c r="A5" s="1"/>` of Excel, XlsxWriter and openpyxl;
- a row with only a custom height.

No row is buffered to decide this.

The `.xlsx` writer cannot emit an empty string cell. It therefore writes a row with no value with `=""` and an empty cached result in its first cell. That formula is content for the extent, and the note about uncalculated formulas does not count it. Trailing rows of nulls therefore survive a round trip.

#### Invalid coordinates

The streaming reader refuses invalid worksheet coordinates with `invalid-data` and the detail tag `workbook-damaged`, in `inspect` and in `convert`:

- A cell reference must name a column from A through XFD and a row from 1 through 1,048,576, and must match its enclosing row.
- Duplicate cells are refused.
- A row with cell elements and a duplicate or decreasing row number is refused.

The checks also apply to empty cell elements, so these cannot overwrite an earlier value. A row with no cell elements and an invalid row number is skipped. An omitted reference takes the next row or column. Distinct explicit columns can appear out of order.

A refusal leaves the input and any existing destination as they are.

### The workbook-structure budgets

Row and cell counts do not bound what one workbook can make the reader hold, because the text of a cell, a shared string and the shared-string index all grow independently of them. These structures therefore have fixed budgets. They apply to each conversion, and the sheet jobs of a workbook that [a run shares](../../reference/formats/tabular/workbook-limits.md#how-many-workbooks-a-run-shares) use one styles table, one shared-string index and one cache between them:

| Budget | Limit | What it bounds |
|---|---|---|
| `xl/styles.xml` | 16 MiB | The declared and the decoded size of the styles part |
| `xl/sharedStrings.xml` | The larger of 64 MiB and 500 × its compressed size, at most 32 GiB | The declared and the decoded size of the shared-strings part, which is spooled to disk |
| Shared-string index | 32 MiB | The offset index over that part: one `u64` for each `<si>`, so 4,194,304 entries |
| One `<si>` entry | 16 MiB | The XML span of a single shared string. It is checked while indexing and bounds the string that the entry can resolve to |
| One sheet cell | 16 MiB | The XML from a `<c>` start tag through its `</c>`. It bounds a single enormous text event and text gathered over many events in one cell |
| Resolved-string cache | 1 MiB | Shared strings already decoded, kept so that a repeated index is not parsed again |
| Shared-string read buffer | 8 KiB | The one buffer through which a sheet pass reads every cache miss, allocated on its first miss and freed when the pass ends |

A workbook that exceeds one of the first five is refused with a `read-failed` error and the detail tag `workbook-over-limit`. The message names the limit and its units. The cache and the read buffer never fail a conversion: the cache stops admitting when it is full, and the buffer has a fixed size.

#### The cell budget

The cell budget is enforced in two ways, because either alone leaves a gap:

- The reader hands the parser no more bytes once a cell has passed its budget. This bounds the buffer that a single text run of several gigabytes could allocate.
- Each parsed event is checked against the budget. This bounds text gathered over many small events.

The budget restarts at every cell, so a sheet of any size converts as long as no single cell is oversized.

#### The shared-string index

A shared-strings part of up to 64 MiB cannot exceed the index limit. The shortest shared string that an editor can write is the 17-byte `<si><t>x</t></si>`, so such a part holds at most about 3.9 million entries, below the 4,194,304 that the index allows. A larger part, such as one of 100 MiB, can hold more entries than that. The index limit then refuses it, not the size of the part.

The part is spooled to disk. Its index is held in memory for the length of the conversion, or until the run releases a shared workbook.

#### The shared-string cache

A shared string is resolved by a seek into the spooled part and a read of the one `<si>` that is asked for. The cache of 1 MiB sits in front of that read, so a repeated index is decoded once and not for every cell that refers to it.

- When the cache is full, it stops admitting and keeps what it holds. A workbook whose strings are nearly all distinct then pays no bookkeeping for eviction, from which it could not gain.
- Lookups that the cache misses are read through one 8 KiB buffer for each sheet pass, not a new buffer for each miss.
- The cache and the buffer are budgeted apart from the offset index and the spool, because the four behave differently.
- The cache is small because conversions run concurrently, and each workbook that is open pays for its own.

See [Bounded shared-string caching](../shared-string-caching.md) for the design. The measurements are in the records of [the bounded cache](../conversion-baselines/shared-strings/bounded-cache.md#bounded-shared-string-caching) and [the reused read buffer](../conversion-baselines/shared-strings/read-buffer-reuse.md#reusing-the-shared-string-read-buffer).

### Tests

- `core/tests/ods_repeated_text_memory.rs` uses a counting allocator and fails when the stored `.ods` cell grows past its charge. It measures the stored numeric and text cell with `calamine` directly and compares each with its constants. It also converts sheets of repeated numeric, blank and short-text cells and of zero-padded cells, gives the same file a budget equal to its measured heap peak, and requires the refusal.
- `core/src/read/guard/budget_source.rs` pins `IQLEB_MEMORY_BUDGET_MB` as the source of the budget.
- `core/src/read/dimensions/tests/legacy_resolved.rs` pins the weights of an `.xlsb` text cell and their knees. `core/src/read/excel/xlsb/charge_tests.rs` pins the charge of whole sheets and the term for the columns.
- `core/tests/legacy_bytes_held.rs` converts `.xlsb` sheets of inline and shared text, narrow and wide, under a budget that admits them, and requires that the conversion holds no more than that budget.
