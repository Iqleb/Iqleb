# Part 3 — Machine checks

These checks are commands. Paste the output of each into the record. Each section
ends with the output recorded so far.

## A · The flyout, asked directly — MACHINE

`iqleb-menu-probe` asks the real COM object the questions Explorer asks, in the
same order: `CoCreateInstance`, `GetState`, `EnumSubCommands`, and `GetState` on
each subcommand. It compares the answers with the targets the conversion matrix
allows for the menu, and exits non-zero on any mismatch.

This covers checks 1 and 2 of
[Part 4](5-part-4--checks-only-a-person-can-make.md) except for the rendering.
Whether Explorer draws the result in the compact menu is Explorer's own decision
and stays a human check.

```powershell
$probe = ".\target\release\iqleb-menu-probe.exe"
$files = Get-ChildItem .\data\test_datasets\images -File |
    Where-Object { $_.Name -ne 'MANIFEST.md' } | ForEach-Object FullName
& $probe @files
& $probe --together .\data\test_datasets\images\sample.png .\data\test_datasets\sample\csv\customers_sample.csv
```

Do not use `-Exclude` to drop `MANIFEST.md`. With `-File` and no wildcard in the
path it silently matches nothing, and the probe then reports "no files to probe".

The `Activation:` line of the output says what the run proves:

| Activation line | What it proves |
|---|---|
| `CoCreateInstance through the system's registration` | The handler's logic, and also that the package is registered and its DLL loads |
| `in-proc DLL …`, from `--in-proc` | The handler's logic and nothing about registration. A record made this way must say so |

Expected results:

| Selection | Menu |
|---|---|
| Any image except `.svg`, `.psd`, `.psb` and camera RAW | The eleven image targets and PDF |
| `.psd`, `.psb` and camera RAW | The same twelve targets, each marked (beta) |
| `.svg` | PNG and PDF, both marked (beta) |
| `control.docx` | The five DOCX targets: Markdown, plain text, HTML, EPUB and ODT. The menu is built from the matrix and the extension, not from the file content. Invoking a target must still refuse this malformed fixture safely |
| `sample.png` with `sample.webp` and `sample.tif` | The eleven image targets and PDF |
| `sample.png` with `control.docx` | Hidden, because no target serves both files |
| `sample.png` with `customers_sample.csv` | PDF only |
| `customers_sample.csv` with `customers_sample.xlsx` | The targets both allow. CSV and XLSX each drop out as targets |

The top-level entry appears only when at least one output format serves the whole
selection. It is not enough that every file is readable: the flyout would then
open empty.

### Record of 2026-08-09, registered package

Windows 11 Home, build 26200. In that build the matrix had twelve output
formats. It offered no target for a DOCX file, and no PDF, TGA, PNM, QOI, ICO or
ICNS target for an image:

```text
Activation: CoCreateInstance through the system's registration
Subcommands expected: 12, one per OutputFormat

| Selection | Menu | Targets offered | Matches the matrix |
|---|---|---|---|
| `animated.gif`   | shown  | png, jpg, bmp, tiff, webp, gif | yes |
| `control.docx`   | hidden | -                              | yes - nothing here is readable |
| `oriented.jpg`   | shown  | png, jpg, bmp, tiff, webp, gif | yes |
| `photo.jpg`      | shown  | png, jpg, bmp, tiff, webp, gif | yes |
| `sample.bmp`     | shown  | png, jpg, bmp, tiff, webp, gif | yes |
| `sample.gif`     | shown  | png, jpg, bmp, tiff, webp, gif | yes |
| `sample.jpeg`    | shown  | png, jpg, bmp, tiff, webp, gif | yes |
| `sample.jpg`     | shown  | png, jpg, bmp, tiff, webp, gif | yes |
| `sample.png`     | shown  | png, jpg, bmp, tiff, webp, gif | yes |
| `sample.tif`     | shown  | png, jpg, bmp, tiff, webp, gif | yes |
| `sample.tiff`    | shown  | png, jpg, bmp, tiff, webp, gif | yes |
| `sample.webp`    | shown  | png, jpg, bmp, tiff, webp, gif | yes |
| `UPPERCASE.PNG`  | shown  | png, jpg, bmp, tiff, webp, gif | yes |
exit 0
```

Multi-selections of the same run:

```text
| sample.png + sample.webp + sample.tif | shown  | png, jpg, bmp, tiff, webp, gif | yes |
| sample.png + control.docx             | hidden | -                              | yes - nothing here is readable |
| sample.png + customers_sample.csv     | shown  | *(none)*                       | yes |
```

In the last row both files were readable, so the handler of this run showed the
entry although no target served both: the flyout was empty. The next record shows
the handler that hides the entry.

### Record of 2026-08-09, in-process DLL

Windows 11 Home, build 26200, `--in-proc` against the freshly built DLL, so it
proves the handler and nothing about registration.

