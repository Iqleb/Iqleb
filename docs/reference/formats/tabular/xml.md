# XML records and HTML tables

This page describes how Iqleb reads XML files made of repeated records (`.xml`) and the tables of HTML pages (`html-tables`) as tabular input. It is for readers who convert these files and need to know which rows and columns they get.

Both are input only. Every tabular output accepts them, and Iqleb does not write tables back as XML or HTML. The two readers are separate: `.xml` selects the XML reader, and `.html` and `.htm` files are [documents](../documents.md) unless you ask for their tables.

## XML records (.xml)

Iqleb reads an XML file made of repeated record elements as a table. Each record element is a row. The [XML limits](#xml-limits) are the same for every file.

### Choosing the record element

Without a name, the record element is the single child element name of the root, as in `<catalog><book/><book/></catalog>`. When the children of the root are not all the same element, the file is refused and the refusal lists the elements found.

You choose the record element as you [choose a SQLite table](sqlite.md#choosing-a-table). `--record` is an alias of `--table` and `--sheet`.

| Option | Effect |
|---|---|
| `--record NAME` | Reads the element with that name |
| `--record N` | Reads entry N of `--list-tables`, counted from 0 |
| `--record all` | Writes one output per listed element |

A name that matches nothing is refused, and the refusal also lists the elements found: `it has no 'entry' record element. It holds: channel, item, guid`.

`--list-tables` lists, in document order, every element below the root that carries attributes or child elements, plus the child elements of the root. The name is the qualified name of the element as written, so `dc:item` is listed as `dc:item`.

A record element nested inside another of the same name is part of the outer record.

### Columns

| Source | Column | Value |
|---|---|---|
| attribute of the record | `@name` | the attribute value |
| text of a child element | `child` | its text, trimmed |
| child of a child | `child/grandchild` | its text; the path from the record, joined with `/` |
| attribute of a child | `child@name` | the attribute value |
| text of the record element itself | `#text` | its text, trimmed |

Every column is text. A record without a value for a column holds null there. An empty attribute holds empty text, not null.

Namespace declarations (`xmlns`, `xmlns:p`) are never columns. Prefixes stay in the column names. Namespaces are reported, not resolved: the report lists the namespace URIs that the file declares, and nothing is fetched.

### Repeated elements

A path that occurs more than once in one record is a list column (an Arrow list of text) for the whole file. A path that never repeats stays a text column. CSV, TSV, PSV and delimited text write a list as a JSON array, for example `["news","tech"]`.

- An empty occurrence in a repeated text column holds a null list item. For example, `<v>A</v><v/><v>C</v>` becomes `["A",null,"C"]`.
- A record with no occurrence of the path holds null for the whole column.

A list column contains only the occurrences that are present in the XML. When a child or attribute occurs under some repeated parents in a record and is absent under others, the report counts each missing position that affects a value in that record. A missing group counts once, even if it has several columns. The desktop app flags the affected columns, and `--fail-on-loss` refuses the conversion.

For example, if the second of three items has no `price` child, the report counts one omission, and the two prices cannot be matched to items by list index alone.

### Text, entities and comments

- Entity references are decoded: `&amp;`, `&lt;`, `&gt;`, `&apos;`, `&quot;` and numeric character references.
- CDATA is text.
- Comments and processing instructions are dropped.
- Mixed content, text beside child elements, keeps the element's own text chunks joined with single spaces in its column, and each child element in its own column. The report counts the elements to which this applied.

### Content left out of the table

Two kinds of content have no place in the table. The report counts and names them, and neither is a loss that `--fail-on-loss` refuses:

- Attributes and text of the root element, such as the number of an invoice, unless the root is itself the record.
- Elements that are empty in every record, with no attribute, child or text, such as `<admin/>`. An element that is empty in some records and has a value in others has its columns from those others, and holds null where it is empty.

Iqleb tracks at most 2,048 distinct empty elements. Once it has found that many, the count is a lower bound, and the report says `at least`.

When `--record` picks one element, the values of elements outside it are not reported. `--list-tables` shows what else the file holds.

### XML refusals

| Input | Result |
|---|---|
| A `DOCTYPE` | Refused before anything is expanded. No internal or external entity is declared, expanded or fetched, so a billion-laughs sample or a `SYSTEM` entity sample is refused at the declaration |
| A reference to any entity other than the five predefined ones | Refused |
| A document that declares an encoding other than UTF-8, such as `windows-1256` | Refused, and the message names the encoding. Transcode the file to UTF-8 first |
| A UTF-16 document | Refused with `the XML is UTF-16; only UTF-8 is read`. Transcode the file to UTF-8 first |
| A file with no element below the root | Refused |
| Records with no attribute, text or child element | Refused |

### XML limits

| Item | Limit |
|---|---|
| Levels of nesting | 128 |
| Elements | 20,000,000 |
| Attributes on one element | 256 |
| One element name or attribute name | 256 bytes |
| One text or attribute value | 16 MiB |
| Distinct element names | 10,000 |
| Distinct columns | 2,048 |

A file past one of these limits is refused, and the message names the limit. It also gives the byte position, except for the limit on distinct columns.

What the reader holds at one time, such as one record and the rows of a batch, is charged to the memory share of the conversion (see [conversion memory](parquet-arrow.md#conversion-memory)). When it does not fit, the file is refused with the usual message on needed memory. The whole file does not have to fit: with a small share, the rows are read in smaller batches.

An XML file is read three times: once to choose the record element, once to build the columns, and once while the conversion streams the rows. The row count is known before the first row is written.

### XML implementation and tests

The reader runs on the `quick-xml` crate that is already in the dependency graph, so it adds no dependency. `core/fuzz/fuzz_targets/xml_read.rs` fuzzes the whole read path.

The fixtures under `core/tests/fixtures/xml_records/` are:

- an RSS feed with a namespaced element and a repeated child;
- a catalog with nested lists, attributes and mixed content;
- an Arabic file with Arabic element and attribute names;
- a file whose root has two different child elements;
- a billion-laughs sample;
- an external-entity sample.

They are written by hand. No files from other producers were available, so none of them was written by another program.

## HTML tables (html-tables)

Iqleb reads each `<table>` of an HTML page as a table. This reader has its own token, `html-tables`, and no extension. `.html` and `.htm` stay [documents](../documents.md), and a tabular reading is never chosen by extension or by sniffing.

Broken markup is handled as a browser handles it, because the reader walks the `html5ever` tree that the HTML document reader builds. The encoding rules (byte order mark, `<meta charset>`, Windows-1256 and Windows-1255) are those of the HTML document reader.

### Reading tables on the command line

`--from html-tables` reads the tables of a file, and needs `-o` or `--output-dir`:

```sh
iqleb convert page.html --from html-tables -o page.csv
```

`--from html-tables` also reads standard input, where `--from` is always required. For a named file, `--from` accepts `html-tables` but refuses every name that `iqleb convert --help` lists as an input extension, such as `csv`. The extension of the file selects those formats.

Output goes where `-o` or `--output-dir` says.

### Reading tables in the desktop app

In the desktop app a page opens as a document. `Read the tables on the page`, among its settings, reads its tables instead. It offers the tabular targets, and lists the tables to choose from, or all of them. The outputs go where any other output of that page would go, and errors name the page.

Several pages converted together, a dropped folder and the file-manager menu read pages as documents only.

### Choosing a table

Tables are named `table-1`, `table-2` and so on, in document order.

| Option | Effect |
|---|---|
| none | Reads the first table. When the page holds others, the conversion gives the [`sheetChosen`](../../notes.md) note, which `--fail-on-loss` refuses |
| `--table NAME` | Reads the table with that name |
| `--table N` | Reads table N, counted from 0 |
| `--table all` | Writes one output per table |

`--table all --dry-run --output-dir <folder>` lists the tables. `iqleb inspect` does not list them, because it reads `.html` as a document.

A name that matches nothing is refused with the names of up to three tables, or with the first and the last name when there are more. An index past the end is refused with the number of tables.

### Header row

A leading `<thead>` row, or a first row made only of `<th>` cells, is the header.

- Several header rows join their texts into one column name per column. A cell that spans down several header rows adds its text once.
- Columns without a header are named `column_N`.
- A repeated name takes a numeric suffix, such as `_2`.

The report counts the columns without a header and the repeated names.

### Rows and spans

Rows are read in document order, except that `<tfoot>` rows always come after the body rows, also when the `<tfoot>` is written before `<tbody>`.

`colspan` and `rowspan` expand by repeating the text of the cell into every position it covers. The report counts the repeated cells. A span is clamped to 1,000 columns and 65,534 rows, and a row span ends with its `<thead>`, `<tbody>` or `<tfoot>`.

A row shorter than the table is padded with empty text.

### Cell text

Every column is text. The text of a cell is its own text and the text of everything inside it, with entities decoded and runs of ASCII whitespace collapsed to one space.

- Inline text elements such as `<sub>`, `<span>`, `<a>`, `<b>` and `<i>` join their text to the words around them.
- Every other element, such as `<br>`, `<p>`, `<div>` or a nested table, separates words with one space.
- A cell without text that holds images, such as a tick icon for "yes", gives the `alt` text of those images. Beside text, `alt` text is left out.
- A table nested in a cell is not a table of its own. Its text stays in the cell, and the report counts it. This is a note and not a loss that `--fail-on-loss` refuses.
- A MathML equation is written in the linear form of the [document reader](../documents/word-markdown-and-markup.md#what-is-read), such as `1/2`, with a space on each side. The report counts it. This is also a note and not a loss that `--fail-on-loss` refuses.

`<script>` and `<style>` text is never read, and nothing is fetched or executed.

A `<caption>` is not written to the table. The report names it, because it often holds the unit of the whole table.

### HTML table limits

| Item | Limit |
|---|---|
| Columns | 2,048 |
| Cells across the expanded tables | 4,000,000 |
| Text repeated by `colspan` and `rowspan` across the page | 64 MiB |

The limits of the HTML document reader also apply:

| Item | Limit |
|---|---|
| Nodes | 500,000 |
| Different element names | 1,000 |
| Formatting steps | 1,000,000,000 |
| Attributes in one tag | 1,024 |
| Levels of nesting | 256 |
| Text | 8 MiB |
| Input | 64 MiB |

The whole page is read into memory. Before the reader opens the file, it charges 16 times the file size against the memory share of the conversion, and refuses a larger page as `needs-memory`.

### HTML implementation and tests

The reader uses the `html5ever` tree of the HTML document reader, so it adds no dependency. `core/fuzz/fuzz_targets/html_tables_read.rs` fuzzes the whole read path.

`InputFormat::from_token` resolves `html-tables`, and any extension, to a format. The engine resolves every input format from the path, in about forty places. The command line therefore stages each file under the alias `page.html-tables`, in its own subfolder of a temporary folder, and passes that path to the engine. The alias is a hard link, else a symbolic link, else a copy. The alias lets the engine read the page as `html-tables` without a separate format argument in each of those places and each reader.

Output is never written beside the temporary alias. Every line that the command line prints, including errors and the JSON summary, shows the path of the original file in place of the alias.

The desktop app stages the one page that it reads or converts under the same alias, `page.html-tables`, in a temporary folder. There too, the alias is a hard link, else a symbolic link, else a copy. The app removes the alias afterward.

The fixtures under `core/tests/fixtures/html_tables/` are one page exported by LibreOffice Calc, whose version and command are in the `README.md` there, and four pages written by hand:

- a Wikipedia-style table with a two-row header, `rowspan`, `colspan`, a nested table and entities;
- a page in the shape of the HTML export of a spreadsheet, with no header;
- an Arabic page with `dir="rtl"` and numeric character references;
- a page of two tables.
