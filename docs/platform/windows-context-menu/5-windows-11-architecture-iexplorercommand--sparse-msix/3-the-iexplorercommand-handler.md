# The `IExplorerCommand` handler

This page describes the DLL that serves the menu on Windows 11: its language, its crates, where the menu contents come from, and its COM interface.

## Rust vs. a C++ shim

The handler is written in Rust (`windows` and `windows-core`, `#[implement(IExplorerCommand)]`), for two reasons:

- The menu contents come from the same source of truth as the engine, not from a hand-maintained copy. This is the decisive reason.
- It needs only one toolchain, which CI already has.

A C++ shim, as in the samples of Microsoft and PowerToys, is the fallback if the Rust handler misbehaves inside its `dllhost.exe` host in ways that are hard to diagnose. The interface is small enough that a rewrite takes days, not weeks.

## Crate layout: keep `iqleb-core` out of Explorer

The DLL loads into the `dllhost.exe` COM surrogate that Windows starts for the packaged handler (`com:SurrogateServer`), once per menu host. Linking `iqleb-core` would bring Arrow and Parquet (tens of MB) into the shell, which is unacceptable for load time and risk. The menu must still never drift from `iqleb_core::allowed_outputs`, so the format matrix has its own dependency-free crate:

| Crate | Contents |
|---|---|
| `core-formats` (`iqleb-formats`) | `InputFormat`, `OutputFormat`, `allowed_outputs`, `INPUT_EXTENSIONS`, menu labels and token parsing, with no mandatory dependencies. `iqleb-core` re-exports it, so its users need not depend on it directly. |
| `src-tauri/shell-ext` (`iqleb-shell-ext`) | `crate-type = ["cdylib", "rlib"]`. Windows loads the `cdylib`. The `rlib` lets `xtask` and `src-tauri` link the `identity` module (CLSID, package name, menu title, `convert-silent` argument tokens), so these cannot drift. It depends on `iqleb-formats` and `windows`, not on `iqleb-core` or `tauri`. |

## The one menu model

Three surfaces render the menu: the registry verbs, the Windows 11 handler, and the manifest of the sparse package. None of them defines any part of it. Every fact about the menu has exactly one source, so a new format, a changed label or a changed click command is a change in one place:

| Menu fact | Single source | Rendered by |
|---|---|---|
| Which extensions can get the menu | `iqleb_formats::INPUT_EXTENSIONS` and `COMPRESSION_EXTENSIONS`; the registry leaves out `.ts` (`shell_input_extensions()`) | Registry verb keys; `ItemType` entries of the manifest |
| Whether a `.ts` is a transport stream | `iqleb_formats::transport_stream_layout`, also used by the engine | Handler `GetState` |
| Admitted compressed inputs | `InputFormat::from_path` and `DECOMPRESSED_INPUT_EXTENSIONS` | Selection checks of the handler; `AppliesTo` suffix conditions of the registry |
| Targets offered per input | `offers` in `shell-ext/src/menu.rs`: `iqleb_formats::allowed_outputs`, without the targets that `OutputFormat::offered_in_menus` leaves out, and with Word and Markdown for `.txt` | Registry subitems; handler `GetState` |
| Flyout order | `OutputFormat::ALL` (every `allowed_outputs` list is an in-order subsequence, which a test checks) | Sort-index prefixes of the registry; handler enumerator |
| Label of each format | `menu_label_for`: the base text of `OutputFormat::menu_label`, and the `(beta)` suffix for beta routes | Registry `MUIVerb`; handler `GetTitle` |
| "Open in Excel", first in the flyout | `opens_in_excel` in `shell-ext/src/menu.rs`; `identity::OPEN_IN_EXCEL_TITLE` and `OPEN_IN_EXCEL_VERB` | Registry key `00OpenInExcel`, with `MultiSelectModel=Single`; handler enumerator |
| Top-level title | `identity::MENU_TITLE` | Registry `MUIVerb`; handler `GetTitle` |
| Arguments of the click command | `identity::CONVERT_SILENT_VERB`, `CONVERT_TO_FLAG` and `OutputFormat::token` | Registry `command` strings; handler `Invoke`; parsed by `shell_common` |

The two rendering models differ on purpose. The registry tree is built at registration time, and the COM handler filters for each selection. They therefore share this data, not a rendering abstraction.

For compression suffixes, the `AppliesTo` conditions of the registry, at the top level and for each target, are suffix predicates such as `System.FileName:~>".csv.gz"`, joined by `OR`. Only admitted text suffixes contribute, and the condition of each target keeps only the inputs that `offers` accepts for it.

## Interface surface

The DLL has one coclass, the top-level command, and one lightweight subcommand type.

### Top-level command

