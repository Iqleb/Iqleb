# Convert and inspect with an add-on

An add-on converts only what Iqleb cannot. `iqleb formats` lists those routes
under "Needs an add-on" or, on a computer that can run add-ons, in a section of
the add-on once one is enabled. A route Iqleb converts itself never goes to an add-on.
[What an add-on can lift](../formats/unsupported-and-beta.md#what-an-add-on-can-lift)
has the full list.

```bash
iqleb convert photo.heic --to png
iqleb convert song.wav --to aac
iqleb inspect photo.heic
```

`--to aac` writes an `.m4a` file with AAC sound, and `--to mp3` an `.mp3` file.
Iqleb writes neither itself. Without `--to` or `-o`, `.heic` becomes PNG and
`.aac` becomes WAV. A batch may mix files for an add-on with others.

Add-ons work only on Linux, on x86-64, with kernel 6.2 or later. Everywhere else
no add-on is started: the conversion is refused with `sandbox-unavailable`, or
earlier with one of the other [kinds](#what-can-go-wrong).

## Options

An add-on's conversion takes `--to`, `-o`, `--output-dir`, `--source-root`, `--jobs`,
`--fail-on-loss`, `--overwrite`, `--skip-existing`, `--dry-run`, `--json` and
`--quality`, which only the JPEG and WebP routes use. An add-on that does not
list `quality` for its route does not get it. Any other option is
refused instead of being ignored. An add-on route takes a named file: it does
not read standard input, write standard output, or work with `--combine` or
`all`.

`--dry-run` names the add-on and does not start it.

## What Iqleb checks

What an add-on writes is treated as a file from a stranger:

1. The add-on writes into a private folder. Only one regular file with the name
   Iqleb chose counts. A link, a second name for the file, a folder or a file
   that is over the limit is refused.
2. Iqleb copies the file to a temporary file next to the destination and reads
   the copy. The add-on has ended by then.
3. The copy must be in the format of the route. Iqleb decodes a PNG, JPEG, BMP,
   TIFF, WebP, WAV, AIFF, FLAC or MP3 file with its own reader and the limits of
   that reader:
   - A picture file must hold exactly one image and no animation.
   - Sound must not be empty, damaged or shorter than it says.
   - The file must start like its format, state its true length and end where the
     format ends, with nothing after it.
   - A TIFF file does not say where it ends, so every byte must belong to one of
     its parts. Only up to three zero bytes that bring the next part, or the end of
     the file, to an even place may be left over. A TIFF file that keeps its colors
     in separate planes is refused.
4. Iqleb has no decoder for AAC. In an M4A file it checks the structure: known
   boxes only, each once except empty free space, one track, AAC with its decoder settings, no data in
   another file, and packets that fill the sound data without a gap or overlap.
5. Only then does the file get its name, in one step and with the usual rules
   for an existing file. After a refusal nothing is left, and an existing file
   is unchanged.

These checks do not say that the picture or the sound is right. They also do not
judge:

- text and tags inside the file, which can hold anything, as in every file;
- the checksums of text parts in a PNG file, or spare bytes behind the pixels
  inside a part of a PNG or TIFF file;
- a JPEG picture that stops early and is closed properly, which shows a flat area;
- whether AAC sound can be decoded, and the length an M4A file says it has.

| Limit | Images | Sound |
|---|---|---|
| Time for the add-on, and again for the checks | 2 minutes | 30 minutes |
| Output | 4 GiB | the limit of Iqleb's own audio routes |

The output is also limited to the free space on the disk, and the memory to the
share Iqleb gives each file of a batch, at most 4 GiB.

## An add-on that uses another program

Some add-ons use a program you installed yourself. You name it with
`iqleb addons enable <id> --program <path>`. The add-on cannot start it; Iqleb
does, in the same sandbox:

- Before each job Iqleb runs the program once, with the arguments that
  `iqleb addons show <id>` prints as "Version check", and reads the first line it prints. A version the add-on
  does not accept, no answer within 10 seconds, a failed start or a missing program is refused as
  `program-missing`.
- The program can open the input for reading, and it can write only into the
  private folder of the job. It gets no network and cannot start a program.
- The time and the memory of a job are for the add-on and the program together.
- The path you confirmed is fixed. The program's own updates do not need a new
  confirmation, so its SHA-256 is in the report and is not compared.

## The report

Before the first add-on starts, `convert` prints its name, id and version, such as
`Example (example-photo) 1.0.0`, and the path of the program when it uses one, to
standard error; with `--json` only the
report names it. The line for a converted
file ends with the add-on's name, id and version. With
`--json`, an entry has a `provider`:

```json
{
  "kind": "addon",
  "id": "example-photo",
  "name": "Example",
  "version": "1.0.0",
  "fingerprint": "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
  "protocol": 1,
  "sandbox": "landlock and seccomp",
  "deterministic": true,
  "program": null
}
```

`fingerprint` is the SHA-256 of the manifest, which holds the hash of every file
of the add-on. `deterministic` is the add-on's own claim. `program` is `null`, or
an object with the `name`, `path`, `version` and `sha256` of the program the
add-on used. The last two are `null` when the job failed before Iqleb had them. An entry that
failed has it too, when the add-on was chosen before the failure.

In a run in which an add-on takes part, the entries Iqleb converts itself have
`{ "kind": "built-in" }`. An entry without a `provider` in such a run never
reached a program: it was skipped or refused before one could start. In every other run there is no
`provider`, and it was Iqleb itself.

A loss the add-on reports is the note `addonLoss`, and `--fail-on-loss` refuses
it. Any other remark is `addonNote`.

`inspect --json` gives `schemaVersion`, `provider`, `container`, `streams` and
`notes`. These are the add-on's answers, cleaned and limited in length but not
checked against the file.

## What can go wrong

| `errorKind` | Meaning |
|---|---|
| `missing-addon` | No installed add-on that Iqleb can use converts this, or add-ons are off |
| `addon-disabled` | An installed add-on can convert this and is not enabled |
| `addon-changed` | The add-on's files are not the ones you enabled, the add-on you chose for this conversion is gone, or you enabled or chose another one while a batch was running |
| `addon-incompatible` | The enabled add-on has no program for this computer |
| `sandbox-unavailable` | The protection could not be proven, so the add-on was not started |
| `program-missing` | The program the add-on uses was not found, did not start, or has a version the add-on does not accept. Install that version and enable the add-on again with `--program` |
| `addon-crashed` | The add-on ended before it was done, or passed a limit of the system |
| `addon-timeout` | The add-on took too long |
| `addon-protocol` | The add-on broke a rule of the [protocol](protocol.md) |
| `addon-output-rejected` | The file did not pass the checks above |
| `addon-refused` | The add-on itself gave up. `errorFields.code` is its code |

`addon-refused` with the code `several` means that more than one enabled add-on
converts this. Choose one with `iqleb addons prefer`.
