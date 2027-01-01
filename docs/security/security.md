# Security

This page describes how Iqleb treats untrusted input, which guards sit between a
hostile file and your machine, and which limitations are known. It is the
detailed reference behind [SECURITY.md](../../SECURITY.md), which also says how to
[report a vulnerability](../../SECURITY.md#reporting-a-vulnerability).

Identifiers such as `SEC-12` and `FIX-7` name one finding or guard. Code, tests and
other pages use them to point to this page. The numbers have gaps, because some name
other work, such as `SEC-3` for the supply-chain checks in CI. When a finding is
added or a limitation closes, update the [register](#known-limitations-register).

## Trust model

Iqleb converts files; it does not edit data or run transforms. Iqleb's own
code contains no networking; the app window uses the system web view
(WebView2 on Windows, WKWebView on macOS, WebKitGTK on Linux), which Iqleb does
not control.

Every input file is untrusted, attacker-shaped input, whether it is dropped on
the window, picked from the dialog or right-clicked in Explorer.

In the desktop app, two callers reach the conversion engine: the webview, which is
trusted for the user's own files, and the Explorer menu or a script, whose file
names are untrusted.

The local user is trusted. Settings and the output directory are user-owned
by design. Apart from the conversion, the app does these things without being asked:

- On macOS, a released app that is not running from a disk image or another
  read-only place copies its Finder menu to `~/Library/Services` at each start,
  unless the menu is switched off in the settings or a menu that it did not install is there. When the menu is switched off, the
  app removes the one that it installed. It runs the system programs `defaults` and `pbs` to switch a
  new menu on and to refresh Finder, also after a change in Settings. See [macOS](../platform/macos.md#installed-by-the-app).
- On Windows, the app renews its own Explorer menu and its "Open with" entry at
  start. On Windows 11 it tries to register its menu package even when no menu is
  there. Elsewhere it renews only registry entries that exist. It leaves the menu of
  another copy of Iqleb alone.

### The webview

The webview runs the bundled React app only. It loads no remote content, `src/`
uses no `eval`, `new Function` or `dangerouslySetInnerHTML`, and the content
security policy (CSP) sets `default-src 'self'`. The webview is trusted for the
user's own files, which is the product's contract.

A compromised webview, for example through cross-site scripting, could:

- read and convert any file the user can access, and write outputs next to it;
- open a file of a type Iqleb reads in the app the system has set for it
  ([SEC-12](#sec-12-the-window-chooses-which-source-files-are-known)).

This is inherent to a local converter, so the webview's integrity is the app's
most important property. [The desktop surface](#the-desktop-surface) lists what
protects it.

### Explorer and scripts

The context-menu verbs run
`iqleb-app.exe convert-silent <path>… --to <fmt>` with the selected file names as
arguments. Here the names themselves are attacker-shaped, because a hostile file
can have any name that NTFS allows. This path therefore keeps every name as
`OsString` from end to end.

### Add-on processes

Iqleb includes no add-on. Add-on support is off
until the user turns it on. While it is off, Iqleb reads no file of an add-on and
starts no add-on, also not for `iqleb addons check`.

Iqleb's own code contains no networking. Add-ons are separate programs that you install yourself; Iqleb does not download, update or include them. Iqleb runs every add-on with network access blocked by the operating system, and refuses to run one where it cannot.

An add-on is a third kind of untrusted party, beside the input file and its
name. Nothing it sends or writes is trusted: Iqleb reads its messages through a
bounded reader and checks its output file with Iqleb's own code before
publishing it.

Three rules hold for every platform:

- An add-on may never use the network, loopback included. A manifest that asks
  for it is refused.
- Where the operating system cannot prove the sandbox, the route is refused as
  `sandbox-unavailable`. There is no override.
- No Iqleb installer carries an add-on.

#### Platforms

| Platform | What holds an add-on | Status |
|---|---|---|
| Linux on x86-64, kernel 6.2 or later | Landlock for files, a system-call filter, `no_new_privs`, no capabilities and resource limits. Each must be set without an error, and a check inside the new process must prove the file rules and the system-call filter, before the add-on's first instruction | Built and [measured](../architecture/decisions/add-on-system.md#sandbox-findings-linux) |
| Older Linux kernels, other processors | Nothing is started: `sandbox-unavailable` | The refusal was run on kernels 5.4, 5.15 and 5.19, and not on another processor |
| macOS | Nothing is started: `sandbox-unavailable` | No sandbox is built |
| Windows | Nothing is started: `sandbox-unavailable` | Protection not built, so Iqleb refuses add-ons there: see the [findings on Windows 11](../architecture/decisions/add-on-system.md#sandbox-findings-windows). The refusal is tested on Windows 11 |

#### Layers on Linux

From the outside in:

1. What may start: only an add-on the user enabled, from one folder, or one
   that its author names for [`iqleb addons check`](../reference/add-ons/author-guide.md#test-it),
   which runs it in the same sandbox. Before each job Iqleb compares the manifest
   and every file it lists with the hashes recorded when it was enabled. A program
   an add-on uses is the one whose full path the user confirmed.
2. What it can reach: the input through an open handle for reading, the files
   its manifest lists, the system libraries, and an empty private folder for its
   output. No network, no other process, no other file's contents, no environment.
3. What it can use: time, memory, output size and number of files are limited
   for the add-on and the program it asks for together, and threads for each of
   them.
4. What Iqleb believes: messages go through a reader with fixed bounds that
   ends the job at the first wrong one. Text is shown without control or invisible
   characters.
5. What is kept: Iqleb copies the output and checks the copy with its own
   readers before it gets its name. After any refusal nothing is left.

#### Known limits of add-ons

- The checks prove the format, not that the picture or the sound is right. An
  add-on can hide what it read in the output file, which stays with the user. See
  [what Iqleb checks](../reference/add-ons/convert.md#what-iqleb-checks).
- The hashes are of what the user enabled. They say nothing about whether the
  publisher is honest, and there is no signature.
- A program an add-on uses is not pinned by its hash, because its own updates
  change it. Its hash is in the report.
- The add-on can learn the size and times of a file whose path it guesses, and
  processor side channels are not addressed. The decision record lists the
  [remaining limits](../architecture/decisions/add-on-system.md#known-limits-of-the-protection).

The design is the [add-on system decision](../architecture/decisions/add-on-system.md).

#### What is not an add-on

- Handing a file or folder to the system's own opener or app chooser when the
  user clicks Open, Open with, Show in folder or the Explorer item
  [Open in Excel](../platform/windows-context-menu.md#open-in-excel). See
  [`SECURITY.md`](../../SECURITY.md#conversion-history).
- Opening the user's web browser at the fixed
  [update page](../../SECURITY.md#the-update-page) after the user confirms it.

## Guard layers

The guards are layered, from the input format to the output path. Most of them
refuse a file before the expensive work starts:

| Guard | When it acts |
|---|---|
| Workbook extent, Parquet footer, Parquet page headers, Arrow IPC, raw document package | Before the expensive work starts |
| ORC | Before the decoder parses the tail and the type tree, then on every later read |
| Compression ratio (SEC-1) | While decoding, because these compressed streams have no directory to inspect first |
| PDF objects and decoded streams | While parsing. The earlier check of the raw file cannot prove that its objects and decoded streams are safe |
| Panic containment | When a parser panics. It catches only the recoverable unwinds that the checks before it cannot prevent |

A refusal has a code, such as `needs-memory`, and sometimes a detail tag that names
the cause, such as `decoder-memory-limit`. `iqleb convert --json` reports both; see
[JSON output](../reference/cli/json-schemas.md#machine-readable-json-output---json).
A document refusal has the kind `document-refused` and its own code, such as
`limit-exceeded` or `timed-out`.

### Where the limits come from

| Limit | Value |
|---|---|
| Compression ratio ceiling | Fixed |
| Image decoder working memory | A third of the memory share of the conversion, at most 1 GiB ([decoder memory limit](../reference/formats/images/limits-and-memory.md#decoder-memory-limit)) |
| Legacy Excel checks (`.xls`, `.xlsb`, `.ods`) | The whole memory cap |
| Parquet, Arrow IPC, Avro and the workers that read large text files in parallel | The memory share of each conversion, except where this page names the memory cap |

The memory cap is the total for all conversions. The memory share is the cap divided
between the conversions that run together, so a single conversion gets the whole cap.

To set the cap, give the environment variable `IQLEB_MEMORY_BUDGET_MB` a whole
number of MiB above zero. That number is used as it is, even below 64. When the variable is not set or is empty, the cap is a quarter of the available memory, at least 64 MiB. For any other value, `iqleb convert` and `iqleb inspect` stop with exit code 2, and the desktop app ignores the value and uses the quarter. When the
host's memory cannot be read, the legacy Excel readers use 64 MiB and the others
apply no cap. On Linux an address-space limit can lower these figures. See [which
value is the
budget](../engineering/large-files/5-size-reads-pdf-and-workarounds.md#which-value-is-the-budget).

Shared helpers charge a size read from a file against the budget before the
allocation, and release the charge when the returned buffer is dropped. Not every
reader uses them yet; see
[charging a size read from a file](../engineering/large-files/5-size-reads-pdf-and-workarounds.md#charging-a-size-read-from-a-file).

### Compression ratio ceiling (SEC-1)

A compression suffix is admitted only over the streaming text inputs `.csv`,
`.tsv`, `.psv`, `.txt`, `.json`, `.jsonl` and `.ndjson`. A wrapper over any other
registered reader is refused as `unsupported-compressed-input`, before the path
reaches a reader or a destination is planned.

Two kinds of file compressed with gzip, Zstandard, XZ or bzip2 are read as archives
instead: a compressed tar file, and a file whose inner name (the name without the
compression suffix) has no registered reader, so Iqleb does not know its extension.
The [archive limits](../reference/formats/archives/entries-limits-and-testing.md)
apply to them. An `.lzma` file is never read as an archive: `.tar.lzma` is refused
as `unsupported-compressed-input`, and an `.lzma` file whose inner name has no
registered reader is refused as an unsupported format.

Text inputs that end in `.gz`, `.zst`, `.zstd`, `.bz2`, `.xz` or `.lzma` run under
a ceiling on decoded bytes as they stream out of the decoder:
`max(64 MiB, compressed_len × 500)`. This is a streaming ceiling, not a check in
advance. It refuses the file when decoded output crosses the ceiling, before that
output can drive unbounded work or disk use.

The decoders also have fixed memory limits:

- A zstd frame's window is at most 2²⁷ bytes (128 MiB).
- The XZ and LZMA decoder may use 128 MiB of memory in all, so the largest
  dictionary it accepts is 96 MiB, the largest `xz` writes below that figure.

A file past either limit is refused as `needs-memory` (`decoder-memory-limit`).
The message names the declared dictionary or window, the limit and a smaller
setting to recompress with.

### Workbook extent checks

A workbook that is too large is refused with a cell-count message instead of
running out of memory.

#### `.ods`, and `.xlsx` and `.xlsm` on the fallback reader

Cell counts are checked before any sheet is loaded into memory. For `.ods`, a
bounded streaming pass over `content.xml` measures every sheet. On the `calamine`
fallback for `.xlsx` and `.xlsm`, the declared dimensions and the measured extent
of the sheet are both checked.

#### `.xls` and `.xlsb`

These files are checked before `calamine` opens them, because `calamine` sizes
allocations from fields in the file, and an abort with
`memory allocation … failed` cannot be caught.

For `.xls`, the check:

- bounds the compound-file header counts, every sector chain and every stream
  size by the file's real length;
- fails closed: it refuses a compound file that it cannot follow from end to end;
- walks the workbook stream once and refuses a `DIMENSIONS` reserve, or the extent
  spanned by the cells of all sheets together, that exceeds the memory cap.

A damaged container is refused with `invalid-data`, a sheet that is too large with
`needs-memory`.

For `.xlsb`, the check measures the extent of each worksheet part during the pass
that rewrites short records. The scans are linear in the file and stop at the
first overlap of sheet offsets.

#### The streaming `.xlsx` and `.xlsm` reader

This reader holds no sheet in memory, but it writes every row of the used range,
empty rows and cells included. It ignores the `<dimension>` tag.

While its first pass reads the sheet, it multiplies the rows emitted by the
columns spanned. It refuses with `needs-memory` as soon as that product passes
1,073,741,824 cells (2^30), before any output exists. This is a ceiling on output
volume rather than memory:

- A 20,000-row sheet with a value in column `XFD` still converts.
- A sheet with a header in `A1` and one value at `XFD1048576` is refused instead
  of writing gigabytes.

See [extent of a sheet](../reference/formats/tabular/workbook-limits.md#extent-of-a-sheet).

The reader also refuses two kinds of amplification as `decompression-bomb`:

| What is counted | Limit |
|---|---|
| XML that the sheet, shared-strings and styles parts declare in total | The larger of 1 GiB and 100 times the file's size |
| Shared-string text that the cells resolve to, summed across the sheets of the run | The larger of 1 GiB and 500 times the file's size |

### Parquet footer walk (SEC-6)

The file's Thrift footer is bounds-checked against its own real bytes before the
`parquet` decoder trusts a single declared count. Without this check, a file below
1 KB could make `Vec::with_capacity` ask for several gigabytes and abort the app.

### Parquet page headers (FIX-7)

Iqleb walks the page region of every column chunk before it is decoded, so that a
declared length cannot drive an absurd allocation in the decoder.

The structure checks are:

- page type, level lengths and compressed size against the chunk's remaining
  bytes;
- a data page's `num_values` against the chunk's value count;
- a dictionary page's entry count against its own uncompressed size;
- every page of an uncompressed chunk must declare the size it stores.

Each count comes from the sub-header that the decoder reads for that page type.

A page cannot declare more uncompressed bytes than its codec can expand its
compressed length to:

| Codec | Largest expansion |
|---|---|
| Snappy | 22 times |
| LZ4 | 256 times |
| gzip | 1,032 times |
| Zstandard | 65,536 times |
| Brotli | 2,097,152 times |

Declared sizes must also fit in memory, else the file is refused as `needs-memory`
before the decoder allocates. Each of these figures must fit the memory cap:

| Item | Figure that is checked |
|---|---|
| Fixed-length column | Its `type_length` times the rows of the first batch |
| Dictionary page of a `FIXED_LEN_BYTE_ARRAY` column | Its uncompressed size plus eight bytes per entry |
| Dictionary page of any other column, numbers included | Its uncompressed size, plus the larger of that size and eight bytes per entry, plus four times the longest value it can hold |
| Data page of variable-length values | Three times its uncompressed size for plain and delta-length encoding, four times for delta byte arrays, otherwise once |
| Data page of a repeated column | The larger of two figures: the one its page has without repetition, and its value count times the sum of its value width and four bytes of levels |
| Page of a column with two or more levels of repetition | Also 80 bytes per value, as a separate check |
| Any other page | Its uncompressed size |

A page that declares more than 1 GiB uncompressed is refused whatever the cap. The
page buffers that a row group holds together must fit the memory share. Pages of
flat columns are not bounded by value count, because the decoder streams them.

### Arrow IPC

Iqleb reads the footer and every record and dictionary batch message before
`arrow-ipc` allocates from them. It checks that:

- each block ends inside the file, and every buffer inside its block body;
- the uncompressed lengths that the LZ4 or ZSTD buffers of a batch declare add up
  to at most two thirds of the memory share, and this limit is never below 64 MiB
  or above 1 GiB;
- a batch's row count does not expand `Null` columns past 64 MiB; they are cast to
  `Utf8` at `(rows + 1) × 4` bytes each;
- the run-end-encoded columns of a batch together fit the memory cap, else the file
  is refused as `needs-memory`. Such a column expands to its logical length, so the
  batch's row count is multiplied by the sum of the narrowest widths of these
  columns' values (32 bits for text and binary offsets, 1 bit for booleans);
- the blocks that the footer lists do not overlap, so the bytes read for them never
  exceed the file size.

A footer that lists overlapping or repeated blocks is refused as a damaged footer
before any block is read. Record batches listed out of file order are refused with
the same message. A file that fails one of these checks is refused as
`invalid-data` or `needs-memory`, never with an abort.

### ORC (FIX-13)

An `.orc` file's magic, postscript, footer and metadata envelope are validated
before parsing. These limits apply:

| Item | Limit |
|---|---|
| Footer and metadata together | 64 MiB |
| Each read after the footer and metadata | 256 MiB, or the end of the stripe's streams when the read lies inside the streams of the stripe being read. Never past the end of the file |
| Decompressed metadata and stripe-footer sections | 64 MiB |
| All streams of one stripe together, as stored in the file | 512 MiB, else the file is refused as `needs-memory`. The decoder applies the same limit again to the selected streams that it keeps in memory |

LZO data is refused, because its decompression is unbounded. Reader panics are
contained, so malformed ORC becomes a read error.

The type tree needs a separate check (FIX-13). The `orc-rust` schema builder
recurses through the footer's flat type list with no depth or cycle check, so a
crafted tree that refers to itself, or is only very long, would overflow the
stack. A stack overflow is not a panic, so no `catch_unwind` boundary can recover
from it. Iqleb therefore decodes the footer itself and walks the types
iteratively before the reader is built. The walk detects cycles and has the same
depth limit that Parquet, Avro and Arrow IPC enforce.

### Panic containment

The engine runs behind `catch_unwind` boundaries, so a parser panic surfaces as an
error or a toast instead of taking down the app:

- around Parquet page decoding, reader construction and the footer walk;
- around the Arrow IPC and ORC readers;
- around the `calamine` open and every sheet read of `.xls` and `.xlsb` workbooks.
  A caught panic is refused as `invalid-data` with the detail tag
  `excel-undecodable` and never shows the panic text;
- around each file of a batch conversion, which reports that file as failed.

Containment covers only wrapped, recoverable unwinds. It never covers running out
of memory, an abort, a stack overflow or a native fault.

What the command line prints depends on where the panic happens:

- A panic does not print the internal-error message when it is recovered by a
  reader guard, the conversion pipeline, the document containment boundary, the
  image decoding boundary, a step of the SVG reader, the MP3 decoder, the step of the
  XLSX writer that builds the workbook, a CSV or JSON formatting worker, or the check
  of a picture that an add-on wrote. Only the error it becomes, if any, is printed.
- `iqleb inspect --structure` never prints the internal-error message. After a panic
  it prints only "inspection failed".
- Any other panic prints "iqleb hit an unexpected internal error", even one that a
  worker thread such as a Parquet encoder catches and reports.
- The pipeline's boundary spans every tabular reader. A bug in Iqleb's own reader
  code during `convert` therefore also prints only "the reader panicked while
  decoding a batch", without the request to report it.

### Document processing (SEC-DOC-1)

SEC-DOC-1 is the name of the limits that the document, presentation and text
adapters share:

- strict checks of OOXML ZIP paths, nesting, entry count, expansion and ratio;
- bounded XML depth, text, events, attributes, entities and relationships;
- refusal of external resources, which fails closed.

[document-processing.md](document-processing.md) describes them in full. The
supported directions are in
[documents.md](../reference/formats/documents.md) and
[presentations.md](../reference/formats/presentations.md). Legacy `.doc` and OCR
are unsupported.

The document adapters start no process; [add-on processes](#add-on-processes)
are the only helpers that a conversion starts. Iqleb's own
process does not run in a network sandbox.

The PDF, DOCX, ODT, EPUB, FB2, notebook, ODP and PPTX readers and the DOCX and PPTX
writers work under a deadline of 30 seconds in a release build; [debug
builds](#the-deadline-in-debug-builds) allow more. Work past the deadline is refused
with the code `timed-out`, and its output is not kept. Cancellation and deadline
checks are cooperative: the code checks at regular points, so one long step can run
past the deadline before it stops.

#### PDF

The PDF reader parses objects within bounds and reflows the PDF features it
supports. It decodes only the stream filters it supports, within the limits below.
It does no page rendering, OCR or arbitrary document conversion.

| Item | Limit |
|---|---|
| Content-stream bytes interpreted across all pages | 128 MiB |
| One row of a Flate predictor | 1 MiB |
| One object stream, inflated | 16 MiB |
| All object streams, inflated | 8 times the file plus 1 MiB, at most 32 MiB |
| One object in an object stream | 256 KiB |
| Objects, and compressed cross-reference entries | 250,000 |

Content streams: a stream that many pages share is decoded once and counted once per
page that interprets it. Without the limit, a page that draws nothing could cost the
work of its whole stream each time, and only the deadline would stop it. At the
slowest [measured
speed](document-processing/07-pdf-aggregate-content-stream-ceiling.md), about 11
MB/s, the limit is about twelve seconds of work. The refusal is `limit-exceeded` and
names the page that crossed the limit.

Flate predictors (`/Predictor` 2 and 10-15) are undone one row at a time, inside
the same decoded-size budget and expansion-ratio limit. A longer row, from a
hostile `/Columns`, is refused with `limit-exceeded` before any row buffer is
allocated.

Object streams are inflated once, when the object table is built. Objects and
compressed cross-reference entries are charged to the object limit as the header
is read.

Repeated work is bounded too:

- Large dictionary lookups that the page loop repeats are answered from a cache
  for the conversion, by binary search over the decoded buffers. A shared 150 KB
  `/Resources` dictionary is scanned once for each key asked of it, not once per
  page and key.
- The `/Font` and `/XObject` tables are built once per distinct dictionary and
  reused across pages and form invocations.
- The decision to accept or omit an image object is made once per object.
- The annotation merge is amortized linear.
- Every loop over a count that the file controls checks the deadline.

## The desktop surface

### Commands

The webview reaches the engine through a fixed list of Tauri commands. Every
command maps engine errors to structured `AppError`s.

- Format and codec tokens pass fixed allow-lists before any file is touched, and
  the engine checks them again.
- `open_output_path` and `reveal_output_path` act only on results that this
  session produced or that the
  [conversion history](../../SECURITY.md#conversion-history) names.
- `open_source_path` and `reveal_source_path` act on a source only when the
  session opened it or the history names it, and Iqleb reads its type. See
  [SEC-12](#sec-12-the-window-chooses-which-source-files-are-known).
- `choose_app_for_path` takes a result or a source under the same rules, on Windows
  only.
- `cancel_conversion` accepts only an operation identifier of at most 128 bytes
  that is present in the active in-process registry.
- `file_sizes` reads only file-system metadata and reports `null` for anything that
  is not a regular file.
- `image_thumbnail` accepts only image-family paths. It decodes the requested
  frame, the first by default, through the same guarded decoder that conversion
  uses. Dimension and allocation limits apply before any pixel is decoded. It
  returns at most a 512×512 PNG as raw bytes.
- `announce` hands a text of the page to the desktop's screen reader on Linux and
  does nothing else.

### Window permissions

The window's capability set is fixed at compile time:

- `core:default` and the defaults for events, window and webview;
- `dialog:allow-open`;
- `core:window:allow-set-theme`, which lets the webview switch the native window
  between light, dark and the system theme;
- `core:window:allow-set-background-color`, with which it paints the window behind
  the page;
- the five permissions of the
  [window frame](../design/review-and-maintenance.md#custom-window-frame).

The webview has no `opener` permission. It reaches the open and reveal actions only
through the commands that Rust gates, and `open_update_page` takes no address from
the webview. There are no `shell`, `process` or `http` plugins, so the webview
cannot spawn processes or open sockets through a plugin.

### Explorer context menu

The Windows 11 DLL and the Windows 10 registry verbs build the same
`convert-silent <paths> --to <fmt>` contract, which one shared parser reads. No
shell sits in the middle on either side: Windows 11 uses `CreateProcess`, and
Windows 10 uses Explorer's own `%1` substitution. The DLL finds the program in its
own module directory, never through a registry value.

### Content security policy

`tauri.conf.json` sets
`default-src 'self'; style-src 'self'; connect-src 'self' ipc: http://ipc.localhost`.

- Styles need no `'unsafe-inline'` exception. The frontend's inline styles, such as
  progress-bar widths and the gradient stop colors of the logo, are React `style`
  props written through CSSOM assignment. Nothing in the frontend inserts HTML or
  runs dynamic script.
- The connection sources admit only the app origin and Tauri's local IPC protocol.
  They do not enable remote network access.
- `pnpm gui-smoke` serves the built UI under this policy, with the Tauri host
  stubbed, and fails on any violation.

Checked with WebView2 on Windows 11 on 2026-09-27: at launch, on reload and during a
local conversion, the page reaches the Rust side directly over the IPC protocol,
with no policy violation and no fallback to `postMessage`. Other web views are untested with these connection sources.

### Paths and settings

- The engine refuses to convert a file onto itself. It compares canonical paths, or
  absolute paths when one side does not exist yet.
- Iqleb replaces an existing output only when the user asks for it, with "Replace"
  in the desktop app or `--overwrite` on the command line. Otherwise the app and the
  Explorer menu take the base name, then counters 1 to 999, then an
  `output-name-exhausted` refusal, and the command line refuses.
- A symlink at a candidate output name counts as taken, so a conversion never
  writes through one. With "Replace" or `--overwrite`, a symlink at the output name
  is refused and left as it was.
- In a dropped folder, linked files are listed and linked folders are not entered.
  The walk visits at most 100,000 entries and 64 levels, and plans at most 2,000
  files.
- A damaged `settings.json` is kept aside as `settings.json.corrupt`, or as
  `settings.json.corrupt.1` to `settings.json.corrupt.7` when that name is taken,
  and the app starts with defaults. When all eight names are taken, the oldest copy
  is replaced.
- Saving settings holds a lock from the read to the write.

## Known-limitations register

### Open limitations

#### SEC-10: the desktop app loses non-Unicode file names

The command layer receives paths as `String` over Tauri IPC, which has no
`OsString` channel. The loss happens before the commands run, at the JavaScript
string boundary.

A file whose NTFS name contains an unpaired UTF-16 surrogate therefore converts
from the Explorer context menu, which keeps `OsString` from end to end, but not
from the app. There the name arrives as `U+FFFD` and the conversion targets a path
that does not exist. SQLite input is an exception: the engine refuses such a
name and asks for a rename.

These commands are affected:

- `inspect_file`, `convert_file`, `convert_plan`, `convert_sheets`,
  `convert_frames`, `convert_slides`, `convert_members`, `convert_combined_pdf`;
- `estimate_pdf_pages`, `plan_pdf_pages`, `plan_split`, `plan_video`,
  `plan_output`, `plan_folder`;
- `path_kinds`, `file_sizes`, `icon_fits`, `image_thumbnail`;
- `open_output_path`, `reveal_output_path`, `open_source_path`,
  `reveal_source_path` and `choose_app_for_path`, for their gated paths.

Inside a dropped folder, a file whose name is not valid Unicode is listed under its
`U+FFFD` name and fails as a file that cannot be read. That file fails alone and
the rest of the folder converts.

This is a fidelity gap, not a crash. It is structural to Tauri IPC, so it is
documented and not fixed. To convert such a file, rename it.

#### SEC-12: the window chooses which source files are known

The session's list of known source files is filled by the paths the window sends to
`inspect_file` and the convert commands, and by the sources that the conversion
history names.

A compromised window can therefore open any file of a type Iqleb reads, such as an
HTML page, an Office file with macros or an archive, in the app the system has set
for it, show it in its folder, or on Windows put it in the app chooser. It cannot do
so with a file named as a program, script or shortcut: neither the path sent nor the
file it resolves to may have an extension that Iqleb does not read.

#### There is no sandbox around the readers

Iqleb reads every file in its own process, with the rights of the user. The guards
on this page lower the risk from a hostile file and do not remove it.

#### Memory use is not fully limited

The memory cap is a budget. Not every reader charges every size it reads from a file
against it. When the host's memory cannot be read, only the legacy Excel readers still
have a cap; the other readers apply none. See
[charging a size read from a file](../engineering/large-files/5-size-reads-pdf-and-workarounds.md#charging-a-size-read-from-a-file).

#### A deadline can be overrun

The checks for a deadline or a cancellation run at regular points, so one long step
can run past the deadline before it stops.

#### A damaged file can give other values

Some damage changes a value without an error. In the [recorded replay](../engineering/stability/status-and-replays.md#damage-replay-status),
196 copies with one changed bit converted with other values.

#### Cell text that looks like a formula

Iqleb does not change such text. A spreadsheet program may run it when it opens a CSV
made from data you don't trust. In `.xlsx` output the text is stored as text.

#### Files on network shares are not detected

A file on a UNC path, a mapped drive or a mounted remote folder is read and written
by the operating system over the network. Iqleb neither detects nor refuses such a
path. See
[Files on network shares](../../SECURITY.md#files-on-network-shares).

#### Accepted low-severity notes

- When the app starts, it repairs its Windows registry entries. The check compares
  only the start of a stored command with the quoted path of the running program,
  not the whole command.
- Iqleb does not escape the text of a Windows toast for XML itself. It relies on
  the notification library, which sets the title and the body as element text.

### Closed findings

| Finding | What holds |
|---|---|
| SEC-7: length of the `convert-silent` command line | The Windows 11 menu splits a large selection into groups of at most 30,000 UTF-16 units, below the Windows limit of 32,767, and starts one process per group. A single path above the bound is still tried alone. A process that cannot start is reported in a message box |
| SEC-8: a file name that imitates `--to` | Only the last two arguments are read as `--to <fmt>`. Everything before them is a path |
| SEC-9: sheet names that look like a selector | A sheet name from the window is always a name. `all` or `123` from the window is never read as the selector of the command line |
| SEC-11: size of the restored window | A saved window size is fitted to the work area of the monitor |

## Implementation and tests

### Guards

| Guard | Implementation |
|---|---|
| Budget helpers | `core/src/read/guard/budget.rs`: the `Budget` type with `charged_vec`, `charged_read_exact` and `charged_repeat` |
| Compression ratio | `core/src/read/guard.rs`, `core/src/read/guard/limits.rs` |
| Workbook extents | `core/src/read/dimensions.rs`, `core/src/read/dimensions/`, `core/src/read/excel/xls/guard.rs`, `core/src/read/excel/xlsb.rs`, `core/src/read/excel/xlsx_stream.rs`, `core/src/read/guard/limits.rs` |
| Parquet | `parquet_guard::check_footer_metadata`, `parquet_guard::check_page_headers` |
| Arrow IPC | `arrow_ipc::footer::preflight` |
| ORC | `core/src/read/orc/tail.rs`, `core/src/read/orc/chunks.rs`, `core/src/read/orc/admission.rs`, and `validate_schema_tree` in `core/src/read/orc/schema_tree.rs`, which runs before `ArrowReaderBuilder::try_new` and uses `MAX_NESTED_DEPTH`. The `orc-rust` fork enforces the limits on decompressed sections and selected streams and refuses LZO |
| Panics in readers | `PanicGuardedPages`, `PanicGuardedBatches`, `guarded()`, and `contained()` for Excel |
| Panics in a batch | `run_job` in `cli/src/batch/job.rs` |
| PDF | `PdfLimits`, with `max_interpreted_content_bytes`, in `core/src/document_security/mod.rs` |
| Work time | `RELEASE_WORK_TIMEOUT` in `core/src/document_security/control.rs` |

### Desktop app

- `TAURI_COMMANDS` in `src-tauri/src/lib.rs` lists the commands.
  `parse_output_format` and `parse_codec` hold the allow-lists.
- `KnownOutputs` and `KnownInputs` gate the open and reveal commands.
- `resolves_to_same_file` compares an input with its output.
- `MAX_FANOUT_FILES`, `MAX_WALK_ENTRIES` and `MAX_WALK_DEPTH` bound the folder walk.

### Tests

- SEC-1: `core/tests/compressed_early_refusal.rs`, `core/tests/compressed_inputs/`
  and the compressed cases in `core/tests/malformed_inputs/`.
- Parquet page headers: the fixtures of several writers in
  `core/tests/fixtures/parquet-matrix/`.
- Arrow IPC: the `arrow_ipc_read` fuzz target and the crafted-header test in
  `core/tests/arrow_ipc/`.
- Declared sizes in Parquet and Arrow IPC: `core/tests/declared_size_preflight.rs`,
  in a child process under an address-space cap.
- SEC-10: `core/tests/edge_paths.rs` is the reference for the names that the
  context-menu path handles without loss.
  `src-tauri/src/commands/convert_plan/tests.rs` covers a dropped folder, and
  `src/components/plan/PlanNames.test.tsx` the rows of the plan.

The switches in `core/src/read/knockout.rs` let a test turn off one guard, to prove
that the test fails without it. They cover Parquet only: `guarded()`, page
iteration, footer metadata and page headers. They are not evidence for the
compressed-text ceiling.

### The panic hook

The boundaries that print only their own error, such as the reader guards, the
conversion pipeline and the document containment boundary, call
`panic_scope::enter()` inside their `catch_unwind`. The command line's panic hook
stays silent while that region is open. Boundaries that do not call it, such as the
Parquet encoder's workers and the per-file boundary of a batch, do not silence the
hook.

Call `enter()` only inside the `catch_unwind` that recovers the panic: outside
one, a real crash would exit 1 with no message.

Debug builds panic on purpose when `IQLEB_CLI_TEST_PANIC` is set.
`cli/tests/recovered_panics.rs` uses this to check the message.

### The deadline in debug builds

A debug build, which includes every `cargo test` run, allows 3600 seconds instead of
30. The deadline is wall time, and a starved test thread spends it waiting for a
processor. On a machine with 32 busy CPUs and one test thread per CPU, a PDF table
test that takes 0.03 seconds alone can still be waiting after 300 seconds.

`cargo xtask preflight`, the local check before a merge, runs tests on 4 threads
unless `--test-threads` or `RUST_TEST_THREADS` says otherwise. The 3600-second bound
is needed as well, because fewer threads shorten that wait but do not bound it. The
preflight's own stall and hard-cap limits stop a debug run that hangs.
