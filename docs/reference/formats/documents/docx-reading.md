# Reading Word documents (.docx)

This page describes how Iqleb reads Word documents: which parts of a package it opens, which structure and text it keeps, and what it leaves out or reports. The reader is bounded and runs inside the Iqleb process.

A `.docx` file converts to Markdown (the default), plain text, HTML, EPUB and ODT, for example with `iqleb convert report.docx --to markdown`. The reader is the same for all of them. This page also describes what Markdown and plain text do with Word content; [HTML, EPUB and ODT output](html-ebooks-and-mail.md) has its own page.

## Package and main part

The main document part is the target of the one root `officeDocument` relationship. Its name and folder do not matter: `word/main.xml`, `docs/main.xml` and `main.xml` all work. `[Content_Types].xml` must declare that part with the main-document content type.

The relationships file of the main part is `<folder>/_rels/<name>.rels`. Every target in it resolves from the folder of the main part.

Styles and numbering are read through the `styles` and `numbering` relationships of the main part. When the main part has no such relationship, Iqleb uses `word/styles.xml` and `word/numbering.xml`.

A note labels the main part `word/document.xml`, whatever its real name.

### XML encoding of the parts

An XML part can be UTF-8, or UTF-16 with a byte order mark, in little-endian or big-endian order. The result is the same. A UTF-16 part is refused as `malformed`, with a message that names UTF-16, when it has:

- an odd number of bytes;
- an unpaired surrogate;
- no byte order mark.

## Supported structure

Iqleb reads:

