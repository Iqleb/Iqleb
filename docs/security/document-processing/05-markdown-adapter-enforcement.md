# Markdown adapter enforcement

The Markdown adapter reads and writes Markdown text in memory. It opens no package or
PDF, renders nothing and writes no file itself. This page lists its limits and the reasons for
them.

The adapter checks the byte length before UTF-8 conversion, refuses invalid UTF-8
and NUL bytes, and bounds parsing and retention as follows:

| Markdown surface | Limit |
|---|---:|
| Raw input / serialized output | 64 MiB each |
| Retained model text and link metadata before serialization | 8 MiB |
| Parser events / serializable model nodes | 200,000 each |
| Parser nesting depth | 32 |
| [Structure bytes](#structure-bytes-counted-before-parsing) counted before parsing, over the whole input | 3,200,000 |
| Lines that look like footnote definitions | 100,000 |
| First footnote sum: bytes after each line starting with `[^` that follows a non-blank line (a definition is charged the bytes after its run of consecutive definitions) | 32 GiB |
| Second footnote sum: bytes from each definition line to the end of its run of consecutive definitions | 64 GiB |
| Structured diagnostics | 1,024 |
| One link target | 2,048 bytes |

Each limit refuses with `limit-exceeded`, except the link target limit, which
drops the target.

## Diagnostics

The diagnostic ceiling counts distinct notes, not occurrences. Reader and writer
report a construct once, with the location of its first occurrence, however often
it repeats. Two notes are the same construct when code, severity, construct,
action, fidelity impact and message match. A document that would produce more
than 1,024 distinct notes is refused.

## Links and unsupported content

Incomplete but valid UTF-8 Markdown uses the parser's deterministic CommonMark
recovery. Unsupported nodes are reported with structured diagnostics, while
unsafe links retain only their local display text. No target is opened, resolved
or fetched.

A retained target is one of:

- a `http://` or `https://` URI with a nonempty, credential-free authority;
- a simple `mailto:` address with exactly one non-edge `@` and no `/`, `?` or `#`;
- a same-document `#fragment` with no second `#`, kept as an inert target.

Schemes match in any letter case. A target that contains whitespace, controls,
markup delimiters, backslashes, credentials or excessive bytes is not retained.

## Footnote lines counted before parsing

The three footnote limits are guards against the parser dependency, not parser
fixes. The parser reads footnote lines in its block pass, before it yields the
first event, so the event limit cannot interrupt that work. One linear scan
before parsing applies all three limits.

The times in this section were measured with version 0.13.4 of `pulldown-cmark`, the
Markdown parser. The version in use, 0.13.6, still has the rescan that the two sums
bound.

### Number of definition lines

The parser spends time quadratic in the number of consecutive `[^label]: text`
lines:

| Consecutive definition lines | Time |
|---:|---:|
| 80,000 | about 1.2 s |
| 160,000 | about 5.4 s |
| 320,000 | about 33 s |

The scan counts lines with at most three spaces of indentation, then `[^`, a
nonempty label with no `]` or whitespace, then `]:`. Above 100,000 it refuses with
`limit-exceeded` (`footnote definition count`). At the ceiling the parser still
costs about 2 s.

- LF, CRLF and a lone CR are line ends, as in the parser. Form feed, vertical tab,
  U+0085, U+2028 and U+2029 are not.
- The count ignores fences, block quotes and list prefixes. A document with more
  such lines is refused even when they sit inside a code block.

Each consecutive definition costs the parser five events, so the event limit
refuses 40,001 consecutive definitions such as `[^40000]: x` before the 100,000
count is reached; 40,000 read. The count is reached by lines that the parser turns
into few events: 100,000 definition-looking lines inside a code fence read, and
100,001 are refused.

### First sum: bytes after a footnote line

For every line that starts with `[^` and continues a paragraph (or a link label or
table), the parser validates the whole remaining input as UTF-8. The time
is the number of such lines times the bytes that follow them, whatever the label
looks like:

| Input | Time |
|---|---:|
| 200,000 consecutive lines of `[^`, `[^a`, `[^1]`, `[^1] x`, `> [^` or `  [^` | 2 to 5 s |
| 800,000 such lines | 37 s |
| 20,000 such lines before a 32 MiB tail | 95 s |

A `[^` line that follows a blank line starts a block instead, and the parser only
reads its label there (at most 999 bytes). 100,000 blank-separated paragraphs of
`[^`, `[^1] text` or `[^` plus 1,500 bytes read in linear time (0.1 to 0.3 s, until
the event limit refuses them).

The scan therefore sums the bytes from a line to the end of the input for every
line that:

- starts with `[^` after only spaces, tabs or `>` markers;
- is not counted as a definition above;
- does not follow a blank line, which is a line holding only spaces, tabs and `>`
  markers.

Above 32 GiB it refuses with `limit-exceeded`
(``bytes after lines that start with `[^` and follow a non-blank line``).

At the ceiling the parser does about 2 s of work at 15 GB/s, its speed on a file of a
few megabytes, which is about the cost at the definition ceiling. When memory-bound it
runs at about 7 GB/s, so a large file can take up to 5 s. 2,000 lines of
`[^x` before a 16 MiB tail sum to 32 GB and took 2.1 s.

The ceiling is above a realistic document:

| Input | Sum | Result |
|---|---:|---|
| A `[^a-z]+` regex-class line on each of 30,000 consecutive lines (1.5 MB) | 23 GB | reads |
| 5,000 footnote references starting wrapped lines in a 5 MiB book | 12 GiB | reads |
| 40,000 consecutive regex-class lines (2 MB) | 40 GB | refused |

Mid-line `[^`, which the parser does not rescan, and a `[^` line after a blank line
are not counted, so a reference-led paragraph in each of 100,000 paragraphs is not
a cost. Like the definition count, the sum includes lines inside code blocks.

### Second sum: bytes inside a run of definitions

A definition line that does not follow a blank line is rescanned the same way.
20,000 consecutive definitions before a 4 MiB tail took 3.8 s, about 20 GB/s;
before a 32 MiB tail they took 92 s. Such a line is charged in two parts:

- The first sum takes the bytes after the end of the line's run of consecutive
  definition lines, once per definition, not the bytes after the line itself.
- The second sum takes the work inside the run. A run of m definitions whose lines
  start at s_1 ... s_m and whose last line ends at e costs the parser the bytes
  from each line to e, which is m x e - (s_1 + ... + s_m), about m^2 x L / 2 for
  lines of L bytes.

Above 64 GiB the second sum refuses with `limit-exceeded`
(`bytes from each footnote definition line to the end of its run of consecutive definitions`).
Without it, 99,000 lines of `[^k]: ` and 600 bytes (60 MB, one run, no tail) did
not finish in 170 s; with it they are refused in 0.4 s.

Two measurements set the 64 GiB ceiling:

- The rescans ran at 10 to 20 GB/s, so a run just inside the ceiling costs 3 to
  6 s.
- 40,000 consecutive definitions such as `[^39999]: x` must still read. They are
  the most that the event limit admits: 12 to 13 bytes a line with CRLF line ends,
  about 10 GB. The 64 GiB (68.7 GB) ceiling leaves about six times above that.

One run is refused when it has:

| Lines in the run | Longer than |
|---:|---:|
| 99,000 | about 14 bytes a line |
| 30,000 | about 153 bytes a line |
| 10,000 | about 1,370 bytes a line |

Both sums include lines inside code blocks, count lines ended by LF, CRLF or a lone
CR, and accept one to three spaces of indentation. They cannot be avoided by
splitting a run:

- A text line between definitions makes each definition its own run, whose tail is
  charged to the first sum.
- A definition in a block quote is charged as a `[^` line.

A definition after a blank line is not rescanned (20,000 blank-separated
definitions before a 4 MiB tail took 0.2 s), and the first line of the file is not
charged.

Measured examples:

| Input | Result |
|---|---|
| 40,000 short definitions in a small file | almost nothing in the first sum and 6.4 GB (8-byte lines) in the second |
| 99,000 short definitions in a small file | refused by the 200,000-event limit, not by either sum |
| A book with a few hundred definitions in 5 MiB | reads; the sum is 1.5 GB |
| 20,000 definitions before 32 MiB of text | 671 GB, refused in about a second |
| 4,000 definitions before 8 MiB, or 20,000 before 1.55 MiB, just inside the bounds | read in 1.6 to 1.7 s |
| One run of 30,000 lines of 128 bytes (4 MB) | reads in 2.9 s |
| Runs of 2,000 to 3,000 lines of 14,000 to 31,000 bytes (41 to 62 MB, 6.2e10 bytes in the second sum) | 8 to 9 s, of which the rescans are about 6 s, before the 8 MiB model text limit refuses them |

## Structure bytes counted before parsing

The parser builds the structure of the whole input, inline and block, before it
yields its first event. It keeps a node for every delimiter-like byte, even inside
a code span or link destination. The event limit therefore cannot interrupt that
work, and the memory follows the number of such bytes and lines, not the size of
the file.

Before parsing, and before the front-matter pass, which parses the input too, the
reader makes one linear pass over the text after line-end normalization. It sums a
cost over the whole document, not per paragraph. `convert` and `inspect` share the
reader, so both apply it.

When the sum passes 3,200,000, which is 16 times the event limit, the reader
refuses with `limit-exceeded` and the sentence of the event limit:
`Markdown parsing exceeded the parser event (start, text or end token) count limit of 200000`.
An input whose sum is exactly 3,200,000 reads, and one more is refused.

### Cost of a line

A blank line costs nothing. A non-blank line costs 1, plus:

| Bytes | Cost |
|---|---|
| `\`, `[`, `]`, `$`, `\|` | 1 each |
| `<` | 1 each, but 4 when it starts a block-level tag on a line of an HTML block |
| `*` and `_` in a run | 1 each, unless the run has a space, a tab or the line edge on both sides |
| `>` | 1 each while only spaces, tabs, `>`, list markers and digits precede it on the line |
| A run of backticks | 1, however long |
| `~` | 1 each in a run of one or two, none in a longer run |
| `!` | 1 only when `[` follows |
| `&` | 1 only when a letter, digit or `#` follows |
| `-` or `+` | 1 only when a space, a tab or the line end follows |
| `.` or `)` | 1 when it follows a digit |

Examples: `a ** b` and a line of only `***` cost nothing for their asterisks, and
`a**` and `**a` cost 2 each. `> > a` costs 2 for its markers, and `a > b` nothing.

The block-level tags are `p`, `div`, `table`, `tr`, `td`, `li`, `h1` to `h6` and
the rest of the list that the HTML reader treats as paragraph breaks, opening or
closing, in any letter case. A line of an HTML block is a line that starts one, or
a line after it up to the next blank line. Block-level tags cost more because the
HTML reader keeps a paragraph for every one of them and nothing for the others.
Lines of `b`, `i`, `u`, `sup`, `a`, `span` or `img` tags cost 1 per tag.

Every non-blank line costs at least 1, so the sum is also a bound on lines: more
than 3,200,000 non-blank lines are refused whatever they hold.

### Fenced code blocks

The opening line and the closing line of a fenced code block each cost 1, because
the parser builds a node for every fenced block. The lines inside it cost nothing,
because the parser keeps no per-byte structure for them. They are still copied once
into the block's text, about 3 bytes of memory for each fenced byte. A fence of
63 MiB of one-character lines peaks at about 200 MB before the event limit refuses
it, and 190,000 lines of 20 `[` each read.

A fence is skipped only when the scan can be sure that the parser reads it as a
fence. All of these must hold:

- The opening line starts at column 0 with at least three backticks or tildes. A
  backtick opener has no backtick in its info string.
- The document does not start with a front matter delimiter (`---` or `+++`).
- No earlier line outside a skipped fence is an indented fence opener.
- No earlier line starts an HTML block, because an HTML block can swallow a fence
  line without making it a fence. A line starts one when `<` comes first after any
  spaces, tabs, `>` quote markers, list markers (`-`, `+`, `*`, `1.`, `1)`), task
  boxes and `[^note]:` labels. `<` inside a line does not count.

A skipped fence ends at a line of at most three spaces, the same marker at least as
long as the opener and nothing else, or at the end of the input, as in the parser.
Any other fence is read normally and its lines are costed.

### Inputs refused although they yield few events

The count is of structure bytes, not of events. These inputs are refused with the
event-limit sentence because their sum is above the bound:

- a single code span, link destination, inline HTML run or math span holding more
  than the bound in costed bytes, although it is one event;
- an HTML block (or a table cell of an HTML table inside one) whose inline tags add
  up to more than the bound: every tag costs 1 wherever it sits, so the total
  counts however the tags are split into lines, whether one very long line or many
  ordinary ones;
- more than about a million link reference definition lines, which yield no event
  (`[a]: x` costs 3; 25-byte definitions reach the sentence at about 27 MB);
- an indented code block, because lines indented four spaces cost like paragraph
  lines and a scan cannot tell the two apart cheaply: 150,000 lines of 25
  underscores between letters (about 3.9 million in all) are refused, while 120,000
  such lines read;
- a line of more than the bound in `|`, `\`, `[`, `]`, `<` or `$` bytes in one run,
  and a `*` or `_` run of that length next to text;
- a very large fenced block (more than the bound in costed bytes) behind a document
  that starts with front matter, a line that starts an HTML block, an indented
  fence, or an opening line that is not at column 0, such as a fence in a quote or
  list item.

### Measured sizes and memory

These are measurements on one host, not a guarantee.

Ordinary text reaches the event limit long before the structure sum. As one
paragraph or as blank-line separated paragraphs, the event limit refuses:

| Text | Refused at about |
|---|---:|
| English prose (80-column lines) | 7 MB |
| Base64 text (76-column lines) | 7.7 MB |
| CSV lines | 4.8 MB |
| Pretty-printed JSON text | 0.7 MB |

The same text inside a fence read at 60 MB.

One-character lines (`a` per line, or `a` paragraphs separated by blank lines) of
16 MiB and of the 64 MiB input limit are refused in 0.2 s at no more than 140 MB
(the input buffers). At 4 MiB (about 2 million lines, under the bound) the structure
is still built, peaks at about 210 MB and is refused by the event limit.

Peak memory of inputs that sum to 3,200,000, in `inspect` and in `convert` alike:

| Input | Peak |
|---|---:|
| A single line of 1,596,000 titled links, the worst class measured (2.4 s) | about 490 MB |
| 1,600,000 links | 435 MB |
| 1,060,000 links with an angle-bracket target | 390 MB |
| 3,200,000 `## a` lines | 375 MB |
| 3,200,000 one-character paragraphs separated by blank lines (1.2 s) | 370 MB |
| HTML table rows of 8 to 40 cells | 330 to 345 MB |
| A code span of 3.2 million `[ ` or `$ ` units | 320 to 335 MB |
| 3,200,000 one-character lines | 310 MB |
| 1,600,000 `- a` lines | 300 MB |
| A run of 3.2 million of one such byte | 170 MB |
| 1,600,000 `> a` lines | 165 MB |
| 1,600,000 empty fenced blocks | 140 MB |

Text that costs nothing adds its own memory on top, because the input is held and
copied. With the rest of a 64 MiB input filled by one plain line, the peaks rise:

| Input at the bound, filled to 64 MiB | Peak |
|---|---:|
| Titled links | 535 MB |
| HTML table rows | 512 MB |
| Links, and the code span | 488 MB |
| Angle-bracket links | 445 MB |
| `## a` lines | 422 MB |

The worst measured peak at the 64 MiB input limit is therefore about 540 MB. To
leave a margin for allocator differences, allow about 560 MB; no check enforces that
figure. The memory is not charged to the
[memory budget](../../reference/formats/tabular/parquet-arrow.md#conversion-memory)
that `IQLEB_MEMORY_BUDGET_MB` sets, because the parser allocates it before the budget
is consulted.

Inline tags are cheap. An HTML block of 150,000 lines of three inline element
pairs, or one line of 500,000 `b` elements, reads at about 30 MB, and 1,590,000 `b`
elements on one line peak at about 35 MB.

## Cancellation, staging and commit

The in-memory reader and writer do not invoke the ZIP, XML and PDF preflight,
cooperative cancellation, panic containment, private staging or atomic destination
commit of the shared boundary.

The Markdown-to-DOCX route adds a bounded local-file read, then passes the owned
model to the DOCX writer. The writer validates and stages the package, reopens it
through the DOCX reader, and atomically commits only the completed DOCX. A Markdown
parse refusal happens before staging. A writer or reopen refusal drops the staged
package and preserves any previous destination bytes.

## Parser options that must stay off

The reader builds its parser options in `core/src/rich_content/markdown.rs` from
explicit flags: tables, strikethrough, task lists, footnotes, GFM and math. The
front-matter pass in `core/src/rich_content/markdown/source.rs` enables only the
two metadata-block flags.

`Options::ENABLE_WIKILINKS` and `Options::all()` must stay off:

- Wikilinks are not a supported construct. pulldown-cmark has two wikilink-only
  quadratic-time advisories: RUSTSEC-2026-0414, fixed in 0.13.5, and
  RUSTSEC-2026-0433, fixed in 0.13.6. Enabling the flag would let a hostile `.md`
  file reach a parser path that the resource limits above cannot interrupt.
- `Options::all()` turns that flag on, and it would also enable every future option
  without review.

The dependency floor is 0.13.6.

## Implementation and tests

The rescan behind the first footnote sum is `scan_paragraph_interrupt_no_table` in
`firstpass.rs` of pulldown-cmark.

- `core/tests/markdown_scan_limits.rs` covers the footnote limits.
- `core/tests/markdown_tree_bound.rs` covers the structure-byte sum, and
  `core/tests/markdown_tree_bound_memory.rs` its memory.