Pass `--dll` explicitly. The default search prefers `dist\iqleb-win11-dev\` over
`target\release\`, and only the activation line tells you which DLL was loaded.

```powershell
$probe = ".\target\release\iqleb-menu-probe.exe"
$dll   = ".\target\release\iqleb_shell_ext.dll"
& $probe --in-proc --dll $dll --together .\data\test_datasets\images\sample.png .\data\test_datasets\sample\csv\customers_sample.csv
& $probe --in-proc --dll $dll --together .\data\test_datasets\sample\csv\customers_sample.csv .\data\test_datasets\sample\excel\customers_sample.xlsx
```

```text
| sample.png + customers_sample.csv             | hidden | -                              | yes - no target serves the whole selection |
| customers_sample.csv + customers_sample.xlsx  | shown  | parquet, arrow, json, jsonl    | yes |
```

The second row checks that a selection of one family keeps its entry when its files
share only some of their targets: CSV and XLSX each drop out. All thirteen single-file
rows and `sample.png + sample.webp + sample.tif` gave the same result as in the
first record, exit 0.

## B · Sampled extensions and targets — MACHINE

This check runs the real binary over real files. The test that pins the matrix,
`the_matrix_is_unchanged_by_families`, only compares one constant with another.

The check covers 8 of the image extensions and 13 targets: PDF, 6 of the 11 image
targets and 6 tabular ones. The 56 image and image-to-PDF pairs must convert, and
the 48 cross-family pairs must be refused.

Part 2 builds the app and the DLL but not the CLI, so build that first:

```powershell
cargo build --release -p iqleb-cli
```

```powershell
$iqleb   = ".\target\release\iqleb.exe"
$src     = ".\data\test_datasets\images"
$out     = Join-Path $env:TEMP "iqleb-image-sweep"
$targets = "png","jpg","bmp","tiff","webp","gif","pdf","parquet","arrow","csv","json","jsonl","xlsx"
Remove-Item -Recurse -Force $out -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $out | Out-Null

$fail = 0
$rows = foreach ($ext in "png","jpg","jpeg","bmp","tif","tiff","webp","gif") {
    $row = [ordered]@{ source = ".$ext" }
    foreach ($t in $targets) {
        $dest = Join-Path $out "$ext-to-$t.$t"
        & $iqleb convert "$src\sample.$ext" --to $t -o $dest *> $null
        $ok       = ($LASTEXITCODE -eq 0) -and (Test-Path $dest)
        $expected = $targets.IndexOf($t) -lt 7
        if ($ok -ne $expected) { $fail++ }
        $row[$t] = if ($ok) { "ok" } else { "refused" }
    }
    [pscustomobject]$row
}
$rows | Format-Table -AutoSize
"mismatches: $fail"
```

A refusal reads:

```text
Converting PNG to PARQUET isn't supported — PNG is image data, and PARQUET is
tabular data. Iqleb has no converter between these two formats.
```

### Record of 2026-08-09, conversions

96 conversions attempted, 0 mismatches. This run did not include the `pdf`
column.

| source | png | jpg | bmp | tiff | webp | gif | parquet | arrow | csv | json | jsonl | xlsx |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| .png | ok | ok | ok | ok | ok | ok | refused | refused | refused | refused | refused | refused |
| .jpg | ok | ok | ok | ok | ok | ok | refused | refused | refused | refused | refused | refused |
| .jpeg | ok | ok | ok | ok | ok | ok | refused | refused | refused | refused | refused | refused |
| .bmp | ok | ok | ok | ok | ok | ok | refused | refused | refused | refused | refused | refused |
| .tif | ok | ok | ok | ok | ok | ok | refused | refused | refused | refused | refused | refused |
| .tiff | ok | ok | ok | ok | ok | ok | refused | refused | refused | refused | refused | refused |
| .webp | ok | ok | ok | ok | ok | ok | refused | refused | refused | refused | refused | refused |
| .gif | ok | ok | ok | ok | ok | ok | refused | refused | refused | refused | refused | refused |

## C · Quality, lossless and strip-metadata — MACHINE

This check shows what the quality, lossless and metadata options do in the
engine. The desktop app offers a control for the first two; camera data is never
carried into an image output, so no setting for it is listed. Run the commands
from the repository root:

```powershell
$iqleb = ".\target\release\iqleb.exe"
$src   = ".\data\test_datasets\images"
$out   = Join-Path $env:TEMP "iqleb-image-knobs"
Remove-Item -Recurse -Force $out -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $out | Out-Null

