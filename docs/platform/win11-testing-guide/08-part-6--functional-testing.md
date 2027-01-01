# Part 6 — Functional testing

These checks test the context menu in Explorer, and the parts of the desktop app
that the automated window tests cannot reach.

## Context menu

Right-click a file with a convertible extension. A `test.csv` that contains `a,b`
and `1,2` works. [The table of registered extensions](../windows-context-menu/1-registered-extensions-and-their-targets.md)
lists every extension and its targets. This sample covers the common kinds:

- Tables: `.csv`, `.tsv`, `.psv`, `.txt`, `.json`, `.jsonl`, `.ndjson`, `.xlsx`,
  `.xlsm`, `.xls`, `.xlsb`, `.ods`, `.parquet`, `.avro`, `.orc`, `.arrow`,
  `.feather`, `.db`, `.sqlite`, `.sqlite3`
- Documents: `.pdf`, `.docx`, `.md`, `.markdown`, `.html`, `.htm`
- Images: `.png`, `.jpg`, `.jpeg`, `.jfif`, `.bmp`, `.tif`, `.tiff`, `.webp`,
  `.gif`

Check each line:

- [ ] "Convert with Iqleb" appears directly in the right-click menu, not behind
      "Show more options". This is the main purpose of the Windows 11 package.
- [ ] Hovering it opens a flyout with the correct target formats. A `.csv`
      offers the 14 targets in the table of registered extensions, not CSV.
- [ ] Clicking a target format converts the file: the new file appears next to
      the original within a second or two.
- [ ] The toast is branded "Iqleb", not "Windows PowerShell".
- [ ] Shift+F10 or "Show more options" shows "Convert with Iqleb" exactly once,
      not duplicated.
- [ ] Converting a selection of 2 or 3 files converts all of them, and exactly
      one aggregate toast appears ("Converted N files").
- [ ] Opening and closing the menu 10 to 15 times in quick succession on the same
      file leaves Explorer responsive.

Compressed text inputs:

- [ ] `.csv.gz`, `.jsonl.zst`, `.json.zstd`, `.tsv.bz2`, `.csv.xz` and
      `.ndjson.lzma` show the inner format's targets.
- [ ] Compressed and uncompressed tabular inputs convert together, and each
      converted file drops both suffixes: `report.csv.gz` converts to
      `report.parquet`, never `report.csv.parquet`.
- [ ] `.parquet.gz`, `.docx.xz` and `.png.zst` show no entry.
- [ ] A bare `.gz`, a nested `.csv.gz.xz` and a `.zip` are archive inputs and
      offer archive targets.

Documents:

- [ ] `.docx` shows five items: "to Markdown", "to plain text", "to HTML",
      "to EPUB" and "to ODT", and no tabular or image target.
- [ ] `.md` and `.markdown` show "to Word (DOCX)", "to plain text", "to HTML",
      "to EPUB" and "to ODT".
- [ ] The old `.doc` format is not supported and shows no entry.
- [ ] `.html` and `.htm` show three items: "to Word (DOCX)", "to Markdown" and
      "to plain text", and no tabular target. Converting a saved page writes the
      file beside it and never opens a browser or a network connection.

