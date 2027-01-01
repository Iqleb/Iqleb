# Write an add-on

An add-on is a program that converts one file. Any language works if it can make
one executable file. You do not need Iqleb's source, and you publish the add-on
yourself: Iqleb has no store and lists nobody's add-ons. An add-on runs only on
Linux on x86-64, with kernel 6.2 or later.

## The folder

```text
example-photo/          the name is the id
  addon.json            the manifest
  example-photo         your program
  LICENSE.txt
```

Write `addon.json` as the [manifest page](manifest.md) says. `files` holds the
SHA-256 of every file the add-on needs, so make it as the last step of your build:

```sh
sha256sum example-photo LICENSE.txt
```

On Linux the program must be an ELF file. Link it statically, or use only
libraries of the system or of your own folder.

## What the program does

1. Read one line from standard input: Iqleb's `hello`. Answer with yours.
2. Read the next line: `convert` or `inspect`.
3. Read the input from the open file whose number is `input.handle`. You cannot
   open it by its path.
4. Create the file `output.name` in the working folder. Send `progress` while you
   work, and a `note` for everything the output loses.
5. Send `done`, or `error` with the code that fits, and exit.

```text
core    {"type":"hello","protocol":[1],"core":"0.2.0","features":[]}
add-on  {"type":"hello","protocol":1,"id":"example-photo","version":"1.0.0"}
core    {"type":"convert","job":1,"input":{"handle":3,"format":"heic","size":48213}, ...}
add-on  {"type":"progress","fraction":0.4}
add-on  {"type":"note","code":"metadata-dropped","text":"GPS position"}
add-on  {"type":"done"}
```

[Protocol 1](protocol.md) has every message, limit and error code.

Things that go wrong most often:

- Output stays in a buffer. Flush standard output after every line.
- Nobody reads a cancel. Read standard input in a thread of its own and exit
  when `cancel` arrives.
- Other text goes to standard output. Every line there must be a message. Write anything
  else to standard error. `iqleb convert` and `iqleb addons check` do not print it.
- The add-on uses the network, another program or another file. These calls fail.
  Do not depend on them, not even for a font or a settings file outside your
  folder. A file of your own folder counts as another file until `files` lists
  it, and the folder cannot be listed.
- The input is damaged. Send `error` with `invalid-data`. Do not crash, and do not send
  `done` for half a picture.

### In Rust

The small crate `iqleb-addon-author`, in [`addon-author/`](../../../addon-author/README.md),
has the messages as types and the loop with the cancel in it. It is optional and not
published yet, so name it by its git path. Iqleb itself does not use it.

`iqleb-core`, the [library](../library.md), is something else: it puts Iqleb's engine
into another program. It has no plugin interface and an add-on does not need it.

## Test it

Put at least one input file for each conversion you declare into a folder, then:

```sh
iqleb addons on
iqleb addons check example-photo --samples samples
```

The add-on does not have to be enabled, but add-ons must be on. Name the program
your add-on uses with `--program <path>`. Every check prints `pass`, `warn` or
`FAIL`, and the exit status is 1 when one failed. `--json` prints
`schemaVersion`, `passed` and `checks`, an array of objects with `check`, `route`,
`sample`, `result` (`pass`, `warn` or `fail`) and `reason`.

| Check | What must happen |
|---|---|
| `manifest` | The manifest is valid, every file has its hash, and there is a program for this computer |
| `sandbox` | This computer can run add-ons |
| `samples` | Shown only when the samples cannot be read |
| `hello` | The add-on answers within 10 seconds |
| `convert` | Each sample converts, and Iqleb's own checks accept the output |
| `deterministic` | Two conversions give equal bytes. Only when the manifest says so |
| `inspect` | Each sample can be inspected. Only for a route with `inspect` |
| `damaged-input` | Noise is refused with an error code. Half a sample is refused, or converted into a file that Iqleb's own checks accept |
| `cancel-at-start`, `cancel-after-hello`, `cancel-while-working` | The add-on ends by itself within 2 seconds of a cancel. The last one cancels at your first `progress` or `note`, and is a warning when you send neither |
| `malformed-hello`, `oversized-hello`, `malformed-job` | The add-on ends when a line from Iqleb cannot be read |
| `little-memory` | With 32 MiB it converts or sends `needs-memory`. Anything else is a warning |

The checks after `inspect` use the first sample of each conversion. An output that
is too large, too many files, a wrong message or a job without progress fails
`convert`, with the reason.

A pass says that the add-on keeps the rules. It says nothing about whether it is
safe or its pictures are right, and Iqleb does not certify add-ons.

## Publish it

Users unpack your folder themselves and see your manifest before they enable it.
Any change to a file, also an update, has to be enabled again.
