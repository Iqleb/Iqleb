# Desktop settings file

The desktop app keeps its preferences in `settings.json` in the app config
folder: `%APPDATA%\com.iqleb.desktop\` on Windows,
`$XDG_CONFIG_HOME/com.iqleb.desktop/` or `~/.config/com.iqleb.desktop/` on Linux,
and `~/Library/Application Support/com.iqleb.desktop/` on macOS. This page says how the file
is read, saved and recovered, and what its keys mean. Tests pin the behavior
described here.

## Where the file lives

When the environment variable `IQLEB_CONFIG_DIR` names an absolute path to an
existing folder, `settings.json`, its lock file, its staging files and its kept
copies live in that folder instead of the app config folder. The automated
desktop tests use it to give each run its own settings.

A value that is empty, relative, missing on disk or a file is ignored, and the
app config folder is used. The variable is read each time the path is needed.
Iqleb never creates the folder it names and never writes the variable.

## One writer at a time, across processes

Every read and every read-modify-write takes an exclusive advisory lock on
`settings.json.lock`, next to the settings file. The open file holds the lock,
so the operating system releases it when the process exits or is killed. A lock
left behind by a crash therefore cannot block a later launch, and the lock file
itself is never deleted or checked for age. Two app windows, which are two
processes on Linux, take turns to save, and the keys of both survive.

Within one process, the callers of one settings file take the lock in arrival
order: each joins a queue before it polls the file lock. A window that saves
again straight after releasing the lock cannot starve a caller that already
waits. Other processes still poll the file lock.

A caller waits in the queue and polls the file lock, every 2 ms, for 5 seconds
in total. A caller that gives up leaves the queue and never blocks the ones
behind it. What happens then:

- A save fails with `app-file-locked`, whose `file` field names the settings
  file.
- A read reads the file without the lock and keeps nothing aside.

A folder, lock file or write that the system refuses is `app-file-failed`, with
the path and the system's own text.

## File held by another program

On Windows, a virus scanner or a backup tool can hold the file open for a
moment, and a read or a rename then fails with error 32 or 33. Iqleb retries
each of these operations every 2 ms for 1 second:

- the read
- the rename of a save
- the rename of a damaged file

The rename of a save also retries error 5, which Windows returns while the file
it replaces is open. A read-only file returns error 5 too, so a save over one
fails after 1 second instead of at once.

Any other error, and a hold that lasts longer, counts. An unreadable file is
then treated as damaged, and a failed rename fails the save and leaves the file
as it was.

The history file uses the same retry. Other systems do not retry.

## Damaged file

A missing or zero-byte `settings.json` is a first run: defaults, nothing kept.
A file that cannot be read, is not valid JSON, or holds a JSON value that is not
an object is damaged.

Under the lock, the damaged file is renamed to the first free name of
`settings.json.corrupt`, `settings.json.corrupt.1`, ...,
`settings.json.corrupt.7`. When all eight exist, the one with the oldest
modification time is replaced. Defaults are used and the next save writes a new
file, so a save never touches a kept copy. One line on standard error names both
paths. If the rename fails, a save fails and a load answers `null`; the damaged
file stays where it is.

The process also remembers the path of the kept copy. The next `load_settings`
call adds it to the returned object under `settingsKeptAside` and forgets it, so
the window shows one note per launch that names the copy, with a Dismiss button,
in the [status line](../design/layout-and-screens/shell-and-frame.md#settings-notices-in-the-status-line).
A field of that name saved in `settings.json` is dropped from the result. A clean
first run or a valid file adds nothing.

## Unread file

A file that can be neither read nor moved aside is not a first run.
`load_settings` then answers `null`, not an object. So does a load that cannot
get the lock and finds the file unreadable or damaged.

The window then shows defaults and saves no full settings until a load answers
with an object:

- Each change made after a `null` answer loads again. A setting changed in the
  meantime keeps its new value and every other one takes the stored value. Only
  then are they saved.
- A change made before the first answer has the same effect: if that answer is
  `null`, the window loads once more by itself.
- A shortcut reset or a remembered route removed in the meantime stays removed.
- A preset saved in the meantime under the name of a stored one is kept beside it
  as `Name (2)`.

While the file stays unread, nothing is written over it. After each change made
in that state the window asks for a save without any setting. The host either refuses it with
the reason, which the status line shows, or writes the stored file back as it is.

An answer that the window cannot apply saves nothing and is not read again,
because the same answer would fail in the same way. The saves of one key,
described below, do not wait, because they merge into the stored file.

## Staging files

A save writes `settings.json.<pid>.tmp`, syncs it and renames it over
`settings.json`. Before each write, under the lock, every regular file named
`settings.json.<digits>.tmp` is removed, which clears the leftover of a process
killed mid-save. Nothing else is removed: not `.corrupt` copies, the lock file, a
directory, or a name that only resembles the pattern.

## A save that fails

Each `save_settings` patch holds the changed keys, and the host leaves the other
keys as they are. The window keeps a patch until the host has stored it and sends
it along with the next one, so a change that was refused is not lost when
something else is saved. Until then the
[status line](../design/layout-and-screens/shell-and-frame.md#settings-notices-in-the-status-line) says
that the settings couldn't be saved.

## Saving keys

| Key | Value |
|---|---|
| `saveTo` | The folder new files go to. `null` or absent means next to the original. |
| `ifExists` | `"number"` or `"replace"`. |
| `recentFolders` | Up to five folders the user chose, newest first. |

A file without these keys loads as next to the original, add a number, and no
recent folders.

`load_settings` records the stored folders as known for the session, and
`save_settings` drops a folder the user did not choose through the folder dialog.
See [Saving](desktop-ipc/app-history-and-files.md#saving).

## Last seen version key

`lastSeenVersion` is the highest Iqleb version that has run with this file. It
decides whether the
[What's New banner](../design/components-dialogs-and-menus/start-settings-and-help.md#whats-new-banner)
is shown.

- Versions compare as major.minor.patch, and a suffix after them is ignored.
- The window writes the installed version when the stored one is lower, absent or
  not a version, and never lowers it.
- When the banner is due, the window writes only once the banner is shown.
- An absent or unparsable value shows no banner.
- A file that is [not read](#unread-file) writes nothing.

## Column types key

`columnTypesDefault` is `"byTarget"`, `"guessed"` or `"text"`. It decides
whether a delimited text file opens with "Read every column as text" on; the
rule is in
[the data table](../design/components-data-and-previews/data-table-and-outline.md#data-table).
A table cut by a column layout is text whatever this key says. An absent or
unknown value loads as `"byTarget"`, except for the migration below.

The boolean `allStringsDefault` is the older form of this setting. On load, a
file that has no valid `columnTypesDefault` is migrated:
`allStringsDefault: true` becomes `"text"`, and anything else becomes
`"byTarget"`. Every save of the full settings writes both keys, with
`allStringsDefault` equal to `columnTypesDefault === "text"`, so an older build
that reads the file keeps a user's choice of Text.

A [saved preset](#presets) for a target that a CSV file can be converted to, CSV
included, carries the same pair. A preset that holds only
`allStringsDefault` keeps its meaning: `true` as `"text"` and `false` as
`"guessed"`.

## Conversion option keys

These keys hold the options last chosen in the window. An absent value, or one of
the wrong type, loads as the default. A number outside its range is moved to the
nearest limit, except for the audio keys, where a value that is not listed loads
as `null`.

| Key | Value | Default |
|---|---|---|
| `codec` | `"snappy"`, `"zstd"`, `"gzip"`, `"lz4"` or `"none"` | `"snappy"` |
| `zstdLevel` | 1 to 22 | 3 |
| `rowGroupSize` | 1,024 to 10,000,000 rows | 122,880 |
| `imageQuality` | 1 to 100 | 90 |
| `imageLossless` | Boolean. Saved as `false` while the target has no lossless form. | `false` |
| `imageStripMetadata` | Boolean | `true` |
| `pdfPageSize` | `"original"`, `"a4"` or `"letter"` | `"original"` |
| `pdfMarginMm` | 0 to 50 | 0 |
| `pdfOrientation` | `"auto"`, `"portrait"` or `"landscape"` | `"auto"` |
| `pdfRepeatHeader` | Boolean | `true` |
| `pdfSheets` | `"combined"` or `"separate"` | `"combined"` |
| `audioSampleRate` | 8000, 11025, 16000, 22050, 32000, 44100, 48000, 88200, 96000, 176400, 192000 or `null` | `null` |
| `audioChannels` | 1, 2 or `null` | `null` |
| `audioFlacLevel` | 0 to 8 or `null` | `null` |
| `audioQuality` | `"small"`, `"balanced"`, `"high"` or `null` | `null` |
| `audioAuEncoding` | `"pcm"`, `"mulaw"`, `"alaw"` or `null` | `null` |

## Presets

`presets` is the list of saved presets, and `presetsVersion` is the version of
their form, now 3. Each preset holds:

| Field | Value |
|---|---|
| `id` | A unique text that the window makes. |
| `name` | The name the user gave, at most 40 characters. |
| `target` | The output format. |
| `options` | An object whose `kind` is `"tabular"`, `"image"`, `"pdf"`, `"audio"` or `"none"`, with the options of that kind. |
| `columnTypesDefault`, `allStringsDefault` | Optional; see [Column types key](#column-types-key). |
| `columnSchema` | Optional: `{ "version": 1, "columns": { "<name>": "<type>" } }`, the type each named column is read as. |

On load, a preset that lacks a required field or holds a wrong one, or repeats the `id` or the name of
an earlier one, is dropped and counted on the Presets page. When `presetsVersion`
is higher than 3, the window hides the presets and no save writes either key, so
they stay as a newer version wrote them.

## Routes and shortcuts

### Remembered routes

`rememberTargets` (default `true`) says whether a finished conversion records
its route.

`routes` maps a source format to
`{ "to": "<target>", "updatedAt": <ms>, "onDrop": true }`. An entry without a
string `to` and a numeric `updatedAt` is ignored. `onDrop` is written only as
`true`, for a route whose Convert on drop switch is on. A missing key, or any
other value, is off, so a file without the switch loads with every route off.

`target` is the format the app showed last, a proposal included, so it never
counts as a choice. `legacyTarget` is written only for a file that had no
`routes` key when it was first loaded: it keeps that file's one `target`, which
is proposed until the first route is stored.

### Shortcuts

`shortcuts` maps an action to a chord in the `aria-keyshortcuts` spelling
(`"Control+K"`) or to `null`, which turns the action's shortcut off. Only changed
actions are stored: an action that is absent uses its default, and resetting one
removes its entry. A file without a `shortcuts` key loads with every default;
from then on the app writes the key, as `{}` while nothing is changed.

On load:

- An entry that is neither a string nor `null` is dropped.
- A string that is not a chord is ignored.
- An entry for `cancel` or `closePanel` is ignored, because Esc is fixed.

The file can be edited by hand, so the window also gives every chord to one
action only. It walks the actions in registry order and ignores a chord the
system keeps, a bare Escape and a chord an earlier action already holds. That
action then keeps its default, or has no shortcut when an earlier action took its
default too.

The Rust side stores `routes` and `shortcuts` as the window sends them. It writes
only `finderMenu` and the five [window keys](#window-keys) itself, and it checks
only the folders of the [saving keys](#saving-keys).

## Island width keys

`listWidth` and `panelWidth` are the widths in CSS pixels of the Conversions list
and the end panel, as the user left them with a
[width handle](../design/layout-and-screens/shell-and-frame.md#width-handles).
Both are optional.

| Key | Narrowest | Widest | Default |
|---|---|---|---|
| `listWidth` | 160 | 440 | 240 |
| `panelWidth` | 280 | 600 | 380 |

The names and limits are defined once, in the Rust code, and
`cargo xtask gen-ipc-contract` writes them into `src/ipc.generated.ts`, so the two
sides cannot disagree.

The Rust side stores the keys as the window sends them, and the window validates
them on load. A missing key, a value that is not a number and a number outside the
limits each mean the default, and the file still loads. A fraction is rounded.

A key is written when a drag ends and on each key step, never while the pointer
moves, as a `save_settings` patch of that one key. The saved value is the user's
choice: a narrow window shows a smaller width without changing it.

## Terminal key

`terminalOpen` is `true` while the
[terminal island](../design/layout-and-screens/shell-and-frame.md#terminal-island)
is open. The window writes it as a `save_settings` patch of that one key each
time the island is shown or hidden, and reads it on load: anything but `true`
means closed. The log itself is never written to disk.

## Finder menu key

`finderMenu` says whether Iqleb keeps the macOS Finder Quick Action installed.
Only `false` switches it off; an absent or other value means on. The Rust side
writes it, in `set_finder_menu`, and the window never saves it. See
[Finder menu](desktop-ipc/app-history-and-files.md#finder-menu).

## Window keys

Five keys hold the size and place of the window. The Rust side writes them, as it
does [`finderMenu`](#finder-menu-key), and the web code of the window writes none
of them.

| Key | Value |
|---|---|
| `windowWidth`, `windowHeight` | Inner size in logical pixels of the window when it was last neither maximized, minimized nor full screen. |
| `windowX`, `windowY` | Outer position in physical pixels at that same moment. |
| `windowMaximized` | Whether the window was maximized when it closed. |

On Linux under Wayland (`WAYLAND_DISPLAY` is set), no position is saved or
restored, because the compositor places windows.

### When the window state is saved

The size and position are tracked on every resize and move while the window is in
its normal state. They are not read at close, because a maximized window would
report the size of the monitor. They are written:

- when the window closes, which on macOS hides the app instead of ending it
- when the event loop ends with the window still open: Cmd+Q and Quit in the
  macOS menu, and signing out of Windows

A killed process or a crash saves nothing. A window that was never in its normal
state during a run, for example one that opened maximized and closed maximized,
saves only `windowMaximized` and leaves the other four keys as they were.

On Windows, the normal state is also read from the system (`IsZoomed`,
`IsIconic`). The move event of a maximize arrives before the window library
updates its own maximized flag, and the window already has the monitor's size by
then.

### How the window state is restored

1. The size is restored first, fitted to the work area. With no saved size it is
   the one in `tauri.conf.json`.
2. The position is restored only when the window would overlap the work area of a
   monitor that is connected now. The window is then moved the least distance that
   puts it inside that work area; a window larger than the work area starts at its
   top-left corner. With no saved position, or one that is on no connected
   monitor, the window is centered.
3. On Windows, the size is set once more after the window is placed, because a
   move to a monitor with another scale lets the system resize the window with a
   frame that does not scale evenly.
4. A saved `windowMaximized: true` maximizes the window, so restoring it down
   gives the saved size and position.

On Windows, tao 0.37.2 computes the first frame of the frameless window itself.
Versions up to 0.37.1 leave that frame to the
system's default, which counts a title bar, so the window grows by 30 px at each
restart.

## Appearance and notice keys

| Key | Value |
|---|---|
| `language` | The code of the chosen language. |
| `theme` | `"system"`, `"light"` or `"dark"`. |
| `betaNoticesSeen` | The routes whose [beta notice](../reference/beta-routes.md) the user has seen, such as `csv>parquet`. |
| `firstLightSeen` | `true` once the [start screen light](../design/layout-and-screens/shell-and-frame.md#first-light) has shown. |
| `buildAgeDismissedFor` | The app version whose update reminder was dismissed, so another version reminds again. |

The window writes `firstLightSeen` and `buildAgeDismissedFor` as `save_settings`
patches of that one key.

## Implementation

| Part | Where |
|---|---|
| Reading, locking and saving | `src-tauri/src/settings.rs`, the only code that reads or writes the file. The lock uses `std::fs::File::try_lock`, which needs no extra crate. `merge_settings` merges a patch. |
| Name of the `settingsKeptAside` field | The `SETTINGS_KEPT_ASIDE_FIELD` constant in `src/ipc.generated.ts` |
| Saves of the window | `save` in `src/hooks/useSettings.ts` |
| What's New rule | `src/whatsNew.ts` |
| Actions and chords | `src/keymap.ts`, with `resolveKeymap` for the one-action rule |
| Presets | `src/presets.ts` |
| Island widths | `LIST_WIDTH` and `PANEL_WIDTH` in `src-tauri/src/settings.rs`; `storedIslandWidth` in `src/hooks/useIslandWidths.ts` validates |
| Window keys | `src-tauri/src/window.rs` and `src-tauri/src/window/state.rs` |

The real-app scenario `window-size` restarts the app and compares the window
size.
