# Known limitations (v1)

This page lists the limits of the Explorer menu that a user can notice.

## Where the menu appears

- On Windows 11, until a signed release ships, the menu is behind **Show more options** (**Shift+F10**). The compact menu accepts only `IExplorerCommand` handlers from apps with MSIX identity, never classic registry verbs. The handler and the sparse package are implemented and can be tested, but the package must be signed with the release certificate, so it reaches users with the signed installer. Until then, registration falls back to the registry verbs. Windows 10 is not affected: its only menu shows the entry at the top level.
- A Microsoft Store install shows no entry on types that Windows does not know, such as `.parquet` on a PC without an app for it. It cannot write the [keys](../windows-context-menu.md#file-types-windows-does-not-know) that Explorer needs.
- A `.ts` recording has no entry in the registry menu. In the Windows 11 package menu it has none when it is on a network drive, is not downloaded from the cloud, is one of more than eight selected `.ts` files, or starts in the middle of a packet ([limits](../../architecture/decisions/ambiguous-extensions-in-menus.md#decision)). The command line, the file picker and drag and drop still read it.
- The menu is for Windows only. See [Linux](../linux.md) for the file-manager actions and [macOS](../macos.md) for the Finder Quick Action.

## Plain-text files

Every `.txt` gets the table formats, and a file that is not a table is refused when the conversion runs. Menus are registered per extension, and the menu does not look into a `.txt`, because a one-column list and prose look the same. Prose files therefore show the table formats beside Word and Markdown, which convert them.

For a table format, `convert-silent` first checks the file (`iqleb_core::txt_looks_non_tabular`). When no delimiter recurs in the first 10 non-empty lines, it refuses the file with a failure toast that explains why. The check is a heuristic:

- A single-column `.txt` list is refused too, by design. To declare its shape, rename it to `.csv` or open it in Iqleb.
- Prose with a delimiter on every sampled line still passes.

## Several selected files

| | Registry menu | Windows 11 package menu |
|---|---|---|
| Processes | One per file | One for the whole selection; several only when the selection overflows one command line |
| Toasts | One per file, in whatever order the files finish | One per process, for its whole batch |
| More than 15 selected files | Explorer hides per-item verbs entirely (`MultipleInvokePromptMinimum`, which Iqleb does not raise) | No such limit, because `IExplorerCommand::Invoke` receives the whole selection in one call |

In the package menu, a selection of different file types shows only the targets that every selected file has. When there is none, or when the selection contains a folder, the entry is hidden.

## Progress and cancellation

A menu conversion shows no progress and has no cancel control. The result appears only at the end, in the [toast or message box](../windows-context-menu.md#notifications). To follow or cancel a conversion, use the desktop app.

## Toast sender

Without package identity, toasts are attributed to "Windows PowerShell", the fallback identity (AUMID) that `notify-rust` uses for unpackaged apps. This applies to Windows 10 and to development and other unpackaged runs. With the Windows 11 package registered, toasts use Iqleb's own AUMID. Delivery is the same either way, and failures fall back to a message box.

## Parquet codec

Menu conversions always use Snappy, which is also the default of the command line. The codec picker of the desktop app is not available in the menu.
