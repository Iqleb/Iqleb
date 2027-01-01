# Ambiguous file extensions in file-manager menus

This record states when a file-manager menu may look inside a file whose extension has two meanings, and how the Windows 11 menu does it for `.ts`.

- Status: Accepted
- Date: 2026-12-30

## Context

`.ts` names an MPEG transport stream and, far more often, TypeScript source or a Qt Linguist file. A menu entry on every `.ts` file would therefore mostly appear on files that Iqleb cannot convert. The question is whether a menu can tell the two apart without becoming slow.

### Windows 11 menu

The package handler gets the selection in `IExplorerCommand::GetState`. Microsoft's contract is that a handler returns `E_PENDING` when `fOkToBeSlow` is `FALSE` and the answer needs slow work. Explorer then asks again on a background thread with `TRUE` ([GetState](https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-iexplorercommand-getstate)).

How the compact menu treats `E_PENDING` is not documented. It was tested on Windows 11 build 26300 on 2026-12-30 with a registered package:

| File | Compact menu | "Show more options" |
|---|---|---|
| Transport stream, 188-byte packets | item shown when the menu opened, flyout complete | item shown |
| Transport stream, 192-byte packets | the same | not tested |
| TypeScript source | no item | no item |
| A stream whose read was made to hang for 5 s | menu opened after 0.3 to 0.4 s, no item | not tested |

### Registry verbs

Windows 10, and Windows 11 without the package, use static registry verbs. A static verb cannot read a file. `AppliesTo` works only on fast properties of the shell. On the test machine `.ts` is a video by its extension alone, so `System.Kind` does not separate the two meanings.

### Linux

Ubuntu 24.04 with shared-mime-info 2.4 lists `*.ts` for both `video/mp2t` and `text/vnd.trolltech.linguist` and decides by content. The two command-line tools differ:

| Tool | Both streams above | TypeScript file |
|---|---|---|
| `gio info` | `video/mp2t` | `text/vnd.trolltech.linguist` |
| `xdg-mime query filetype` | `text/vnd.trolltech.linguist` | `text/vnd.trolltech.linguist` |

No file manager was tried.

### Usage

No figure was found for how many people convert `.ts` recordings from a file manager.

## Product boundary check

The check reads the first bytes of a local file the user has just right-clicked. It stays offline and starts nothing. The [product boundaries](../product-boundaries.md) need no amendment.

## Decision

The Windows 11 handler checks the content of a `.ts` file. Static menus (the registry verbs, the Linux actions and the macOS Quick Action) leave `.ts` out.

| Option | Result |
|---|---|
| A. Keep `.ts` out of every menu | Not chosen: it gives `.ts` recordings no menu entry. It was the fallback, had the live test failed |
| B. Check the content in the Windows 11 handler; keep static menus without `.ts` | Chosen |
| C. One generic entry that reads every file on each right-click | Not chosen: it needs a read for every type, and only one platform can do it |

B is chosen because real support for `.ts` recordings is a goal.

### Limits of the check

- It runs only when the selection holds a `.ts`, and only in the call that may be slow.
- It reads at most 817 bytes of a file, enough for five packets of 188, 192 or 204 bytes. The engine uses the same layout rule, so the menu offers no file the engine refuses for its layout.
- It reads at most eight `.ts` files, and every one in the selection must pass. With more than eight, the entry is hidden.
- It has 250 ms for the whole selection, on one worker thread. While a worker still hangs, no second one starts.
- A selection that holds a `.ts`, `.mts` or `.m2ts` gets no entry when one of its files has no path, such as a file on a phone.
- It skips network paths and drives, cloud files that are not on this computer, devices and symbolic links. It checks each parent from the drive root down and stops at a junction or directory link before inspecting its children.
- Whatever is not known to be a stream gets no entry.

### Rule for other extensions

A menu checks the content only when the other meaning is the usual one and one short read settles it.

- `.mts`, `.db` and `.obj` have a second meaning too and keep their entry without a check.
- `.txt` gets no check either. A one-column list and prose look the same, so the menu offers both kinds of target.

## Consequences

The package manifest lists `.ts`. `GetState` may read a file when Explorer allows a slow answer. For every other extension it still uses names and cached attributes only.

## Recheck trigger

Repeat the tests above on either of these when it appears:

- a Windows release in which the compact menu no longer asks again after `E_PENDING`;
- a file manager on Linux that shows an action by the sniffed type.

## Implementation

| Part | Location |
|---|---|
| The check and its limits | `src-tauri/shell-ext/src/stream_check.rs` |
| `GetState` and `E_PENDING` | `src-tauri/shell-ext/src/command.rs` |
| The layout rule, shared with the engine | `iqleb_formats::transport_stream_layout` |
| The extensions that static menus leave out | `SHELL_EXCLUDED_EXTENSIONS` in `core-formats/src/input_format.rs` |