foreach ($q in 1, 50, 95) {
    & $iqleb convert "$src\photo.jpg" --to jpg --quality $q -o "$out\q$q.jpg" *> $null
    "--quality {0,2}: {1,7} bytes" -f $q, (Get-Item "$out\q$q.jpg").Length
}
foreach ($t in "png","bmp","tiff","webp","jpg","gif") {
    $err = & $iqleb convert "$src\sample.png" --to $t --lossless -o "$out\ll.$t" 2>&1 | Out-String
    "{0,-5} --lossless: exit {1} {2}" -f $t, $LASTEXITCODE, ($err.Trim() -replace '\s+', ' ')
}
& $iqleb inspect "$src\oriented.jpg" --json
& $iqleb convert "$src\oriented.jpg" --to png --strip-metadata -o "$out\oriented.png" *> $null
& $iqleb inspect "$out\oriented.png" --json
```

The output must show three behaviors. Each is intended, although it can look like
a bug:

- Quality changes the file size for JPEG and for no other target. PNG, BMP, TIFF,
  WebP and GIF produce byte-identical output at quality 1 and 95.
- `--lossless` is refused for JPEG and GIF, with a message that says why, and
  accepted for the other four. WebP encodes losslessly with or without the
  option, because the pure-Rust stack has no lossy WebP encoder.
- The rotation is applied to the pixels and no EXIF survives, with or without
  `--strip-metadata`. The EXIF orientation is applied while the file is read, so
  a 96×64 source with `Orientation=6` already inspects as 64×96. The reported
  size is always the upright one, not the stored one, and the outputs are 64×96
  too.

### Record of 2026-08-09, options

```text
--quality  1:    9211 bytes
--quality 50:   64300 bytes
--quality 95:  195984 bytes        (photo.jpg source: 94961 bytes)

quality at 1 vs 95, other targets:
  png     922218 vs   922218   identical
  bmp     921654 vs   921654   identical
  tiff    921810 vs   921810   identical
  webp    418578 vs   418578   identical
  gif     221047 vs   221047   identical

--lossless:  png ok   bmp ok   tiff ok   webp ok
             jpg exit 1: "JPEG — its compression is lossy by design — choose
                          PNG, BMP, TIFF or WebP for lossless output."
             gif exit 1: "GIF — it is palette-quantized by design — …"

oriented.jpg inspect:     64 x 96, RGB8, 1 frame
  -> png   64x96   EXIF marker present: False
  -> jpg   64x96   EXIF marker present: False
  -> webp  64x96   EXIF marker present: False
  -> tiff  64x96   EXIF marker present: False
  without --strip-metadata: EXIF marker present: False

animated.gif inspect:     64 x 64, RGBA8, 3 frames
```

## D · Settings persistence, at the file — MACHINE

The app writes `settings.json` through a Rust command, not `localStorage`. It
merges the file key by key, so an older file gets the defaults of newer settings
and is not refused as a whole.

| Build | Folder of `settings.json` |
|---|---|
| Debug (`pnpm tauri dev`, `pnpm tauri build --debug`) | `%APPDATA%\com.iqleb.desktop.dev\`, apart from an installed Iqleb's |
| Release | `%APPDATA%\com.iqleb.desktop\`, the same as the installed app's |

Read the file of the build under test, here a debug build:

```powershell
Get-Content "$env:APPDATA\com.iqleb.desktop.dev\settings.json" -Raw
```

Run it before check 5 of [Part 4](5-part-4--checks-only-a-person-can-make.md) and
again after it, and record both. The three image keys are `imageQuality`,
`imageLossless` and `imageStripMetadata`.

### Record of 2026-08-09, settings

Before check 5 the file did not exist, because the app had never run on that
machine. The state after check 5 was not recorded, because check 5 was not run.

## E · The panel's wiring — MACHINE

`gui-smoke` drives the built UI in headless Chromium with the Tauri host
stubbed. It covers the image panel replacing the Parquet one, both controls
being present, lossless disabled for JPG, quality live for JPG and not offered
for PNG, and the options reaching `convert_file`.

```powershell
$env:CHROME = "C:\Program Files\Google\Chrome\Application\chrome.exe"
pnpm build
pnpm gui-smoke
```

Outside CI, `gui-smoke` skips and exits 0 when it finds no browser, so a record
that does not show the assertions running proves nothing. When `$CHROME` names no
existing file, it looks for an installed browser.

`cargo xtask preflight` does not set `$CHROME`: it runs `pnpm gui-smoke` with the
environment it inherited. A tool that loads `.claude/settings.json` exports
`$CHROME` to both commands; anywhere else, set it first as above.

### Record of 2026-08-09, panel

`40/40 checks passed`, with Chrome found and driven, not skipped. The ten checks
about images:

```text
ok  FTR-1e an image reports its size and colour instead of rows and columns
ok  FTR-1e the image target offers the image options, not the Parquet ones
ok  FTR-1e the quality, lossless and metadata controls are all present
ok  FTR-1e lossless is disabled for a format that has no lossless mode
ok  FTR-1e quality is live for the one format that reads it
ok  FTR-1e quality says so when the format ignores it
ok  FTR-1e the settings are remembered
ok  FTR-1e the image options are sent with the conversion
ok  FTR-1e a tabular target still gets the codec controls
ok  FTR-1e an animation says how many frames it holds
```

## Implementation

- The probe takes its expected targets from `iqleb_formats::allowed_outputs`,
  without the targets that `OutputFormat::offered_in_menus` leaves out.
- `usesQuality` in `src/formats.ts` is true for `jpg` alone.
