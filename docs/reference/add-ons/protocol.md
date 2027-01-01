# Add-on protocol 1

The core starts the add-on's executable for one job, talks to it over standard
input and output, and ends it. One process serves one job.

## Framing

- A message is one JSON object in UTF-8 on one line that ends with a line feed.
  A line has at most 65,536 bytes, line feed included. There is no byte order
  mark and no empty line. The outermost object is nesting level 1, and 64 levels
  are the most. A carriage return before the line feed is white space. Output that
  ends without a line feed is a violation.
- The key `type` names the message. Unknown keys are ignored. The rules of the
  [manifest](manifest.md#file) for repeated keys, whole numbers, `null`,
  surrogates and the range of numbers hold here too.
- File contents never travel through the pipes.
- Standard error is free text and always a pipe to the core. The core reads it
  to the end, keeps at most its last 65,536 bytes,
  [cleaned](manifest.md#untrusted-text), and does not show it to the user.

## What the add-on is given

- The input, read-only and seekable. On Linux it is descriptor 3, and the
  message names it as `handle`. The core opens the file a second time for its own
  use, because a descriptor's position is shared. Windows has no rule for
  the input yet: no add-on starts there or on macOS.
- The working folder, a private empty staging folder. The add-on can create files
  there. It cannot remove or rename one, or create a folder or a link.
- Its own folder: the files the manifest lists, read-only.
- On Linux, for an executable that needs the dynamic loader: the system's library
  folders, read-only.
- The environment variables `LANG=C.UTF-8` and `MALLOC_ARENA_MAX=2` on Linux. Nothing else
  is passed on, and the command line has no arguments.
- Threads: 128 always work, and a process never gets to 256. Starting one more
  fails with `EAGAIN` on Linux. The add-on cannot start a program, itself included.

Everything else is refused: the network with loopback, other files, other
processes, devices. A refused call fails with an error; it does not end the
add-on. The exception is a system call through the 32-bit or x32 entry of Linux,
which ends it.

## Order

```text
core    hello
add-on  hello
core    convert, or inspect
add-on  progress, note                      any number, within the limits
add-on  run          core  ran              only with a declared program
add-on  done, or inspected, or error        exactly one, the last message
```

- The core sends `hello` at once and waits up to 10 seconds for the answer.
- While a `run` is open, the add-on may send only `progress` and `note`.
- `done` ends a `convert` job and `inspected` ends an `inspect` job. `error` ends
  both.
- After its last message the add-on must send nothing more, close its output and
  exit with status 0 within 2 seconds. After `error`, the status is not looked at.
- The core closes the add-on's standard input after the last message, or when it
  ends the job.
- When the user cancels, the job has the same result as any canceled conversion.
  What the add-on sends afterward changes nothing.

## Messages from the core

### `hello` from the core

| Key | Type |
|---|---|
| `protocol` | The versions the core speaks, `[1]` |
| `core` | The version of Iqleb, text |
| `features` | Feature names, empty in protocol 1 |

### `convert`

| Key | Type |
|---|---|
| `job` | Whole number |
| `input` | Object: `handle` (whole number), `format` (format name), `size` (bytes). With a declared program also `path`, a text to put in the arguments of `run`. On Linux it is `/proc/self/fd/3` |
| `output` | Object: `directory` (`"."`, the working folder), `name` (exact file name to create), `format` (format name) |
| `options` | Object from option name to value. Only options the route lists |
| `limits` | Object: `wallSeconds`, `stallSeconds`, `memoryBytes`, `outputBytes`, `runs`, all whole numbers |

The only option in protocol 1 is `quality`, a whole number from 1 to 100, for a
lossy image output.

### `inspect`

`job`, `input` and `limits` as above. The add-on creates no file.

### `ran`

| Key | Type |
|---|---|
| `run` | The number of the `run` it answers, from 1 |
| `exit` | Exit status, or `null` when the program did not exit by itself |
| `output`, `errors` | The last 8,192 bytes of each output stream as text. Bytes that are not UTF-8 are replaced, and control characters other than a tab and a line feed become a space |

### `cancel`

No other key. Stop, also while you work: read standard input in a thread of its
own. The core reads no further message and ends the process 2
seconds later, or as soon as it exits.

### A line you cannot read

Iqleb sends no such line. If one arrives all the same, because it is not JSON or
is longer than you accept, end at once. Do not guess what it meant.

## Messages from the add-on

### `hello` from the add-on

| Key | Type |
|---|---|
| `protocol` | The highest version both sides speak, `1` |
| `id`, `version` | Exactly as in the manifest |
| `features` | Array of texts. Optional. Names the core did not offer are ignored |

### `progress`

`fraction`, a number. The core clamps it to 0 to 1 and never shows a lower value
than before. A number outside the range of a 64-bit float is malformed.

### `note`

| Key | Type |
|---|---|
| `code` | One of the codes below |
| `text` | Optional text, cut after 500 characters |

A note tells the user that the result differs from the input. The codes are
`animation-dropped`, `bit-depth-reduced`, `channels-mixed`,
`color-profile-dropped`, `lossy-encode`, `metadata-dropped`, `resampled`,
`stream-dropped`, `tags-dropped`, `transparency-flattened` and `other`. At most
64 notes per job.

### `run`

`args`, an array of up to 256 texts: the literal arguments for the declared
program. At most 8 per job. No text may contain a zero character. The core starts
the program; no shell is involved. An argument that is a path must be a plain file
name in the working folder or exactly the `path` of the input. The core refuses
any other argument that contains `/` or `\`, and one that is `..`.

This check finds mistakes early. It is not what protects the user: many programs
read paths from an option, a list file or an expression. What protects the user is
that the program runs in the same sandbox as the add-on, sees the same files and
cannot start another program. The add-on can put a settings file in the working
folder that the program then reads; what the program does with it stays inside the
same sandbox.

### `done`

No other key. The message itself proves nothing. When the process has ended, and
not before, the core looks for the one file it named, without following a link,
and checks it. A file with a second name (a hard link) is refused. A cancel that
arrives before the process has ended still cancels the job.

### `inspected`

| Key | Type |
|---|---|
| `container` | Text of 1 to 80 characters, not blank after [cleaning](manifest.md#untrusted-text) |
| `streams` | Up to 64 objects |

Each stream has `kind` (`image`, `audio`, `video` or `other`) and optionally
`codec` (text of 1 to 80 characters) and the whole numbers `width`, `height`,
`channels`, `sampleRate` and `durationMs`, each at most 4,294,967,295.

### `error`

| Key | Type |
|---|---|
| `code` | One of the codes below |
| `text` | Optional text, cut after 500 characters |

| Code | Meaning |
|---|---|
| `invalid-data` | The input is damaged |
| `unsupported-content` | The input is valid and the add-on cannot convert it |
| `needs-memory` | The job needs more memory than the limit |
| `limit-exceeded` | The job is over a limit the add-on keeps itself |
| `program-missing-feature` | The user's program lacks what the job needs |
| `internal` | Any other failure |

The text of a note or an error is shown with the add-on's name and id in front. A longer
text is cut to 500 characters. Every text of a message is
[cleaned](manifest.md#untrusted-text) before it is shown.

## Limits

| Limit | Value | When it is passed |
|---|---|---|
| Answer to `hello` | 10 seconds | `addon-timeout` |
| Whole job | 2 minutes for an image, 30 minutes for audio and video | `addon-timeout` |
| No message and no growth of the output | 120 seconds, not counted while a program runs and writes | `addon-timeout` |
| Exit after the last message | 2 seconds | `addon-timeout` |
| Processor time | The time of the whole job on every processor | `addon-timeout` |
| Memory | Stated in `limits`; add-on and program together | An allocation fails; the add-on should send `needs-memory`. If it ends instead: `addon-crashed` |
| Files in the working folder | 64, or none for `inspect`, and together the output bytes stated in `limits` | `addon-output-rejected` |
| Threads | 128 per process, and never 256 | Starting the next one fails; the job goes on |
| Line | 65,536 bytes | `addon-protocol` |
| Messages from the add-on, `hello` and the last one included | 10,000 | `addon-protocol` |
| Notes, runs | 64, 8 | `addon-protocol` |

The report names the limit that ended a job, except memory: an add-on that ends for
lack of memory is reported as one that ended without a last message.

## Codes of the core

The core reports these itself. An add-on that sends one breaks the protocol.
When Iqleb cannot read the input or make the working folder, the job ends with
Iqleb's ordinary `io` or `write-failed`, and no add-on starts.

| Code | Meaning |
|---|---|
| `missing-addon` | Only an add-on converts this, and none that Iqleb can use is installed, or add-on support is off |
| `addon-disabled` | The add-on is installed and not enabled |
| `addon-changed` | A file is not the one the user enabled |
| `addon-incompatible` | The enabled add-on has no executable for this computer |
| `addon-crashed` | The process ended without a last message, or with a status other than 0 after `done` or `inspected` |
| `addon-timeout` | A time limit ended the job |
| `addon-protocol` | A violation from the list below |
| `addon-output-rejected` | The output file is missing or did not pass Iqleb's own check |
| `program-missing` | The confirmed program is not there, or its version is not accepted |
| `sandbox-unavailable` | The operating system did not prove the sandbox. The add-on did not run |

## Violations

Each of these ends the process at once with `addon-protocol`. There is no second
chance, and nothing the add-on wrote is kept.

- A line that is too long, is not UTF-8, is empty or is not one JSON object, and
  output that ends inside a line.
- A message without `type`, with an unknown `type`, or with a type only the core
  sends.
- A missing key, a wrong type, or a value outside its bounds, except where this
  page says that a value is clamped, cut or ignored.
- A message out of order, or a second last message.
- An `id`, `version` or protocol version in `hello` that is not the expected one.
- `run` without a declared program, a ninth `run`, or a refused argument.
- An unknown note or error code.
- One message or note too many.
