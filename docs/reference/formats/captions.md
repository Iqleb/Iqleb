# Captions and lyrics (SRT, WebVTT, ASS, SSA, LRC, TTML, SBV and MicroDVD)

This page describes how Iqleb converts caption and lyrics files: the routes, how each format is read and written, what a target leaves out, the encodings and the limits.

Iqleb converts SubRip (`.srt`), WebVTT (`.vtt`), Advanced SubStation Alpha (`.ass`), SubStation Alpha (`.ssa`), synced lyrics (`.lrc`), TTML (`.ttml`, `.dfxp`, and `.xml` by content), YouTube SBV (`.sbv`) and MicroDVD (`.sub`) files into one another. Among these formats, LRC converts only to and from SRT and WebVTT. The cue text of every caption format can also be exported to plain text.

Cue times are carried exactly, except that a target with coarser times gets [rounded times](#timing). The words of a cue are carried as they are. Some targets change line breaks, spaces or single characters, as the section on [writing](#writing) and the sections on TTML, SBV and MicroDVD describe. Iqleb does not re-time, shift, merge, split or restyle cues ([product boundaries](../../architecture/product-boundaries.md)). The one shift is the offset that an LRC file itself [declares](#offset). Every construct that the target cannot express is counted in the [fidelity report](#fidelity-report).

## Routes

| From | To | Tier |
|---|---|---|
| `.srt` | `plain-text`, `vtt`, `ass`, `ssa`, `lrc`, `ttml`, `sbv`, `microdvd` | Stable |
| `.vtt` | `plain-text`, `srt`, `ass`, `ssa`, `lrc`, `ttml`, `sbv`, `microdvd` | Stable |
| `.lrc` | `plain-text`, `srt`, `vtt` | Stable |
| `.ass` | `plain-text`, `srt`, `vtt`, `ssa`, `ass`, `ttml`, `sbv`, `microdvd` | Stable |
| `.ssa` | `plain-text`, `srt`, `vtt`, `ass`, `ssa`, `ttml`, `sbv`, `microdvd` | Stable |
| `.ttml`, `.dfxp`, `.xml` by content | `plain-text`, `srt`, `vtt`, `ass`, `ssa`, `sbv`, `microdvd` | Stable |
| `.sbv` | `plain-text`, `srt`, `vtt`, `ass`, `ssa`, `ttml`, `microdvd` | Stable |
| `.sub` (MicroDVD) | `plain-text`, `srt`, `vtt`, `ass`, `ssa`, `ttml`, `sbv` | Stable |

`--to ttml` also accepts the name `dfxp`. MicroDVD output needs `--to microdvd` or an output name that ends in `.sub`, and always needs [`--frame-rate`](#frame-rate).

To read captions from standard input, use `-` as the input, name the format with `--from` and its file extension, and name the output with `-o`, as in `iqleb convert - --from srt -o film.vtt`. See [piping](../cli.md#piping-with-standard-input-and-output).

A compressed caption file, such as `film.srt.gz`, is refused. Extract it first.

### Default targets

`.srt` converts to `vtt` by default. Every other caption format converts to `srt` by default.

`plain-text` is never a default. Choose it with `--to plain-text` or a `.txt` output name (`-o film.txt`), as for [documents](documents.md). The output file is named `.txt`. A `.txt` input is read as tabular data or as a plain-text document, never as captions.

### Converting to the same format

Converting a file to its own format is refused. For ASS to ASS and SSA to SSA the reason is that the output would be a copy.

ASS to ASS and SSA to SSA are accepted when `--input-encoding` is given, because the encoding choice makes the route meaningful: the file is read in that encoding and written as UTF-8. The rewrite keeps the cues and the markup that Iqleb carries, and counts the rest as for any other target.

### Output files

Output is always UTF-8 with `\n` line endings and no byte order mark. It is never compressed and never written to standard output.

## Plain text

`--to plain-text` writes only the spoken text, in the source order of the cues, whatever their times say. No cue is merged, deduplicated, reordered, re-wrapped or reflowed.

- The lines of a cue keep their line breaks.
- A blank line separates one cue from the next, and the file ends with one `\n`.
- A cue with no text left after its tags are removed writes nothing, and no run of blank lines is left in its place.
- Bidi marks and right-to-left text pass through untouched.

The encoding and line endings follow the same rule as the plain-text document writer: UTF-8 without a byte order mark, with `\n` line endings.

### What plain text removes

These parts are not written:

- timing, cue numbers, cue identifiers, cue settings and coordinates;
- `NOTE`, `STYLE` and `REGION` blocks and header lines;
- positioning tags (`{\an8}`), `<i>`, `<b>`, `<u>`, `<font>`, `<c>`, `<lang>`, `<ruby>` and every other tag;
- the speaker name of a `<v Name>` tag.

The text that a tag wrapped is kept. For a ruby annotation, the base text and the `<rt>` reading are both kept, in order.

`&amp;`, `&lt;`, `&gt;`, `&lrm;`, `&rlm;`, `&nbsp;` and numeric references are decoded as in [Reading WebVTT](#reading-webvtt), so `&amp;` is written as `&`. Text is never escaped.

Every construct that is removed is counted in the [fidelity report](#fidelity-report), including `<i>`, `<b>` and `<u>`, which plain text cannot carry. The exceptions are timing and SRT cue numbers, which are removed without a note. Odd timing is not reported on this route.

### Plain text from ASS and SSA

Only `Dialogue:` events are cue text. `\N` and `\n` are line breaks, so a cue written over two lines keeps both. These parts are not written:

- `Comment:` events;
- `{...}` comment blocks such as `{this is a note}`;
- override blocks (`{\an8}`, `{\pos(...)}`, `{\i1}`, `{\k20}`, `{\t(...)}`);
- drawing commands;
- headers, styles and the `[Fonts]` section.

### Captions without text

Captions with no cue text, such as an `.srt` of blank lines or a WebVTT file that holds only a header or `NOTE` blocks, write an empty file and the note `captionTextEmpty`. A zero-byte file is refused on every route, because it holds no data.

## Reading SRT

A cue is a block of non-blank lines: an optional cue number, a timing line `hh:mm:ss,mmm --> hh:mm:ss,mmm`, then the text lines. One or more blank lines separate blocks. A line that holds only whitespace is blank. `\r\n`, `\r` and `\n` line endings are all read.

In a time, the hours have one or two digits, the minutes and seconds two (below 60), and the milliseconds exactly three. A `.` is accepted in place of the `,`. A time beyond `99:59:59,999` is refused.

Text after the end time, such as the `X1:… Y1:…` coordinates that some tools write, is counted as `coordinates` and left out.

The cue numbers of the input are not kept. SRT output is renumbered from 1, and WebVTT output carries no identifiers.

A block with no timing line is refused with its line number.

### Missing blank line in SRT

When the blank line between two cues is missing, a full timing line still starts a new cue, and a line of digits right before it is read as the number of that cue. A full timing line has two valid times and nothing after them except `name:value` settings. Any other line with an arrow or a number stays cue text.

## Reading WebVTT

The first line must be `WEBVTT`, alone or followed by a space or tab. Text after it, and any header lines before the first blank line, are counted as `header-text`.

A cue is an optional identifier line, a timing line `[hh:]mm:ss.mmm --> [hh:]mm:ss.mmm [settings]`, then the text lines up to the next blank line. Hours, when present, have at least two digits. A malformed timestamp is refused with its line number.

Only the five ASCII whitespace characters (space, tab, line feed, form feed, carriage return) pad a timing line or separate its settings. A vertical tab or a Unicode space there is refused as a malformed timing line. SRT, in contrast, also reads a Unicode space there.

`&amp;`, `&lt;`, `&gt;`, `&lrm;`, `&rlm;`, `&nbsp;` and numeric references (`&#65;`, `&#x41;`) are decoded. A carriage return (`&#13;`) is decoded as a line break. Any other `&name;` is kept as written.

### WebVTT blocks that are not cues

`NOTE`, `STYLE` and `REGION` blocks are counted and left out. A block that starts with `NOTE` is a comment up to its blank line, also when it holds timing lines.

Any other block whose first two lines hold no `-->` is counted as `untimed-block` and left out, as WebVTT parsers do.

### Missing blank line in WebVTT

A missing blank line between two cues is recovered by the same rule as for [SRT](#missing-blank-line-in-srt). An identifier that is not a number then stays in the text of the cue before it.

## Reading ASS and SSA

Sections are read by name: `[Script Info]`, `[V4+ Styles]` or `[V4 Styles]`, and `[Events]`. A file without an `[Events]` section is refused. Any other section, such as `[Fonts]`, `[Graphics]` or an unknown one, is counted as `embedded-section` and skipped.

### ASS and SSA events

An event is a `Dialogue:` or `Comment:` line. Its fields follow the `Format:` line of `[Events]`, which must:

- list `Start`, `End` and `Text`, with `Text` last;
- hold no duplicate and no empty name;
- list at most 64 fields.

These lines are refused with their line number:

- a malformed `Format:` line;
- an event before any `Format:` line;
- an event with fewer fields than the format lists;
- an event with a bad time.

`Text` may contain commas. An event whose `Text` is empty is a cue without text.

Times are `h:mm:ss.cc`, to the centisecond. A fraction of one to three digits is read as a true fraction.

`Layer` (ASS), `Marked` (SSA), the margin fields and the name field are read and do not affect a cue. An event on a layer other than 0 is counted as `layer` (see [Markup](#markup)).

Events are kept in file order. Overlapping, zero-length, negative-length and out-of-order events are reported as for the other formats and never repaired.

### Override blocks and escapes

Override blocks `{...}` are read tag by tag. The reader turns tags, escapes and special characters into these results:

| Source | Result |
|---|---|
| `\i`, `\b`, `\u` followed by `1` or any non-zero number | Italic, bold or underline on. A `\b` font weight is bold from 600 up, so `\b400` is not bold |
| `\i0`, `\b0`, `\u0` | The style off |
| `\r` | Closes the open styles |
| `\N`, `\n` | A line break |
| `\h` | A no-break space |
| `\{`, `\}` | A literal brace |
| A word joiner (U+2060) right after a backslash | Marks the backslash as text, and is left out |
| A bidi mark (U+200E, U+200F, U+202A to U+202E, U+2066 to U+2069) inside an override block | Kept as text where the block stood |
| `{` with no `}` after it | Text |

Styles that are still open at the end of an event are closed there.

Everything else in a block is counted and dropped (see [Markup](#markup)). A block without a backslash is an inline comment, counted as `inline-comment`.

While a drawing is on (`\p1` to `\p0`), the text is drawing commands and is dropped. An event that is left without text is not a cue and is counted as `textless-event`.

### ASS and SSA comment events

`Comment:` events are kept as comments only where the target has them:

- WebVTT gets a `NOTE` block with the text, without its override blocks. A `-->` in the text is written as `-- >`.
- ASS and SSA get a `Comment:` event with the text as it was read, including its override blocks.

For every other target they are counted as `comment` and left out.

## Reading LRC

Each line is `[mm:ss.xx]text`. Minutes have one to three digits, seconds one or two (below 60), and the fraction one to three digits or none: `.5`, `.50` and `.500` are all 500 ms. Blank lines are ignored. A timestamp that starts with a digit but is not valid (`[00:99.00]`, `[00:1x.00]`) is refused with its line.

Several timestamps before the text, as in `[00:15.00][00:35.00]Hush now`, make one cue each, so a repeated chorus becomes several cues. Cues are ordered by start time. Cues with the same start keep the order of the file.

Other content of a line is handled as follows:

| Content | Result |
|---|---|
| Enhanced LRC word timestamp (`<mm:ss.xx>` inside the text) | Removed and counted as `word-timestamp`; the words stay |
| Timestamp with no text (`[00:20.25]`) | Marks silence: it ends the cue before it, is not a cue itself and is counted as `silence-marker` |
| Line with no leading timestamp or ID tag, such as plain text or a `[Chorus]` label | Left out and counted as `untimed-line` |
| Bracket after the timestamps that is not a timestamp or tag, as in `[00:01.00][Chorus] la la` | Text |

### ID tags

ID tags are `[ti:]`, `[ar:]`, `[al:]`, `[au:]`, `[by:]`, `[length:]` and any other `[letters:value]` before a timestamp. They are kept as file metadata and counted as `id-tag`. No target of an LRC file has a place for them, so they are left out of the output.

Tags and timestamps that follow a tag on its line are read too, so `[ar:Someone][00:01.00]Hello` holds a cue. A malformed `mm:ss` time there is refused, and other text there is counted as `untimed-line`.

### Offset

`[offset:+500]` is applied as the format defines it: a positive value moves every timestamp earlier by that many milliseconds, a negative one later. A time that would fall before 0:00 starts at 0:00 and is counted.

The first offset tag applies, and a later one is counted as `id-tag`. A value that is not a number of milliseconds is refused with its line.

### End times

LRC cues have a start only. Each cue ends where the next cue with a later start begins, so cues that share a start also share an end. A silence marker ends the cue before it. The last cue lasts a fixed 5 seconds.

This rule holds for every conversion that reads LRC, and the [fidelity report](#fidelity-report) says so with `derived-end`.

## TTML

### TTML files and the XML extension

`.ttml` and `.dfxp` are always TTML. A `.ttml` file whose root is not `<tt>` is refused (`the root element is not <tt>`) and is never read as records.

`.xml` is also a tabular input ([XML records](tabular/xml.md)), so Iqleb looks at the content of a `.xml` file before reading it. The file is TTML when its root element is `<tt>` and the root declares the TTML namespace, with or without a prefix. The namespace is `http://www.w3.org/ns/ttml` or the older `http://www.w3.org/2006/10/ttaf1`. Every other `.xml` file goes to the XML records reader.

This check reads the first mebibyte of the decoded text and never fails a conversion. It applies to `convert`, `inspect` and the desktop app alike, and to `--from xml` on standard input.

### TTML cues

`<tt>`, `<body>`, `<div>` and `<p>` are read by local name, so any namespace prefix works. A cue is a `<p>` with `begin`, `end` or `dur`. A `<p>` with none of them is counted as `untimed-block` and left out.

The start and end of a cue follow these rules:

- `begin` and `end` are relative to the nearest `<body>` or `<div>` that sets `begin`, and `dur` is added to `begin`.
- With both `end` and `dur`, the earlier one applies.
- A `<p>` with no `end` and no `dur` ends where its container ends, or else where it starts.
- Nothing outlasts its container: a `<p>` ends no later than the `<body>` or `<div>` around it. A `<p>` that would start at or after that end keeps its text with no duration, which is counted as `zero-duration`.
- In a `<body>` or `<div>` with `timeContainer="seq"`, each child starts where the one before it ended.

### TTML time expressions

| Form | Examples | Read |
|---|---|---|
| Clock time | `hh:mm:ss.fraction`, with any number of fraction digits | Always, rounded to the millisecond |
| Offset time | `10.5s`, `1200ms`, `2m`, `1h` | Always |
| Frames | `hh:mm:ss:ff`, `300f` | Only when `<tt>` declares `ttp:frameRate` (with `ttp:frameRateMultiplier`), except `hh:mm:ss:ff` in [SMPTE time code](#smpte-time-code) |
| Ticks | `10000000t` | Only when `<tt>` declares `ttp:tickRate` |

Without the declaration that it needs, a frame or tick time is refused.

An offset time may count part of a frame or tick (`1.5f`), which is kept until the time is rounded to the millisecond. Sub-frames are ignored.

### SMPTE time code

With `ttp:timeBase="smpte"`, a clock time is a frame label, so it is converted through its frame count, as [TTML](https://www.w3.org/TR/ttml1/) defines. For example, `01:00:00:00` at `ttp:frameRate="24"` and `ttp:frameRateMultiplier="1000 1001"` is 86,400 frames, which is 3,603.6 seconds.

- A label without `ttp:frameRate` counts 30 frames a second.
- `ttp:dropMode` can be `nonDrop` (the default), `dropNTSC` or `dropPAL`. Any other value is refused by name.
- In this time base, a `ttp:frameRate` or `ttp:frameRateMultiplier` that is not a usable rate is refused. In the other time bases such a rate counts as not declared, so only frame times are refused.
- `ttp:markerMode` is not read.

Offset times are elapsed time in every time base. The other time bases, `media` (the default) and `clock`, read a clock time as elapsed time.

### TTML text and whitespace

`<br/>` is a line break. Whitespace is collapsed as `xml:space="default"` says. Only spaces, tabs, carriage returns and line feeds are collapsed; an ideographic, em or no-break space stays as it is.

Inside `xml:space="preserve"`, set on the element or inherited from one around it, spaces and tabs are kept as written until a nearer `xml:space="default"`. A piece of text that holds a line feed is still collapsed, because the line feed belongs to the indentation of the file. Iqleb itself writes a line break as `<br/>`.

### TTML styles

`<span>`, `<p>`, `<div>` and `<body>` set the carried styles through these attributes. The namespace prefix must be `tts`.

| Attribute | Turns the style on | Ends an inherited style |
|---|---|---|
| `tts:fontStyle` (italic) | `italic`, `oblique` | `normal` |
| `tts:fontWeight` (bold) | `bold` | `normal` |
| `tts:textDecoration` (underline) | `underline` | `none`, `noUnderline` |

The attributes can be on the element or come through `style` references to `<style>` elements in `<head>`. An attribute on the element wins over its `style` references.

### What the TTML reader leaves out

Metadata, regions, span times and other styling are left out and counted. The keys are under [Constructs in TTML files](#constructs-in-ttml-files).

Elements that Iqleb does not know are skipped. Their text is kept only when they are inside a cue. An element of another namespace inside a cue, such as `ttm:title` or `ttm:desc`, is the exception: it is left out with its text and counted as `metadata`.

### TTML refusals and limits

The reader refuses:

- a file that ends before `</tt>`, such as a download that was cut off, because later cues may be missing;
- a DOCTYPE, so no DTD, entity declaration or external entity is ever read or fetched;
- any entity other than the five predefined ones and character references;
- more than 128 levels of nesting;
- more than 20,000,000 elements;
- more than 256 attributes on an element;
- element names longer than 256 bytes.

The last four limits are the same as in the [XML records reader](tabular/xml.md). The decoded text is capped at 32 MiB, as for every caption format.

### Writing TTML

The output is plain TTML 1.0: `<tt>` with the TTML and `tts` namespaces and an empty `xml:lang`, one `<body>`, one `<div>`, and one `<p begin="hh:mm:ss.mmm" end="hh:mm:ss.mmm">` per cue.

| Content | Written as |
|---|---|
| Line break | `<br/>` |
| `&`, `<`, `>` | Escaped |
| Carriage return | `&#13;` |
| Characters that XML cannot hold: U+0000 to U+001F except tab, line feed and carriage return, U+FFFE and U+FFFF | Left out, and counted as `control-character` |
| Italic, bold, underline | `<span>` with `tts:fontStyle="italic"`, `tts:fontWeight="bold"` and `tts:textDecoration="underline"`, one span per run of text with the styles active there |
| Cue text with a tab, a carriage return, two spaces in a row, or a space at the start or end of a line | The `<p>` also gets `xml:space="preserve"`, so that the spacing is not collapsed |

A time beyond `999999999:59:59.999`, the latest clock time that the reader accepts, is refused before anything is written.

## SBV

### Reading SBV

A cue is a timing line `h:mm:ss.mmm,h:mm:ss.mmm` (one to nine hour digits), followed by text lines up to the next blank line. SBV has no markup, so the text is read as written, `<b>` included.

A full timing line inside a block starts a new cue, so a missing blank line between two cues is recovered. A line that is a timing line only in part stays text. A block whose first line is not a timing line is refused with its line number.

### Writing SBV

The output is one timing line with its text lines per cue, separated by a blank line. Italic, bold and underline are dropped and counted.

A time beyond `999999999:59:59.999`, the latest that the reader accepts, is refused before anything is written. A MicroDVD frame number read at a very low frame rate can reach such a time.

SBV cannot escape a line of cue text that looks like a complete timing line. For example, `0:00:07.000,0:00:08.000` starts a new cue when it is read back. The writer leaves the text unchanged and reports the number of affected cues as `captionTextAsMarkup`. With `--fail-on-loss`, the conversion stops before it writes the file.

## MicroDVD

An entry is a line `{start}{end}text`, with the times in frame numbers. Blank lines are skipped, and any other line is refused with its line number. A `.sub` file that is not MicroDVD, such as the binary half of a VobSub pair, is refused as malformed.

### Frame rate

Iqleb never guesses the frame rate. It comes from one of two places:

- A first entry whose two frame numbers are equal and whose text is a number declares the rate, by the convention `{1}{1}23.976`. That entry is not a cue, and its rate wins over `--frame-rate`.
- Otherwise `--frame-rate` is required to read the file. Without it, the conversion is refused with a message that names `--frame-rate`.

`--frame-rate` takes a number (`25`, `23.976`) or a fraction (`24000/1001`), above 0 and at most 1000. Every conversion without MicroDVD ignores it.

`inspect` has no `--frame-rate`, so it reads only a file that declares its rate. The desktop app has no setting for the rate, so only the command line can read MicroDVD files without a declared rate or write MicroDVD.

Frame rates are not converted. Iqleb holds times in milliseconds: a cue read at 25 fps keeps its milliseconds when it is written at 23.976 fps, to the nearest frame.

### Writing MicroDVD

Writing always needs `--frame-rate` and is refused without it. The output starts with the declaring entry `{1}{1}<rate>`, so reading the file back needs no option. The rate in that entry is rounded to six decimals from a rate of 10 up, and written in full below 10.

Each time is written as the nearest frame. With a rounded rate, a time that is read back can differ by a millisecond, and by less than 0.2 ms more for each hour into the file.

A frame number has at most ten digits, which is also what the reader accepts. A later time is refused, and the message names the cue.

### Line breaks in MicroDVD

`|` is a line break, and is written as `|` between lines. A literal `|` in cue text is written as `¦` (U+00A6), so that it stays text.

The fidelity report counts each cue with at least one such replacement once, under `captionTextAsMarkup` with the key `MicroDVD-line-break`. Line breaks and existing `¦` characters do not count. With `--fail-on-loss`, a replacement stops the conversion before the file is written.

### MicroDVD tags

| Tag | Result |
|---|---|
| `{y:i}`, `{y:b}`, `{y:u}`, with any combination of letters | Italic, bold and underline for the line that the tag leads |
| `{Y:...}` | The same styles for the whole cue |

Every other tag is left out and counted. The keys are under [Constructs in MicroDVD files](#constructs-in-microdvd-files).

MicroDVD styles whole lines. On output, a line with any italic, bold or underlined text therefore gets the matching `{y:...}` tag for the whole line. Whitespace at the start and end of a line is left out.

## Writing

This section covers SRT, WebVTT, ASS, SSA and LRC. The [TTML](#writing-ttml), [SBV](#writing-sbv) and [MicroDVD](#writing-microdvd) writers are described with their formats.

A text line that is left empty after a tag without counterpart is removed is not written, because an empty line ends a cue in SRT and WebVTT.

### Writing SRT

Cues are numbered from 1, with `hh:mm:ss,mmm` times, the text as it is, and one blank line between cues.

A line of text that would read as a timing line gets an empty tag pair such as `<i></i>` before it, so that it stays text. The SRT reader drops the pair again and does not count it.

A time beyond `99:59:59,999`, which a WebVTT file can hold, is refused before anything is written, because SRT has no later time.

### Writing WebVTT

The output has the `WEBVTT` header and `hh:mm:ss.mmm` times. `&`, `<` and `>` in the text are written as `&amp;`, `&lt;` and `&gt;`.

A time beyond `999999999:59:59.999`, the latest that the WebVTT reader accepts, is refused before anything is written. A MicroDVD frame number read at a very low frame rate can reach such a time.

### Writing ASS and SSA

The output is a minimal script:

| Part | ASS | SSA |
|---|---|---|
| `[Script Info]` | `ScriptType: v4.00+` | `ScriptType: v4.00` |
| Styles section | `[V4+ Styles]` | `[V4 Styles]` |
| The one style, `Default` | Arial, 20 point, white, bottom center | The same |
| `Dialogue:` lines in `[Events]` | Layer 0 | `Marked=0` |

Italic, bold and underline are written as `{\i1}`/`{\i0}`, `{\b1}`/`{\b0}` and `{\u1}`/`{\u0}`, a line break as `\N`, and `{` as `\{`. SSA has no underline tag of its own, so `{\u1}` in SSA output is the ASS extension, which libass-based players honor and other players ignore.

Times are `h:mm:ss.cc`. A time beyond `9:59:59.99` is refused before anything is written.

A literal backslash in cue text is written as it is. Where the next character would turn it into `\N`, `\n`, `\h`, `\{` or `\}`, an invisible word joiner (U+2060) follows it. ASS has no escape for a backslash, and with the word joiner libass shows the text as it was.

### Writing LRC

The output has one line `[mm:ss.xx]text` per cue, at the start of the cue, in the order in which the cues come. Nothing is sorted or repaired.

- Minutes have at least two digits. A time up to `999:59.99` is written, and a later one is refused before anything is written.
- Times are written to a hundredth of a second, rounded to the nearest.
- End times are dropped.
- The lines of a multi-line cue are joined with one space. Whitespace at the start and end of each line is left out.
- Markup is dropped and its text is kept.
- Text that starts with `[` and a digit gets one space before it, so that it is not read as a further timestamp.
- A cue that would make a line longer than 4,096 bytes, the longest line that the LRC reader takes, is refused before anything is written.

File metadata that a source carries is written first, as `[key:value]` lines. None of the formats that convert to LRC carries any, and Iqleb does not invent any.

Each loss is counted in the [fidelity report](#fidelity-report).

### Caption round trips

SRT to ASS to SRT keeps every cue text and every cue time that is a whole centisecond. SRT to WebVTT to SRT is byte-identical for an SRT file written in the form that [Writing SRT](#writing-srt) describes, including Arabic and Hebrew text and bidi marks.

## Markup

Italic, bold and underline are carried between SRT, WebVTT, ASS, SSA, TTML and MicroDVD. In SRT, the tags `<i>`, `<b>` and `<u>` are read in any letter case. Unbalanced tags are written as they were read.

LRC and SBV have no style markup. Writing either one counts the three styles as `italic`, `bold` and `underline` and keeps the text.

Everything else is left out and counted, and the text it wrapped is kept. The tables below give the key of each counted construct, grouped by the format it is read from. The last table gives the losses that only a certain target has.

### Constructs in WebVTT files

| Key | Construct |
|---|---|
| `header-text` | Header lines after `WEBVTT` |
| `cue-id` | Cue identifiers |
| `cue-settings` | Cue settings such as `align:start line:0` |
| `note-block`, `style-block`, `region-block` | `NOTE`, `STYLE` and `REGION` blocks |
| `untimed-block` | Blocks without a timing line |
| `class-span` | `<c>` spans |
| `voice-span` | `<v>` spans. The voice name is not cue text and is left out |
| `language-span` | `<lang>` spans |
| `ruby` | `<ruby>` annotations. The base text and the `<rt>` reading are both kept, in order |
| `timestamp-tag` | Inline timestamps such as `<00:00:05.000>` |
| `style-class` | Classes on `<i>`, `<b>` or `<u>`, such as `<i.loud>`. The tag itself is carried |
| `unknown-tag` | Any other tag |

A `<` is text when white space follows it, or when no `>` comes before the next `<` or the end of the cue. The WebVTT standard would read a tag there and drop the text after the `<`.

### Constructs in SRT files

| Key | Construct |
|---|---|
| `position-tag` | Override blocks such as `{\an8}` |
| `font-tag` | `<font>` tags |
| `coordinates` | Text after the end time on the timing line |

An SRT override block or tag longer than 512 bytes is text, not a tag. In SRT, a `<` or `{` that does not start one of these tags or a style tag is also text, and WebVTT output escapes a `<`.

### Constructs in ASS and SSA files

| Key | Construct |
|---|---|
| `position-tag` | `\an`, `\a`, `\pos`, `\move`, `\org`, `\clip`, `\iclip` and `\q` |
| `comment` | `Comment:` events, when the target is not WebVTT, ASS or SSA (see [comment events](#ass-and-ssa-comment-events)) |
| `inline-comment` | `{...}` blocks without a tag |
| `script-info` | `[Script Info]` lines and `;` comment lines |
| `style-definition` | `Style:` lines. The formatting a style defines, including a bold or italic style, is not carried |
| `style-name` | Events whose style is not `Default` |
| `layer` | Events on a layer other than 0 |
| `colour` | `\c`, `\1c` to `\4c`, `\alpha`, and `\1a` to `\4a` |
| `font-override` | `\fn`, `\fs`, `\fsp`, `\fsc*`, `\fr*`, `\fa*`, `\fe`, `\bord`, `\xbord`, `\ybord`, `\shad`, `\xshad`, `\yshad`, `\be`, `\blur`, `\s`, `\r`, and a bare `\i`, `\b` or `\u` |
| `karaoke` | `\k`, `\K`, `\kf`, `\ko` and `\kt` |
| `drawing` | `\p` drawing blocks, each block once. The drawing commands are dropped |
| `fade` | `\fad`, `\fade`, `\t` animations and a non-empty `Effect` field |
| `textless-event` | Events with no text left, such as a drawing or override blocks only |
| `embedded-section` | `[Fonts]`, `[Graphics]` and any other section, and `Picture:`, `Sound:`, `Movie:` and `Command:` lines |
| `unknown-tag` | Any other override tag |

### Constructs in TTML files

| Key | Construct |
|---|---|
| `metadata` | `<metadata>` blocks, and inside a cue an element of another namespace, such as `ttm:title` and `ttm:desc`, with its text |
| `region` | `<region>` elements and `region` attributes |
| `styling` | `tts:` styling on a cue or span other than italic, bold and underline |
| `timestamp-tag` | `begin`, `end` or `dur` on a `<span>`. The text of the span is shown for the whole cue |
| `untimed-block` | A `<p>` without `begin`, `end` and `dur` |

### Constructs in LRC files

| Key | Construct |
|---|---|
| `id-tag` | `[ti:]`, `[ar:]` and other ID tags, and repeated `[offset:]` tags |
| `silence-marker` | Timestamps without text |
| `untimed-line` | Lines without a timestamp |
| `word-timestamp` | Enhanced LRC `<mm:ss.xx>` word timestamps |

### Constructs in MicroDVD files

| Key | Construct |
|---|---|
| `colour` | `{c:}` tags |
| `font-override` | `{f:}` and `{s:}` tags |
| `position-tag` | `{p:}` tags |
| `unknown-tag` | Any other tag, except the style tags `{y:}` and `{Y:}` |

### Losses counted when a target is written

| Key | Loss | Target |
|---|---|---|
| `end-time` | The end time of every cue | LRC |
| `joined-lines` | Cues whose text had several lines, joined with a space | LRC |
| `control-character` | Characters of the cue text that XML cannot hold | TTML |

### Cue text that looks like markup

SRT, MicroDVD, LRC and SBV have no way to escape text. When the words of a cue themselves look like a tag of the target, they are written as they are:

| Target | Text that reads as markup |
|---|---|
| SRT | `<b>`, `</i>`, `<font …>` or `{\an8}` |
| MicroDVD | A `{...}` block at the start of a line |
| LRC | A word timestamp such as `<00:05.00>` |
| SBV | A line such as `0:00:05.000,0:00:07.000` |

One `captionTextAsMarkup` note counts the cues that would lose text when the file is read. The note is a loss, so `--fail-on-loss` refuses the conversion. Its key is the name of the target, such as `SRT`. MicroDVD can add a second note of this kind, with its own key, for a replaced [`|`](#line-breaks-in-microdvd).

### What a target drops, as data

`iqleb_formats::CAPTION_CONSTRUCTS` lists the key of every counted construct. `iqleb_formats::caption_target_drops(target)` gives the keys that a caption target or plain text leaves out. `cargo xtask gen-frontend-formats` writes those per-target keys to `src/formats.generated.ts` as `CAPTION_TARGET_DROPS`, keyed by the token of the target.

The engine takes its construct keys from the same list. `core/tests/captions/target_drops.rs` converts the fixtures to every target. It checks that each `captionConstructsDropped` note names a key of the table, and that every construct present in the input is noted exactly when the table lists it.

## Timing

When the target holds coarser times than the source, each time is rounded to the nearest value the target can hold:

| Target | Precision | Rounded times |
|---|---|---|
| ASS, SSA | Centiseconds | Start and end, to the nearest centisecond (half up) |
| LRC | Hundredths of a second | Start only, because LRC has no end, to the nearest centisecond (half up) |
| MicroDVD | Frame numbers | Start and end, to the nearest frame |

SRT, WebVTT, TTML and SBV output holds milliseconds, and the centisecond times of ASS and SSA input are exact in milliseconds.

One `captionTimesRounded` note gives the number of cues with a changed time. The note is a loss, so `--fail-on-loss` refuses such a file. Its key names the rounding:

- `centisecond`: a start or end (for LRC, only a start) was not a whole centisecond. A time that already is one produces no note.
- `frame`: a start or end, read back at the written frame rate, differs from the source.

## Fidelity report

Each counted construct is one note of kind `captionConstructsDropped`, which is a loss. Its `key` comes from the tables under [Markup](#markup), or is `italic`, `bold` or `underline`, and its `count` says how many were left out, for example `SRT has no counterpart for voice spans (<v>): 2 left out; the cue text is kept.`

For `plain-text` the note starts `Plain text has no counterpart for`, and the carried styles (`italic`, `bold`, `underline`) are counted too.

`--fail-on-loss` refuses a file with a loss as `fidelity-loss` and writes nothing.

An empty plain-text output gives the `captionTextEmpty` note, which is not a loss.

### Odd timing

Odd timing is kept as written and reported as `captionTimingKept`, which is not a loss. Each kind gives one note:

| Key | Cues that |
|---|---|
| `zero-duration` | end where they start |
| `negative-duration` | end before they start |
| `out-of-order` | start before the cue ahead of them |
| `overlapping` | start before the cue ahead of them ends |

Reading LRC can add three more `captionTimingKept` notes, for the targets SRT and WebVTT:

| Key | Meaning |
|---|---|
| `derived-end` | The end times follow the [end-time rule](#end-times). The note always appears when the file has cues, and gives the cue count |
| `offset` | The `[offset:]` value that was applied, in milliseconds, earlier or later. An offset of 0 gives no note |
| `offset-clamped` | Cues moved to 0:00, because the offset would place them before it |

Plain-text output reports no timing.

### Where the notes appear

The command line and `--json` carry every note. The desktop app shows translated notices in every interface language. One notice lists every construct that was left out, with its count. Another lists every kind of odd timing, with its count. An empty plain-text output has its own notice. See [Notes](../notes.md).

## Encodings

Captions are decoded with the same reader as [delimited text](tabular/delimited.md). Output is always UTF-8. The reader chooses the encoding in this order:

1. A byte order mark selects UTF-8, UTF-16 LE or UTF-16 BE, and is skipped. A byte order mark that contradicts `--input-encoding` is refused.
2. `--input-encoding` names the encoding of the input.
3. Without either, the file is read as UTF-8. A file that is not valid UTF-8 can be read with a [detected code page](#detected-caption-code-page), and is otherwise [refused](#caption-files-that-are-not-valid-utf-8).

A file that is valid UTF-8 is read as UTF-8 even when its bytes would also decode in a legacy code page.

Unicode bidi marks (U+200E, U+200F, U+202A to U+202E, U+2066 to U+2069) and right-to-left text pass through untouched.

### Choosing the caption encoding

On the command line the option is `--input-encoding`. There is no `--encoding`. It accepts `windows-1252`, `windows-1256`, `windows-1255`, `iso-8859-6`, `cp720`, `cp864` and the other code pages listed in the [CLI reference](../cli.md), and the double-byte `gbk` and `big5`, which lyrics often use. A byte that the code page does not define is refused.

GBK and Big5 are decoded with the `encoding_rs` library. A truncated or undefined sequence is refused with its line. Delimited text reads these two encodings as well, while DBF and SAS transport files refuse them.

The desktop app offers the "Text encoding" choice, with the same encodings, for every subtitle and lyrics file, and passes it as the input encoding. A file that the app cannot read as UTF-8 opens with the choice in "Inspect". The other delimited-text options are not shown for captions.

### Detected caption code page

`convert` and `inspect` can read a file that is not UTF-8 as Windows-1252 or Windows-1256, when its bytes show which. They use the same in-house byte rule as for [delimited text](tabular/delimited.md#detected-code-page). The file must meet all of these conditions:

- It is an SRT, WebVTT, LRC, SBV, MicroDVD, ASS or SSA file. The code page of TTML, which is XML, and of standard input is not detected.
- It has no byte order mark, no `--input-encoding` and no compression suffix.
- Its first 64 KiB (65,536 bytes) are not valid UTF-8.

Both commands print a note before reading, such as:

`note: 'film.srt' is read as Windows-1256, because it is not UTF-8 and its non-ASCII text reads as Arabic in Windows-1256 — if its text looks wrong, pass --input-encoding with the code page that wrote it.`

When the letters also fit Windows-1250, the note names that code page too, and the desktop app offers both readings, as for delimited text.

The desktop app and the Explorer menu detect by the same rule:

- The preview and the done view show a "Read as Windows-1256" notice.
- "Inspect" shows the code page as detected under "Text encoding", where you can choose another one.
- A batch row or the Explorer note names the code page.

No other legacy code page is guessed.

### Caption files that are not valid UTF-8

Every other file that is not valid UTF-8 and has no byte order mark is refused with its line and the `--input-encoding` option, whichever legacy code page wrote it (Windows-1256, Windows-1255, ISO-8859-6, Windows-1252 or GBK). The reason is that several code pages read the same bytes as different text.

Iqleb looks at the first 64 KiB of the file to choose the wording of the refusal, never to convert the file. It uses the first row that matches:

| Bytes | `errorFields.legacy` | Advice |
|---|---|---|
| Every run of bytes above `0x7F` is whole pairs in the GB2312 range, as GBK writes Chinese | `double-byte` | `--input-encoding gbk` or `big5` |
| A run of three or more bytes from `0xC0` to `0xFF`, as Windows-1256, Windows-1255, ISO-8859-6, Windows-1251 and Windows-1253 write Arabic, Hebrew, Cyrillic and Greek letters | `non-latin` | Names those five code pages and says that Iqleb does not guess |
| Anything else | Not set | `windows-1252` for Western European text, `windows-1250` for Central European, `windows-1254` for Turkish |

Each wording also advises saving the file again as UTF-8 if none of the named encodings fits.

A file whose every non-ASCII run is an even number of bytes of valid pairs, such as a very short Russian text of only even-length words, is classed as double-byte. It gets the double-byte advice and is never converted with a wrong code page.

`convert`, `inspect`, the JSON error and the desktop text in English, Spanish, French and Arabic give the same advice. In the desktop app the encodings to choose, such as GBK, Big5 or any of the five code pages, are under "Text encoding".

## Caption limits

| Limit | Value | Refusal |
|---|---|---|
| Decoded text | 32 MiB | `invalid-data`: the decoded text is larger than 32 MiB |
| Cues | 250,000 | `invalid-data`: the file holds more than 250000 cues |
| ASS and SSA events (`Dialogue:` and `Comment:`) | 250,000 of each | The same refusal as for cues |
| ASS and SSA sections | 64 | `invalid-data`: more than 64 sections |
| ASS and SSA styles | 4,096 | `invalid-data`: more than 4096 styles |
| Fields of an ASS or SSA `Format:` line | 64 | `invalid-data`: a Format line Iqleb cannot use |
| ASS and SSA override block | 4,096 bytes between the braces | `invalid-data`: an override block longer than 4096 bytes, with its line |
| LRC lines, and LRC ID tags | 1,000,000 of each | `invalid-data`: the file holds more than 1000000 lines |
| LRC line length | 4,096 bytes | Reading: `invalid-data`, the line is longer than 4096 bytes. Writing: `write-failed`, naming the cue |
| LRC cue text after repeated timestamps are expanded | 32 MiB | `invalid-data`: the cues hold more than 32 MiB of text |

These limits are checked while reading. A file eight times the size limit is refused after the first 32 MiB. A file with more cues than the limit stops at the first cue past it, so a later malformed line is never reached. The exception is the LRC line length of an output, which is checked while writing. TTML has [further limits](#ttml-refusals-and-limits).

A cue time that the target cannot hold is refused as `write-failed`, naming the cue. The latest time of each target is under [Writing](#writing) and in the TTML, SBV and MicroDVD sections.

A WebVTT hour field has at most nine digits and an SRT hour field at most two, so no time can overflow.

Malformed input is refused as `invalid-data`. The message names the format, for example `expected SRT captions`, `expected WebVTT captions`, `expected ASS captions`, `expected SSA captions` or `expected LRC captions`, and the line where the error belongs to one.

## Inspecting captions

`iqleb inspect` prints:

- the cue count;
- the time span from the earliest to the latest time;
- the encoding, with `with a byte order mark` when the file has one;
- one `markup:` line for each construct found, including the carried styles;
- one `timing:` line for each kind of odd timing.

`--json` fills `subtitle` (see the [JSON schemas](../cli/json-schemas.md#inspect---json)). The `subtitle` object also carries `firstCues`, which holds at most the first 10 cues. Each has `startMs`, `endMs`, the text without markup, cut at 500 characters, and `italic`.

## Implementation and tests

### Caption engine

The caption family has the registry name `subtitle`. Its engine is `core/src/subtitle/`, Iqleb's own code. Its readers and writers add no dependency: TTML is parsed with `quick-xml`, which Iqleb already uses for other formats.

The routes and the list of counted constructs are in `core-formats/src/subtitle.rs`.

### Fuzz targets for captions

Each caption reader has a target in `core/fuzz` ([fuzzing](../../../core/fuzz/README.md)):

| Target | Reader |
|---|---|
| `srt_read` | SRT |
| `vtt_read` | WebVTT |
| `ass_read` | ASS and SSA |
| `lrc_read` | LRC |
| `ttml_read` | TTML |
| `sbv_read` | SBV |
| `microdvd_read` | MicroDVD |

The seeds of `srt_read` and `vtt_read` replay in `core/tests/malformed_inputs.rs` and `core/tests/fuzz_conversions.rs`.

### Caption test files

These files are in `core/tests/captions/`. Their fixtures are in `core/tests/fixtures/captions/`.

| File | Covers |
|---|---|
| `hostile.rs` | Malformed timestamps, missing arrows, reversed ranges, overlong hour fields, NUL bytes, mixed line endings, byte order marks inside the text and overlong override blocks |
| `detection.rs` | Encoding detection |
| `round_trips.rs` | The [round trip](#caption-round-trips) of SRT through WebVTT |
| `rtl.rs` | Right-to-left text, bidi marks and CJK |
| `bidi_cjk_all_formats.rs` | Right-to-left, bidi-control, CJK and astral text, written through every caption format and read back |
| `ass_limit_scaling.rs`, `lrc_limit_scaling.rs`, `caption_cue_scaling.rs`, `microdvd_ttml_limit_scaling.rs` | Every limit of the ASS, SSA, LRC, SBV, MicroDVD and TTML readers: at the limit, one past it and eight times it |

The limit of 20,000,000 elements in a TTML file has no test. It cannot be reached under the 32 MiB size cap, because an element takes at least four bytes.

### Comparison with other readers

An ignored, development-only test, `core/tests/captions/srt_differential.rs`, compares the SRT reader with ffmpeg. Run it with:

```bash
cargo test -p iqleb-core --test integration_media srt_differential -- --ignored
```

The test converts the fixtures, the committed seeds and generated files with both programs, and compares cue count, timings and text. It skips when ffmpeg is absent. Fixtures and generated files agree. Four seeds differ, each by design of one side:

| Seed | ffmpeg | Iqleb |
|---|---|---|
| `empty-cue.srt` | Drops a cue with no text | Keeps the cue |
| `nul-bytes.srt` | Drops NUL bytes | Keeps them in the text |
| `overlong-hours.srt` | Accepts hour fields of three digits, which SRT cannot hold | Refuses the file |
| `reversed-range.srt` | Reorders a reversed range and wraps its end time to 4294968296 ms | Keeps the range exactly |

The WebVTT file-parsing tests of the web platform test suite are pinned in the [conformance corpus](../../engineering/conformance-corpus.md) and replayed by `scripts/corpus/wpt-webvtt.mjs`.
