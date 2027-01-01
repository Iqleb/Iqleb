# Turn a large text file into an Excel workbook

Iqleb turns a CSV or other delimited text file into an `.xlsx` workbook on your
own computer. It uploads nothing and needs no Excel to do it. A table that is
too long for one sheet can go on over several sheets, or be split into one sheet
for each value of a column.

Pick your task:

- [Convert a large text file to Excel](#convert-a-large-text-file-to-excel)
- [My file opens as one column](#my-file-opens-as-one-column)
- [My file shows strange characters](#my-file-shows-strange-characters)
- [Split into sheets by a column](#split-into-sheets-by-a-column)

Then check [the limits](#limits) and [what is never changed](#what-is-never-changed).

Each task has steps for the desktop app and for the command line. The command-line
steps were run on Linux only. The app steps were written
from the app's source and its automated screen tests and have not been followed in
an installed app yet.

## Before you start

[Install Iqleb](../../README.md#install) first. On macOS the app does not add
`iqleb` to your `PATH`: with the app in Applications, type
`/Applications/Iqleb.app/Contents/MacOS/iqleb` where the steps say `iqleb`.
[Support](../../.github/SUPPORT.md) says where to ask.

For the command line, open a terminal in the folder that holds your file. On Windows, open the
folder in File Explorer, right-click an empty space and choose **Open in
Terminal**. Linux and macOS have a similar entry or setting in their file
managers. Check that Iqleb answers:

```sh
iqleb --version
```

The examples use a file named `sales.csv`. Put the name of your own file in its
place, in quotes if it has spaces.

## Convert a large text file to Excel

### In the app: the whole table

1. Choose **Open files**, or drop the file on the window, and check the columns and
   rows it shows. If they look wrong, go to [one column](#my-file-opens-as-one-column)
   or [strange characters](#my-file-shows-strange-characters) first.
2. Check that the output format is XLSX. The app proposes it for a CSV file, unless you
   chose another format for CSV files before or it already knows that the table is too
   long for one sheet. In that case it proposes CSV: choose XLSX yourself.
3. Press **Convert**. If the table is too long for one sheet, the app asks before
   it starts. **Continue on more sheets** goes on over further sheets, and
   **Split by a column** makes [a sheet for each value](#split-into-sheets-by-a-column).

By default the workbook appears beside your file. If one with that name is already there, the
app picks a free name, such as `sales (1).xlsx`.

### On the command line: the whole table

1. Look at the file first. This writes nothing:

   ```sh
   iqleb inspect sales.csv
   ```

   It shows the column names and a few rows of data. For a large file it reads
   only the start and does not count the rows. If the columns or the letters
   look wrong, go to
   [one column](#my-file-opens-as-one-column) or
   [strange characters](#my-file-shows-strange-characters) before you convert.

2. Convert it:

   ```sh
   iqleb convert sales.csv --to xlsx
   ```

   `sales.xlsx` appears beside `sales.csv`. Iqleb never replaces an existing
   file by itself: whenever you convert the same file again, add `--overwrite`.

3. If the file has more than 1,048,575 rows below the header, step 2 stops and
   says so. Let the table go on over further sheets:

   ```sh
   iqleb convert sales.csv --to xlsx --split-rows
   ```

   The sheets are `Sheet1`, `Sheet2` and so on, and each starts with the header
   row. To see the sheets before writing them, run
   `iqleb inspect sales.csv --split-rows`. For shorter sheets, give a number:
   `--split-rows=500000`.

4. To have Iqleb read the workbook back before it saves it, and compare every
   row with what it read from your file, add `--verify=values` to a split:

   ```sh
   iqleb convert sales.csv --to xlsx --split-rows --verify=values --overwrite
   ```

   Without a split, `--verify=values` is refused for a workbook; `--verify` alone
   still works ([value verification](cli.md#value-verification---verifyvalues)).

A large file needs free space while it converts, far more than the finished
workbook takes. In the [measured runs](../engineering/text-to-excel-measurements.md),
a 1 GB file needed 4.6 GiB in the temporary folder and 1.5 GiB where the
workbook goes, so keep about 7 GB free if both are on one drive. If the
temporary drive is too small, point Iqleb at a folder with more room: put
`TMPDIR=/path/to/folder` before the command on Linux or macOS, or first run
`$env:TMP = "D:\temp"` in PowerShell.

## My file opens as one column

The character between the values is not the one expected. Excel expects a comma
or a semicolon depending on the language of your computer, so a file can open as
one column there and still be fine. An `.xlsx` workbook has real columns, so
converting it settles that.

### In the app: the separator

Open **Inspect** (it can be open already), type the right character in
**Separator** (`\t` for a tab) and press Enter. The app reads the file again and
shows the new columns.

### On the command line: the separator

Iqleb usually finds a semicolon, tab or `|` by itself and says so:

```console
$ iqleb convert semi.csv --to xlsx
note: 'semi.csv' is read with ';' as its delimiter, because ';' recurs in its first lines where ',', the default for its extension, does not — pass --delimiter ',' to split it on ',' instead.
semi.csv → semi.xlsx (2 rows)
```

If `iqleb inspect` still shows one column, or columns cut in the wrong places,
name the character yourself:

```sh
iqleb convert sales.csv --to xlsx --delimiter ';' --overwrite
```

Use `'|'` for a vertical bar, `'\t'` for a tab, or whatever single character
your file uses, such as `'^'`.

### If the file has a title above the column names

If Iqleb says a line "looks like a title", or the lines above it "look like a
title", the file has a heading or a report name above the column names. This can
be a refusal or only a note after a finished conversion. Delete those lines in a
text editor and convert again.

### If the file has no column names

Iqleb takes the first line as the column names, so in a file without them the
first row of data ends up in the header. In the app, open **Inspect** and turn on
**First row is data, not column names**. On the command line, add `--no-header`:

```sh
iqleb convert sales.csv --to xlsx --no-header --overwrite
```

The columns are then named `column_1`, `column_2` and so on.

## My file shows strange characters

A text file does not say which letters its bytes stand for. Excel often guesses
wrong for a UTF-8 file, and converting it with Iqleb is enough. If the letters
are wrong in `iqleb inspect` or in the workbook, the file was saved in an older
encoding.

Iqleb reads UTF-8, and UTF-16 that starts with a byte order mark. It recognizes
many Western European (Windows-1252) and Arabic (Windows-1256) files and says
which it used. Read that note: a Central European or
Baltic file can be taken for Western European, so that `Jiří` shows as `Jiøí`.

### In the app: the encoding

Open **Inspect** (it can be open already) and choose another **Text encoding**,
until the text reads correctly. The app reads the file again after each choice.

### On the command line: the encoding

When Iqleb cannot tell, it stops and lists encodings to try. Name one:

```sh
iqleb inspect sales.csv --input-encoding windows-1251
```

Check that the sample reads correctly, then convert with the same option:

```sh
iqleb convert sales.csv --to xlsx --input-encoding windows-1251 --overwrite
```

A wrong choice can succeed and show wrong letters (`Jürgen` read as
Windows-1251 gives `Jьrgen`), so always look at the sample.

### Encodings to try

| Text | Try |
| --- | --- |
| Western European | `windows-1252` |
| Central European | `windows-1250` |
| Cyrillic | `windows-1251` |
| Greek | `windows-1253` |
| Turkish | `windows-1254` |
| Hebrew | `windows-1255` |
| Arabic | `windows-1256` |
| Baltic | `windows-1257` |
| Simplified Chinese | `gbk` |
| Traditional Chinese | `big5` |

`iqleb convert --help` lists the rest. Japanese and Korean legacy encodings
(such as Shift-JIS and EUC-KR) are not read: save the file as UTF-8 in the
program that made it, then convert.

## Split into sheets by a column

To get one sheet for each branch, month or customer, name the column. The file
does not need to be sorted.

### In the app: a sheet for each value

With XLSX as the output format, open **Inspect**, choose **All** as the
settings shown, and pick your column under **Split into sheets**. The app lists the
sheets with their rows. Then press **Convert**.

### On the command line: a sheet for each value

With this `sales.csv`:

```text
order_id,branch,amount
1,Vienna,10
2,Graz,20
3,Vienna,30
4,Linz,40
5,,50
```

1. See the sheets before writing anything:

   ```console
   $ iqleb inspect sales.csv --split-by branch
   …
   split (4 sheets):
     Vienna   2 rows
     Graz     1 row
     Linz     1 row
     (blank)  1 row
   ```

2. Write them (add `--overwrite` if `sales.xlsx` is already there):

   ```console
   $ iqleb convert sales.csv --to xlsx --split-by branch --verify=values
   sales.csv → sales.xlsx (5 rows on 4 sheets) ✓ verified (values)
   ```

### What to expect

- Sheets are in the order their value first appears, and rows keep their order.
- Every sheet has the header row and every column, the split column included.
- Text must match exactly: `Paris`, `paris` and `Paris ` are three sheets.
  Numbers, dates and true/false columns are grouped by value, so `1.50` and
  `1.5` share a sheet, and `2` in a column of decimals gets the sheet `2.0`.
- Rows with an empty value go to `(blank)`.
- A sheet name is cut to 31 characters and Excel's forbidden characters become
  `_`. The cells keep the full value.
- A value with more rows than a sheet holds goes on to a further sheet right
  after it, such as `Vienna (2)`.
- A column that does not exist is refused, with a suggestion if a name is close.
- More than 200 sheets is refused. Choose a column with fewer values.
- `--split-by` and `--split-rows` cannot be used together.

## Limits

| What | Limit | Past it |
| --- | --- | --- |
| Rows on one sheet | 1,048,576, the header included, so 1,048,575 of data | Refused; add `--split-rows` or `--split-by` |
| Sheets in a workbook | 200 | Refused |
| Columns | 16,384 | Refused |
| Characters in one cell | 32,767 | Refused, naming the column and line; nothing is cut |
| Dates and times | 1900-01-01 to 9999-12-31 | Refused; add `--all-strings` to keep them as text |

A refused conversion leaves no half-written workbook and keeps an existing one.
A very wide table split into many sheets can also be refused for
[memory](formats/tabular/table-splitting.md#memory-and-temporary-disk).

Opening split workbooks in Excel and LibreOffice has not been checked yet.

## What is never changed

- Your text file. Iqleb only reads it.
- Which rows and columns there are. Each row is written once, on one sheet, in
  source order, with every column. Nothing is filtered, sorted or edited. An
  empty line is not a row and is left out, so in a file with a single column an
  empty value written as an empty line is lost.
- Text. A value that starts with `=`, `+`, `-` or `@` and is not a number is
  stored as text, never as a formula.
- Codes with leading zeros, such as `007`, stay text.
- Whole numbers of more than 15 digits are stored as text with every digit,
  because an Excel number keeps only 15.

A column that holds only numbers, dates or true/false values is stored as
numbers, dates or booleans, so Excel can sort and total it. That can change a
value:

- `1.50` is the number `1.5`, and spaces around a number are dropped.
- A UTC mark (`Z` or `+00:00`) at the end of a date and time is dropped, with a
  note.
- A number with a fraction and more than about 15 digits is rounded, with a
  note.
- `nan` and `inf` in a column of numbers become empty cells, with a note.

A number written with a decimal comma, such as `12,50`, stays text. To keep
every value as the text in your file, add `--all-strings`:

```sh
iqleb convert sales.csv --to xlsx --all-strings --overwrite
```

Excel cannot tell an empty text from a missing value, so both are empty cells.

## More

- [Command reference for splitting](cli.md#splitting-a-table-for-excel---split-rows-and---split-by)
- [Delimiters, encodings and types](formats/tabular/delimited.md)
- [Measured time, memory and disk](../engineering/text-to-excel-measurements.md)
