# Windows Explorer right-click integration

This page describes "Convert with Iqleb", the cascading entry in Explorer's right-click menu: what it offers, how it is registered and how it reports results. Right-click a supported file and pick a target format, and the converted file appears next to the original. You do not need to open the Iqleb window.

```
Right-click data.json
│
├─ Open with...
├─ Convert with Iqleb          ▶
│    ├─ Open in Excel
│    ├─ to Parquet
│    ├─ to CSV
│    ├─ to JSONL
│    └─ to Excel
├─ Copy
└─ ...
```

The example is shortened. See [registered extensions and their targets](windows-context-menu/1-registered-extensions-and-their-targets.md) for the full list.

> The Windows installer of a release registers the menu. You can also [register it from a build you make yourself](windows-context-menu/2-using-it-today-before-theres-an-installer.md).
>
> On Windows 11, until a signed release ships, the menu appears in the classic context menu only: right-click, then **Show more options** (or **Shift+F10**). The compact-menu integration is implemented and can be tested from a checkout (see [Register the menu from a checkout](windows-context-menu/2-using-it-today-before-theres-an-installer.md#register-the-menu-from-a-checkout)). It reaches users with the signed installer. See [Known limitations](windows-context-menu/4-known-limitations-v1.md#known-limitations-v1).

## How it works

On Windows, version 0.1.0 supports Windows 11 x64 only ([status](../../README.md#status)). The Windows 10 column says what the program does there.

`iqleb-app.exe register-context-menu` registers the menu in one of two ways:

| | Windows 10 (build below 22000) | Windows 11 (build 22000 or later) |
|---|---|---|
| Mechanism | One registry verb per supported extension, with a subitem per target format | A sparse MSIX package whose manifest declares an `IExplorerCommand` COM handler, `iqleb_shell_ext.dll` |
| Location | `HKCU\Software\Classes\SystemFileAssociations\.<ext>\shell\ConvertWithIqleb` | The package, registered for the user |
| Reason | Explorer reads the per-user `HKCU` overlay in the same way as `HKCR`, and writing it needs no elevation | It is the only mechanism that the compact menu accepts |

On Windows 11 the handler serves both the compact and the classic menu, so the registry verbs are removed to avoid a duplicate entry.

On Windows 11 the package cannot be registered when the build is unsigned, a policy refuses it, or files are missing next to the executable. The command then prints the reason. Unless a working Iqleb package is already registered, it writes the Windows 10 registry verbs instead and exits 0, and the entry is under **Show more options**. A later successful package registration removes those verbs. See [Windows 11 architecture](windows-context-menu/5-windows-11-architecture-iexplorercommand--sparse-msix.md#windows-11-architecture-iexplorercommand--sparse-msix) for the design.

With either mechanism, clicking a format runs `iqleb-app.exe convert-silent "<file>" … --to <format>`. It uses the same engine and output naming (`data.parquet`, `data (1).parquet`, …) as the **Convert** button of the desktop app, and reports the batch in a [toast](#notifications).

### Open in Excel

"Open in Excel" is the first item of the flyout for exactly one `.parquet`, `.db`, `.sqlite`, `.sqlite3` or `.json` file, and for a compressed `.json` such as `data.json.gz`. It runs `iqleb-app.exe open-in-excel "<file>"`.

The command writes the workbook beside the source, like every menu conversion: `data.xlsx`, then `data (1).xlsx`. An existing workbook is never replaced, and each click writes a new one. What happens next depends on the result:

| Result | What opens |
|---|---|
| The workbook holds everything | The workbook, in the default app for `.xlsx`. Without a default app, Windows asks which app to use. |
| The workbook does not hold everything | The Iqleb window, which names the reasons and offers the saved workbook with its **Open** button |
| The conversion fails, or the workbook cannot be opened | The Iqleb window, with the error |
| The path of the workbook is over 218 characters, the longest path Excel opens | The Iqleb window, with the error. The workbook is saved but not opened. |

- Iqleb never looks for or starts `EXCEL.EXE` ([product boundary](../architecture/product-boundaries.md)). It uses the opener of Windows, so the default app for `.xlsx` opens the workbook, whichever app that is.
- A workbook does not hold everything when the engine reports a note that it classes as a loss, such as other tables of a database. Members of a JSON object beside the list that was read count too. SQLite views are not reported, because their rows come from the tables.
- In that case only the window opens. If both opened, Excel would come in front of the window and hide the reasons.
- Without the WebView2 Runtime there is no window. A message box shows the same reasons.
- There is no progress display during the conversion, as for every menu conversion.

The registry menu also shows the item for several selected files. Windows then runs the command once for each file, so each file gets its own workbook.

A registry submenu shows at most 16 items. Items hidden by their `AppliesTo` filter do not count (measured on Windows 11 build 26300), so the keys of `.gz` may hold more. A test keeps `.txt` and the Open in Excel types within 16. Map files have 18 targets, so two of them [are missing](windows-context-menu/1-registered-extensions-and-their-targets.md#targets-that-are-refused-or-missing).

### Open with

`register-context-menu` also lists Iqleb in the **Open with** menu of data files that rarely have an app of their own: Parquet, Arrow and Feather, Avro, ORC, JSON and JSON Lines, SQLite, MessagePack, CBOR, BSON, PSV, GeoJSON, GeoPackage, dBASE, Stata and SAS transport.

- The command writes one key, `HKCU\Software\Classes\Applications\iqleb-app.exe`, with a `SupportedTypes` list.
- It writes no ProgID, no `OpenWithProgids`, no `Capabilities` and no association in the package manifest, because Windows makes a ProgID that is alone for its type the default app. Iqleb therefore never becomes the default app for a file type unless the user chooses it.
- Iqleb marks a new key with its launch command, and repairs missing values only in its own registration.
- Unregistering removes matching values and empty keys. Other registrations and additions stay.
- A Microsoft Store install has no such entry, because Windows alone manages what that package registers.

### File types Windows does not know

Explorer leaves an entry of a package out of the main menu on a file whose extension has no registry key, and never asks the handler. This is the case for `.parquet`, `.orc`, `.sqlite` or `.jsonl` on a PC without an app for them (measured on Windows 11 build 26300). `ItemType Type="*"` in the manifest does not change that.

With the package registered, Iqleb therefore creates the missing keys, `HKCU\Software\Classes\.<ext>`, for the extensions of its menu:

- Each key holds only the marker value `IqlebMenu`. It names no program, so the default app stays what it was.
- A key that already exists, for the user or the machine, is left alone.
- A start of Iqleb adds keys that are missing.
- `unregister-context-menu` removes the marker from every extension that has it, including one that an older version added. It deletes the key only when nothing else was added to it.

The registry menu needs no such key and gets none.

### Output names

Desktop and context-menu batches reserve all destination names before they start their conversion workers. The same allocator covers single-file, sheet and frame exports, and simultaneous requests.

- It chooses the base name or the first available counter from ` (1)` through ` (999)`. When none is free, it returns `output-name-exhausted` before any conversion in that batch starts.
- A destination that cannot be reserved at all, because its folder is missing or not writable, fails only that item, with `output-reservation-failed`. The other items still convert.

Long names:

- The allocator never reserves a name over 255 bytes (255 UTF-16 units on Windows). Names that already fit are unchanged.
- When the base name is too long, as for a fan-out row whose table name is long, the allocator cuts the stem at a character boundary and appends `~` plus eight hex digits of the FNV-1a hash of the full stem. Tables that share a long prefix therefore keep distinct names.
- When only the counter pushes a name over the limit, it cuts the stem and keeps the ` (n)` counter and the extension.
- A stem that is not valid Unicode is not shortened, and that item fails with a `write-failed` error.

Working files:

- The desktop app and the context menu mark each name they are writing with a `.<hash>.iqleb-reserve` file, and stage the output in a `.<nonce>.iqleb-tmp` file beside it.
- A closed or crashed run can leave both behind. The next desktop or context-menu conversion in that folder removes the abandoned ones.
- A `.iqleb-reserve` directory, which older builds create, is never removed. Delete it once no older Iqleb is converting there.

See [name identity](../architecture/notes.md#staging-and-reservation-names-have-a-fixed-length) and the [sweep rules](../architecture/notes.md#abandoned-staging-and-reservation-files-are-reclaimed).

The reservation coordinates only the desktop and context-menu allocator. An older Iqleb binary, the standalone command line, or another program that ignores the reservation can still write the destination during a conversion. Publication by the engine keeps its atomic replacement behavior.

### Notifications

One toast summarizes each batch. The registry menu starts one process for each file, so there each file gives its own toast ([several selected files](windows-context-menu/4-known-limitations-v1.md#several-selected-files)).

The titles and texts are:

| Batch | Title | Text |
|---|---|---|
| One file, converted | `Iqleb` | `Converted to <file>` |
| One file, failed | `Iqleb — conversion failed` | The cause |
| Several files, all converted | `Iqleb` | `Converted N files` |
| Several files, some failed | `Iqleb — M of N converted` | `Failed: ` and the failing names |
| Several files, all failed | `Iqleb — conversion failed` | `All N files failed to convert. Failed: ` and the failing names |

Long file names are shortened in the middle. After five failing names the list ends with `and N more`.

If a failure toast cannot be shown, because of Focus Assist or because notifications are off, a native message box is used instead. A failed conversion is never silent.

With package identity (Windows 11, package registered), toasts carry Iqleb's name and icon. Runs without it are attributed to "Windows PowerShell" (see [Known limitations](windows-context-menu/4-known-limitations-v1.md#known-limitations-v1)).

#### Notes and fidelity warnings

Conversion notes and fidelity warnings appear on the same toast. Examples are transparency flattened for JPEG, only the first frame of an animated GIF kept, and Markdown formatting lost in plain text.

- One file with one note shows it: `Converted to logo.jpg. Flattened transparency …`
- One file with several notes counts them: `Converted to note.txt with 2 notes`
- A batch counts the files that have any: `Converted 3 files, 2 with notes` or `2 of 3 converted, 1 with notes`

The console output lists every note and warning in full (see [Scripting `convert-silent`](windows-context-menu/3-scripting-convert-silent.md#scripting-convert-silent)).

#### Delimiter, encoding and column types

The menu has no settings for these, so it detects them from the file:

- Delimiter: when another delimiter, such as a semicolon, recurs where the one that belongs to a `.csv`, `.tsv` or `.psv` file is missing (see [Delimited Text](../reference/formats/tabular/delimited.md#sniffing-and-schema-inference)), the menu reads the file with it, as `iqleb convert` does, and adds advice that names it. To split the file on the extension's delimiter instead, the advice says to open the file in Iqleb and set that delimiter in **Inspect**.
- Encoding: a delimited, caption or plain-text file in Windows-1252 or Windows-1256 with no byte order mark is read with the code page that its bytes show, as in the window. A note names the code page. It says to open the file in Iqleb and pick its encoding under **Text encoding** in **Inspect** if the text looks wrong.
- Column types: a delimited file converted to CSV, TSV, PSV or delimited text keeps every value as written (`129.00`, `1e3`). Any other target gets detected column types. These are the window's defaults for new files. The menu does not read the **Column types** setting of the window, so a changed setting applies to the window alone.

The encoding note comes before the delimiter advice. Both are notes of the file when the file converts, and follow the error in the console, each on its own line, when it fails.

#### Text of a failure

The toast for a single failed file shows only the cause:

- It names the file instead of its path, both for the input and for the output that a write failure names.
- It is cut before any remedy that names a command-line flag.
- It is at most 140 characters long.

The console keeps the whole message.

## Sections

- [Registered extensions and their targets](windows-context-menu/1-registered-extensions-and-their-targets.md)
- [Register the menu from a checkout](windows-context-menu/2-using-it-today-before-theres-an-installer.md)
- [Scripting `convert-silent`](windows-context-menu/3-scripting-convert-silent.md)
- [Known limitations (v1)](windows-context-menu/4-known-limitations-v1.md)
- [Windows 11 architecture: `IExplorerCommand` + sparse MSIX](windows-context-menu/5-windows-11-architecture-iexplorercommand--sparse-msix.md)

## Implementation

The code is in `src-tauri`:

| Piece | Role |
|---|---|
| `src/shell/registry.rs` | Registry verbs and their repair at startup |
| `src/shell/menu.rs` | Both mechanisms behind one interface |
| `src/shell/convert.rs` | Driver of a `convert-silent` batch |
| `src/shell/open_in_excel.rs`, `src/shell/shell_open.rs` | [Open in Excel](#open-in-excel) and the call to the opener of Windows |
| `src/shell/open_with.rs`, `src/shell/unknown_types.rs` | [Open with](#open-with) and [file types Windows does not know](#file-types-windows-does-not-know) |
| `src/shell/notify.rs` | Delivery of the toast or the message box |
| `src/shell/console.rs` | Attachment to the parent console |
| `src/packaged_menu.rs` | Registration, removal and identity of the Windows 11 sparse package |
| `src/shell_common/`, `src/shell_strings.rs` | Code that does not depend on the operating system: the choice of the mechanism (`menu.rs`), parsing, summaries and all user-facing strings. Its unit tests run on any platform; see [the current Actions status](../ci.md#current-actions-status) for CI availability. |
| `shell-ext/` | The `IExplorerCommand` DLL, without a dependency on the engine |
| `src/lib.rs` (`handle_shell_cli`) | Dispatches `register-context-menu`, `unregister-context-menu`, `convert-silent`, `open-in-excel`, and the installer's `add-to-path` and `remove-from-path`, before any window starts. The exit code is 0 or 1. |

`src/shell/` is compiled on Windows only.

- The extensions, targets, labels and order of the menu all derive from `iqleb_core::allowed_outputs` and the `iqleb-formats` crate, the source that the command line and the desktop app use. No surface can drift from what the engine supports.
- `OutputFormat::offered_in_menus` leaves out MicroDVD, a target that needs an option a menu cannot ask for.
- The registry unit tests run against a sandboxed `HKCU` (`RegOverridePredefKey`), so `cargo test` never touches the real registry.
- Open in Excel waits until Windows has handed the file over (`SEE_MASK_NOASYNC`), because its process ends right after the call.