Its class is `CLSID_CONVERT_COMMAND`, `61948942-CB55-43BC-9D7E-F6E7853147AC`. The GUID never changes across versions.

| Method | Result |
|---|---|
| `GetTitle` | `"Convert with Iqleb"` |
| `GetIcon` | `"<dir-of-DLL>\iqleb-app.exe,0"` |
| `GetFlags` | `ECF_HASSUBCOMMANDS`, which makes it a flyout |
| `EnumSubCommands` | An `IEnumExplorerCommand` that yields "Open in Excel" and then one subcommand per `OutputFormat`, in the order of `OutputFormat::ALL` |
| `GetState` | `ECS_ENABLED` or `ECS_HIDDEN`, as described below |

The DLL finds the install directory from its own module path (`GetModuleFileNameW` on the DLL's `HMODULE`), never from a registry value. The DLL and the executable are in the same directory, so this still works after the app is moved.

`GetState` answers `ECS_ENABLED` when all of these hold:

- `InputFormat::from_path` admits every selected file name.
- No selected item is a folder (`SFGAO_FOLDER` without `SFGAO_STREAM`). A directory named `spark.csv` hides the menu even next to a file.
- The selection has a common target.

It uses only file names and cached shell attributes, except for a selection with a `.ts`. For such a selection it answers `E_PENDING` when `fOkToBeSlow` is `FALSE`, and reads the first bytes of the file when Explorer asks again with `TRUE` ([decision and limits](../../../architecture/decisions/ambiguous-extensions-in-menus.md)).

### Subcommands

There is one instance per format. Subcommands have no registered CLSID of their own.

- `GetTitle` returns `"to Parquet"` and so on, from `menu_label_for`, the same labels as the registry verbs.
- `GetState` returns `ECS_ENABLED` if `offers` holds for this target and all selected items, otherwise `ECS_HIDDEN`. For a selection with a `.ts` it takes the verdict of the top-level command and reads nothing.
- `Invoke(IShellItemArray)` resolves the filesystem path of every item (`GetDisplayName(SIGDN_FILESYSPATH)`), silently skips any that do not resolve, and starts one detached process for the whole batch:

  ```
  "<dir>\iqleb-app.exe" convert-silent "<path1>" "<path2>" ... --to <fmt>
  ```

`Invoke` returns immediately and never blocks Explorer on a conversion. When the selection would overflow one command line (30,000 UTF-16 units, counting the program path and the quotes around every path with a space), it starts one process for each share of the batch. A share that cannot start does not stop the others.

Explorer hands the entire selection to this single `Invoke` call, unlike classic verbs, which start one process per file. One process therefore converts the batch in parallel and reports one toast, and the limit of 15 files of the registry menu (`MultipleInvokePromptMinimum`) does not apply. [Notifications](../../windows-context-menu.md#notifications) and [Known limitations](../4-known-limitations-v1.md#known-limitations-v1) describe the behavior that the user sees, the console output and the `.txt` refusal.

Apart from the short `.ts` check, files are examined only in the started process, never in `GetState`, which runs while the menu opens.

"Open in Excel" is the same type with another action. It is `ECS_ENABLED` for exactly one Parquet, SQLite or JSON file, and its `Invoke` starts `"<dir>\iqleb-app.exe" open-in-excel "<path>"` ([what it does](../../windows-context-menu.md#open-in-excel)).

### DLL exports

The DLL exports `DllGetClassObject`, which serves only `CLSID_CONVERT_COMMAND`, and `DllCanUnloadNow`. `ThreadingModel` is `STA` in the manifest, which Explorer expects. There is no `DllRegisterServer`: registration is entirely the job of the manifest, and the DLL writes nothing to the registry.

On Windows MSVC, rustc generates the export definition of the DLL. The linker reports LNK4104 for these COM entry points, because they are not marked `PRIVATE` in its import library. The shell extension and the desktop app library, which also links these exports through the shared `identity` dependency, therefore allow rustc's `linker_messages` lint on Windows MSVC only. Linker diagnostics stay enabled elsewhere in the workspace.

## Implementation and tests

| File | Role |
|---|---|
| `src-tauri/shell-ext/src/command.rs` | The handler |
| `src-tauri/shell-ext/src/stream_check.rs` | The `.ts` check |
| `src-tauri/src/shell/registry.rs` | The registry verbs |
| `xtask/src/sparse_manifest.rs` | The manifest, written by `cargo xtask gen-sparse-package` |
| `src-tauri/shell-ext/tests/linker.rs` | A fresh build that checks the build output for LNK4104 and resolves both exports from the DLL |
| `src-tauri/shell-ext/src/bin/iqleb-menu-probe.rs` | The in-process menu probe, which also checks that `DllGetClassObject` can activate the handler |
