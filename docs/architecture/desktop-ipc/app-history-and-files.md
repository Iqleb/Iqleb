# Desktop IPC: app info, notices, launch paths, history and saving

This page describes the commands that report the running build, pass launch files to the window, manage the Finder menu and the history, and open files. It also covers the request fields that every convert command shares, including where outputs are saved. It is part of the [Desktop IPC notes](../desktop-ipc.md).

## `app_info`

Takes no argument and returns `AppInfo`, the facts about the running build.
Nothing in it is read from the network, the clock or the registry.

| Field | Source | Absent when |
|---|---|---|
| `version` | The package version | never |
| `releaseDate` | `YYYY-MM-DD` in UTC, from the build's date input | the build had no date input |
| `commit` | The build's commit input, nine characters from Git by default | the build had no commit input |
| `arch` | `x64`, `arm64`, or the Rust name of another architecture | never |
| `platform` | `windows`, `linux` or `macos` | never |
| `installKind` | See below | never |
| `distribution` | `PRETTY_NAME`, else `NAME`, of `/etc/os-release` | not Linux, or the file has neither |
| `publisher` | `IQLEB_SIGNED_PUBLISHER` at build time | the build is not signed |
| `cliInstalled` | `true` when an `iqleb` executable (`iqleb.exe` on Windows, any case) is beside the app executable or, on Linux, at `/usr/bin/iqleb`. Always `false` on macOS, where the tool inside the bundle is not on `PATH` | never |
| `updatePageUrl` | The [update page](#opening-the-update-page) address for this build | a system or processor the address does not name, or `installKind` is `microsoft-store` |

The build inputs are listed in
[Build inputs of the desktop app](../../engineering/releases/local-builds.md#build-inputs-of-the-desktop-app).

`installKind` is decided from the platform, the path of the executable and the
names of the files beside it, and on Windows also from whether the app runs as
a full package. The first match applies:

| Platform | Condition, in this order | `installKind` |
|---|---|---|
| Windows | `packaged_menu::is_full_packaged()` is `true` | `microsoft-store` |
| Windows | `uninstall.exe` is beside the executable | `windows-installer` |
| Windows | A `.msix` file (the context-menu package of the zip layout) is beside the executable | `windows-zip` |
| Windows | `AppxManifest.xml` is beside the executable | `microsoft-store` |
| Linux | The executable is under `/usr/bin` | `deb` |
| Any | Everything else, including a development build | `other` |

At most 1,024 file names beside the executable are looked at. At most 64 KiB of
`/etc/os-release` is read; the name is cut to 80 characters and control
characters are dropped.

## `announce`

`announce(text)` hands one sentence to the screen reader on Linux. Only
[`speakChanges`](../../design/motion-and-accessibility/semantics-and-keyboard.md#speech-that-webkitgtk-leaves-out)
calls it, and only there; on Windows and macOS it does nothing. It answers
nothing, stores nothing and opens nothing.

On the main thread the command emits the signal `announcement` of ATK, the
accessibility toolkit of GTK 3, on the root object of the program. ATK has that
signal since 2.46. With an older version, without a window, or for a text with a
NUL character, nothing is sent.

The four functions the command needs are declared by hand in
`src-tauri/src/commands/announce.rs`, with the one `unsafe` block that calls
them: four functions are no reason for a direct dependency on the `atk` and
`glib` crates
([dependency policy](../../engineering/dependency-policy.md#choosing-a-dependency)).

## `third_party_notices`

Takes no argument and returns the text of the generated root
`THIRD-PARTY-NOTICES.md`, compiled into the program
([`legal/README.md`](../../legal/README.md)).
The About page shows it
([About page](../../design/components-dialogs-and-menus/start-settings-and-help.md#about-page)).

The text is compiled into the program with `include_str!`, so the command
opens no file when it runs and has nothing to be pointed at: with no
argument, no path, no name and no state, it cannot be made to read another
file. Its type is `fn() -> &'static str`, and
`src-tauri/src/commands/notices/tests.rs` checks that the answer equals the
shipped file. The window never fetches the file by address either, so the
notices need no `connect-src` or asset-protocol allowance.

## `take_launch_paths`

Takes no argument and returns the files and folders the app was started with,
as absolute paths in command-line order. Each path is handed out once: a later
call returns only the paths that arrived since, so a reload of the window does
not reopen them.

`src/hooks/useConversion.ts` listens for `launch-paths-changed`, then asks, and
asks again on each event. It feeds the answer into the same code as a drop on
the window:

- One supported file is opened.
- One folder opens its folder plan.
- Two or more paths open one selection plan.

Opening them starts no conversion. When paths are announced while a conversion
runs, the window first does what its New conversion button does: the running
conversion goes on in its own row of the sidebar, and the paths open on an empty
stage. An open dialog stays in front of what was opened.

Outside the desktop host (unit tests, the page opened in a browser) the window
makes no call and has no launch paths.

### Paths from the command line

The list is built from the command line when the app starts:

- A launch whose first argument is `register-context-menu`,
  `unregister-context-menu`, `add-to-path`, `remove-from-path`, the
  silent-convert verb `convert-silent` or `open-in-excel` has no launch paths. On
  Windows those launches exit before a window exists, except an `open-in-excel`
  launch that has a [result](#take_launch_result) to hand to the window.
- An argument that starts with `-` is dropped.
- An argument that is not valid Unicode, or does not name an existing file or
  folder, is dropped.

### Paths from macOS

macOS hands over the files of **Open With** and of a drop on the Dock icon as
an open event, not as arguments, both at launch and while the app runs.
`src-tauri/src/macos.rs` adds the ones that exist to the same list, brings the
window back and emits `launch-paths-changed`.

An opened folder, such as an `.rtfd` document, arrives as a directory URL. Its
path is listed without the trailing separator, so the window reads it by its
name, like a dropped folder.

The bundle declares the file types in `src-tauri/tauri.macos.conf.json`: every
extension the command line reads except `.ts`, with role `Viewer` and rank
`Alternate`. Iqleb is therefore offered under **Open With** and does not take a type from an app
that claims it with a higher rank. When no other app claims a type, macOS can
still open it with Iqleb.

macOS has no type of its own for `.mkv`, so `src-tauri/Info.plist` imports
`org.matroska.mkv`. The import is needed because macOS does not match a file-type
entry by its extensions once the entry names a content type, and the `.mkv` entry
names `org.matroska.mkv`.

## `take_launch_result`

Takes no argument and returns what
[Open in Excel](../../platform/windows-context-menu.md#open-in-excel) has to
show, or `null`. It is handed out once, like the launch paths. `LaunchResult`
has three fields:

| Field | Holds |
|---|---|
| `input` | The path of the source |
| `outcome` | The outcome of a conversion that wrote a workbook, of the type `convert_file` returns |
| `error` | Why there is no outcome, or why the workbook was not opened |

With an outcome, the workbook is saved but was not opened, for one of these
reasons:

- It leaves data out, which the outcome names. There is no error then.
- The system did not open it: the error is `open-failed`, with the fields `path`
  and `detail`.
- Its path is too long for Excel: the error is `workbook-path-too-long`, with the
  fields `path` and `limit`.

Handing the result out records the workbook as an output of this session, so
Open and Show in folder accept it. A workbook that an error names in
`publishedPath` is recorded too.

`src/hooks/useConversion.ts` shows an outcome as a finished conversion to Excel,
also when the source can no longer be read. When there is no outcome, it opens
the source with the reason beside it.

## Finder menu

`finder_menu_status()` and `set_finder_menu(enabled)` both answer
`FinderMenu { enabled, state }`. `enabled` is the
[`finderMenu`](../desktop-settings-file.md#finder-menu-key) key; `state` says
what is true of the Quick Action now:

| `state` | Meaning |
|---|---|
| `installed` | Iqleb's menu is in `~/Library/Services`, whether or not it is ticked in Finder |
| `absent` | There is no menu there |
| `moveToApplications` | The app runs translocated or from a read-only volume, such as the disk image. Nothing is installed and no path is recorded |
| `otherMenuExists` | `Convert with Iqleb.workflow` is there but Iqleb did not install it, for example one from `scripts/macos/install.sh`. It is never touched |
| `unavailable` | Not macOS; the app is not inside an `.app` that holds `Contents/MacOS/iqleb` and the workflow; or `IQLEB_CONFIG_DIR` is set. No file is written |

### Installing and removing the menu

The menu is a copy of the bundle's
`Contents/Resources/Convert with Iqleb.workflow` plus
`Contents/Resources/iqleb-cli-path`, one line with the absolute path of the
bundled command-line tool. That file also marks the menu as Iqleb's: only a menu
that holds it is rewritten or removed.

`src-tauri/src/finder_menu.rs` applies the key at each start, on a background
thread, and again before `finder_menu_status` answers:

- It installs the menu when it is missing and the key is not `false`.
- It rewrites the menu when a bundled file or the tool's path differs.
- It removes the menu when the key is `false`.

It stages the copy inside `~/Library/Services`, renames it into place with the
script mode `0755`, and runs `pbs -update` after a change.

`set_finder_menu` saves the key, applies it and answers. A write the system
refuses is `app-file-failed` with the menu's path; the key stays saved, so the
next start tries again. A translocated or read-only app still removes a menu
that is switched off.

`finder_menu_status` does not fail on such a refusal: it answers the key and
what is there, so `enabled` with `absent` is a menu that could not be installed.

The window asks only on macOS (`src/hooks/useFinderMenu.ts`) and shows no
switch for `unavailable`
([the switch](../../design/components-dialogs-and-menus/start-settings-and-help.md#settings-panel)).

### Switching the Quick Action on

Recent macOS versions can leave a copied Quick Action switched off until
`NSServicesStatus` in the `pbs` preferences has an entry for it. So after adding
a menu that was not there, and only then, the app runs two commands before
`pbs -update`:

1. `/usr/bin/defaults write pbs NSServicesStatus -dict-add` for the key
   `(null) - Convert with Iqleb - runWorkflowAsService`
2. `pbs -flush`

An update of a menu writes nothing to `NSServicesStatus`, so a menu unticked in
Finder stays off. Adding the menu again writes the whole entry, so a keyboard
shortcut assigned to it under **Keyboard Shortcuts > Services** is dropped.

- `-dict-add` adds that one key and keeps the entries of other services.
- The key is passed inside double quotes: `defaults` reads the argument as a
  property list and cannot parse it bare.
- The value is XML that sets `ContextMenu`, `FinderPreview` and `ServicesMenu` of
  `presentation_modes` to `true`. The brace form of `defaults` stores text, which
  Finder reads as off.
- A command that fails is ignored: the menu stays installed, to be ticked by
  hand ([macOS](../../platform/macos.md#installed-by-the-app)).
- Apple documents none of this. It follows what
  [right-here](https://github.com/boyugou/right-here/blob/main/docs/decisions/0048-quick-actions-are-switched-on.md)
  observed on macOS 15 and 26 and
  [pdfcraft](https://github.com/storytold/pdfcraft/pull/2741) on macOS 26.6.

## macOS app life

- The close button and Cmd+W hide the app and keep it running, so a conversion
  goes on. A click on the Dock icon brings the window back.
- Quit ends the app. On every system the exit removes the reservation and staging
  files of a conversion that was still running.
- Finder starts an app with room for 256 open files, too few for a folder run
  with many subfolders. The app raises its own limit to 10,240 at start, or to
  the system's hard limit when that is lower.

## History and the single-run guard

| Name | Kind | What it does |
|---|---|---|
| `load_history` | command | Returns the stored conversions |
| `clear_history` | command | Empties them |
| `remove_history_entries` | command | Deletes the ones whose `ids` it is given |
| `history-changed` | event | Tells the window to load again |

Every convert command appends one entry when its run ends, whether it finished,
failed or was stopped. A request refused before its run starts, for example
because of its `saving` value, adds none.

A convert command sent while another conversion runs is refused with the error
kind `conversion-running` before anything is written, and adds no entry. Fields,
bounds and the path checks are in [`desktop-history.md`](../desktop-history.md).

## Opening the update page

`open_update_page(extension?)` asks the system to open the web browser at
`appInfo.updatePageUrl`, with `&ext=<extension>` added when one is given. An
extension that is not 1 to 16 lower-case ASCII letters and digits with at least
one letter opens nothing, and the command returns `no-application`.

The Rust side builds the address from the compiled version, system and processor
([`SECURITY.md`](../../../SECURITY.md#the-update-page)). The window shows that
same string, adding the same `&ext=`, before it calls the command.

There is no `updatePageUrl` on a system or processor other than those the address
names, or in a `microsoft-store` install. The window then offers no button, and
`open_update_page` returns `no-application`.

Windows and macOS use `tauri-plugin-opener` from Rust. Linux runs `xdg-open`,
whose exit status is checked. A failure answers `no-application`. The command
needs no capability.

## Opening a source file

`open_source_path(path)` opens a source file in the app the system has set
for its type, and `reveal_source_path(path)` shows it in its folder. They are
the source-side twins of `open_output_path(path)` and
`reveal_output_path(path)`, which do the same for an output that
[`KnownOutputs`](#recorded-outputs) holds. Both pairs run the same `open` and
`reveal` code:

- On Linux, opening runs `xdg-open` on the file and answers `no-application`
  when that fails ([Open](../../platform/linux/06-open.md)).
- On Linux, showing a file asks the file manager over D-Bus to select it. When
  that fails, `xdg-open` opens the folder of the file without selecting it, and
  the answer is `no-file-manager` when that fails too
  ([Show in folder](../../platform/linux/05-show-in-folder.md)).
- On Windows and macOS an opener the system refuses answers `open-failed` or
  `reveal-failed`, with the path and the system's own text.
- On macOS a refused open of a file that is there answers `no-application`
  instead, because `/usr/bin/open` fails when no app takes the type.

Neither needs a capability: `src-tauri/tests/capabilities.rs` refuses every
`opener:` and `shell:` permission.

`open_source_path` and `reveal_source_path` are gated by `KnownInputs` (`src-tauri/src/known_inputs.rs`), which
holds the files this session opened: the input of each `inspect_file` that
passed the regular-file check, every input given to a convert command, and
the input paths `load_history` kept. An `.rtfd` document is a folder and counts
as a file here.

The window names those files, so `KnownInputs` takes a file only when Iqleb reads
its type: both the path as sent and the file it resolves to must have an
extension that `InputFormat::from_path` accepts. A link to a file whose own name
has no such extension still converts, but is not opened or shown.

`KnownInputs::lookup` answers:

| Answer | When | The command returns |
|---|---|---|
| `Known` | The path has a readable extension, and its canonical path was recorded and still names a regular file or an `.rtfd` folder | The result of opening or revealing it |
| `Missing` | The path was recorded as sent and no longer resolves | `source-missing` with the fields `file` and `folder` |
| `Unknown` | Anything else: a path never recorded, a file of a type Iqleb does not read, any other folder, a recorded path that now names such a folder | `forbidden` |

A source that disappears between the lookup and the open is reported as
`source-missing` too, not as `output-missing`. The window shows
`source-missing` as "That file is no longer there".

### Recorded outputs

`KnownOutputs` (`src-tauri/src/known_outputs.rs`) gates the two output commands.
It is kept in memory until the app exits and holds:

- each output a convert command wrote, also one that an error names in
  `publishedPath`
- the folder in `saving`, after a `convert_plan` that wrote at least one output
  or a `convert_combined_pdf` that succeeded
- the output paths `load_history` read, except those that are folders
- the workbook that [`take_launch_result`](#take_launch_result) hands out

A recorded path that no longer resolves answers `output-missing` with the fields
`file` and `folder`. Any other path that is not recorded answers `forbidden`.

## Choosing another app

`choose_app_for_path(path)` shows the Windows "Open with" dialog for one
file. It serves "Choose another app…" in the stage header's
[Open with menu](../../design/components-dialogs-and-menus/inspect-search-and-menus.md#open-with-menu),
which only a Windows window renders. It needs no capability.

The path must be one [`KnownOutputs`](#recorded-outputs) or `KnownInputs` holds. The outputs are
asked first, and the inputs only when the outputs do not know the path:

| The path | The command returns |
|---|---|
| A recorded output or source that is still there | `Ok` once the dialog has closed, whether an app was chosen or the dialog was canceled |
| A recorded output that is gone | `output-missing` |
| A recorded source that is gone | `source-missing` |
| Anything else | `forbidden` |
| Any path, on Linux or macOS | `forbidden`, before either set is read |

On Windows the command calls `SHOpenWithDialog` with the flag `OAIF_EXEC`
alone, so the dialog starts the chosen app with the file and does nothing
else. `OAIF_ALLOW_REGISTRATION` and `OAIF_REGISTER_EXT` are never passed:
the dialog has no "Always" choice and Iqleb cannot change which app is the
default for a file type.

The dialog is modal and owned by the window that sent the command. The command
is `async` and hands the call to the main thread with `run_on_main_thread`, then
waits on a channel, so no thread of the async runtime blocks while the dialog is
open.

A failure other than a canceled dialog is `open-failed`, with the path in
`path` and the system's own text in `detail`. When the dialog has closed and
Windows brings no window to the front, the Iqleb window takes it
([why](../../design/motion-and-accessibility/semantics-and-keyboard.md#the-keyboard-that-windows-loses)).

The call and its one `unsafe` block are in
`src-tauri/src/commands/open/choose_app.rs`, compiled only on Windows. It
uses the `Win32_UI_Shell` feature of the `windows` crate. The path is passed as
NUL-terminated UTF-16 in a buffer that outlives the call, and the owner is the
window handle Tauri reports.

Linux has no chooser because one needs the desktop portal over D-Bus, a new
dependency; the file manager that "Show in folder" opens offers its own.

## Convert request extras

Every convert command (`convert_file`, `convert_plan`, `convert_sheets`,
`convert_frames`, `convert_slides`, `convert_members`, `convert_combined_pdf`)
takes one optional argument, `extras`, of type `ConvertExtras`. Tauri reads
each command argument from its own key, so the struct is one argument and is
not flattened into the request.

Four of these commands are fan-outs, which write several outputs from one input:
`convert_sheets` (sheets), `convert_frames` (frames), `convert_slides` (slides)
and `convert_members` (the fonts of a collection).

A request without `extras`, with `extras: {}`,
or with every field `null` builds exactly the same engine options: those that
the command's other arguments give.

| Field | Accepted | Effect |
|---|---|---|
| `failOnLoss` | boolean | Sets the engine's `fail_on_loss`. |
| `verification` | `"counts"`, `"values"` | `counts` asks for nothing more than every conversion already runs (see [Convert outcome proof](planning-and-conversion.md#convert-outcome-proof)). `values` sets the value check and is refused with `internal` unless the target is Parquet or Arrow IPC; `convert_plan` lowers it to `counts` for its other targets. |
| `slideDpi` | 36 to 600 | Sets the engine's slide DPI; a value outside the range is refused with `internal`. The engine refuses it for a route that renders no slides. |
| `archiveLevel` | unsigned integer | Sets the engine's archive level. A value outside the target's range (`iqleb_formats::archive_level_range`, the `ARCHIVE_LEVEL_RANGES` table) is refused with `internal` before any output is reserved. `convert_plan` drops it for a target with no range. The other commands pass it on: the engine refuses it for TAR and LZ4 (`archive-level-unsupported`) after the output name is reserved, leaving nothing on disk, and every non-archive target ignores it. |
| `saving` | `{ folder?, onExisting?, keep? }`: `folder` is a path, `onExisting` is `number` or `replace`, and `keep` is a list of paths | Where the outputs go and what happens to a name that is taken; see [Saving](#saving). |
| `columnTypes` | `{ name, readAs }[]`, `readAs` one of `text`, `int64`, `float64`, `boolean`, `date32`, `timestamp` | `convert_file` passes the list to the engine as `CsvOptions.column_types`; the six other commands refuse a non-empty list with `not-yet-supported`. See [Declared column types](planning-and-conversion.md#declared-column-types). An empty list is the same as no list. |
| `split` | `{ by: "rows" }`, `{ by: "column", column }` | Sets the engine's `split`: a new sheet when one is full, or one sheet for each value of the column. Refused with `internal` unless the target is an Excel workbook; `convert_plan` drops it for its other targets. See [`plan_split`](planning-and-conversion.md#plan_split). |

A value of the wrong type, or a name outside a field's list, fails the command
before any file is touched.

The window sends three of these fields:

- `saving`, from the Saving group of Adjust, for one file, its fan-outs, a plan,
  its retries and its One PDF for all pictures
- `columnTypes`, for one file whose column types were set
- `split`, for one table written to Excel

No control in the window sends the other fields.

## Saving

`extras.saving` is read first by every convert command, before any output is
reserved (`src-tauri/src/inputs/saving.rs`). The folder checks touch the
disk, so they run on the blocking pool (`SavingArgs::checked_for`) and a slow
or dead network folder cannot stall the async runtime.

### The `folder` field

Without `folder`, every output is written next to its input. With it, every
output of the command is written in that folder under the name it would have had
next to its input. When `convert_plan` also gets `mirror`, each output goes into
the matching subfolder of that folder
([Keep subfolders](planning-and-conversion.md#keep-subfolders)).

The folder must be an absolute path the user chose in this session through
`choose_output_folder`, or one that `load_settings` read from the `saveTo` or
`recentFolders` key. These refusals are raised before any output or reservation
exists:

| The folder | Error kind | Field |
|---|---|---|
| Was not chosen or read from those keys | `forbidden` | none |
| No longer exists | `output-folder-missing` | `path` |
| Is a file | `output-folder-not-a-folder` | `path` |
| Cannot be written in by Iqleb | `output-folder-read-only` | `path` |

`output-folder-read-only` is found by creating and removing one empty marker file
in the folder. The empty marker does not find a full volume. The write that runs
out of space reports it and leaves no partial output.

### The `onExisting` field

`number` (the default) keeps every existing file: a taken name gets " (1)",
" (2)" and so on.

`replace` replaces the file that has exactly the planned name, and only that
one: a numbered name is never replaced. The planned name is numbered instead of
replaced in these cases:

- It is a directory, a symbolic link or anything else that is not a regular file.
- It is one of the command's inputs: the same path, a hard link to it, or, where
  the file system ignores case, as on Windows, a name that differs only in case.
- It is one of the files in `keep`.
- Its identity cannot be read.
- Another output of this process already holds it. The single-run guard allows one
  convert command at a time, but one command can plan the same name twice, for
  example for two inputs with the same file name and one `folder`.
- It names an OBJ output whose
  [material library](#a-model-with-a-material-library) already exists.

The new file is written beside the old one and renamed over it when it is
complete, so a conversion that fails or is stopped leaves the old file as it was.
The one exception is [a failed check after replacing](#a-failed-check-after-replacing).
In a fan-out this holds for each output on its own; see
[Rolling back](#rolling-back).

When the system does not permit the replacement, the conversion fails with the
detail tag `output-replace-refused` and the old file stays. On Windows this happens for an
older file that is read-only.

### The `keep` field

`keep` lists files that `replace` must leave alone although the command does not
convert them. A path that does not exist is ignored.

A folder plan sends `keep` with `replace` (`keptFiles` in
`src/components/plan/model.ts`). The list holds:

- every listed file the plan does not convert in this run: set to Skip,
  unreadable, or already converted
- every result its other rows have written since the plan was opened

So a skipped file is never replaced, and a retry, or Change and convert again,
never replaces another row's result.

With Keep subfolders on and a file to keep, the window's
[terminal island](../../design/layout-and-screens/shell-and-frame.md#terminal-island)
offers no `iqleb` command to copy, because `plan_output` names no mirrored path and the command line has no such
list.

### A model with a material library

An OBJ output writes `name.mtl` beside `name.obj`. When `name.mtl` already
exists, `name.obj` is not replaced and both new files get a numbered name, so a
library nobody planned to replace is never overwritten.

### A failed check after replacing

The row-count check of `proved` (`src-tauri/src/publish.rs`) reads the published
file, so it runs after the rename. Any failure of this check keeps the new file
and names it in the `publishedPath` field, as when existing files are kept: a
`verify-mismatch`, a `verify-read-failed`, or the read error of a source that can
no longer be opened for the comparison. The older file is already gone. A failure
of this check is the one failure of an output's own conversion after which
`replace` does not leave the older file.

### Rolling back

Only `convert_slides` and `convert_members` roll back. When one output fails or
the run is canceled, they remove the finished files they created, unless the
request sets `keepPartial`. They keep a file that replaced an older one, because
the older bytes are gone.

`convert_sheets` and `convert_frames` keep the outputs that were finished.
