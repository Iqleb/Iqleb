# Conversion cancellation

This page describes how a caller stops a running conversion, what "stopped"
guarantees, and where the engine looks at the token. Read it before you add a
checkpoint, a reader or a writer.

## The contract

`ConversionCancellation` is one clone-shared flag. A caller keeps a handle,
hands clones to whatever runs the work, and calls `cancel()` from any thread:

```rust
let cancellation = ConversionCancellation::new();
let worker = cancellation.clone();
std::thread::spawn(move || {
    convert_with_cancellation(&input, &output, &options, &worker, |_| {})
});
cancellation.cancel();
```

A canceled conversion fails with `IqlebError::Cancelled`, which carries the input
or output path and the checkpoint that observed the token. It is a refusal, not a
success: callers that report rows converted must not treat it as one.

### Functions that take the token

The same token drives every conversion route, so a caller that tracks one
conversion tracks one type.

| Function | Token |
|---|---|
| `convert_with_cancellation`, `convert_to_writer_with_cancellation` | The caller's token. |
| `convert_with` | The caller's token together with its `ResourceArbiter` and `OnExisting`, for a caller that runs conversions under its own arbiter and still needs to cancel them. |
| `convert_pdf_to_docx_on_existing`, `pdf_to_docx` | The caller's token, in the separate PDF-to-DOCX functions. |
| `convert`, `convert_with_resources`, `convert_to_writer` | No token parameter. They pass a token that is never canceled. |

### The PDF-to-DOCX exception

`convert_pdf_to_docx_on_existing` deliberately does not report
`IqlebError::Cancelled`. It keeps the `document-refused` shape with code
`cancelled` and stage `document-control` that every document refusal uses.

Its admission is therefore not cancelable: a job that waits for its share of the
process budget ignores a canceled token until it is admitted. The token is then
checked first thing by the PDF-to-DOCX code itself (`pdf_to_docx_on_existing`),
before it reads the PDF, and that checkpoint reports the cancellation. The
desktop app converts PDF to DOCX through this function.

The command line uses the common route, which reports a cancellation at `admission`
or `discovery` as `IqlebError::Cancelled`. Once the PDF-to-DOCX code runs, a
cancellation there has the same `document-refused` shape. See
[`../security/document-processing.md`](../security/document-processing.md).

## What cancellation guarantees

### The destination is preserved

Every tabular and image route stages into a `TempOutput` and checks the token
immediately before the rename. A canceled conversion never renames, so the
destination keeps the bytes it already had, including no file at all.

### Ordinary temporary state is cleaned

`TempOutput`'s `Drop` removes the staged file on the canceled path exactly as it
does on the error path. Two cases, listed below, can leave a file that only a later
desktop plan removes. A desktop plan is the step in which the desktop app, after the user
starts a conversion, reserves the output names; it first removes abandoned files
from each output folder. The command line never does this, so a leftover stays in
a folder that the desktop app does not convert into.

