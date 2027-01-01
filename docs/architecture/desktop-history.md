# Desktop conversion history

The desktop app keeps a list of the conversions it ran, which feeds the
Conversions list beside the stage. This page describes the file that holds the
list, its limits, and what the window may do with it. Only the backend writes the
file; the window reads it and can clear it.

## Where it lives

`history.json` sits beside `settings.json`: in the app's config directory, or
in the directory named by `IQLEB_CONFIG_DIR` when that variable is set. See
[Where the file lives](desktop-settings-file.md#where-the-file-lives) for the
directory rule.

## What an entry holds

The file is `{ "schemaVersion": 1, "entries": [...] }`, newest entry first.
One entry is written per convert command, when the command returns:

| Field | Meaning |
|---|---|
| `id` | The operation identifier the window sent with the command. |
| `name` | For a folder run, the folder's name, which the window sends as `namedAfter`; else the file name of the first input. A stored folder run without that name keeps the name of its first file. |
| `inputs` | The input paths, at most 50. |
| `inputCount` | How many files the run converted, failed on or did not start. For a run of every sheet, picture, slide or font of one file, how many of those. A file the run left out is in `inputs` and not in the count, so the count is the total of "Converted {done} of {total} files". |
| `outputs`, `outputCount` | The paths written and how many there were. Of more than 50, the first 49 and the last one are kept, because a folder run lists its results in the order of their paths and the window names the folder they share. |
| `failedCount` | How many files of a queue failed for a reason other than being stopped. Read as 0 when absent. |
| `from` | The key the window uses for the format of the first input (`csv`, `threegp`, `targz`). Empty when the first input is a folder or has no known extension. |
| `to` | The format token of the target. `mixed` for a `convert_plan` run whose files go to more than one target. |
| `status` | `done`, `failed` or `stopped`. A queue with a canceled file is `stopped`; one with any other failed file is `failed`. |
| `startedAt`, `finishedAt`, `durationMs` | Milliseconds since the Unix epoch, and the run time. |
| `inputBytes`, `outputBytes` | Sizes of what was converted, when known. |
| `error` | For a failed or stopped run: the error kind, its English sentence and the `fields` that the window's translated sentence needs. When `fields` is absent, the window shows the kind's title. |
| `options` | A short summary of the options that shaped the output, such as `codec` for Parquet or `mode: combined` for a combined PDF. |
| `verification` | The check the result passed: `counts`, `values`, `sample-exact` or `structural`, or `null` when the route has no check. A queue carries a level only when every finished file passed the same one. Read as `null` when absent. |

`failedCount`, `verification` and the `fields` of an `error` can be absent,
because an older version of Iqleb may have written the entry. `fields` is also
left out when the error has none.

A run whose check found a difference after the file was published
(`verify-mismatch` or `verify-read-failed` with a `publishedPath` field) is
stored as `failed`, and its `outputs` holds the kept file. A queue lists the
kept file of each such row after the files that finished.

A command that was refused before it started writes no entry:

| Error kind | Cause |
|---|---|
| `conversion-running` | A second conversion while one runs |
| `operation-in-progress` | A repeated operation identifier |
| `invalid-operation` | An invalid identifier |

## Bounds and safety

### Limits

- The file holds at most 500 entries. Appending the 501st drops the oldest.
- At most 500 entries are read, and at most 50 input and 50 output paths of each,
  whatever the file holds.
- A file over 64 MiB is not read at all and is moved aside like a damaged one.

### Writing

- Every write goes to a staging file in the same directory and is renamed over
  `history.json`, the same routine `settings.json` uses. A crash leaves either the
  old file or the new one.
- Every read and every write holds the `history.json.lock` file lock and uses the
  same kind of in-process queue as `settings.json`, so two windows that append at
  once both land.
- `load_history`, `clear_history`, `remove_history_entries` and the append after a
  conversion run on the blocking thread pool, so a slow drive or a held file lock
  never freezes the window.

### Damaged file

A file that is not a JSON object with a `schemaVersion` is moved aside as
`history.json.corrupt`, then `.corrupt.1` up to `.corrupt.7`, and then the oldest
is reused, so that future writes recover cleanly. So is a version 1 file whose
`entries` is not a list.

`load_history` also answers `app-file-failed` when it moves a damaged or
oversized file aside, so the window alerts the user instead of silently starting
empty. A single entry that does not parse is skipped and the rest are kept.

### Newer schema

A file whose `schemaVersion` is anything but a whole number up to this version's
is read and never written: nothing is appended, Clear leaves it alone and it is
never moved aside, so a newer Iqleb finds its file as it left it. This holds
whatever the rest of the file looks like, as long as it is valid JSON within the
size limit. When its `entries` is missing or is not a list, the list shows empty.

### A file the system refuses

Loading, clearing or removing entries answers one of these errors:

- `app-file-failed`, with the path and the system's own text, when the file cannot
  be read or saved.
- `app-file-locked`, when another window keeps the lock for the 5 seconds that a
  caller waits.

A load of the history never reads the file without the lock. This differs from
[`settings.json`](desktop-settings-file.md#one-writer-at-a-time-across-processes),
where a read that cannot get the lock goes on without it and only a save fails.

The window shows `load_history` failures explicitly. It discards stale
out-of-order reloads, so an older slow read never overwrites a newer one.

A record that cannot be added after a conversion is written to standard error
alone: the conversion itself succeeded.

## Commands and the event

| Name | Kind | What it does |
|---|---|---|
| `load_history` | command | Returns the entries, newest first, after the checks under [What the window may reopen](#what-the-window-may-reopen). |
| `clear_history` | command | Empties the list. Returns `false` when the file belongs to a newer version and was left alone. |
| `remove_history_entries` | command | Takes `ids` and deletes the entries with those ids, keeping the order of the rest. Ids it does not find are ignored, and the file is not rewritten when none matched. Returns `false` when the file belongs to a newer version and was left alone. It deletes no file, only entries of `history.json`: sources and results stay on disk. |
| `history-changed` | event | Sent after an entry is appended, after a clear and once after each `remove_history_entries`. The window answers by calling `load_history`. |

## What the window may reopen

`load_history` does not hand stored paths to the window unchecked.

### Input paths

An input path is kept in the entry only if it still names a regular file or an
`.rtfd` document, which is a folder. A path that is missing, or that now names any
other folder or anything else, is dropped from the entry before it is sent. The
entry keeps its `name`.

The backend remembers, for the session, the paths of a type Iqleb reads, by
canonical path and as stored. This set of known inputs holds:

- each input path kept by `load_history`
- each input of `inspect_file`, once it has passed the regular-file check
- each input given to a convert command

`open_source_path` and `reveal_source_path` accept only known inputs.
`choose_app_for_path` accepts a known input or a known output. Open with
therefore works for the source of a row from an earlier session, and for nothing
the window did not already open or write. See
[Opening a source file](desktop-ipc/app-history-and-files.md#opening-a-source-file).
Convert and inspect commands are not limited to the set: they take any path the
window sends.

### Output paths

Each stored output is recorded as a known output, unless it names a folder, so
Open and Show in folder work for a row from an earlier session. A stored output
that no longer exists answers `output-missing`, as an output of the current
session would.

### Trust in the file

`history.json` is a file in the user's own profile, so it carries the trust of
that user account and no more: anyone who can edit it could already open any
of the user's files. Open hands the stored path to the system's default
handler, so an edited file can make a row's Open start a program or script
it names. The trust level is recorded in
[`SECURITY.md`](../../SECURITY.md#conversion-history).

## Privacy

Entries hold local paths and file names. Iqleb sends them nowhere, and no other
part of it reads the file. A backup or a Windows roaming profile can still copy
it.

- "Clear the conversions list" in the Settings panel empties the list. Deleting
  `history.json` does the same.
- "Remove from the list" in a conversion's More menu deletes that conversion's
  entries alone.

Neither touches the source or the converted files.

## One conversion at a time

The backend runs one conversion at a time. A convert command sent while
another runs is refused with the error kind `conversion-running`, and nothing
is written: no output and no history entry. In the window, Convert on another
open conversion is disabled and says "Wait for {name} to finish".

## Implementation

The history file is written by `src-tauri/src/history.rs`. Known inputs are
`KnownInputs` in `src-tauri/src/known_inputs.rs`, and known outputs are
`KnownOutputs` in `src-tauri/src/known_outputs.rs`.
