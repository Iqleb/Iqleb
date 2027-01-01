# CLI exit codes, environment variables, dry-run plan, and completions

This page is part of the [Command-line reference](../cli.md). It describes the exit codes, the `IQLEB_*` environment variables, the output of `--dry-run`, and the shell completions and man pages.

## Exit codes

| Code | Meaning |
| --- | --- |
| `0` | Success, or every file was skipped |
| `1` | A conversion or inspection failed, or standard output could not be written |
| `2` | A usage error: the command line or an environment variable is wrong by itself |
| `3` | A flag that you set refused at least one conversion, and nothing else failed |
| `130` | The run was canceled by an interrupt |
| `153` | On Unix, the process went past its file-size limit (shell status for SIGXFSZ) |

Later versions may add other non-zero codes, so a script should treat any code it does not know as a failure.

### Exit code 0

`--sheet all` skips blank sheets, so a workbook with data in some sheets exits `0`.

### Exit code 1

The code is `1` in these cases:

- any conversion or inspection failure that is not covered by `3`;
- a workbook whose sheets are all blank under `--sheet all`. The sheets are reported as blank and skipped, not as failed;
- an `inspect`, `formats` or `convert` run whose standard output cannot be written; see [Standard output that cannot be written](#standard-output-that-cannot-be-written);
- a `convert --dry-run` run in which any input would be refused; see [Dry-run plan](#dry-run-plan).

### Exit code 2

A usage error is, for example, an unknown flag, a missing argument, or an option value that is wrong by itself. The argument parser refuses these before any file is touched. For an option value it prints `error: invalid value '<value>' for '<option>'` with the reason and a usage hint. Nothing is written to standard output, even under `--json`.

[Invalid option values](#invalid-option-values) lists which values exit `2` and which exit `1`. An invalid [environment variable](#environment-variables) also exits `2`.

### Exit code 3

The flag is `--fail-on-loss`: every failure of the run is a `fidelity-loss` refusal. The code covers one file, a batch and a [fan-out](../cli.md#multi-part-fan-out---sheet---table---page), which writes one file per sheet, table or page of an input. Other files of the run may have been converted or skipped.

The code is `1` instead in these cases:

- any other failure is among the refusals;
- a `--verify` mismatch;
- standard output could not take the report;
- a use of `--fail-on-loss` that Iqleb does not support: output to standard output, or a document route that the flag does not judge yet.

### Exit code 130

An interrupt is Ctrl-C or, on Unix, SIGINT, SIGTERM or SIGHUP. A run that was started with SIGHUP ignored, as `nohup` does, keeps ignoring it. A `convert` run that receives one stops at its next check:

- The conversion that was running publishes nothing, its staging file is removed, and an existing destination stays as it was.
- Files that the run had already finished stay. The exception is the slide images of a deck, which are removed unless `--keep-partial` is given.
- With `-o -`, what was already written to standard output stays there.
- A batch ends with a line such as `Cancelled after 1 of 3 conversions — nothing was written for the rest.`
- With `--json` the summary is still printed. Each conversion that did not finish is `failed` with the `errorKind` `cancelled`.

A second interrupt ends the process at once, after removing the staging files. The code is `130` even when `--fail-on-loss` had already refused a file.

### Exit code 153

The process has a file-size limit (`ulimit -f`, `RLIMIT_FSIZE`) and the converted output would grow past it. The kernel's default action ends the process before the write can fail. As a result:

- no `Failed while writing` sentence is printed;
- the hidden staging file `.<id>.iqleb-tmp` beside the destination stays on disk. Delete it by hand;
- the destination is not replaced.

A caller that ignores the signal first (`trap '' XFSZ`) gets the normal exit `1` with the sentence and no leftover file.

The same applies to the other signals that end a process by default and that the cancel handler does not cover: SIGQUIT, SIGUSR1, SIGUSR2, SIGALRM and SIGXCPU.

This is a known limitation. Iqleb cannot ignore the signal itself without `unsafe` code or a new dependency.

### Standard output that cannot be written

| Standard output | Result |
| --- | --- |
| A write error, such as `> /dev/full` | Exit `1` |
| Open but read-only, on Linux with `/proc` mounted (`1<file` in a shell, or a read-only descriptor handed over by a supervisor) | The run prints `iqleb couldn't write to standard output.` and exits `1`. `convert -o -` refuses before it converts and prints no `→ stdout` line |
| Open but read-only, on macOS, on Windows, or on Linux without a mounted `/proc` | Not detected: exit `0` with the output discarded |
| A pipe that its reader has closed | Not a failure: the run finishes and exits by its results |
| Closed when the run starts (`>&-`) | Not detected: exit `0`, no panic, and the output is discarded as with `> /dev/null`. Closing standard error too (`2>&-`) changes nothing |
| `/dev/null`, a pipe, a socket or a writable file | Written normally |

A read-only standard output is detected by reading the access mode of descriptor 1 from `/proc/self/fdinfo/1` before the first write.

A standard output that is closed at the start cannot be detected, because the Rust runtime reopens a closed descriptor 1 as `/dev/null` before `main` runs. The result is indistinguishable from the read-write null device that `subprocess.DEVNULL` or Node's `ignore` supply. A script that needs the data writes it to a file with `-o` and checks that file.

### Invalid option values

One rule decides the exit code of an option value:

- A value that the parser can refuse without looking at the input or the target is a usage error and exits `2`.
- A value that is only wrong for this input or this target is refused by the conversion and exits `1`, with the message alone on standard error.

An unreadable `--schema-file` is a usage error too, although it needs the filesystem.

These values exit `2`:

| Option | Refused value |
| --- | --- |
| `--quality` | Outside 1–100, or not a number |
| `--row-group-size` | Outside 1,024–10,000,000, or not a number, for any target |
| `--margin` | Outside 0–50, or not a whole number |
| `--jobs` | Below 1, or not a number |
| `--flac-level` | Outside 0–8, or not a whole number |
| `--sample-rate` | Outside 1,000–768,000, or not a whole number |
| `--channels` | Outside 1–32, or not a whole number |
| `--archive-level` | Outside 0–19, or not a whole number |
| `--split-rows` | Outside 1–1,048,575, or not a number |
| `--dpi` | Outside 36–600, or not a whole number |
| `--bitrate` | Below 1, or not a whole number |
| `--frame-rate` | Not a number or fraction above 0 and at most 1,000 |
| `--video-stream`, `--audio-stream` | Not a whole number from 0 |
| `--fixed-widths` | Not a column layout such as `10,5,8` or `1-10,11-15` |
| `--codec` | Not `snappy`, `zstd`, `zstd:<1-22>`, `gzip`, `lz4` or `none` |
| `--delimiter`, `--quote`, `--escape`, `--comment` | Not one ASCII character (or `\t`) |
| `--output-delimiter` | Not one ASCII character (or `\t`), or a quote, newline, carriage return or control character |
| `--png-preset` | Other than `default`, `fast` or `best` |
| `--svg-size` | Not a scale of `0.125x` to `64x` or a width or height of 1 to 32,768 px |
| `--max-size` | Not a whole number of bytes with an optional suffix, `0`, or larger than 18,446,744,073,709,551,615 bytes (refused as too large, not as malformed) |
| `--from` | Not a known input format |
| `--to`, `--input-encoding`, `--line-ending`, `--output-compression`, `--page-size`, `--orientation`, `--svg-pdf`, `--audio-quality`, `--au-encoding`, `--verify` | Outside its choices |
| `--column-type` | Not `NAME=TYPE`, or an unknown type |
| `--schema-file` | A file that cannot be read or parsed |

Options that cannot be combined, whatever the input, also exit `2`:

- `--combine` with `--verify`, `--max-size`, `--output-dir` or `--source-root`
- `--split-rows` or `--split-by` with `--combine`, or with each other
- `--skip-existing` with `--overwrite`
- `-o` with `--output-dir`
- `--max-size` with `--quality` or `--lossless`
- `--audio-quality` with `--bitrate`
- `--fixed-widths` with `--delimiter`, `--quote`, `--escape` or `--comment`
- `inspect --list-sheets` with a selector, a split option or an option for reading delimited text

So does an option without the one it needs: `--combine` without `-o`, and `--source-root` without `--output-dir`.

These values exit `1`:

| Option | Refused when | Depends on |
| --- | --- | --- |
| `--codec`, `--row-group-size`, `--output-delimiter`, `--output-no-header`, `--line-ending`, `--page-size`, `--margin`, `--orientation`, `--no-repeat-header`, `--split-sheets`, `--svg-pdf`, `--split-rows`, `--split-by`, `--output-compression`, `--verify=values` | The target does not use it | The target |
| `--from` | The input is a file, except `html-tables` with `-o` or `--output-dir` | The input |
| `--column-type`, `--schema-file` | It names a column that the input does not have | The input |
| `--sheet`, `--table`, `--page` | It names nothing, or the input has nothing to select | The input |
| `--delimiter`, `--quote`, `--escape`, `--comment` | It clashes with another marker, or is a newline, carriage return or control character | The other markers and the extension's delimiter |
| `--to` | The input cannot convert to the format | The input |

#### Wording of a number out of range

`--quality`, `--row-group-size` and `--margin` use two sentences, one for a value that is not a number and one for a number outside the range:

- `--quality must be a whole number from 1 to 100 (got 'abc').`
- `--quality must be between 1 and 100 (got 0).`

`--jobs`, `--dpi`, `--flac-level`, `--sample-rate`, `--channels`, `--archive-level` and `--split-rows` use the whole-number sentence for both, as in `--flac-level must be a whole number from 0 to 8 (got '9').`

#### Values that start with a hyphen

A negative number is a value for `--quality`, `--margin`, `-j`/`--jobs`, `--row-group-size` and `--max-size`, whether written `--quality -5` or `--quality=-5`. Both forms print the option's own range message.

Any other value that starts with `-` (`--quality -x`) is read as an unknown option unless written with `=`. An input file whose name starts with `-` still needs `--` or `./`.

#### Usage errors and JSON output

A usage error never reaches the per-file result. A script that parses `--json` finds an exit `2` with empty standard output, not a `failed` entry.

---

## Environment variables

`convert` and `inspect` read these tuning variables:

| Variable | Accepted value | Effect |
| --- | --- | --- |
| `IQLEB_MEMORY_BUDGET_MB` | A whole number of MiB greater than zero, such as `300`; not `300MB`, `2G`, `3e2`, `-300` or `0` | Replaces the default memory cap (a quarter of the available memory) and is never re-measured. It also sets the decoder limit of every raster image format: a third of the share of one conversion, up to 1 GiB. See [Conversion memory](../formats/tabular/parquet-arrow.md#conversion-memory) and [Image limits and memory](../formats/images/limits-and-memory.md) |
| `IQLEB_CPU_BUDGET` | A whole number greater than zero | Caps the CPU slots shared by conversions. Values above the CPU count are lowered to it. The default is the CPU count |
| `IQLEB_PARQUET_JOBS` | A whole number; `0` counts as `1` | Number of Parquet encode workers, at most 4 and the memory budget's allowance. The default is half the CPU count, from 1 to 4. `--jobs` takes precedence |
| `IQLEB_TEXT_PARALLEL_JOBS` | A whole number; `0` counts as `1` | Number of workers that read an uncompressed delimited or JSONL file of 8 MiB or more, at most 256 and the CPU slots of the conversion. The default is the CPU count less the default number of Parquet workers, and at least 1 |
| `IQLEB_STDIN_STAGE_MAX_BYTES` | A whole number of bytes greater than zero, no spaces | Largest input accepted on standard input before it is refused. The default is 32 GiB (34359738368 bytes) |

An unset or empty variable means "not set", and the built-in default applies. Surrounding spaces are accepted, except on `IQLEB_STDIN_STAGE_MAX_BYTES`.

A value that is not in the accepted form is refused before anything is converted or read. The run exits `2` and prints `error: <VARIABLE> must be <form> (got '<value>').` as its first line, so a typo in a limit never leaves the run unbounded.

`--help`, `--version` and `formats` do not read the variables.

The desktop app reads the same variables through the engine, but it has nowhere to print a refusal. It ignores an invalid value and uses the default. Only the command line refuses.

## Dry-run plan

`iqleb convert --dry-run` plans a conversion without running it. It expands inputs, picks each target and names each output with the code a real run uses, so the output paths are the ones the same command would write for unchanged inputs and filesystem.

```
iqleb convert in/a.csv in/b.tsv --output-dir out --skip-existing --dry-run
in/a.csv → out/a.parquet (would convert)
in/b.tsv → out/b.parquet (would skip: already exists)
1 would convert, 1 would skip, 0 refused (dry run: nothing was written)
```

Run the same command without `--dry-run` to convert.

A plan converts nothing and creates no output folder, no output file and no staging file beside an output. In two cases it uses the system's temporary folder and removes what it put there when it ends:

- `--from html-tables` with file inputs makes a temporary folder with a link to each input, or a copy where a link is not possible;
- listing the sheets of an `.xls`, `.xlsb` or `.ods` workbook, as `--sheet all` does, can write a repaired temporary copy of the workbook.

A plan is not a validation of the data. Nothing about rows, types or output size is checked or promised. A refusal that depends on content the plan does not check is reported only by the real run, and the plan says `would convert` for it. See [What a plan reads](#what-a-plan-reads) and [What a plan does not check](#what-a-plan-does-not-check).

`--dry-run` is refused for standard input or standard output (`-` as input or `-o -`), with exit `1` and a message that names the flag. Planning those is not supported yet.

### Verdicts

Each input gets one verdict:

| Verdict | Meaning |
| --- | --- |
| `would convert` | The input's extension and format are supported, the target is valid, and the output name is free to write or `--overwrite` is given |
| `would skip` | `--skip-existing` is given and the output already exists |
| `refused` | A real run would not convert this input |

`would convert` does not say that the content converts. A real run can still refuse it.

An output that would replace an existing file says `would convert, replacing the existing file`, and its `--json` entry has `"replaces": true`.

The reason of a `refused` entry is the real run's message, shown once after the input's name. A message that begins with the input's name drops that prefix.

### What a plan refuses

The plan refuses an input for its format or file:

- an unsupported conversion or `--to`;
- an extension Iqleb does not read;
- a re-encode that needs an explicit destination;
- an archive written to the format it already has without `--archive-level`;
- a directory (with other inputs), another non-regular file or a missing input.

It refuses an option that does not fit the input or the target:

- a `--sheet`, `--table` or `--page` selector given to an input with nothing to select;
- `--max-size` off a JPEG image target;
- `--svg-size` on anything but an SVG;
- `--lossless` with a JPEG or GIF target;
- `--dpi` on anything but a presentation converted to images;
- an `--archive-level`, `--audio-quality`, `--bitrate` or `--sample-rate` the target format does not take;
- MicroDVD output without `--frame-rate`;
- an `--output-compression` the target cannot produce;
- `--verify` on an input it cannot check;
- `--fail-on-loss` on a document route that the flag does not judge yet.

It refuses an output path:

- a destination outside `--source-root`;
- two inputs that write one output;
- an output that would overwrite a selected input or the `--schema-file`;
- an `-o` path that ends in a separator on a run without `--combine`. It is a `refused` entry in the text plan and the `--json` document, with the message the real run prints, not a bare error;
- an output file that already exists, unless `--overwrite` or `--skip-existing` is given. The other slides of the same deck are then refused too, unless `--keep-partial` is given;
- an output that exists and is not a regular file (a directory, device or symbolic link), unless `--skip-existing` applies;
- an `-o` output whose folder does not exist or is not a folder. On Windows it is reported with the real run's path-not-found error, `os error 3`;
- an `--output-dir` that is, or lies under, an existing file;
- an output file name over the limit of the system, listed after these rules;
- an `--output-dir` with a path component over the same limit, which refuses every input with the real run's `creating …` message;
- an existing output folder with no write permission bit set, reported with the real run's `Permission denied` message.

| System | Longest output file name | Message, the real run's system message |
| --- | --- | --- |
| Linux | 255 bytes | `File name too long` |
| macOS | What the destination's file system accepts; APFS accepts names over 255 bytes | `File name too long` |
| Windows | 255 UTF-16 code units | The invalid-name error, `os error 123` |

A plan runs no conversion, so it can know about fidelity loss only for a video or video to audio route whose loss shows in the file's header. For every other route `--fail-on-loss` leaves the plan unchanged, except for the refused document routes listed above.

### Batches

A real batch stops before converting anything in these cases:

- two inputs would write one output;
- one output would overwrite another selected input;
- `--verify` is given and any input cannot be verified (a document route with no verification level, or `--to pdf`).

The plan shows that as `refused`, with the collision or `--verify` message, on every input that would otherwise convert or be skipped. An input that the plan already refuses for its own reason keeps that reason.

Checks run in the order of the real run, so an input with two problems gets the same reason from the plan as from the run:

- For one input, the order is: an `-o` ending in a separator, the input's format, the target, `--max-size`, `--fail-on-loss`, `--video-stream` and `--audio-stream`, `--verify`, and the selector.
- With several inputs, or with `--source-root`, the plan follows the batch order, which checks the selector before the target.

`--svg-size` on a single input that is not an SVG is an exception. The plan refuses it right after the `--max-size` check, with the sentence of a batch (`--svg-size only applies to SVG input, not CSV input.`). The real run refuses it only when the conversion starts, with the sentence `a raster size applies only to SVG input`.

### Exit code of a plan

The exit code is `0` when no input is refused and `1` when any is, as a real run exits when a conversion fails. A `would skip` is not a refusal. A plan never exits `3`, even where the real run would.

### JSON plan

With `--json` the plan is one document on standard output:

```json
{
  "plan": 1,
  "total": 3,
  "would_convert": 1,
  "would_skip": 1,
  "refused": 1,
  "results": [
    {"input": "in/a.csv", "output": "out/a.parquet", "to": "parquet", "status": "would_convert"},
    {"input": "in/b.tsv", "output": "out/b.parquet", "to": "parquet", "status": "would_skip", "reason": "already exists"},
    {"input": "in/notes.xyz", "status": "refused", "error": "..."}
  ]
}
```

The top-level `plan` is the schema version, `1`. A change that removes or renames a field raises it; an added field does not. `results` keeps the order of the inputs after glob expansion.

| Entry field | Present | Content |
| --- | --- | --- |
| `input` | Always | The input path |
| `status` | Always | `would_convert`, `would_skip` or `refused` |
| `output`, `to` | Once the destination is planned | The output path and the target format token |
| `reason` | With `would_skip` | `already exists` |
| `replaces` | When `--overwrite` would replace an existing file | `true` |
| `error` | With `refused` | The message |
| `plan` | For a `would_convert` video input with a video target, and for an input for an add-on | The plan description; see [Video and add-on inputs](#video-and-add-on-inputs) |
| `warnings` | For a `would_convert` video input with a video target, when they apply | The large-file and low-disk sentences |
| `columnTypes` | For a delimited-text or fixed-width input given `--column-type` or `--schema-file`, unless it is `refused` | The requested types; see [Requested column types](#requested-column-types) |
| `unit`, `part`, `blank` | For a fan-out entry | See [Fan-out and `--combine` plans](#fan-out-and---combine-plans) |
| `inputs` | For a `--combine` entry | Every input, in order |

Fields that do not apply are left out, never `null`. Path text follows the rules of the [JSON summary](json-schemas.md#machine-readable-json-output---json).

#### Video and add-on inputs

For a video input with a video target, `plan` is the sentence of the plan description:

`Remux to MP4 (beta): copy video stream 0 H.264 (64x48, 10 fps), copy audio stream 2 AAC (48,000 Hz, 1 channel); leave out 1 audio stream, 1 subtitle stream; carry 0 chapters and 1 metadata fields.`

The sentence is built by the code a real run builds its plan with, so it lists the streams the run copies and leaves out. Stream indices appear in it only when `--video-stream` or `--audio-stream` is given. The text plan prints it as an indented `plan:` line, and each warning as `warning:`.

A video input converted to audio has neither field.

A video input that the real run would refuse (a codec the target cannot carry, a stream index that does not exist) is `refused` with the real run's message.

For an input for an add-on, `plan` holds the add-on's name, id and version.

#### Requested column types

`columnTypes` is an object whose `requested` array is the one `convert --json` prints, such as `{"column": "id", "type": "text"}`. The schema-file entries come first, then each `--column-type` override. The text plan prints it as an indented `schema: id=text, qty=int64` line.

It is the request, resolved from the command line and the schema file. The plan reads no data rows, so the object has no `fallbacks`, which only a real run reports. The plan does not check that a column exists in the header or that its values parse.

### What a plan reads

What a plan reads of an input depends on the input and the options:

| Input and options | What the plan reads of the input |
|---|---|
| Parquet, Arrow IPC, ORC, Avro, JSON, JSON Lines, PDF, DOCX, Markdown, and a workbook (`.xlsx`, `.xlsm`, `.xltx`, `.xltm`, `.xlam`, `.xls`, `.xlsb`, `.ods`) or an image without a selector | None of the file: its metadata only |
| A video | The container's header and index. An MPEG-TS or MPEG-PS file is also read ahead for its first pictures and frames, and with `--strip-metadata` a timed-text track is read when the target carries timed text. The plan reads the stream list the way `inspect` does, plus the file's size and the free space of the output folder |
| An archive (ZIP, TAR, 7z and the compressed forms) | The first bytes only, to tell which archive format the file holds |
| CSV, TSV, PSV, TXT | The first bytes only: about 1 KiB, about 3 KiB for `.txt`. They are decoded with `--input-encoding` to find a `sep=` line and check the dialect options, and for `.txt` to tell a plain-text document from a delimited file |
| A sheet, table or page selector (a name or `all`), compressed delimited text, or a SQLite database with a table selector | Part or all of the file, sometimes more than once. How much depends on the format and the file layout, so plan a large file as a conversion would read it for that selector |

The file's metadata is read in every case, and so are the existing entries of the output folder. The sizes are measurements on Linux with `strace`, not limits.

The plan never converts data rows. Apart from the name check below, its reads are the ones a real run's planning makes: the sheet-name lookup that decides whether a selector spelled like `all` names a sheet, the sniff that tells a plain-text document from a delimited `.txt` file, and the sheet, table or frame lookup of a fan-out.

A real batch writes a probe into a destination folder to learn whether names that differ only in letter case are the same file. A plan replaces the probe with a read-only check of the folder's existing entries.

#### Checking a sheet or table name

For these inputs the plan looks up the names, as `inspect --list-sheets` does, and refuses a `--sheet`, `--table` or `--message` name or index that matches nothing:

- an `.xlsx`, `.xlsm`, `.xltx`, `.xltm` or `.xlam` workbook;
- a SQLite database;
- a GeoPackage, GPX, iCalendar, SAS transport or XML file, and a page read with `--from html-tables`;
- a mailbox.

It also refuses a chart, dialog or macro sheet, a view, and a table that needs an SQLite module this build lacks. The message and exit code are those of the real run.

Listing the names of an `.xls`, `.xlsb` or `.ods` workbook makes the reader parse the whole file. For those the plan does not check a `--sheet`, `--table` or `--page` value (a name or an index) against the file's contents. It does not check the number of an image frame, a slide or a font of a collection, or the table of a PDF, either.

An `.xlsx` whose sheet list cannot be read in the plan (damaged, UTF-16 parts) is planned as `would convert` and left to the real run's error.

### What a plan does not check

A plan reports every refusal that the input's name, the reads above and the command line decide, and none that needs content the plan does not check. In `--json`, `status` `would_convert` carries the same meaning. It is not a promise about rows, types or layout.

| A plan reports (`refused`) | Only a real run reports |
|---|---|
| An unsupported conversion or `--to`, a conversion from a format to itself, or an extension Iqleb does not read | A damaged, truncated or empty file, such as an Arrow file with a cut-short body |
| A missing input, or a directory or other non-regular file | A legacy layout, such as a Feather file compressed by pyarrow 0.17 |
| A selector given to an input with nothing to select, and a missing name in an input whose [names the plan checks](#checking-a-sheet-or-table-name) | An unsupported column type, such as an Arrow union, and a column nested past the depth limit |
| A fan-out whose count of sheets, tables or frames is known from the names and is over the ceiling | A sheet name in an `.xls`, `.xlsb` or `.ods` workbook, and an out-of-range frame |
| Two inputs writing one output, and an output that would overwrite an input | A limit or memory refusal, such as a decoder memory limit or a row or column budget |
| A dialect conflict in the options, read from the start of a delimited input | An `--input-encoding` that fails after the first bytes, such as a UTF-8 file with an invalid byte on line 1000 read with `--input-encoding utf-8`, and a column name that is not in the header |
| An output that already exists, unless `--overwrite` or `--skip-existing` is given, and a missing or non-writable output folder | An encrypted PDF, a locked workbook, an unreadable file and a write failure |

An `--input-encoding` is checked only on the first bytes, which the plan decodes to find a `sep=` line, because a full check needs every row.

An output that already exists is refused in both runs with the same message. `--skip-existing` turns it into `would skip`, and `--overwrite` into `would convert` with `"replaces": true`. A file or folder that appears or changes after the plan is found by the real run only.

#### Limits of the destination checks

- The plan reads only the folder's permission bits. It cannot prove that a destination is writable for `root`, under ACLs, on a read-only mount or on a full disk. It can say `would convert` where a real run then fails with `Permission denied` or `No space left on device`.
- The reverse also holds. A folder with no write bit at all is reported as `refused`, although `root`, a capability or an ACL may still let a real run write there.
- The folder permission check is applied on Unix only.
- The destination containment check that a real `--source-root` run performs while it creates folders is not repeated.

#### Checking the content first

`iqleb inspect FILE` is the command that reads the content cheaply.

- For an Arrow IPC file it refuses an unsupported column type such as a union, the pyarrow 0.17 layout and a damaged compressed buffer with the same sentence as `convert`.
- For other formats `inspect` samples rows or reads the metadata, so a refusal that appears only later in the file is not promised.

Run `inspect` for a pre-flight of an Arrow file, and `convert` without `--dry-run` for a certain answer.

### Fan-out and `--combine` plans

#### Fan-out

`--sheet all`, `--table all` and `--page all` are planned with the code a real run uses. The plan lists one entry per sheet, table or frame and the file each would write (`book-people.csv`, `scan-2.png`), in the order a real run lists them. With a PDF target and without `--split-sheets`, all sheets go into one PDF, so the plan has one entry for the input.

```
iqleb convert book.xlsx --sheet all --to csv --dry-run
book.xlsx [sheet 'people'] → book-people.csv (would convert; blank: unknown until read)
book.xlsx [sheet 'notes'] → book-notes.csv (would convert; blank: unknown until read)
2 would convert, 0 would skip, 0 refused (dry run: nothing was written)
```

The names come from the lookup that `inspect --list-sheets` uses (the sheet or table names, the frame count). The plan reads only what listing the names or frames needs, which for some formats is the whole file (see [What a plan reads](#what-a-plan-reads)).

A real run skips a sheet or table that holds no data, which only a read can tell. A sheet or table entry is therefore `would convert` with the marker `unknown until read`. A frame or a slide is never skipped and carries no marker.

These are `refused` per input with the real run's message, even for a single input without `--json`:

- a selector on an input with nothing to select;
- a workbook with no cell sheets;
- a count or planned byte total over the fan-out ceilings; see the [image fan-out ceilings](../formats/images/decoders-and-beta-formats.md#multi-page-and-animated-images---page).

Two parts that write one file, a part that would overwrite a selected input, `--skip-existing` and `--output-dir` follow the rules of [batches](#batches). `-o` with a fan-out selector is refused as a bare error with the real run's message, as without `--dry-run`.

Fan-out entries add these fields to the JSON:

| Field | Content |
| --- | --- |
| `unit` | `sheet`, `table`, `frame`, `slide`, `message` or `member` (a font of a collection) |
| `part` | The sheet or table name, or the 1-based number of a frame, slide, message or font |
| `blank` | For sheets and tables, always `"unknown until read"` |

```json
{"input": "book.xlsx", "unit": "sheet", "part": "people", "blank": "unknown until read",
 "output": "book-people.csv", "to": "csv", "status": "would_convert"}
```

#### Combined output

`--combine` is planned as one entry: `input` is the first input, `inputs` lists every input in order, and `output` is the one PDF, ICO or ICNS file.

An `-o` that does not name a file of the combined kind (`.pdf` unless `--to` says `ico` or `icns`), including one that ends in a separator, is a bare error as in the real run: exit `1`, the message on standard error and nothing on standard output, also under `--json`.

The plan applies the real run's other checks to the entry:

- an existing output file (refused; replaced with `--overwrite`, skipped with `--skip-existing`);
- an existing output that is not a regular file;
- a missing or unusable output folder, and an unwritable one;
- a name too long for the file system;
- an input that is not an image, and an empty image file;
- an option that applies to no image.

It does not open the images, so a corrupt or unreadable image, or a page limit, is reported only by a real run.

## Shell completions and man pages

Shell completions for Bash, Zsh, Fish, PowerShell and Elvish, and the man pages, are generated from the clap CLI definitions:

```sh
cargo xtask gen-cli-docs
```

The output is maintained under `completions/` and `man/man1/`. The Debian package installs the man pages and the Bash, Zsh and Fish completions. Without it, load the file for your shell from a copy of the repository, for example in Bash:

```sh
source completions/bash/iqleb.bash
man ./man/man1/iqleb-convert.1
```

## Implementation and tests

- `core/tests/tuning_env_ignored.rs` pins that the engine, and so the desktop app, ignores an invalid tuning variable. `cli/tests/tuning_env_values.rs` pins that the command line refuses it.
- `cli/tests/option_value_exit_codes.rs` pins which option values exit `2` and which exit `1`.
- `cli/tests/fail_on_loss_exit_code.rs` pins when a run exits `3`.
- `cli/tests/stdout_closed_descriptor.rs`, `cli/tests/stdout_read_only.rs` and `cli/tests/stdout_lost.rs` cover a standard output that is closed, read-only or full.
- `cli/tests/dry_run_differential.rs` compares plans with real runs over many sets of arguments.
