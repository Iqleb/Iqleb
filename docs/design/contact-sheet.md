# Contact sheet

The contact sheet is one page that puts each screen of the app beside the artboard it was built from, so a person can see where they differ. This page says how to make and read it, and which artboard belongs to which screen. It is part of the [desktop design system](../../DESIGN.md).

The artboards are those of the design canvas "Iqleb Desktop · Vision 8 · Room to grow", version 21. Only a maintainer can make the sheet, because the canvas is not public. To show a visual change without it, compare screenshots with a [baseline](review-and-maintenance.md#comparing-against-a-baseline).

The sheet is made when it is needed. The pictures and the page are never committed; the repository keeps only this mapping.

## Making the sheet

1. Take the pictures of the app. gui-smoke takes one of every state in the table below ([section 17](review-and-maintenance.md#17-visual-review-screenshot-mode)). A picture of the installed app works too when it is named the same way: `<state>-<width>x<height>-<scheme>.png`, with the inner size of the window and `light` or `dark`.
2. Export each artboard from the canvas by hand, as a PNG at its own size, once in the light and once in the dark theme. Name it `<Artboard>-<width>x<height>-<scheme>.png`, for example `Main-1024x640-light.png`. No script here reads the canvas from the network.
3. Put both in folders of `target/`, which Git ignores, and run the script. It writes `index.html` with a copy of every picture it shows.

On Linux:

```sh
pnpm build
GUI_SMOKE_SCREENSHOTS=target/shots pnpm gui-smoke
node scripts/contact-sheet.mjs --app target/shots --canvas target/canvas --out target/contact-sheet
```

In PowerShell:

```powershell
pnpm build
$env:GUI_SMOKE_SCREENSHOTS = "target/shots"
pnpm gui-smoke
node scripts/contact-sheet.mjs --app target/shots --canvas target/canvas --out target/contact-sheet
```

Attach the folder, zipped, to the issue the comparison was made for. A sheet of a whole run is too large for that: copy the pictures you compared into a folder of their own first, and give that folder to `--app`. The `--canvas` folder can stay whole: an artboard that the mapping names is not reported when it has no picture of the app.

## Reading it

### Pairs

A pair is the artboard on the left and the app on the right, in the same theme, with the name and the size of both. The canvas draws most screens at 1024×640 only, so a picture of 560 or 1280 px stands beside that artboard.

Settle each difference in one of these ways:

- It is meant and has a row in [Canvas items left out](canvas-items-left-out.md).
- It is a defect and gets an issue.
- It is not settled yet: ask a maintainer.

### Without a partner

The list at the top of the page names each of these:

- a picture whose state has no artboard here
- an artboard that the [mapping](#mapping) does not name
- an artboard without a capture in the theme of the picture

The script then ends with exit code 1, as it does when it finds no pair at all. Add a row here, a mark, or the missing capture.

### Left out

The mark "left out" in the mapping stands for what has no partner on purpose. It links to the table that says why.

## Mapping

A cell names its states as the table of [section 8](layout-and-screens/workspace-stage-and-screens.md#8-screens) does. A picture belongs to the widest column it fills: 640 px goes with 560 px, and 320 px too. `scripts/contact-sheet.test.mjs` fails when a state that gui-smoke captures has no row, or a row names a state that is gone.

| State | Screen | 560 px | 1024 px | 1280 px |
|---|---|---|---|---|
| `idle` | Start | `Main` | `Main` | `Main` |
| `returning-list-open`, `returning-list-closed` | Start | `Main-Returning` | `Main-Returning` | `Main-Returning` |
| `drag-over` | Start | `Flow-Drag` | `Flow-Drag` | `Flow-Drag` |
| `whats-new` (with `-en`, `-ar`) | Start | [left out](canvas-items-left-out.md#screens-the-canvas-does-not-draw) | [left out](canvas-items-left-out.md#screens-the-canvas-does-not-draw) | [left out](canvas-items-left-out.md#screens-the-canvas-does-not-draw) |
| `refusal-block`, `status-long-name` (each also `-ar`) | Files that cannot be opened | `Refusal-HEIC` | `Refusal-HEIC` | `Refusal-HEIC` |
| `rows-question`, `split-preview`, `split-refused` (each also `-ar`) | A table too long for one sheet | [left out](canvas-items-left-out.md#screens-the-canvas-does-not-draw) | [left out](canvas-items-left-out.md#screens-the-canvas-does-not-draw) | [left out](canvas-items-left-out.md#screens-the-canvas-does-not-draw) |
| `dropped-locked`, `dropped-unsupported`, `dropped-picture`, `error`; `locked-workbook`, `stage-unread` (each also `-ar`) | Files that cannot be opened | [left out](canvas-items-left-out.md#screens-the-canvas-does-not-draw) | [left out](canvas-items-left-out.md#screens-the-canvas-does-not-draw) | [left out](canvas-items-left-out.md#screens-the-canvas-does-not-draw) |
| `adjust-folder-failed`; `save-to-failed` (also `-ar`) | Table | `Flow-Understood` | `Flow-Understood` | `Flow-Understood` |
| `ready-tabular`, `ready-table` | Table | `Var-Small` | `Flow-Understood` | `Var-Light` |
| `table-type-menu`; `table-type-menu-opened`, `table-all-types-menu` (each also `-ar`); `table-menu-all-types-detected`, `table-menu-all-types-corner`, `table-menu-column-type`, `table-menu-all-types-text` (each with `-en`, `-ar`, `-es`, `-fr`) | Table | `Allt-Column` | `Allt-Column` | `Allt-Column` |
| `open-with` | Table | `OpenIn` | `OpenIn` | `OpenIn` |
| `table-type-card` (also `-ar`) | Table | `Table` | `Table` | `Table` |
| `table-caption-card` (also `-ar`) | Table | `Allt-Text` | `Allt-Text` | `Allt-TSV` |
| `ready-table-ar`, `ready-tabular-ar` | Table | `Var-Arabic` | `Var-Arabic` | `Var-Arabic` |
| `ready-table-pdf` (also `-ar`) | Table | `Calm-Adjust` | `Calm-Adjust` | `Calm-Adjust` |
| `fact-line-wrapped` (with `-en`, `-ar`) | Table | [left out](canvas-items-left-out.md#screens-the-canvas-does-not-draw) | [left out](canvas-items-left-out.md#screens-the-canvas-does-not-draw) | [left out](canvas-items-left-out.md#screens-the-canvas-does-not-draw) |
| `ready-notices`, `notices-latin-first-ar`, `ready-pdf`; `stage-pdf-marks` (also `-ar`) | Notices | `Fmt-PDF-Word` | `Fmt-PDF-Word` | `Fmt-PDF-Word` |
| `excel-date-refusal` (also `-ar`) | Notices | `Refusal-Excel` | `Refusal-Excel` | `Refusal-Excel` |
| `ready-docx`; `notice-token` (also `-ar`) | Notices | `Calm-Notice` | `Calm-Notice` | `Calm-Notice` |
| `inspect-settings` (also `-ar`) | Inspect | `Allt-Columns` | `Allt-Columns` | `Inspect-Table` |
| `inspect-settings-all` | Inspect | `Text-To-Excel` | `Text-To-Excel` | `Text-To-Excel` |
| `inspect-changes`, `inspect-file`, `inspect-view-stored`, `inspect-view-written`, `inspect-view-differences` (each also `-ar`) | Inspect | `Inspect-Table` | `Inspect-Table` | `Inspect-Table` |
| `inspect-picture`, `inspect-outline-slides`, `inspect-outline-cues`, `inspect-outline-folders`, `inspect-outline-model`, `inspect-outline-pages`, `inspect-outline-document`, `inspect-view-structure`, `inspect-view-one-page` (each also `-ar`); `image-settings`, `png-compression` | Inspect | `Inspect-Scan` | `Inspect-Scan` | `Inspect-Scan` |
| `inspect-outline-streams`, `inspect-outline-audio`, `inspect-view-tags` (each also `-ar`) | Inspect | `Fmt-MOV-M4A` | `Fmt-MOV-M4A` | `Fmt-MOV-M4A` |
| `inspect-outline-families`, `inspect-outline-font` (each also `-ar`) | Inspect | `Fmt-Fonts-WOFF2` | `Fmt-Fonts-WOFF2` | `Fmt-Fonts-WOFF2` |
| `sheets`, `ready-image`, `jpg-opaque`, `jpg-clear`, `frames`, `slides`; `stage-picture-pair` (also `-ar`); `sheets-running`, `sheets-stopped` (each with `-en`, `-ar`, `-es`, `-fr`) | Other files | [left out](canvas-items-left-out.md#screens-the-canvas-does-not-draw) | [left out](canvas-items-left-out.md#screens-the-canvas-does-not-draw) | [left out](canvas-items-left-out.md#screens-the-canvas-does-not-draw) |
| `ready-audio`, `stage-tags` (each also `-ar`); `audio-same-format` | Other files | `Fmt-WAV-FLAC` | `Fmt-WAV-FLAC` | `Fmt-WAV-FLAC` |
| `slide-map`, `slide-marks` (each also `-ar`) | Other files | `Fmt-Deck-PNG` | `Fmt-Deck-PNG` | `Fmt-Deck-PNG` |
| `stage-cues` (also `-ar`) | Other files | `Fmt-SRT-VTT` | `Fmt-SRT-VTT` | `Fmt-SRT-VTT` |
| `stage-archive` (also `-ar`) | Other files | `Fmt-ZIP` | `Fmt-ZIP` | `Fmt-ZIP` |
| `stage-model` (also `-ar`) | Other files | `Fmt-OBJ-STL` | `Fmt-OBJ-STL` | `Fmt-OBJ-STL` |
| `stage-pdf-tables` (also `-ar`) | Other files | `Fmt-PDF-Tables` | `Fmt-PDF-Tables` | `Fmt-PDF-Tables` |
| `stage-pages-on-paper` (also `-ar`) | Other files | `Calm-Rest` | `Calm-Rest` | `Calm-Rest` |
| `stage-pages-margin` (also `-ar`) | Other files | `Calm-Adjust` | `Calm-Adjust` | `Calm-Adjust` |
| `on-drop-done` | Converting and done | `Fmt-WAV-Done` | `Fmt-WAV-Done` | `Fmt-WAV-Done` |
| `done`; `scanned-left-out`, `lost-labels`, `camera-data`, `gif-transparency` (each with `-en`, `-ar`) | Converting and done | `Fmt-PDF-Done` | `Fmt-PDF-Done` | `Fmt-PDF-Done` |
| `converting`; `checking-file` (also `-ar`) | Converting and done | `Flow-Running` | `Flow-Running` | `Flow-Running` |
| `stopped`, `failed`, `failed-kept` | Converting and done | `States` | `States` | `States` |
| `done-proof`, `done-proof-check-open`, `done-copy-refused`, `done-ar`; `open-failed` (also `-ar`) | Converting and done | `Flow-Done` | `Flow-Done` | `Flow-Done` |
| `past-result` | Conversions list | `Flow-Done` | `Flow-Done` | `Flow-Done` |
| `past-failed`; `past-partly` (with `-en`, `-ar`) | Conversions list | [left out](canvas-items-left-out.md#screens-the-canvas-does-not-draw) | [left out](canvas-items-left-out.md#screens-the-canvas-does-not-draw) | [left out](canvas-items-left-out.md#screens-the-canvas-does-not-draw) |
| `list-over-stage` (with `-en`, `-ar`) | Conversions list | `RunList` | `RunList` | `RunList` |
| `selection-ready`, `plan-sound-settings`; `plan-kinds-ready`, `plan-sound`, `plan-set`, `plan-settings` (each with `-en`, `-ar`); `plan-ready`, `plan-bulk` (each also `-ar`); `plan-one-pdf` | Folder plan | `Batch-Plan` | `Batch-Plan` | `Batch-Plan` |
| `plan-kinds-finished`, `plan-lossy`, `plan-lossy-list`, `plan-lossy-list-terminal`, `plan-failed-narrow` (each with `-en`, `-ar`); `plan-done`, `plan-replaced`, `plan-stopped`, `plan-failed` (each also `-ar`); `plan-one-pdf-done` | Folder plan | `Batch-Partial` | `Batch-Partial` | `Batch-Partial` |
| `plan-running` (also `-ar`) | Folder plan | `Batch-Running` | `Batch-Running` | `Batch-Running` |
| `terminal-running`, `terminal`; `terminal-long`, `terminal-copy-refused` (each with `-en`, `-ar`) | Terminal | `Var-Small-Term` | `Terminal-Mirror` | `Terminal-Mirror` |
| `help` (also `-es`, `-fr`); `help-rtl` | Help, Settings and search | `Help` | `Help` | `Help` |
| `search`; `search-groups`, `search-nothing`, `search-values` (each also `-ar`, `-es`, `-fr`) | Help, Settings and search | `Palette` | `Palette` | `Palette` |
| `about` (also `-ar`, `-es`, `-fr`) | Help, Settings and search | `About` | `About` | `About` |
| `about-old` (also `-ar`) | Help, Settings and search | `About` | `About` | `About` |
| `help-cli`, `help-formats`, `notices`, `settings-files`, `settings-appearance`, `settings-presets` (each also `-ar`, `-es`, `-fr`); `presets-newer` (also `-ar`); `settings-kept-aside-start`, `settings-kept-aside-file`, `settings-not-saved` (each with `-en`, `-ar`) | Help, Settings and search | [left out](canvas-items-left-out.md#screens-the-canvas-does-not-draw) | [left out](canvas-items-left-out.md#screens-the-canvas-does-not-draw) | [left out](canvas-items-left-out.md#screens-the-canvas-does-not-draw) |
| `settings-keyboard`, `settings-keyboard-system`, `settings-keyboard-modifier`; `settings-keyboard-held` (also `-ar`, `-es`, `-fr`) | Help, Settings and search | `Shortcuts` | `Shortcuts` | `Shortcuts` |
| `width-handles` | Help, Settings and search | `Settings` | `Settings` | `RunList` |
| `settings` (also `-ar`, `-es`, `-fr`); `bar-beside-settings` | Help, Settings and search | `Settings` | `Settings` | `Settings` |

These artboards have no state:

| Artboard | Mark |
|---|---|
| `X1-Stage`, `X2-Ledger`, `X3-Routes`, `X4-Desk`, `P1-Line`, `P2-Target`, `P3-Drawer`, `P4-Panel`, `P5-Palette`, `P6-Canvas`, `P7-Inspect`, `P8-Quick` | [left out](canvas-items-left-out.md#artboards-that-are-not-a-screen-of-the-app) |
| `Addons-Adding`, `Addons-Available`, `Addons-Changed`, `Addons-Choose`, `Addons-Details`, `Addons-Enabled`, `Addons-Found`, `Addons-Off`, `Addons-Update`, `Year-After`, `Year-Found`, `Year-Offline`, `Year-Update`, `Conn-Fails`, `Refusal-Addons`, `Settings-On`, `Settings-Off`, `Settings-Managed`, `Terminal-Typed` | [left out](canvas-items-left-out.md#artboards-that-are-not-a-screen-of-the-app) |
| `Calm-Audit`, `Calm-Bar`, `FirstLight`, `Glow`, `Icons`, `Inspect-Views`, `Keyboard`, `Motion`, `Options-Map`, `TopBar` | [left out](canvas-items-left-out.md#artboards-that-are-not-a-screen-of-the-app) |
| `Fmt-Photos-WEBP`, `Var-Dark`, `Installer` | [left out](canvas-items-left-out.md#artboards-that-are-not-a-screen-of-the-app) |