- headings of levels 1 to 6;
- paragraphs;
- inline formatting: bold, italic, [strikethrough](#strikethrough-superscript-and-subscript) and code, including bold and italic that come from a style. Code is text whose character style is named `code`;
- hyperlinks, which are stored but never opened, with the URL fragment of the link kept;
- lists;
- standard tables.

A hyperlink keeps its target when it is a plain `http`, `https` or simple `mailto` address, or a bookmark in the same document. Any other external target is lost: the text stays, and an `unsafe hyperlink target` note is reported.

### How a paragraph becomes a heading

A paragraph is a heading when its style, or a style that its style is based on through `w:basedOn`, meets one of these conditions:

- It is Heading 1 to Heading 6 by its style id.
- It is Heading 1 to Heading 6 by its style name, such as `heading 1` or `Heading 1`. The name is checked when the id does not match, in any letter case and whatever the id is.
- It has an outline level from 1 to 6, which the file stores as `w:outlineLvl` `0` to `5`.

The nearest definition wins. A stored outline level of `6` to `9` makes a style body text, unless the id of that style is itself Heading 1 to Heading 6. Headings of levels 7 to 9 are therefore ordinary paragraphs. An outline level set directly on the paragraph overrides the inherited one.

## Characters stored as markup

| In the file | Read as |
|---|---|
| Non-breaking hyphen | U+2011 |
| `w:cr` line break | A line break |
| `w:ptab` alignment tab | One tab character, like `w:tab` |
| Character inserted from the Symbol or Wingdings font | Its Unicode equivalent |
| `w:sym` in any other font | The Unicode code point in `w:char` |
| Emoji stored in `mc:AlternateContent` | The content of its `mc:Fallback` |
| Bookmark, proofing mark, last-rendered page break of Word, optional hyphen | Nothing, without a note, because it holds no text |

A `w:ptab` becomes a tab whatever its alignment, relative-to base or leader. The words on both sides therefore stay apart, as in a résumé line "Company ⇥ 2019-2021" or a form field "Name: ⇥ value".

### Symbol and Wingdings characters

The arrow that Word's AutoCorrect makes from `-->` is a Wingdings character. It reads as 🡪.

Text set in the Symbol or Wingdings font is converted in the same way when it holds the codes `F020` to `F0FF`. For example, `5 ` followed by `F06D` and `g` reads as 5 μg.

Plain letters in such a run are kept, because Word's display of them has not been checked. One note per font and [document part](#repeated-notes) lists each letter with the character that Word may show, for example `m → μ`.

The font can come from any of these places, and the nearest one counts:

- the run itself;
- its character style, or a style that the character style is based on;
- its paragraph style, or a style that the paragraph style is based on;
- the document defaults.

The nearest font is found separately for Word's ASCII font and its high ANSI font. A code from `F020` to `F0FF` is converted when either of the two is Symbol or Wingdings. A font that comes from a table style is not recognized.

### Symbols in other fonts

A `w:sym` element in any other font stores a Unicode code point in `w:char`. The check boxes that docx.js writes (`MS Gothic` `2610` and `2612`) therefore read as ☐ and ☒.

A symbol is omitted when its `w:char` is one of these:

- a private-use code (`E000` to `F8FF`) that the Symbol and Wingdings tables do not map, as in Wingdings 2 or Webdings;
- a control character;
- a surrogate;
- a non-character;
- an invalid hexadecimal value.

A note then names the font and the code, for example `sym: Wingdings 2 F050`.

## Lists

A numbered or bulleted paragraph keeps its number or bullet. The numbering can be set in two ways:

- directly on the paragraph, as Word's Numbering and Bullets buttons do;
- through the paragraph style: a list style such as List Number or List Bullet, a style based on one, or a numbered default paragraph style.

Iqleb works the marker out from the numbering definitions of the document (`word/numbering.xml`). It supports:

- bullets;
- decimal, zero-padded decimal, letter and roman numbers;
- level text that combines levels, such as `%1.%2.`;
- start values and restarts (`w:startOverride`);
- nesting up to Word's nine levels.

### Continued and restarted numbering

Numbering continues across paragraphs that interrupt a list. Lists that share one definition continue each other's numbering, as in Word, unless a list restarts it. Lists on different definitions are numbered separately.

A restart is a `w:startOverride` in a `w:lvlOverride` of a `w:num`. In ECMA-376 Part 1, the override gives the number that the level has when that `w:num` first uses it. Levels are counted from 0 here, as in the file. A restart follows these rules:

- It applies once, at the first item of that `w:num` at that level.
- It restarts that level and the levels below it. A restart at level 1 leaves level 0 alone.
- When a higher level later restarts a level below it, the lower level starts at its own `w:start`, not at the override. An override of 7 at level 1 therefore reads 7, 8 in the first sub-list and 1, 2 in the next.
- Every later item of any `w:num` of the same definition continues the restarted count. LibreOffice numbers its own export this way: only the restarted item points at the overriding `w:num`. The count is the same when all the restarted items use the overriding `w:num`.

A `w:lvlRestart` on a level changes when that level restarts:

- `0` never restarts it.
- `n` restarts it only after level `n`, counted from 1, or a higher one.

A level that is set not to restart also keeps counting across a `w:startOverride` restart of a higher level.

A `w:lvlOverride` that replaces a level without a `w:startOverride` keeps a counter of its own.

### List markers in Markdown

A numbered item becomes an ordered item that carries its number, such as `3.`. A bulleted item becomes a `-` item. Items are nested by level.

Markdown writes ordinal numbers. Any other marker, such as `b)`, `iv.` or `2.1.`, becomes the number of the item at its level, and the conversion reports an `unsupported-content` note for `list marker`. This applies to every source that has such markers, not only to Word documents.

Two neighboring lists switch between `.` and `)`, so that a restart still shows.

An item whose parent is not open is written at top level. This happens to a sub-item after an interrupting paragraph and to a list that starts at level 1, counted from 0. The next outer item switches the delimiter too, so it does not join that list.

A numbered or bulleted heading is written inside its item, such as `1. # Scope` or `- # Scope`, with the nesting of the item. The Markdown reader reads that as a heading that carries the item.

A paragraph in a table cell keeps its marker as text.

### List markers in plain text

Each item starts with the marker that Word shows, such as `2.1.` or `b)`, indented two spaces per level. A bullet from a symbol font is written as `•`.

### Tables and paragraphs inside a list item

In the body of a document, a table belongs to a list item when both conditions hold:

- It directly follows a list paragraph, a paragraph that belongs to an item, or another table of the item.
- Its indent equals the text indent of a level of the list: `w:tblInd` is equal to the `w:ind` `w:left` of that level. Word's own levels are 720 twips apart.

Markdown writes the table indented under the item, so the next item continues the same list. Every other table is written flush left and ends the list.

In the body, a paragraph without a number belongs to a list item when both conditions hold:

- It comes directly after an item, another such paragraph, or a table that is indented to an item.
- Its indent (`w:ind` `w:left` or `w:start`) equals the text indent of a level of the list above it.

Markdown writes the paragraph indented under the item, so the item stays one list item. The same applies to a heading without a number that meets both conditions. An indented paragraph or heading anywhere else is an ordinary one and ends the list in the Markdown output.

### Numbering that is not shown

When Iqleb cannot work out a marker, the item stays an ordinary paragraph without it. The conversion reports an `unsupported-content` note for `list`, once for each [document part](#repeated-notes) that holds such an item. This happens for:

- picture bullets;
- legal numbering (`w:isLgl`);
- number formats other than the supported ones, including `none`;
- lists defined through a numbering style (`w:numStyleLink`);
- numbering that refers to a missing definition.

## Tracked changes

The result shows the document with its tracked changes accepted. One `tracked changes` note for each [document part](#repeated-notes) that holds such changes says so.

| Tracked change | Result |
|---|---|
| Inserted or moved-to text (`w:ins`, `w:moveTo`) | Read in place |
| Deleted or moved-from text (`w:del`, `w:moveFrom`) | Omitted |
| Inserted table row (`w:trPr/w:ins`) | Kept |
| Deleted table row (`w:trPr/w:del`) | Dropped with its cells |
| Deleted table cell (`w:tcPr/w:cellDel`) | Dropped with its text |
| Deleted paragraph mark | The paragraph is joined with the next one |

### Deleted table rows and cells

When the first row of a table is deleted, the next row becomes the Markdown header. A table whose rows are all deleted is omitted without an `empty table` note.

A tracked column deletion leaves a narrower table. A row whose cells are all deleted is dropped like a deleted row.

### Deleted paragraph marks

A paragraph mark is deleted when it has `w:pPr/w:rPr/w:del` or `w:moveFrom`, with or without a `w:ins`. The paragraph is joined with the paragraph that follows it in the same body, table cell, header, footer, footnote or endnote. The joined paragraph keeps the properties of the last one, as after Word's Accept All. A deleted paragraph whose runs are all deleted therefore disappears.

A deleted mark joins nothing in these places:

- on the last paragraph of a body, cell, header, footer, footnote or endnote;
- before a section break;
- before a table, except a table nested in a cell, which is omitted;
- in the body, on a paragraph that holds a picture, a display equation (`m:oMathPara`), a page break or a section break.

In a table cell, header, footer, footnote or endnote, pictures, page breaks and section breaks are omitted. A paragraph there that holds one of them, or a display equation, is still joined.

### List items with a deleted paragraph mark

A list item that is joined with the next paragraph does not advance any list counter. The joined paragraph is numbered as the last paragraph alone, so a list that starts or continues after the join reads 1, 2, 3 without gaps. A list item joined with a plain paragraph becomes that plain paragraph. One exception: outside the body, a joined item that holds a picture, a display equation, a page break or a section break does advance its counter.

An item whose deleted mark joins nothing stays a separate item and keeps its number.

## Content wrappers

Text inside these wrappers is read in place, in the body, paragraphs, hyperlinks, tables, rows and cells:

- smart tags;
- custom XML;
- simple fields (`w:fldSimple`);
- content controls (`w:sdt`);
- bidirectional wrappers (`w:bdo`, `w:dir`);
- tracked insertions and moves (`w:ins`, `w:moveTo`).

The direction that a `w:bdo` or `w:dir` sets is not applied to the wrapped runs, because the reader keeps only the direction of a paragraph (`w:bidi`) and of a run (`w:rtl`). One `bidirectional override` note is reported for each [document part](#repeated-notes) that holds such a wrapper. It says that the override was ignored and its text was kept.

## Elements without a place and empty elements

An element in the body, a paragraph, a run, a hyperlink, a table, a row or a cell that the reader cannot place is omitted and reported with a note that names it, such as `commentReference`. It is not skipped silently, except for the markers that hold no text.

These common cases are omitted with a note:

| Content | Note |
|---|---|
| Comments. Their text is not read, and the text that they refer to is kept | `commentRangeStart`, `commentRangeEnd` and `commentReference` |
| Text box, shape or chart | `drawing`, or `pict` when the file stores an old-style version |
| A table inside a table cell | `nested table` |
| A table without cells | `empty table` |
| A table in a header or footer | `header/footer table` |

### Empty containers

An empty container is not an element without a place, whether it is written `<w:p/>` or `<w:p></w:p>`:

- An empty `w:p`, `w:r`, `w:hyperlink`, `w:smartTag`, `w:fldSimple`, `w:sdt` or `w:sdtContent` is read as nothing, without a note.
- An empty `w:ins` or `w:moveTo` gets the `tracked changes` note, like a full one.
- A table cell that holds only an empty `w:p` is not reported as an empty cell.

## Table grid and merged cells

A table becomes a rectangular grid, and its rows are laid out in grid columns:

- A cell with `w:gridSpan` takes that many columns. The cell comes first, followed by empty cells. A span larger than 63 counts as 63.
- A row that starts after skipped columns (`w:trPr/w:gridBefore`) gets that many empty cells on the left. They are counted in grid columns like a span, so the cells of the row stay under the headers that Word shows them under.
- A row that ends early, through `w:gridAfter` or with fewer cells, is padded on the right.

A `w:gridBefore` or `w:gridAfter` value that is not a non-negative integer counts as 0.

A row with a `w:gridBefore`, a `w:gridAfter`, a span, a merge or too few cells is reported as `merged or irregular table`, once for each [document part](#repeated-notes) that holds such a table.

### Width of the grid

The width comes from two sources:

- the declared grid, which is the `w:gridCol` entries of `w:tblGrid`. The entries of a `w:tblGridChange` do not count;
- the rows, counted in grid columns: `w:gridBefore`, the cells with their spans, and `w:gridAfter`.

The table is as wide as its widest row, but never wider than the larger of the declared grid and the cell count of the widest row. A `w:gridBefore` or `w:gridAfter` far larger than the table therefore cannot allocate more than the grid.

A row that fits inside the declared grid keeps its leading empty cells, and the other rows are padded to it. When a table has no `w:tblGrid`, or its grid is narrower than the `w:gridBefore` and cells of a row, those cells stay under their own columns instead.

Before Iqleb allocates the padding, it counts the padded table against the [limit on model nodes](#docx-limits-and-refusals). A table whose padding alone would pass that limit is refused with `limit-exceeded`, however few bytes it takes in the file.

## Bold and italic from styles

Bold and italic can come from these places:

- the run itself (`w:b`, `w:i`);
- its character style, such as Strong and Emphasis in Word, Strong Emphasis and Emphasis in LibreOffice, and styles based on them through `w:basedOn`;
- the run properties of its paragraph style, such as Quote, including styles that it is based on. A paragraph that names no style uses the default paragraph style;
- the document defaults (`w:docDefaults`).

Each `w:basedOn` chain is followed to the nearest style that sets the property. A cyclic or missing chain ends there.

### Which value wins

The values combine the way LibreOffice renders the same files, which agrees with the toggle rule of Word:

1. The value of the paragraph style replaces the document default.
2. A character style that sets the property on toggles the result, so text that is bold in both a paragraph style and a character style is not bold. A character style that sets the property to `0`, `false` or `off` turns it off.
3. A direct `w:b` or `w:i` on the run overrides all of this, including one with `w:val` set to `0`, `false` or `off`.

### Bold headings

The bold look of a heading itself is not emphasis, so `# Title` is written without `**`. This applies when the style of the paragraph, or a style that it is based on, is a heading, or when the paragraph has an outline level. A character style or direct bold inside the heading still writes `**`.

### The named-style note

A character style that only supplies bold or italic gives no `run named style` note. A character style that also sets other properties, or that sets neither bold nor italic, gives the note.

### Sources of emphasis that are not read

Bold and italic from these places are not resolved:

- table styles, including the conditional header row;
- paragraph mark properties (`w:pPr/w:rPr`);
- run properties of a numbering level;
- the default character style;
- `w:bCs` and `w:iCs`, which apply to complex-script text only.

## Strikethrough, superscript and subscript

A run that is struck through (`w:strike` or `w:dstrike`, unless `w:val` is `0`, `false` or `off`) keeps its strikethrough. Markdown writes it as `~~text~~`. Plain text writes the text without a marker. Double strikethrough is read as single. No note is reported. In the other direction, Markdown to DOCX and RTF to DOCX write `w:strike`.

A superscript or subscript run (`w:vertAlign` set to `superscript` or `subscript`) keeps its text as plain text, so `10` followed by a superscript `3` reads as `103`. An `unsupported-content` note for `script formatting` reports the loss once per document part. `w:vertAlign` set to `baseline` is not reported.

## Hidden text

A run formatted as hidden (`w:vanish`, in Word Font → Hidden) is omitted, with one `hidden text` note per [document part](#repeated-notes). A `w:vanish` with `w:val` set to `0`, `false` or `off` keeps the run visible.

Hidden formatting that comes from a character or paragraph style is not resolved. Text that is hidden only through a style is therefore written to the output.

## Phonetic guides (ruby)

The base text of a ruby annotation (`w:rubyBase`), for example the text under Japanese furigana, is read in place. It behaves like the same runs outside a ruby element, including formatting, tabs, breaks, hyperlinks and tracked insertions, so `私は東京に行きます。` reads as written.

The phonetic guide text (`w:rt`) is omitted and never mixed into the sentence. An `unsupported-content` note for `ruby` says so, once per document part that holds such text.

- An empty `w:rt` omits nothing and is not reported.
- `w:rubyPr` is ignored without a note.
- A `w:ruby` without `w:rubyBase` contributes no text.

## Drop caps

A Word drop cap is joined to the start of the paragraph that follows it in the same body or table cell, so "D" and "rop cap" read `Drop cap` in Markdown and plain text. The following paragraph keeps its own style and list.

A drop cap is a paragraph with a `w:framePr` whose `w:dropCap` is `drop` or `margin`. It holds at most 3 characters, with no tab or line break.

The paragraph stays separate when:

- it ends the body or the table cell;
- a table follows it;
- it holds longer text;
- it ends a section;
- its `w:framePr` has no `w:dropCap`.

## Whitespace and end tags

A line feed, a carriage return or a CRLF pair inside `w:t` is whitespace in WordprocessingML, not a break. Each one reads as one space, and a CRLF pair is one space. Word, LibreOffice and pandoc read it the same way. Only `w:br` and `w:cr` start a new line.

A tab character inside `w:t` and runs of spaces are kept as written. `w:tab` reads as a tab.

An element without content is read the same whether it is written `<w:tab/>` or `<w:tab></w:tab>`, in every part that Iqleb parses. Whitespace between the tags is content. `<w:tab> </w:tab>` is therefore a tab element with content and is not read as a tab.

## Equations

Iqleb reads a Word equation (Office Math Markup) as linear text in its place. "The energy is E = mc² joules." reads `The energy is E=mc^2 joules.` in Markdown and plain text.

The characters are the `m:t` text in document order, with no spaces added. The structure is written with a few fixed rules that invent no meaning.

### How equation structure is written

| Structure | Written as |
|---|---|
| Fraction | `a/b` |
| Fraction without a bar (binomial) | `n k` |
| Superscript, subscript, both | `x^2`, `x_i`, `y_i^2` |
| Prescript | `_a^bZ` |
| Radical | `√(x+1)`; a degree comes before it: `3√(y)` |
| N-ary operator | Its character, `_lower`, `^upper`, a space and its body: `∑_(i=1)^n ix^2` |
| Delimiters | The begin character, the elements joined by the separator, the end character |
| Matrix | Row by row, with cells joined by `, ` and rows by `; ` |
| Equation array | Lines joined by `; ` |
| Function | Its name, a space and its argument: `sin x` |
| Accent | Its base, then the accent character |
| Lower or upper limit | `lim_(x→0)`, `S^(top)` |
| Bar, group character, box, border box, visible phantom | Its contents, without the decoration |
| Phantom with `m:show` set to `0` | Nothing |

A part of more than one character is put in parentheses, except an unbroken run of digits: `(a+b)/c`, `c^(n+1)`, `y_12^(n+1)`.

When the equation names no character, Iqleb uses `∫` for an n-ary operator, `(` and `)` for delimiters, `|` for the separator and a combining circumflex for an accent. An empty delimiter character writes nothing.

Run properties (`m:nor`, `m:sty`, `w:rPr`) are ignored. Entities and line breaks inside `m:t` read as in `w:t`.

### Place of an equation in the text

An inline equation (`m:oMath` in a paragraph) stays in the sentence. One that is the only content of its paragraph is that paragraph.

A display equation (`m:oMathPara`) is a paragraph of its own, one for each `m:oMath` inside it. This applies in the body, a table cell, a footnote or endnote, a header and a footer. The text before and after it gets its own paragraphs, and a list marker or heading stays on the text before it.

An equation inside a hyperlink, a tracked insertion or a content control is kept in place, with the link. An equation inside a tracked deletion is omitted like other deleted text.

An equation in a text box, or in `mc:AlternateContent` outside a run, is not read. The text box and its other contents are omitted too.

### Equation formatting and notes

An equation takes the bold and italic of the paragraph around it, so Markdown does not italicize it.

The text is not wrapped in `$...$`. The Markdown writer escapes a literal dollar sign, and the document model has no math run, so wrapping would need a new kind of content that the escaping rules leave alone. The characters `+`, `_` and `*` in an equation are escaped in Markdown as in any other text.

An `unsupported-content` note for `equation` says that equations are read as linear text and that their layout and math formatting are not represented. It is reported once for the body and once for each footnote or endnote part, header or footer that holds an equation, without a count. An equation without `m:t` text adds nothing and gives no note.

## Footnotes and endnotes

Iqleb reads the text of footnotes (`word/footnotes.xml`) and endnotes (`word/endnotes.xml`). The document model has no footnotes, so they become ordinary text. The [Markdown](markdown.md) reader treats `[^1]` and its definition the same way.

Each `w:footnoteReference` and `w:endnoteReference` in the body, a table cell, a header or a footer becomes a mark in the text, such as `[1]`. The marks are numbered in the order of first reference, and footnotes and endnotes share one numbering. A footnote or endnote that is referenced twice keeps one number and is listed once.

The bodies of the footnotes and endnotes follow the end of the document, one for each numbered mark and in the same order. Each starts with its mark, such as `[1] The footnote body.`, and keeps all its paragraphs, lists, tab runs, hyperlinks and tables. A reference inside a footnote or endnote is numbered and listed the same way.

Plain text writes the marks as they are, like the plain output of pandoc. Markdown escapes the brackets (`\[1\]`), so the marks read back as text.

### What is left out of footnotes

- Word's own `w:footnoteRef` mark and the leading space after it are dropped.
- A custom mark (`w:customMarkFollows`) is replaced by the number.
- Separator, continuation-separator and continuation-notice notes add no text.
- A footnote or endnote that nothing references adds no text.
- Images and page breaks inside a footnote or endnote are omitted, with a `rich note content` note.

A reference whose footnote or endnote is not in the package keeps its mark. An `unsupported-content` note for `footnoteReference` or `endnoteReference` says that the text is missing.

## Fields

A complex field (`w:fldChar` `begin`, `separate`, `end`) shows only its result:

- Text between `begin` and `separate` is not read. This includes the cached results of fields nested in the instruction, so `{ IF { MERGEFIELD Gender } = "F" "Ms." "Mr." }` reads `Ms.`, not `FMs.`
- Text between `separate` and `end` is read. This includes nested results, such as the page number of an entry in a table of contents.
- A field without `separate` yields no text, except a [`SYMBOL` field](#symbol-fields).

The children of a simple field (`w:fldSimple`) are its displayed result and are read as they are. The two exceptions are `HYPERLINK` and a `SYMBOL` field that stores no result.

### Where a field ends

The state of a field is kept across runs, paragraphs and table cells. It restarts for the body, each header or footer, and each footnote or endnote part.

A field that is still in its instruction at the end of a paragraph is treated as unterminated and dropped, so the text after it is read. A field in its result area can span paragraphs.

Nesting is tracked 64 levels deep. Deeper fields count as instruction text.

### HYPERLINK fields

A simple field whose instruction is `HYPERLINK` is a hyperlink, as Word and some converters write one. The keyword is matched in any letter case and with any whitespace around it. The field follows the rules of `w:hyperlink`, in the body, a table cell, a heading and a list item, and its runs keep their formatting.

| Instruction | Result |
|---|---|
| Quoted `http`, `https` or simple `mailto` target | The target is stored and never opened |
| `\l "name"` alone | A link to `#name` in the same document |
| A target followed by `\l "name"` | The target with `name` as its fragment |
| The switches `\o`, `\t`, `\m` and `\n` | Ignored without a note |
| Any other target, such as a `file:` URL, a relative path, a drive path or a UNC path | The text stays, the target is lost, and an `unsafe hyperlink target` note is reported, as for a `w:hyperlink` relationship |
| No quoted target: empty, unquoted or with unbalanced quotes | The text stays, and a `hyperlink field without a target` note quotes the instruction |

A `HYPERLINK` field inside a `w:hyperlink` keeps the outer link. A `w:hyperlink` inside a `HYPERLINK` field keeps its runs with its own link, and the other runs of the field keep the link of the field. No text of the field is lost.

A `HYPERLINK` written as a complex field (`w:fldChar` and `w:instrText`) gives no link of its own. Its displayed text is read, and the `fldChar` and `instrText` notes report the omitted parts.

### SYMBOL fields

These rules apply to DOCX (`w:fldChar` or `w:fldSimple`) and to RTF (`\field`). A `SYMBOL` field that stores no result writes the character that its instruction names. A stored result is kept as written, and the instruction is not read.

A result is any of these, also inside a nested field and also as hidden text:

- text, a symbol, a tab, a break or a non-breaking hyphen;
- a picture, a drawing, an object or an equation;
- a footnote or endnote reference;
- a paragraph break.

Text that was deleted or moved away with tracked changes is not a result, because tracked changes are shown as accepted. A field that holds only such text writes its character in both formats.

#### Character code of a SYMBOL field

The code is decimal, or hexadecimal with `0x`. It is read by the first rule that applies:

| Condition | Meaning of the code |
|---|---|
| `\u` | A Unicode code point, whatever the font |
| `\j` (Shift JIS) and a code above 127 | Not decoded |
| `\f "Symbol"` or `\f "Wingdings"` and a code from 32 to 255, or `F020` to `F0FF` | A character from the table of that font |
| `\f` naming Webdings, Wingdings 2 or Wingdings 3 and a code in the same ranges | Not decoded |
| Any other code below 256 | An ANSI code: Windows-1252 in DOCX; in RTF the `\ansicpg` page of the document, or Windows-1252 when that page is UTF-8 |
| Any other code | A Unicode code point |

The switches `\a`, `\h` and `\s` do not change the character. When the instruction has no `\f`, the font of the run that holds the field is not used.

#### Hidden SYMBOL fields

In RTF, the character takes the formatting of the instruction text, so hidden or deleted formatting there omits it.

In DOCX, the field is omitted with the `hidden text` note when its `begin` run or instruction run is hidden, or when a `w:fldSimple` holds a hidden run.

#### SYMBOL fields without a known character

A field is omitted when no character can be given for it. This happens for codes such as:

- a Webdings, Wingdings 2 or Wingdings 3 code;
- a Shift JIS (`\j`) code above 127;
- a code that the table of its font does not map;
- a private-use code;
- a control character;
- a code that is not a number.

A note names the font and the code, for example `sym: Webdings 250`. Both readers name up to 32 distinct pairs of font and code. RTF names each pair once and counts further omitted characters in the `symbol` note. DOCX reports the rest once per document part as `sym: … …`.

## Pictures

Markdown does not write pictures. Each picture that is a block of its own gives an `image block` note. Pictures inside a sentence give one such note for the paragraph that holds them. Plain text writes a placeholder: `[image]`, or `[image: alt text]` when the picture has alternative text or a title.

### Pictures inside a sentence

A picture in the line of a paragraph (`wp:inline`) does not cut the paragraph when there is text beside it. The text must be in the same stretch of the paragraph, between page breaks and display equations. The same holds in a heading, a list item, a hyperlink, and a bold or italic run.

In plain text, the placeholder stands where the picture is, without spacing of its own. `Open the settings by clicking the `, a picture with the description "gear icon" and ` icon, then press Save.` read `Open the settings by clicking the [image: gear icon] icon, then press Save.`

In Markdown, the picture is left out and the paragraph stays one paragraph:

- When there is a space on both sides of the picture, the two become one space.
- A single space between the picture and the start or end of the paragraph is dropped, so no `&#32;` is written at the cut.
- Every other character is kept.

The picture still counts in the image count of `iqleb inspect`.

### Pictures in their own block

In the body, these pictures are a block of their own:

- a picture in a paragraph that holds only the picture and, at most, spaces;
- an anchored (floating) picture;
- a picture next to a page break or display equation with no text on its side.

A picture in one of these places is omitted with a note, which also covers page breaks and section breaks there:

| Place | Note |
|---|---|
| Table cell | `rich table-cell content` |
| Header or footer | `rich header/footer content` |
| Footnote or endnote | `rich note content` |

### Grouped pictures

Iqleb reads every embedded picture of a drawing group (`wpg:wgp`, including nested groups) in document order. Each picture has its own size, after the scaling of the group, and its own alternative text. The first picture without alternative text takes the text of the whole drawing. The position of a picture in its group is not kept.

A group that Word stores in `mc:AlternateContent` is read from its `wpg` choice, not from the old-style fallback.

These parts of a group are left out and reported under `drawing`:

- shapes;
- text boxes;
- charts;
- linked pictures. A picture that the document loads from outside the package [refuses the document](#refused-documents) instead;
- pictures whose file the document does not name.

## Word to Markdown

`.docx` to `.md` writes the supported structure as Markdown. The general Markdown rules are on the [Markdown](markdown.md) page. These rules apply to content from a Word document:

- A page break (`w:br` of type `page`) is kept as an `<!-- iqleb:page-break -->` marker at its position. The paragraph that holds it is split there, so the text before it, the marker and the text after it are separate blocks. A break at the start of a paragraph comes before the paragraph.
- Headers, footers and the references of sections to them are omitted, each with an `unsupported-content` note: `headers and footers` and `section header or footer reference`.
- Page layout, such as custom margins (`w:pgMar`), is not read and not reported.
- A watermark is not recognized as one, and no note names it. The header shape that holds it is reported like any other unsupported element, for example as `pict`.

### Dollar signs in Markdown

A literal dollar sign in Word text is written as `\$`, in paragraphs, headings, table cells, list items and link text. The Markdown reader keeps a `$...$` span exactly as written. Without the escape, it would take the text between two dollar signs as math.

For example, `$a_b$ and $x*y$` is written as `\$a\_b\$ and \$x\*y\$`. It reads back as `$a_b$ and $x*y$`, without doubled backslashes.

A dollar sign in a code run stays unescaped inside its code span.

## Word to plain text

The target `plain-text` writes the text in logical reading order to a `.txt` file. Embedded pictures become [placeholders](#pictures). Headers and footers are omitted with a note. A page break writes nothing, and the paragraphs that it splits stay separate.

## DOCX limits and refusals

A document above one of these limits is refused with `limit-exceeded`:

| Limit | Value |
|---|---|
| Nodes of the document model, such as paragraphs, runs, table rows and cells | 200,000 |
| XML element depth in a part that Iqleb opens, counted from the document root | 32 |
| One text element, such as `w:t` or `m:t` | 8 MiB |
| Text in all XML parts together | 64 MiB |
| XML events in one part | 1,000,000 |
| Distinct footnotes and endnotes that are referenced | 10,000 |
| Distinct notes about the conversion | 1,024 |
| The DOCX file | 512 MiB |
| Entries in the package | 10,000 |
| The expanded package | 2 GiB |
| One part of the package | 256 MiB |
| One XML part | 64 MiB |
| All XML parts together | 256 MiB |
| Expansion ratio of the package and of each part | 500 to 1, with a floor of 64 MiB |
| Embedded media kept for an output that writes picture bytes (HTML, EPUB and ODT) | 64 MiB |

### Refused documents

These documents are refused whatever their size:

| Document | Code |
|---|---|
| Password-protected | `encrypted` |
| With macros, ActiveX controls or embedded objects. The data workbook of a chart does not count | `active-content` |
| With an external relationship that is not a hyperlink or an attached template, such as a picture that is linked and not embedded | `external-resource` |
| Damaged, or without a valid [main part](#package-and-main-part) | `malformed` in most cases |

[Damaged documents](../documents.md#damaged-documents-wording-and-detail-tag) lists the messages for damaged files, and [Files that are refused](html-ebooks-and-mail.md#files-that-are-refused) has the rules that the document readers share.

### Repeated notes

The DOCX reader reports the same note once for each document part that causes it, such as a note for an unsupported element, however often the cause repeats there. The parts are the body, each header, each footer, the footnotes and the endnotes. A document with thousands of citation fields is read with a single `fldChar` or `instrText` note. Repetition therefore never refuses a document. Notes do so only when there would be more than 1,024 distinct ones.

### Limits for equations

The XML limits apply to equation text as to other text. A formula that is nested deeper than 32 elements from the document root refuses the document, and nothing beyond that depth is followed. That depth is passed by 14 nested `m:f` fractions in a body paragraph, or 13 inside an `m:oMathPara` display equation.

Every equation run and every paragraph of a display equation counts toward the 200,000 nodes.

The text of a level is copied once for each level around it, so the work is at most 32 times the size of the equation.

### Limits for footnotes

The size of a footnote or endnote counts toward the same budgets for decoded size and model nodes as the body. It counts once, so a document that references one footnote 100,000 times converts in linear time.

### Size of pictures

Markdown and plain text do not read picture bytes, so a document with more than 64 MiB of pictures converts to either. The pictures are reported through the placeholders or through the notes for omitted images. The package limits still apply.

## DOCX reader implementation and tests

The reader is in `core/src/rich_content/docx.rs` and `core/src/rich_content/docx/`, with one file for each subject, such as `numbering.rs`, `tables.rs`, `styles.rs`, `math.rs`, `notes.rs`, `hyperlinks.rs`, `symbols.rs`, `drawings.rs` and `dropcap.rs`. The Markdown list markers are written in `core/src/rich_content/markdown/writer/blocks.rs`, and UTF-16 parts are decoded in `core/src/document_security/xml_encoding.rs`.

These tests are in `core/tests/`:

| Behavior | Tests |
|---|---|
| Main part, relationships and UTF-16 parts | `docx_import_package/main_part.rs`, `refusals.rs` and `utf16_parts.rs` in the same folder |
| Hyperlinks and external relationships | `docx_import_links_relationships.rs` |
| Headings from styles and outline levels | `docx_import_styles_headings.rs` |
| Characters stored as markup | `docx_import_text_runs.rs`, `docx_symbol_font_text.rs` |
| List markers, restarts and nesting | `docx_import_lists.rs`, `docx_list_start_override.rs`, `docx_list_level_restart.rs`, `docx_to_markdown_orphan_sublist.rs` |
| Tables and paragraphs inside a list item | `docx_import_list_tables.rs`, `markdown_list_continuations.rs` |
| Tracked changes and wrappers | `docx_import_tracked_changes.rs`, `docx_import_tracked_cells.rs`, `docx_import_list_deleted_marks.rs`, `docx_import_text_runs.rs` (bidirectional wrappers) |
| Empty containers and explicit end tags | `docx_import_explicit_end_tags.rs` |
| Table grid, merged cells and padding | `docx_import_table_grid.rs`, `docx_import_tables.rs`, `docx_table_padding_memory.rs` |
| Emphasis from styles, superscript and subscript | `docx_import_run_formatting.rs` |
| Strikethrough | `strikethrough.rs` |
| Hidden text, ruby and line endings in text | `docx_import_text_runs.rs` |
| Drop caps | `docx_drop_cap.rs` |
| Equations | `docx_import_equations.rs` |
| Footnotes and endnotes | `docx_import_notes.rs` |
| Fields | `docx_import_fields.rs`, `docx_field_hyperlink.rs`, `symbol_fields.rs` |
| Pictures | `docx_import_pictures.rs`, `docx_import_group_pictures.rs`, `docx_to_markdown/pictures.rs` |
| Word to Markdown and plain text | `docx_to_markdown/`, `docx_to_plain_text.rs` |
| Page breaks | `docx_import_paragraph_structure.rs` |
| Repeated notes and limits | `docx_import_warnings_limits.rs` |
