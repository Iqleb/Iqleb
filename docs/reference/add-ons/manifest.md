# Add-on manifest, version 1

`addon.json` in the add-on's folder says what the add-on is. Iqleb reads it only
while add-on support is on.

## File

- One JSON object in UTF-8 without a byte order mark, at most 262,144 bytes and
  64 levels of nesting. The outermost object is level 1. The file and the folder
  are not links, and the folder's name on disk is exactly the `id`, letter case
  included.
- A key that appears twice in one object, at any depth and compared after
  unescaping, makes the manifest invalid. So do unpaired surrogates and a number
  outside the range of a 64-bit float.
- A whole number is written without a fraction and without an exponent. `null` is
  a wrong type, not an absent key.
- Unknown keys are ignored. A missing required key, a wrong type or a value
  outside its bounds makes the manifest invalid. An invalid add-on is listed with
  the reason and never runs.
- Text is measured in Unicode characters. See [Untrusted text](#untrusted-text).

## Untrusted text

Text from an add-on or a program is cleaned before it is shown anywhere, and also
in the reason a manifest is invalid. These characters become a space: control
characters, line and paragraph separators, and characters without a visible form
or that change the writing direction (`U+00AD`, `U+034F`, `U+061C`, `U+115F`,
`U+1160`, `U+17B4`, `U+17B5`, `U+180B` to `U+180F`, `U+200B` to `U+200F`,
`U+202A` to `U+202E`, `U+2060` to `U+206F`, `U+2800`, `U+3164`, `U+FE00` to
`U+FE0F`, `U+FEFF`, `U+FFA0`, `U+FFF0` to `U+FFFB`, `U+13430` to `U+1343F`,
`U+16FE4`, `U+1BCA0` to `U+1BCA3`, `U+1D159`, `U+1D173` to `U+1D17A`, `U+E0000`
to `U+E0FFF`). Then each run of white space becomes one space, so a text cannot
pad itself to look like another line. A text with nothing but white space after
that is an empty text. In JSON output the hidden characters of a path are
escaped, not replaced.

Cleaning cannot stop a name that only looks like another. Iqleb therefore
shows the `id` too: in `iqleb addons` and `iqleb formats`, and in the lines, notes
and failures of a conversion or an inspection, such as `Example (example-photo)`.

## Keys

| Key | Required | Type and bounds |
|---|---|---|
| `manifest` | yes | The number `1`. A higher whole number means "needs a newer Iqleb" and nothing else is read |
| `id` | yes | 3 to 40 characters of `a` to `z`, `0` to `9` and `-`, starting and ending with a letter or digit. Equal to the folder name. Not a reserved device name (`con`, `prn`, `aux`, `nul`, `com0` to `com9`, `lpt0` to `lpt9`) |
| `name`, `publisher` | yes | Text of 1 to 80 characters |
| `homepage` | no | Text of 1 to 200 characters. Shown, never opened |
| `version` | yes | Semantic version, `major.minor.patch` with an optional pre-release and build part, at most 64 characters |
| `protocol` | yes | 1 to 16 different whole numbers from 1 to 65,535. Without `1`, the add-on is listed as "needs a newer Iqleb" when every number is higher and "needs a newer add-on" when every number is lower, which cannot happen before protocol 2. Either is reported only when the rest of the manifest is valid |
| `executable` | yes | Object from platform to file name, at least one known platform. See [Platforms](#platforms) |
| `files` | yes | Object from file name to SHA-256, 1 to 256 entries. See [Files](#files) |
| `routes` | yes | 1 to 256 routes. See [Routes](#routes) |
| `licence` | yes | SPDX expression as text of 1 to 100 characters. Shown, not interpreted |
| `licenceFile` | yes | A file name listed in `files` |
| `patentNote` | yes | Text of 1 to 600 characters: the patent position the user takes on by using the add-on. Say so when none is known |
| `permissions` | yes | Object. See [Permissions](#permissions) |
| `deterministic` | yes | `true` if equal input, options, add-on and program give equal bytes |

## Platforms

The known platform keys are `linux-x86_64`, `linux-aarch64`, `windows-x86_64`,
`windows-aarch64`, `macos-x86_64` and `macos-aarch64`. The value is a file name
listed in `files`. Unknown platform keys are ignored. An add-on without the key
of the computer it is on is listed as not available there.

On Linux the file must be an ELF program. A script is refused when it is started,
because its interpreter would be a second program.

## Files

- A name is 1 to 100 characters of `A` to `Z`, `a` to `z`, `0` to `9`, `.`, `_`
  and `-`. It does not start or end with `.`, is not `addon.json`, and its part
  before the first `.` is not a reserved device name. There are no folders.
- Two names that differ only in the case of letters make the manifest invalid.
- The value is 64 hexadecimal digits in lower case.
- Every file the add-on runs or loads must be listed. A file that is not listed
  is ignored, and the add-on cannot read it.
- Each listed file must be a regular file, not a link. All of them together may
  have at most 536,870,912 bytes.

Enabling an add-on records these hashes and the hash of `addon.json`. Before
every start Iqleb hashes the files again. A difference disables the add-on with
`addon-changed`. This finds damage and updates. It is no defense against another
program that runs as the same user, which could change Iqleb too.

## Routes

| Key | Required | Type and bounds |
|---|---|---|
| `input` | yes | Format name: 1 to 32 characters of `a` to `z`, `0` to `9` and `-` |
| `output` | yes | Format name, the same bounds |
| `options` | no | Up to 16 different option names the add-on honors on this route, 1 to 32 characters of `a` to `z`, `0` to `9` and `-` |
| `inspect` | no | `true` if the add-on answers `inspect` for this input. Default `false` |

- A route names formats of Iqleb's format list. Iqleb decides which routes an
  add-on may provide; `iqleb formats` lists them.
- Only the routes Iqleb allows are used. Any other route is listed as not used: one
  Iqleb converts itself, one it does not allow, or one with a format it does not
  know. An add-on can never take over a conversion of Iqleb's own, and one
  manifest can serve an older and a newer Iqleb.
- The same pair of `input` and `output` twice makes the manifest invalid.
- An option name Iqleb does not define for the route is ignored and never sent.

## Permissions

| Key | Required | Type and bounds |
|---|---|---|
| `network` | yes | `false`. `true` makes the manifest invalid: no add-on ever gets the network |
| `program` | no | Object, only for an add-on that needs a program the user installed |

`program` has these keys:

| Key | Required | Type and bounds |
|---|---|---|
| `name` | yes | Text of 1 to 80 characters |
| `purpose` | yes | Text of 1 to 200 characters |
| `versionArgs` | yes | 1 to 8 arguments of 1 to 100 characters that make the program print its version. No zero character |
| `minVersion` | yes | Two or three whole numbers joined by `.`, each at most 999,999, without leading zeros. A missing third number is 0 |
| `belowVersion` | no | The same form, higher than `minVersion`: the first version that is not accepted |

The program is shown to the user, with `versionArgs`, before they confirm it. It
always runs in the same sandbox as the add-on, also when it is only asked for its
version. A `.bat` or `.cmd` file is refused on every system, because the command
interpreter of Windows reads arguments a second time.

An unknown key inside `permissions` or `program` makes the manifest invalid. It is the one
place where an unknown key is not ignored: an add-on that asks for something
Iqleb does not know must not run as if it had not asked.

## Example

```json
{
  "manifest": 1,
  "id": "example-photo",
  "name": "Example photo reader",
  "publisher": "Example",
  "version": "1.0.0",
  "protocol": [1],
  "executable": { "linux-x86_64": "example-photo" },
  "files": {
    "example-photo": "0000000000000000000000000000000000000000000000000000000000000000",
    "LICENSE.txt": "1111111111111111111111111111111111111111111111111111111111111111"
  },
  "routes": [{ "input": "heic", "output": "png", "inspect": true }],
  "licence": "MIT",
  "licenceFile": "LICENSE.txt",
  "patentNote": "None known.",
  "permissions": { "network": false },
  "deterministic": true
}
```