Note any deviation exactly, with a screenshot if possible; see
[Reporting a failure](11-reporting-a-failure.md#reporting-a-failure).

### Covered elsewhere

- Install, uninstall and upgrade:
  [`win11-lifecycle-testing.md`](../win11-lifecycle-testing.md).
- The flyout on the image extensions, the app's quality and lossless panel,
  drag-and-drop and settings persistence:
  [`win11-image-testing.md`](../win11-image-testing.md). It also runs the flyout
  through a headless probe.
- Paths longer than 260 characters (`\\?\`) and file names with unpaired
  surrogates have automated coverage in `core/tests/edge_paths.rs` and
  `shell_common`. The `edge_paths` suite also covers a plain long SQLite path and
  an actionable refusal for a SQLite file name with an unpaired surrogate. How
  Explorer's own `IShellItemArray` handles such paths can only be tested on a
  Windows machine.

## Windows surfaces around the app

`pnpm e2e` ([Real-app tests](../../engineering/real-app-tests.md)) drives the
built window over CDP but cannot reach the operating system around it. Check
these by hand on each build you record:

- [ ] Native Open dialog: Open file shows the Windows dialog, and the chosen file
      loads.
- [ ] Native folder dialog: choosing a save folder shows the Windows folder
      picker, and the conversion writes there.
- [ ] Drag from Explorer: dropping a file from Explorer onto the window loads it.
- [ ] Explorer context menu: the checks above.
- [ ] Windows toasts: the toast checks above.

## Stage header menus

These checks cover the More and Open with buttons at the end of the stage
header. They need the desktop app only, not the context menu. Record
the date, the build and each result in the pull request.

1. Open a CSV file. Choose Open with, then Default app: the file opens in the
   app Windows has set for CSV. Choose Open with, then Show in folder:
   Explorer opens the folder with the file selected.
2. Convert a file to XLSX. On the done face choose Open with, then Default
   app: the XLSX result opens. Show in folder selects the result.
3. Open a CSV file, delete it in Explorer, then choose Open with, then
   Default app: the panel says "That file is no longer there" and names the
   file and its folder. Nothing opens.
4. Convert a file, then choose More, then Remove from the list: the row
   leaves the Conversions list at once and the source and the result are
   still in their folders. Close Iqleb and start it again: the row is still
   gone.
5. Choose More, then Copy the file name, and paste into Notepad: the text is
   the name the header showed, with its extension.
6. Note which app Windows opens a CSV file with (double-click one in
   Explorer). In Iqleb open a CSV file and choose Open with, then Choose
   another app…: the Windows "Open with" dialog appears over the Iqleb
   window, has no "Always" choice, and the Iqleb window takes no clicks
   while it is open. Pick Notepad: the file opens in Notepad.
7. Choose Open with, then Choose another app… again and press Cancel or
   Escape: nothing opens, Iqleb shows no error, and the keyboard focus is on
   Open with. Do it once more and click on the Iqleb window beside the dialog:
   it closes, and the next Tab moves the focus in Iqleb.
8. Convert a file and repeat step 6 on the done face: the result opens in
   the chosen app.
9. Double-click the CSV file in Explorer again: it opens in the app noted in
   step 6. The default app for the type is unchanged.
10. Open a CSV file, delete it in Explorer, then choose Open with, then
    Choose another app…: the panel says "That file is no longer there" and
    no dialog appears.

Steps 6 to 10 exercise the `unsafe` call in
`src-tauri/src/commands/open/choose_app.rs`; record a hand review of that
block in the pull request with them.

On Linux, run steps 1, 2, 4 and 5 with the desktop's file manager, and with
no app set for the file's type check that Default app says no application is
set to open it. The Open with menu there has no "Choose another app…" item,
so steps 6 to 10 do not apply. Note in the pull request when Linux was not exercised.

## Splitting a table for Excel

These checks cover the split into sheets and the question before a table that
is too long for one sheet. They need the desktop app and Excel, not the
context menu. Use the mouse only for steps 1 to 6. Record the date, the build,
the Excel version and each result in the pull request.

Make the test file in PowerShell. It has 2,500,000 rows, four cities, one empty
city in every 500,000 rows, and a column `id` that never repeats:

```powershell
$out = [IO.StreamWriter]::new("$env:USERPROFILE\Desktop\orders.csv")
$out.WriteLine("id,city,total")
$cities = "Oslo", "Oslo", "Rome", "Amman"
for ($i = 1; $i -le 2500000; $i++) {
  $city = if ($i % 500000 -eq 0) { "" } else { $cities[$i % 4] }
  $out.WriteLine("$i,$city,$($i % 100).50")
}
$out.Close()
```

1. Open `orders.csv`, choose XLSX and press Convert. The bar says "Counting
   rows" with a rising row number, then "Too many rows for Excel" with
   2,500,000 rows and "Fits on 3 sheets". No error appears, and there is no new
   file on the Desktop.
2. Press Continue on more sheets. The conversion runs to the end. In Excel the
   workbook has 3 sheets with 1,048,575, 1,048,575 and 402,850 rows under a
   header row each, and `id` runs on from one sheet to the next.
3. Open `orders.csv` again, press Convert, then Split by a column. The select
   opens on the stage with "Choose a column", and Convert waits. Choose `city`.
4. Write down the names and row counts of the preview, then press Convert. In
   Excel the sheets have the same names, order and row counts. Oslo needs a
   second sheet, marked "continued" in the preview, and the rows without a city
   have a sheet of their own.
5. Choose `id` in the same select. The refusal under it says that more than 200
   sheets are needed, and Convert waits. Choose `city` again: the refusal goes.
6. Press Convert and then Cancel, once while the rows are counted (with "One
   sheet" chosen) and once while the workbook is written. Each time no new or
   partial file is left on the Desktop, also none with a temporary name.
7. Repeat steps 1 and 3 to 5 with the keyboard only: Tab reaches every button of
   the question, the select and the list of sheets; the arrow keys scroll the
   list; Escape cancels the count and the question; focus is never lost.
8. With Narrator on, press Convert: it reads the question with its row count.
   It reads the refusal of step 5 as the description of the select.
9. Set the language to Arabic and repeat steps 1, 3 and 5. The bar, the select
   and the list run from right to left, `Oslo (2)` keeps its order, and nothing
   is cut or overlaps, also at 200% display scale and in a contrast theme.

## Validation record

| Date | Result | Windows build |
|---|---|---|
| 2026-07-13 | All 8 checks passed | ≥ 22000 |
| 2026-07-18 | All 8 checks passed, plus `.txt`-refusal toast, console output, and filename truncation | ≥ 22000 |
| 2026-07-19 | Passed: full install, uninstall and upgrade lifecycle; see [`win11-lifecycle-testing.md`](../win11-lifecycle-testing.md#findings) | ≥ 22000 |
| 2026-07-19 | Passed: 20-file mixed-extension selection with one aggregate toast; [OneDrive placeholders](#onedrive-placeholders) online and offline | ≥ 22000 |
| 2026-08-09 | Passed: registered again after a rebuild, 25 `ItemType` entries where the earlier package had 12, without `.arrow`, `.feather`, `.db`, `.sqlite`, `.sqlite3` and the image extensions. Flyout probed through the registered package | 26200 |
| 2026-10-31 | Passed: new signed package with 155 `ItemType` entries; see [Record of 2026-10-31](#record-of-2026-10-31). Explorer's rendering, clicks and toasts were not exercised | 26200 |

### Record of 2026-10-31

Windows build 26200, signed package, `iqleb-menu-probe` through the registered
package:

- The menu matched the matrix on all 155 `ItemType` entries. A bare `.lzma` stays
  hidden.
- Compressed and mixed-compression selections matched.
- A 3-file `--together --invoke parquet` converted `report.csv.gz` to
  `report.parquet`, and the sources were unchanged.
- Six single-file conversions through the handler (Markdown, SRT, ASS, XML, JSON,
  HTML) wrote their outputs, and a name clash became `sub (1).srt`.

### OneDrive placeholders

Checked on 2026-07-19 with online-only (cloud) files:

- Online, opening a placeholder hydrates it, and it converts normally.
- Offline, the read fails and Iqleb shows a branded failure toast that names the
  file and the real cause, the "network not available" error of the Windows cloud
  sync provider. Iqleb does not crash, skip the file silently or write a corrupt
  output.

### Not tested yet

These need a machine configured for them. Open an issue if you test one:

- network drives, both mapped drive letters and UNC paths
- the Windows 10 baseline

## Re-testing after a code change

Rebuild, then register again. Windows refuses new content under the same package
version (`0x80073CFB`), so `register-context-menu` unregisters the old package
and retries:

```powershell
git pull
.\scripts\windows\build-and-package.ps1
.\scripts\windows\register.ps1 -RestartExplorer
```

For a repeatable COM check after registration, run
`.\target\release\iqleb-menu-probe.exe`, which `build-and-package.ps1` builds,
with real fixture files as arguments:

| Option | Effect |
|---|---|
| none | Asks the handler through the registered package, one file at a time |
| `--together` | Sends all files as one `IShellItemArray` |
| `--invoke parquet` | Calls the enabled target's `Invoke` with the selection and starts a real conversion. The handler returns before the conversion finishes, so check the resulting files and the source bytes separately |
| `--in-proc` | Tests only a DLL. It does not verify the package registration |

The probe never verifies Explorer's visual rendering.

## Compressed-input validation

Automated tests cover the COM selection path, the compression suffixes in the
manifest, and the registration, repair and cleanup of the registry verbs in a
sandbox.

The manual run of 2026-09-20 used Windows 11 Home build 26200, x64:

- The release app and DLL were built with `scripts/windows/build-and-package.ps1`,
  and the sparse package was signed with the local development certificate.
- The earlier package with the same identity was unregistered, and the new staged
  package was registered. Its manifest contained 39 `ItemType` entries: 33 base
  extensions and all six compression suffixes.

Results:

- `iqleb-menu-probe` activated through `CoCreateInstance` using the system's
  package registration. All 42 combinations of seven text extensions and six
  wrappers, an uppercase `.CSV.GZ` file, and an uncompressed CSV had exactly
  the matrix's targets. Fixture names also included spaces and Unicode.
- Six controls stayed hidden: `.parquet.gz`, `.docx.xz`, `.png.zst`, a bare
  `.gz`, nested `.csv.gz.xz`, and `.zip`. The last three had no archive targets
  in that build. Compressed CSV mixed with either compressed Parquet or an image
  also stayed hidden.
- `--together --invoke parquet` on the 44 supported fixtures invoked the
  registered handler once with the original paths. All 44 Parquet outputs
  contained the expected two rows when independently read with PyArrow;
  every source SHA-256 hash remained unchanged.
- The staged app's `unregister-context-menu` removed the package and six
  deliberately added registry entries for compression suffixes. The
  original development installation's registration was then restored.

Not exercised:

- Explorer's rendering of the compact and classic menus, mouse clicks and toasts
- Windows 10 Explorer's `AppliesTo` evaluation and per-file invocation. The
  Windows 10 registration and repair logic was tested against a sandboxed HKCU on
  Windows 11
- Operating systems other than Windows

## Linker-warning validation

The DLL must link without an `LNK4104` warning for the COM exports
`DllGetClassObject` and `DllCanUnloadNow`. `src-tauri/shell-ext/tests/linker.rs`
checks this on Windows.

The run of 2026-09-22 used Windows 11 Home build 26200, x64.

Build:

- The regression test built a fresh DLL without linker warnings and resolved both
  exports from it.
- A clean debug build and the signed release package build emitted no `LNK4104`
  and no rustc linker warnings. The release build also covers `iqleb_app_lib.dll`,
  which links the shell extension's identity dependency. A targeted lint allowance
  in the app library covers the same warning there.

Registration and conversion:

- The package was signed with the local development certificate. The earlier
  package with the same identity was unregistered, and the new one registered.
- `iqleb-menu-probe` activated the registered handler through `CoCreateInstance`.
  A CSV fixture offered the eight targets expected in that build.
- Invoking Parquet produced one row with `a=1` and `b=2`, confirmed by PyArrow,
  and the SHA-256 hash of the CSV source stayed unchanged.
- The in-process probe also activated the staged release DLL.

Not exercised: Explorer's compact and classic menus, mouse clicks, toasts, and
Windows 10.
