# How the file-manager integration works

This page describes how "Convert with Iqleb" reaches each Linux file manager, what an action runs, and why no action re-encodes a file in its own format.

Linux has no single context-menu API across desktops, so Iqleb uses three independent mechanisms. The installed file manager decides which one applies.

| File manager | Mechanism | Installed to | Filter |
|---|---|---|---|
| Nautilus, Nemo, Caja, elementary Files | Scripts | `${XDG_DATA_HOME:-~/.local/share}/{nautilus,nemo}/scripts/Convert with Iqleb/`; for Caja `${XDG_CONFIG_HOME:-~/.config}/caja/scripts/Convert with Iqleb/` | None |
| Dolphin (KDE) | Service menus | `${XDG_DATA_HOME:-~/.local/share}/kio/servicemenus/` | MIME type |
| Thunar (XFCE) | Custom Actions | `${XDG_CONFIG_HOME:-~/.config}/Thunar/uca.xml` | File name pattern |

The Dolphin and Thunar filters are fixed when the files are generated. The Windows menu instead computes its target list for each file at run time.

## Nautilus and its forks

Nautilus lists the executable scripts of that folder in a Scripts submenu. Nemo, Caja and elementary Files kept the same mechanism. The selected files arrive in an environment variable such as `NAUTILUS_SCRIPT_SELECTED_FILE_PATHS`, one path per line.

Scripts have no extension filter, so they are offered for any selection, and `iqleb convert` accepts or refuses each file. The Windows menu does the same for `.txt`; see its [known limitations](../windows-context-menu/4-known-limitations-v1.md#plain-text-files). A script skips only a file that is already in its target format; see [Same-format re-encodes](#same-format-re-encodes).

## Dolphin

Each target format has a `Type=Application` service menu, a `.desktop` file. `MimeType=` filters it, and `X-KDE-Submenu` groups all of them under one `Convert with Iqleb` submenu. Dolphin shows such a menu only when its `Actions=` key names a `[Desktop Action]` group, which holds the command.

The filter is a MIME type, not an extension, so it is coarser than the conversion matrix. [Registered extensions and their targets](04-registered-extensions-and-their-targets.md#where-dolphin-differs-from-the-extensions) lists the differences.

## Thunar

Each target format has an `<action>` in `uca.xml`, filtered by `<patterns>` such as `*.csv;*.CSV;*.tsv;*.TSV;…`. Every extension of the [targets table](04-registered-extensions-and-their-targets.md#registered-extensions-and-their-targets) has a pattern, so Thunar has none of Dolphin's gaps.

- Thunar matches patterns case-sensitively, and GLib patterns have no case-insensitive form. Each extension therefore carries a lower-case and an upper-case pattern. `IMG_1234.JPG` and `DATA.CSV` get their actions; a mixed-case extension such as `.Jpg` matches neither pattern and gets none.
- Thunar also sorts each file by its MIME type into audio, image, text, video or other files, and shows an action only for the kinds it lists. Every action lists all five and leaves the choice to its patterns.

## The Choose file dialog

The dialog of the desktop app has the same case limit, because the GTK file chooser matches the `*.ext` filter patterns case-sensitively. On Linux the app passes each extension in lower and upper case (`csv` and `CSV`), so `DATA.CSV` is listed. The dialog still hides a mixed-case extension such as `.Csv`, but dropping the file converts it. The filter label is the same on every system, and macOS and Windows get each extension once.

## What an action runs

Every action runs the plain `iqleb` command line, then calls `notify-send` once per batch for a summary. The Windows toast also shows one notification per batch. Linux has no separate silent program like the `convert-silent` verb of the Windows app.

- The notification of a successful batch carries the notes that `iqleb convert` prints to standard error, such as `Converted to JPEG. note: Flattened transparency …`.
- Nautilus lists the notes under each converted file's name, even when other files failed.
- Without `notify-send`, as with a minimal window manager that has no notification daemon, the conversion still happens and only the confirmation is missing.

Every Linux action passes `--skip-existing`, so none replaces a file that already has the output's name. It skips that file, leaves it untouched, exits with 0 and says so in the notification (`1 skipped: output already exists`). The desktop app and the Windows menu write a numbered copy instead.

## Same-format re-encodes

Dolphin and Thunar never offer a file its own format. There is no "to Parquet" for a `.parquet`, and no "to PNG", "to JPEG", "to BMP", "to TIFF", "to WebP" or "to GIF" for an image already in that format.

The reason is the output name. An action runs `iqleb convert` without `-o`, which writes beside the input under the target's extension. For a `.parquet` or a `.png` that is the input's own name, so the command line asks for an explicit destination instead.

- The filters go by the format, not its spelling. Dolphin sees `.jpg`, `.jpeg` and `.jfif` as one `image/jpeg` type, and `.tif` and `.tiff` as one `image/tiff`.
- Dolphin and Thunar show an action only when every selected file matches it. A selection that holds a `.png` and a `.gif` gets neither "to PNG" nor "to GIF".
- Nautilus lists every script for any selection. A script skips a file already in its format, whatever the case of its extension, converts the rest, and names the skipped file in its notification (`photo.png: already PNG, skipped`).

To re-encode in the same format, use the desktop app, which writes a numbered copy such as `data (1).parquet`, or give an explicit destination:

```sh
iqleb convert data.parquet --codec zstd -o data-zstd.parquet
```

The Windows menu offers these re-encodes because its verbs pick the numbered name themselves.

## Implementation and tests

- `cargo xtask gen-linux-actions` (`xtask/src/linux_actions.rs`) generates all three sets from `iqleb_formats::allowed_outputs` and `INPUT_EXTENSIONS`, less the extensions that get no file-manager entry. The Windows surfaces read the same matrix; the Windows manifest generator itself needs only `INPUT_EXTENSIONS`.
- The generated files are not tracked in Git. [`install.sh`](../../../scripts/linux/install.sh) and `smoke-test.sh` generate them into `scripts/linux/` before they use them.
- Each run deletes the files in `nautilus/` and `kde/` that it did not write. It never deletes anything in `xfce/` or elsewhere in the output directory.
- The `cargo test -p xtask` tests in `xtask/src/linux_actions/tests/` check the generated content and, on Unix, that each Nautilus script is executable. Nautilus lists only executable scripts.
- On Windows, `GetState` in `src-tauri/shell-ext/src/command.rs` computes the target list for each file.
- `src/App.tsx` passes the extensions to the file chooser behind `tauri-plugin-dialog`.