- A process that ends mid-conversion runs no `Drop`, so its staged file stays
  until the next desktop plan in that folder reclaims it. See
  [Abandoned staging and reservation files are reclaimed](notes.md#abandoned-staging-and-reservation-files-are-reclaimed).
- On Windows, another program may hold the staged file open without delete sharing
  at that moment. `ClaimedFile`'s `Drop` then hands the path it owns to a detached
  thread that retries the delete every 100 ms for 30 seconds and stops once the
  file is gone, so the staged file is removed shortly after the other program
  closes it. A process that exits inside that window, as a short CLI run does,
  leaves the file for the next desktop plan in that folder to reclaim. The
  destination and the original error are unaffected either way.

### Blocked work wakes

Cancellation reuses the teardown order of the pipeline:

1. The writer turns the token into an error batch.
2. The pipeline releases the receiver and cancels the admission credits.
3. The reader wakes from a full queue or a credit wait instead of parking.

A file queued behind the process budget wakes on the next permit release and stops
rather than taking the budget. The exception is
[`convert_pdf_to_docx_on_existing`](#the-pdf-to-docx-exception).

### The first real failure survives

A batch that already failed outranks a token set while it sat in the queue, so a
corrupt row group is still reported as `read-failed`, not as a cancellation.

## What it does not guarantee

Cancellation is cooperative. Rust cannot interrupt a dependency call already in
progress, so `cancel()` does not abort an Arrow decode, a compression call, or a
blocking read that has already started. Nor does it abort a SQLite step, except
where the [progress handler](#the-sqlite-probe-handler) is installed.

What is bounded is the work observed after the token is set: the checkpoints below
cap it at the batch already in flight plus the batches the credit window had
already admitted. No checkpoint promises a deadline, and no caller should present
cancellation as an instant stop.

The Excel scan cannot check the token inside two calls: the calamine load of an
`.xlsb`, `.xls` or `.ods` workbook, and the single read of the shared-strings table
of an `.xlsx`, which serves the whole run. Those calls are dependency or memoized
work, and the scan checks the token as soon as they return.

The single-shot document routes to Markdown, plain text and HTML read and write in
one bounded pass. Besides the checks of their readers, they observe the token at
admission, at discovery and once more before the rename. The route to DOCX also
checks it while the package is built and verified. Written to standard output, a
document is checked at admission and right before its first byte; from then on it
is written whole.

## The checkpoints

The `stage` field of `IqlebError::Cancelled` names the checkpoint that stopped
the conversion.

### Before a route starts

| Stage | Where | What it bounds |
|---|---|---|
| `admission` | `ResourceArbiter::acquire` | A file waiting for its share of the process CPU and memory budget stops instead of starting. |
| `discovery` | `convert_guarded`, before format detection | Nothing is sniffed, validated or reserved for a conversion already canceled. |

`admission` and `discovery` sit next to each other on the fast path. A token
canceled before the call is reported at `admission`, because that is the first
place the engine looks.

### Tables

| Stage | Where | What it bounds |
|---|---|---|
| `planning` | The schema scans described below, and after `read::open` returns a schema | Type inference and schema planning stop or are done; no batch has been decoded. |
| `decode` | The pipeline reader, per batch | The reader stops pulling batches from the input. |
| `sqlite-step` | The SQLite pump, per batch, and the row-by-row type probe of a wide table | Row stepping stops between batches rather than after the whole table. |
| `encode` | The pipeline writer, per batch | No further batch reaches the writer. |
| `encode` | The XLSX writer, per write to the staged file while the workbook is saved | The deflate of a large sheet stops at its next write to the file instead of running to the end of the workbook. |
| `verify` | `value_verify.rs`, per batch | A canceled verification publishes nothing. |
| `commit` | `run_once`, before the rename | The staged output is discarded and the destination is untouched. |

The schema scans check the token while they run, not only when they finish:

- JSON and JSONL fix their schema by scanning every record, and Excel by scanning
  every row of the sheet. Those scans check the token every `DISCOVERY_TICK`
  (4,096) records or rows. The Excel scan covers the streaming `.xlsx` reader and
  the calamine reader for `.xlsm`, `.xlsb`, `.xls` and `.ods`.
- The SQLite column type probe runs inside SQL statements, so a
  [progress handler](#the-sqlite-probe-handler) bounds it instead.

### Images

| Stage | Where | What it bounds |
|---|---|---|
| `decode` | `convert_image`, right after the first progress callback | Nothing is decoded or staged for an image conversion already canceled. |
| `verify` | `convert_image`, before and during the re-decode | A canceled verification publishes nothing. |
| `commit` | `convert_image`, before the rename | The staged output is discarded and the destination is untouched. |

### Documents

| Stage | Where | What it bounds |
|---|---|---|
| `encode` | `convert/stream.rs`, before a document is written to standard output | Nothing is written. |
| `docx-write`, `epub-write`, `odt-write` | `convert/documents.rs`, while the package is built and before the rename | The package is discarded; the destination is untouched. |
| `markdown-write`, `plain-text-write`, `html-write` | `convert/documents.rs`, `convert/pdf_markdown.rs`, `convert/pdf_html.rs`, after the staged file is written and before the rename | The staged file is discarded; the destination is untouched. |

### Fonts

| Stage | Where | What it bounds |
|---|---|---|
| `decode` | `convert_font_file`, after the first progress report | Nothing is read or parsed for a font conversion already canceled. |
| `transform` | `convert_font_file`, after the font is parsed and before the dropped-feature notes | The parsed font is discarded before any note, loss check or encode. |
| `encode` | `convert_font_file`, before the target font is written | No bytes are encoded for a canceled font conversion. |
| `commit` | `convert_font_file`, after the staged file is written and before the rename | The staged output is discarded and the destination is untouched. |

A font conversion reports progress at each stage boundary (decode, transform,
encode, commit, done) through the same `Progress` type as the archive and video
routes. A test cancels from that callback to stop at each stage deterministically.

### Other routes

These routes use the stage names above and also check `commit` before their rename:

- archives, audio, video, 3D models and subtitles
- presentations to PDF and to images
- tables to Markdown and to PDF
- several images to one PDF or one icon

## The SQLite probe handler

The column type probe of a SQLite table runs as SQL statements, so the engine
cannot check the token between rows. Instead, every 10,000 virtual-machine
instructions SQLite asks the token through a progress handler and aborts the
running statement when it is canceled. The abort is reported as `planning`, never
as a SQLite `interrupted` read failure.

A table with more than 400 columns is probed row by row. That probe runs under the
same handler and also checks the token every 4,096 rows, where it reports
`sqlite-step`.

`InterruptGuard` installs the handler on the connection for the type probe, and for
the queries that read the catalog, the coordinate systems and the geometries of a
GeoPackage before its rows are converted. It removes the handler when that work
ends: on success, on an error and when a panic unwinds. This has these effects:

- The row pump (`sqlite-step`) steps under no handler and keeps its per-batch
  checkpoint.
- A progress handler leaves no sticky interrupt flag behind.
- A connection that `--table all`, a batch or the desktop shares goes back to the
  pool only after a complete pump. A canceled conversion drops its connection
  instead of returning it, and a connection that is returned carries no handler for
  the next job.
- The handler calls only `is_cancelled`, an atomic load, so no thread is added and
  an uncanceled conversion pays for one load per 10,000 instructions.

The CLI shares one process-wide token across its jobs, so a canceled `--table all`
stops every job together. The desktop's `convert_sheets` passes each job a token of
its own that is never canceled, so a canceled sibling cannot stop another job.

## Adding a checkpoint

A new checkpoint belongs wherever a loop can run for an unbounded number of
iterations without returning to an existing one: a new pump thread, a new
multi-batch reader, a new encoder that owns its own loop.

1. Take a `&ConversionCancellation`.
2. Call `checkpoint(path, stage)` once per iteration rather than once per row.
3. Add the stage to the tables above.

Do not add a checkpoint inside a dependency call you do not control; bound the call
instead.

## Desktop callers

### Single conversions

The desktop registers a token per conversion in `ActiveConversions`, keyed by
the bounded operation identifier the frontend generates, and removes it when
the worker finishes. `cancel_conversion` looks the identifier up and cancels
it, so the Cancel button works for every single-file conversion, not only
PDF-to-DOCX.

`convert_combined_pdf` writes several images into one PDF as a single operation,
so it registers one token like `convert_file` and passes it into the engine.
`convert_images_to_pdf` checks it before it decodes each image, TIFF page or
animation frame. A canceled run removes its temporary file and publishes nothing:
a combined PDF is never left with only some of its pages.

### Runs of several items

`convert_plan`, `convert_sheets`, `convert_frames`, `convert_slides` and
`convert_members` each take an `operation_id` and register one token for the whole
run, and the same `cancel_conversion` cancels it. The token is not passed into the
engine for the items. Each queue item checks it before it starts, so canceling is
cooperative and happens between items:

- An item already converting finishes normally and keeps its output, apart from the
  slides and fonts described below.
- Every item not yet started returns a `cancelled` error at the `queue` stage
  without reading its input or writing a file.
- The run still emits `batch-file-done` for each skipped item and releases its
  output reservation.
- The registry entry is removed on every exit path, including a worker panic.

`convert_slides` removes the slide images the run wrote when any slide failed or was
canceled, unless the request sets `keepPartial`. A slide image that replaced an
existing file stays. After Cancel the removed slides come back as `cancelled`, like
the ones not started, so the run counts no failure. After a failure they come back
as `slide-rolled-back`. `convert_members` does the same for the fonts of a
collection, with `member-rolled-back`.

The workbook archive that an All sheets or All tables run shares between its jobs is
held by a guard on the run's stack, so cancellation and a panicking job release it
with the rest of the run.

## Command line

`iqleb convert` shares one process-wide token across every route: a single file, a
batch with any `--jobs`, a `--sheet all` fan-out, and piped input or output.

The CLI cancels on an interrupt: Ctrl+C or Ctrl+Break on Windows, and SIGINT,
SIGTERM or SIGHUP on Unix, through the `ctrlc` crate. A SIGHUP that the program
inherits as ignored stays ignored, so `nohup iqleb convert ... &` goes on after the
terminal or SSH session closes.

### First interrupt

1. Running conversions stop at their next checkpoint, and `Drop` removes their
   staged files.
2. Queued conversions refuse before they read anything, and the staged copy of
   standard input is removed.
3. The CLI reports the cancellation and exits with status 130.

Verification differs by kind:

- The row and column count check of a plain `--verify` on tabular output has no
  checkpoint of its own. It runs after the rename, on the published output, so the
  commit checkpoint is already past. A verification already under way finishes, its
  conversion counts as done and the output is kept.
- `--verify=values` and the image `--verify` re-read check the token at the `verify`
  stage, so a canceled verification publishes nothing and the conversion reports
  `cancelled`.

### Second interrupt

A second interrupt does not wait for the checkpoints. The handler runs on an
ordinary thread, not in signal context, so it can remove files before it exits with
status 130. It removes, in this order:

1. the folders of running add-ons
2. every staged file still in the [registry of staged files](#the-registry-of-staged-files),
   which covers each running job's `.iqleb-tmp`
3. every directory the run created (`--output-dir` and the folders `--source-root`
   mirrors), deepest first and only while empty

A file a job already renamed into place is no longer registered and stays, as does
any directory that existed before the run. The
[temporary directories](#what-it-covers) that are not registered stay too, because
this exit runs no `Drop`.

### Standard input

The loop that stages standard input checks the same token before each chunk it
reads. A blocking `read` on a stalled producer never returns, so a helper thread
reads standard input and hands 64 KiB chunks to the staging loop. The loop waits for
each one for at most 100 ms and checks the token on every timeout.

On an interrupt the loop stops within about 100 ms and leaves the blocked helper
thread behind; it ends with the process. The staged copy is registered through
`ClaimedFile::reserve`, so both the first-interrupt `Drop` and the second-interrupt
`remove_live_claims` remove it.

### Batch log

The batch log is released in input order. Each job collects its result line and
diagnostics in a `JobLog` and hands it to `OrderedLog` by input index when it ends.
`OrderedLog` writes every log whose predecessors are all done and holds the others,
then writes the held logs of jobs that did complete once the run ends. A job
canceled before it prints contributes an empty log, so an interrupt shows the
completed jobs in input order and then the cancellation message.

Debug builds read `IQLEB_BATCH_TEST_DELAY_MS` (`index:millis` pairs, comma
separated) to delay chosen jobs, which makes the out-of-order tests deterministic.

## The registry of staged files

The registry is the shared mechanism for any staged file that must not outlive an
interrupted run: create such a file through `ClaimedFile::create`. The registry
holds one path per live file and `Drop` removes the entry, so it never outgrows the
files open at that moment. A file the interrupt handler already removed does not
fail its destructor.

### What it covers

- the `.iqleb-tmp` staging files
- the staged standard input
- the temporary copies the readers make, all created by `staged_temp` (a
  `NamedTempFile` over a `ClaimedFile`): the UTF-8 copy of a UTF-16 `.xlsx` or
  `.ods` package, which `share_archives` keeps for the whole run, and the normalized
  `.xls`, `.xlsb` and `.ods` copies

Temporary directories are not registered:

- the private staging directory of a DOCX, PPTX, table-to-PDF or table-to-Markdown
  conversion
- the folder with the pages of a comic book
- the folder with the CLI's `html-tables` aliases

A run that is killed, or that ends on a second interrupt, leaves them behind, and on Unix only the user's own account can
enter them
([owner-only rule](notes.md#abandoned-staging-and-reservation-files-are-reclaimed)).

### How the sweep avoids missing a file

The registry and its closed flag share one lock.

- `ClaimedFile::create` holds the lock from creating the file until its path is
  registered.
- `remove_live_claims` takes the same lock, removes every registered path and marks
  the registry closed. A file is therefore either registered before the sweep sees
  it or refused afterward. A job or reader thread still running when the second
  interrupt arrives cannot create a staged file the sweep missed: a `create` after
  the sweep fails with an error instead of leaving a file for a process that is
  about to exit.
- `Drop` deletes the file and unregisters it under that same lock, so the sweep
  never sees a path as unregistered while its file still exists. The exception is a
  file on Windows whose delete another program blocks, which the retry thread
  described [above](#ordinary-temporary-state-is-cleaned) handles.
- `ClaimedFile::reserve` registers its placeholder the same way.
- `create_staged` opens a writer's already-reserved staging path for writing under
  the lock and fails once the registry is closed, so a writer cannot re-create a
  file the sweep just removed. The table and geodata writers that open their staging
  file by path go through it.

On Windows, a claim's delete-denying handle would make that removal fail while its
job still runs, so the registry owns the handle instead of the `ClaimedFile`: the
sweep closes it under the lock and then deletes the path. Iqleb's own handles to the
file share delete, so the name goes at once.
