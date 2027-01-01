# Add-on reference

An add-on is a separate program that a user installs and enables. Iqleb starts
it in a sandbox and talks to it over standard input and output. The design and
its reasons are in the
[add-on system decision](../../architecture/decisions/add-on-system.md).

Iqleb contains no add-on, offers none for download and recommends none.

## Use an add-on

1. `iqleb addons on` turns add-on support on.
2. Unpack the add-on into a folder with its id, in the
   [add-ons folder](manage.md).
3. `iqleb addons enable <id>` shows what it says about itself and asks.
4. `iqleb convert photo.heic --to png` uses it.

| | Linux, x86-64, kernel 6.2 or later | Other Linux | macOS | Windows |
|---|---|---|---|---|
| Install, list, enable, remove (command line) | yes | yes | yes | yes, run on Windows 11 |
| Convert, inspect, `iqleb addons check` | yes | refused: `sandbox-unavailable` | refused: `sandbox-unavailable` | refused: `sandbox-unavailable` |
| Desktop app, file-manager menus, installer option | not built | not built | not built | not built |

## Pages

| Page | Scope |
|---|---|
| [`manifest.md`](manifest.md) | Every key of `addon.json`, its bounds, and what makes a manifest invalid. |
| [`manage.md`](manage.md) | How to install and manage add-ons: the folder, the switch, the commands of `iqleb addons`, and what Iqleb records. |
| [`convert.md`](convert.md) | How Iqleb converts and inspects with an add-on: which files go to an add-on, what Iqleb checks before it keeps the output, and what the report says. |
| [`author-guide.md`](author-guide.md) | How to write an add-on: a first add-on step by step, and `iqleb addons check`, which tests it. |
| [`protocol.md`](protocol.md) | Protocol 1: framing, messages, order, limits, error codes and what the core does on each violation. |
| [`vectors/manifests.json`](vectors/manifests.json) | Test vectors for the manifest reader. |
| [`vectors/sessions.json`](vectors/sessions.json) | Test vectors for the message reader and the order of messages. |
| [`vectors/core-messages.json`](vectors/core-messages.json) | Test vectors for the messages an add-on receives. |

The words "must" and "must not" are requirements. "The core" is Iqleb.

## Stability

Manifest version 1 and protocol 1 are a preview. They may
change in a minor release, with a release note. From the release that declares
protocol 1 stable, the core supports each protocol version for at least 12
months after the release that introduces its successor, and never removes one in
a patch release.

Inside one version, change is additive only. Both sides ignore keys they do not
know. A new message is sent only when both `hello` messages list its feature.

## Test vectors

Each file holds one JSON object with a `cases` array. A reader of what a file
describes should pass every case.

### `manifests.json`

`base` is a valid manifest. A case starts from it, removes
the JSON pointers in `remove`, sets those in `set`, and is read as if it stood
in the folder `folder` (default: the `id` of `base`). A case with `text` or
`hex` is read from that text or those bytes instead; with `padTo`, spaces are added
at the end up to that many bytes. `expect` is `valid`, `invalid`, `needs-newer-iqleb` or
`needs-newer-addon`. For `invalid`, `key` is the key the reader must name: a key of
the outermost object, or a dotted path inside `permissions`. A fault inside a
file, a platform or a route names `files`, `executable` or `routes`. `key` is
absent when the text is refused before its keys are looked at: it is not JSON, is
not an object, or has a key twice.

### `sessions.json`

A case is one job seen from the core. `job` is `convert` or
`inspect` (default `convert`) and `program` says whether the manifest declares a
program (default `false`). Vectors use Linux, where the input's `path` is
`/proc/self/fd/3`. Each entry of `steps` is one of:

| Key | Meaning |
|---|---|
| `core` | The core must send a message of this type now |
| `addon` | The add-on sends this object as one line |
| `text` | The add-on sends this text as one line |
| `hex` | The add-on sends these bytes as one line |
| `unfinished` | The add-on sends this text without a line feed |
| `length` | The add-on sends one valid `progress` line of this many bytes, line feed included |
| `end` | The add-on closes its output and exits with this status |

`times` repeats a step. `expect` is the result of the job: `done`, `inspected`,
an error code the add-on sent, or a code of the core. After the step that decides
the result, no later step is read.

### `core-messages.json`

`base` holds one message of each type the core sends. A
case takes the one that `message` names, removes the JSON pointers in `remove`
and sets those in `set`, or it is the line `text` instead. `expect` is `valid` or
`invalid`. Iqleb sends no invalid one; an add-on that receives one
[ends at once](protocol.md#a-line-you-cannot-read).
