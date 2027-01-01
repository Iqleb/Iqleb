# Install and manage add-ons

Iqleb never downloads, updates or installs an add-on. You get it yourself and
unpack it into a folder of its own. Iqleb looks in one place and nowhere else:

| System | Folder |
|---|---|
| Linux | `$XDG_DATA_HOME/iqleb/addons/<id>/`, or `~/.local/share/iqleb/addons/<id>/` when the variable is not set or is not a full path |
| Windows | `%LOCALAPPDATA%\Iqleb\addons\<id>\` |
| macOS | `~/Library/Application Support/Iqleb/addons/<id>/` |

An add-on runs only on Linux on x86-64, with kernel 6.2 or later. On macOS,
Windows and other systems you can install and enable one, but Iqleb starts none
and refuses the conversion with `sandbox-unavailable`:

- On macOS, the only way to lock in a program that Iqleb starts is one Apple
  marks as deprecated and does not support for others. Iqleb does not rely on it.
- On Windows, the protection is not built yet.

`iqleb addons on`, `enable` and `list` say so. There is no setting that starts an
add-on without the protection.

`<id>` is the name the add-on's [manifest](manifest.md) gives.

## Commands

| Command | Effect |
|---|---|
| `iqleb addons on`, `off` | Turns add-on support on or off. It is off after installation. While it is off, Iqleb reads no file of an add-on |
| `iqleb addons list [--json]` | One line per folder, with its state |
| `iqleb addons show <id> [--json]` | Everything the add-on says about itself |
| `iqleb addons enable <id> [--program <path>]` | Shows what `show` prints, asks, and records the hash of the manifest and of every file it lists. `--program` is the full path of the program the add-on uses, if it uses one. Iqleb never searches for it, and refuses a program inside the add-ons folder |
| `iqleb addons check <folder> --samples <folder> [--program <path>] [--json]` | For authors: runs the add-on on sample files and tests how it behaves. See the [author guide](author-guide.md#test-it) |
| `iqleb addons disable <id>` | Stops using the add-on and keeps its files |
| `iqleb addons remove <id>` | Asks, then disables the add-on and deletes its folder |
| `iqleb addons prefer <id> <route>` | Chooses the add-on for a conversion, such as `heic:png`, that several enabled add-ons can do. Until you choose, that conversion is refused |

`enable` and `remove` go on only when the answer is the word `yes`. Any other
answer, or none, changes nothing and gives exit status 1. The questions go to
standard error.

## States

| State | Meaning |
|---|---|
| `detected` | It can be enabled |
| `enabled` | It is in use |
| `changed` | A file changed after you enabled it. It is not used until you enable it again, also when the old file comes back |
| `not-for-this-computer` | It has no program for this system and processor |
| `needs-newer-iqleb`, `needs-newer-addon` | The two share no version of the protocol, or the manifest is newer than this Iqleb |
| `invalid` | It cannot be used. The reason follows |

A folder is also invalid when its name is not an id, when it or a file it lists
is a link, or, on Linux and macOS, when every user of the computer can change
it. `remove` refuses a folder whose name is not an id; delete it yourself. When
the system does not let Iqleb delete the folder, the add-on is still disabled and
the message says what is left to delete.

## JSON

`list --json` gives `schemaVersion` (`1`), `on`, `unavailable` (why no add-on can
run on this computer, or `null`), `folder` and `addons`, an array that is empty
while add-ons are off. `show --json` gives one entry of it.

| Key | Type |
|---|---|
| `id`, `status` | Text. The state above |
| `reason` | Text or `null` |

An entry whose manifest can be read also has:

| Key | Type |
|---|---|
| `name`, `version`, `publisher`, `licence`, `patentNote` | Text |
| `homepage` | Text or `null` |
| `network` | Always `false` |
| `program` | `null`, or an object with `name`, `purpose`, `versionArgs` and `path`, the path you confirmed or `null` |
| `routes` | The conversions Iqleb lets it do, such as `heic:png` |
| `unusedRoutes` | The conversions it offers and Iqleb does not use |
| `preferredFor` | The conversions you chose it for |
| `sha256` | The hash of its manifest, which holds the hash of every file |

Text from an add-on is shown with control and invisible characters replaced. A
long text continues on lines that start with spaces, so it cannot look like a line
of Iqleb's own. If the add-on you chose for a conversion is gone or changed, the
conversion is refused as `addon-changed`. Iqleb never takes another add-on in its
place. To go on, choose another one with `prefer`. `disable` and `remove` also
clear the choices of the add-on they name.

## What Iqleb records

`addons.lock.json` stands next to the `addons` folder and only you can read it
on Linux and macOS. It holds the switch, the enabled add-ons with their hashes,
the program paths and your choices. Iqleb checks the hashes again before each
use. Several windows and commands can change the file at once: each waits up to 10
seconds for the others, with `addons.lock` as the guard.

If the file is damaged, or a newer Iqleb wrote it, no add-on is used and Iqleb does
not overwrite it. Delete it to start again with add-ons off.
