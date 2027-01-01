# Real-app tests

This page describes the real-app harness in `scripts/e2e/`: how to run it on
Windows and Linux, what each scenario checks, and what it cannot reach.

The harness starts the built app, drives its window, and checks facts it reads
from disk or from the real IPC. `gui-smoke` renders the frontend in headless
Chromium against a stubbed Tauri host, so it never reaches the real window, the
real IPC commands or a real conversion.

The harness has two transports behind one driver interface:

| Transport | Platform | App | How it drives the window | Client |
| --- | --- | --- | --- | --- |
| `cdp` | Windows, the default there | `iqleb-app.exe` | The WebView2 window over the Chrome DevTools Protocol | `scripts/e2e/cdp.mjs`, a small CDP client |
| `webdriver` | Linux, the default there | The installed `/usr/bin/iqleb-app` | The WebKitGTK window over W3C WebDriver, through `WebKitWebDriver` (Debian package `webkit2gtk-driver`) | `scripts/e2e/webdriver.mjs`, an HTTP client; there is no `tauri-driver` |

Neither transport adds an npm or cargo dependency.

## Running it on Windows

The harness never builds. Build the shipped exe and the CLI first, alone,
because the release build is a cargo-heavy job:

```powershell
pnpm build
cargo build --release --locked -p iqleb -p iqleb-cli --features iqleb/custom-protocol
pnpm e2e --exe target\release\iqleb-app.exe --cli target\release\iqleb.exe
```

The app embeds `dist\frontend\`, which `pnpm build` writes. The installer
files (`dist\release\`) and the staged folder (`dist\iqleb-win11-dev\`) of
`build-and-package.ps1` lie beside it and are not embedded.

`pnpm e2e` is `node scripts/e2e/run.mjs`. Its options:

| Option | Meaning |
| --- | --- |
| `--exe <path>` | The app to start. Required; without it the harness exits 2 and prints the build command. |
| `--cli <path>` | The command-line tool the scenarios compare against. Defaults to `iqleb.exe` (Windows) or `iqleb` (Linux) beside `--exe`. |
| `--transport <cdp\|webdriver>` | `cdp` runs on Windows only, `webdriver` on Linux only; the default is the one for the platform. |
| `--shots <dir>` | Writes one PNG per scenario face; see [Screenshots](#screenshots). |
| `--only <scenario>` | Runs one scenario. |
| `--install-kind <kind>` | Makes `launch` require that `app_info` reports this `installKind` (`windows-installer`, `windows-zip`, `microsoft-store`, `deb` or `other`), and `cliInstalled` true for `windows-installer`, `microsoft-store` and `deb`. |

Every launch opens a window that comes to the front. Leave the keyboard and
the mouse alone while the harness runs: your key presses and clicks go to the
app and can fail the scenario. The run also replaces what is on the clipboard.

### Results and exit code

The harness prints one line per scenario and a summary line with the three
counts:

- `PASS <scenario>`
- `FAIL <scenario>: <reason>`
- `SKIP <scenario>: <reason>`

It exits 0 only when no scenario failed and the cleanup found nothing left
behind. A `SKIP` does not fail the run, and it never counts as a pass: PR
evidence quotes the summary line with its skipped count.

### Screenshots

`--shots <dir>` names each picture `<scenario>-<face>.png` and fails the
scenario if a screenshot is blank. The harness takes a picture only after
running fades and slides have ended. A scenario that fails also leaves
`<scenario>-failed-<n>.png` of each window that is still open.

When the scratch folder lies in your profile folder, as on Windows, the picture
names that folder `user`, so it does not show your user name.

## Running it on Linux, against the installed .deb

Build the `.deb` first with `scripts/linux/build-deb.mjs` (see
[Building the .deb locally](releases/local-builds.md#building-the-deb-locally)).
Then, on a machine with Docker, such as Windows with Docker Desktop, run:

```sh
node scripts/watch-command.mjs --name e2e-deb -- node scripts/linux/e2e-deb.mjs --deb target/linux/Iqleb_<version>_amd64.deb --shots target/linux/shots
```

`--shots <dir>` mounts `<dir>` and writes the screenshots there;
`--only <scenario>` runs one scenario.

`scripts/linux/e2e-deb.mjs` builds the image of
`scripts/linux/docker/Dockerfile.e2e`, which holds:

- the digest-pinned `ubuntu:24.04` of the build image;
- the `.deb`, installed with `apt`;
- `xvfb`, `webkit2gtk-driver`, `openbox` and Node 22;
- `fonts-noto-core` for Arabic;
- the harness files listed in `HARNESS_PATHS`: `scripts/e2e/`,
  `scripts/locales.mjs`, `src/locales/`, `src/testing/writtenSamples.json`,
  `THIRD-PARTY-NOTICES.md`, `Cargo.toml` and the fixtures the scenarios open.
  They come from `git archive`, as the build's source does.

The script then runs the harness in a container started with `--network none`
and exits with the harness's exit code:

```sh
xvfb-run -a -s "-screen 0 1920x1080x24" sh -c "openbox >/dev/null 2>&1 & exec node scripts/e2e/run.mjs --exe /usr/bin/iqleb-app --cli /usr/bin/iqleb --transport webdriver"
```

### How a Linux launch works

tauri-runtime-wry 2.12.5 (the version in `Cargo.lock`) allows WebKitGTK
automation when `TAURI_WEBVIEW_AUTOMATION=true`, in any build, and wry 0.57
hands the first webview to the automation session. Each launch:

- starts its own `WebKitWebDriver --port=<free port>` in a new process group,
  with `TAURI_WEBVIEW_AUTOMATION=true`, `IQLEB_CONFIG_DIR=<dir>` and fresh
  `XDG_DATA_HOME` and `XDG_CACHE_HOME` directories, so the WebKit profile and
  the settings stay away from any other launch;
- opens a session whose `webkitgtk:browserOptions` names a small wrapper as
  the binary and the input files as its arguments. The wrapper runs
  `/usr/bin/iqleb-app` with those arguments and records its exit code, which
  is how the `Close` checks read the app's exit status.

The image sets `WEBKIT_DISABLE_COMPOSITING_MODE=1` for every launch. Without it,
WebKitGTK screenshots under Xvfb come out blank.

After each scenario the harness kills each launch's process group. At the end it
lists `/proc` and fails if any process of those groups is still alive. This
includes a launch whose app has ended: the recorded id is that of the
`WebKitWebDriver` group, which can outlive the app.

### Clicks, keys and drags

| Gesture | Linux | Windows |
| --- | --- | --- |
| Click | A W3C pointer action at the center of the element | DevTools mouse events at the same point |
| Key | A W3C key action | DevTools key events |
| Drag | One pointer action: it presses at the center of the element, moves in eight steps with the button held and releases at the end | The same steps as DevTools mouse events |

When a control takes another control's place, the app ignores pointer clicks on
it for 500 ms. The harness therefore waits 600 ms before each click, hover and drag.

### Differences between Linux and Windows

Linux differs from Windows in three ways, so a scenario must not rely on the
Windows behavior:

- Close can end the app before `WebKitWebDriver` answers the click. A launch
  counts as closed when the app exits with 0, with or without that answer.
- An object that a page function returns arrives with its keys in another
  order. Compare its values, not its JSON.
- After a click on a button with an icon, the first Shift+Tab stays on that
  button, because WebKitGTK starts at the icon.

WebKitGTK also lays some rules out differently:

- `overflow-wrap: anywhere` makes a box that is as wide as its words a few
  pixels too narrow.
- A flex item whose `max-block-size` is `max-content` keeps its flex basis when
  it is a flex column itself.
- A `1fr` row fills a dialog up to its greatest height.

A scenario that only presses buttons passes in spite of such a fault, for
example when a table shows two rows above an empty window. After a change of the
layout, compare the pictures of both systems side by side.

## How a Windows launch works

Each launch gets a free port and fresh temporary directories under one
`iqleb-e2e-*` root in the system temporary folder:

- `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=<port>` opens
  the DevTools endpoint. WebView2 reads it from the environment; wry 0.57
  (the version in `Cargo.lock`) passes it through.
- `WEBVIEW2_USER_DATA_FOLDER=<dir>` keeps the WebView2 profile, and so
  `localStorage`, away from any installed Iqleb.
- `IQLEB_CONFIG_DIR=<dir>` keeps `settings.json` and the other config files
  away from the user's own.
- Input files are passed as arguments and reach the frontend through
  `take_launch_paths`.

### Cleanup on Windows

The process tree of every launch is killed after its scenario. At the end of
the run the harness lists the `iqleb-app.exe` and `msedgewebview2.exe`
processes. It fails in two cases:

- One of its launches, or a WebView2 process under its root, is still alive.
  The harness also kills that process.
- It cannot remove the root.

An interrupted run kills its launches and removes the root on exit.

The harness uses the process id of an app only until Node reports its exit.
Until then the id stays reserved; afterward Windows can give it to another
program, which the harness would then kill. WebView2 processes that outlive
their app are found by the root in their command line.

### The custom-protocol feature

Without Tauri's `custom-protocol` feature a build is a development build, even
under `--release`: the window loads `devUrl` (`http://localhost:1420`) instead
of the frontend embedded in the exe, and shows nothing unless `pnpm dev` is
running. The harness refuses an app whose window loads the dev URL.

The `iqleb` crate exposes the feature as `custom-protocol`. These build with
`--features iqleb/custom-protocol`:

- `scripts/windows/build-and-package.ps1` and
  `scripts/windows/build-store-msix.ps1`
- the Windows and macOS jobs of `.github/workflows/release.yml`
- `cargo xtask run desktop` without `--dev`, and `cargo xtask run all`

`pnpm tauri build` turns the feature on and `pnpm tauri dev` leaves it off, so
the `.deb` embeds its frontend.

## Scenarios

Each launch starts on a fresh config directory unless the scenario reuses one
on purpose. Where the platforms differ, the scenario asserts the difference.

| Scenario | What it covers |
| --- | --- |
| [`launch`](#launch) | The bundled frontend, the Tauri host and `app_info` |
| [`convert-csv`](#convert-csv) | One CSV file to JSON |
| [`plain-text`](#plain-text) | A one-column list and a prose note, alone and together |
| [`refusal`](#refusal) | Values that Excel cannot hold, and the two ways on |
| [`stop`](#stop) | Stopping one conversion |
| [`folder-plan`](#folder-plan) | A folder as a plan: save locations, failed files, restarts |
| [`folder-stop`](#folder-stop) | Stopping a folder and converting the rest |
| [`every-part`](#every-part) | Every sheet, slide, page or font as one file each |
| [`pictures`](#pictures) | Several pictures as one PDF, and the page preview |
| [`saving`](#saving) | Save to and If it exists |
| [`messages`](#messages) | Losses, notes, refusals and text encodings |
| [`settings-persist`](#settings-persist) | Theme and language over a restart |
| [`window-controls`](#window-controls) | Maximize, Restore, Minimize and Close |
| [`window-size`](#window-size) | The saved window size |
| [`languages`](#languages) | The text of every language |
| [`column-types`](#column-types) | Column types and the type menus |
| [`inspect`](#inspect) | The Inspect panel, the outline and the table views |
| [`width-handles`](#width-handles) | The dragged widths of the list and the panel |
| [`terminal`](#terminal) | The terminal and its shortcut |
| [`looks`](#looks) | Ten states of the window in three sizes and two themes |
| [`previews`](#previews) | The preview and the outline of twelve files |
| [`proof`](#proof) | The check of the new file, Copy summary and Convert again |
| [`command-line`](#command-line) | Copy as command in real shells |
| [`start-and-list`](#start-and-list) | The first start, damaged settings, and the conversions list |
| [`panels`](#panels) | Help, About, the notices and the search |
| [`keyboard`](#keyboard) | Keys, live regions and focus |
| [`missing-webview2`](#missing-webview2) | Windows only: the message without a WebView2 runtime |
| [`no-network`](#no-network) | Requests to other hosts |

### What every scenario checks

A scenario also fails when a window it opened did one of the following:

- printed a console error
- threw an uncaught exception
- left a rejected promise unhandled
- made a request that failed or answered 400 or more

The `FAIL` line lists each problem with the number of the window. With such a
problem, a scenario that would otherwise be a `SKIP` also fails. gui-smoke makes
the same check, [GUARD-1](../design/csp-selectors-and-guards/csp-and-selectors.md#13-csp-and-assets),
with the same function, `pageProblem` in `scripts/e2e/checks.mjs`.

On Windows the DevTools `Runtime` and `Log` domains report these problems from
the first script on. Tauri answers a missing frontend file with `index.html`, so
a missing icon or font shows in gui-smoke, not here.

WebDriver has no such events. On Linux the harness installs its own listeners
(`watchPage` in `scripts/e2e/webdriver.mjs`) once the frontend has rendered:

- They see console errors, uncaught exceptions, unhandled rejections and
  elements whose file did not load.
- They see nothing from before the first render, no failed `fetch` that the
  page handles, and no file named only in a style sheet.

### Converting one file

#### `launch`

- The window loads the bundled frontend, and `window.__TAURI_INTERNALS__`
  answers.
- `app_info` returns the workspace version and the platform (`windows` or
  `linux`).
- On Linux `app_info` also reports `installKind` `deb` and a `distribution`
  string.
- The scenario prints the `installKind` it read, on Windows with `cliInstalled`
  and on Linux with the distribution.

#### `convert-csv`

- A CSV passed on the command line reaches the ready face, and Convert to JSON
  reaches the done face.
- Exactly one output appears beside the source. Its bytes equal what
  `iqleb convert --to json` writes for the same input.

#### `plain-text`

The scenario opens `ids.txt`, a one-column list, and `notes.txt`, a prose note,
first alone and then together.

- The list shows one column `id`, its three rows and the notice "This may not be
  a table". The note shows the document preview and no notice.
- The list's columns and rows and the note's preview text equal
  `iqleb inspect --json`. Each file's offered targets equal
  `iqleb formats --json`. The converted files (CSV, Markdown) are byte-equal to
  `iqleb convert`.
- Together the files open as a file plan that offers the tabular targets for both
  files and proposes Excel. Its result rows and files equal
  `iqleb convert ids.txt notes.txt --to xlsx`. Each result row carries the same
  notice, as the command line warns about both files.

#### `refusal`

Two CSV files are converted to Excel: one with a 40,000-character cell and one
with a date before 1900.

- Both reach the failed face with the refused value and the limit, and no file
  is written. The command line refuses the same files.
- "Choose another format" writes the first as TSV with the whole cell.
- "Read every column as text" writes the second as Excel, and the command line
  reads the old date back from it.

The platforms press "Read every column as text" in different states:

- On Windows it is pressed twice. In the default window, the refusal wraps under
  its heading. With the same file under another name, at 1280x800, the tooltip of
  "Choose another format" covers the button. In a stage under 860 px the refusal
  text lies between the two buttons and nothing overlaps.
- On Linux it is pressed once, in the default window, while that tooltip shows.
  The wrapping and the overlap are not checked there.

#### `stop`

A generated 20,000,000-row CSV is stopped during conversion. The stopped face
shows, and the folder holds only the source.

### Folders, parts and pictures

#### `folder-plan`

A folder of three kinds in two levels holds a file that Iqleb does not read and
a linked folder.

- It opens as a plan that lists the five readable files and nothing behind the
  link.
- With another format for one kind and for one file, Convert writes each result
  next to its original.
- With Save to set, it writes the same results into the same subfolders of the
  chosen folder. With Replace, the bar counts the five older files there.
- After a restart that run still says "Converted 5 of 5 files", names the chosen
  folder and offers Show in folder but no Open.
- Every result equals the bytes of `iqleb convert`, and the originals are
  unchanged.

A folder in which one of four files fails:

- It ends with "Converted 3 of 4 files", Show in folder and a note at the file
  whose decimals were rounded.
- The list says "3 of 4 converted" and names the folder, also after a restart.

A folder in which every file fails:

- The list says "Failed", and the bar does not say where results are saved.
- The files, repaired one after the other, convert with Try the failed files
  again, and none is written twice.

A folder whose list is longer than the smallest window stands at its title when
it opens and when its run is done.

#### `folder-stop`

A folder with one small table and more large ones than the computer converts at
once is stopped as soon as the first result shows.

- The Cancel button says that files already converting are kept.
- The folder then holds only whole results, byte-equal to `iqleb convert`, and
  as many as the bar says.
- The files that were not reached are then made small, so that the run stays
  short. Convert the rest adds their results and writes none twice.

#### `every-part`

Every sheet of a workbook, every slide of a deck and every font of a collection
is chosen in Inspect.

- Before that, Adjust is opened. The scenario fails if Adjust says that there is
  nothing to choose, because Inspect offers the choice of parts.
- The parts become one file each, with the names and the bytes of
  `iqleb convert --page all`, and the app lists each of them.
- A TIFF of 400 pages is stopped as soon as the first page is done. The Cancel
  button says that the pages already converting are kept, and they are whole.
- A deck of 400 slides is stopped as soon as the first slide is done. The Cancel
  button says that the slides already written are removed, and none is left.
  Neither the bar nor the list counts a removed slide as failed.

#### `pictures`

Five files of two kinds are given in the reverse order of their names:

- They open as one plan. The table becomes an Excel file and the four pictures
  become one PDF.
- The PDF is byte-equal to `iqleb convert --combine` with the pictures in the
  order of their names.
- In the list the name of that PDF stands level with its file.

A TIFF of four pages is converted to PDF on A4 with a 20 mm margin:

- The margin lines show while the settings or Inspect are open and not in
  between.
- Each page is drawn with its picture. Its paper, the place and the size of the
  picture and the words below it match the pages of the written PDF.
- The PDF is byte-equal to that of `iqleb convert`.

### Saving and messages

#### `saving`

An older `orders.xlsx` lies beside the file and in a second folder.

- With Add a number, the plan line names `orders (1).xlsx`. With the second
  folder and Replace set in Adjust, it names the file it replaces and then the
  folder.
- After each run every older file but the replaced one is untouched, the new
  file equals the bytes of `iqleb convert`, and the bar says whether an older
  file was replaced.
- A relaunch keeps both settings.
- A folder that was deleted and one that takes no new file (on Linux `/sys`) are
  refused, the second already in the plan line, and nothing is written. Once the
  folder is back, the file is converted into it.

#### `messages`

What the bar says when the file is done, as a loss or as a note:

| Input | Target | Message |
| --- | --- | --- |
| A Stata file with labels | Excel | Loss: the labels |
| A picture with picture details (EXIF) | PNG | Note: the details were left out |
| A transparent picture | JPG | Loss: transparency is white in the file. The bar says so before Convert too. |
| A partly transparent picture | GIF | Loss: written over white |
| A Stata file with labels | Parquet | None |
| A Stata file without labels | Excel | None |
| An opaque picture | JPG | None, before or after Convert |

The scenario also checks these points:

- The line in the bar does not break while it has room.
- A HEIC file is refused with the reason, and a damaged JSON file with the line
  and column.
- Of two CSV files in Windows-1250, one is read after the encoding is chosen in
  Inspect and the other after its second reading is picked. Both are written
  with the right letters.

### Settings and the window

#### `settings-persist`

Theme Dark and language Arabic, chosen on the Appearance page, make the document
`dark` and `rtl`. After Close and a relaunch on the same config directory, with a
fresh webview profile, both are kept and `settings.json` holds them.

#### `window-controls`

Maximize, Restore and Minimize change the real window, read back through
`is_maximized` and `is_minimized`. Close ends the process with exit code 0. On
Linux, a change the Xvfb window manager does not report is a `SKIP` with the
reason, not a pass.

#### `window-size`

- On a fresh config directory the page is 1024 by 640 px inside. With a saved
  size of 900 by 600 px it has that size. Both hold at the first start and after
  three restarts, and `settings.json` then still holds the same numbers.
- A window saved larger than the screen opens inside the work area.
- A maximized window comes back maximized, and Restore gives it the size it had
  before.

On Linux only the equality of the sizes over the restarts is checked.

#### `languages`

For every language in `src/locales/`:

- The start screen and the done face show no missing-key text: no camelCase key
  name, no unfilled `{placeholder}` and no raw plural source.
- The status line shows the platform's wording: `statusRunsOn` on Windows and
  `statusRunsOnLinux`, "Runs on this computer", on Linux.
- The folder shown on the done face uses the platform's separator.
- On Linux the reveal action reads `showInFolderTitleLinux` ("Opens {folder} in
  your file manager") for the real output folder.

#### `width-handles`

At 1280 px, in English and in Arabic, with two conversions in the list and
Settings open, both handles are dragged. After Close and a relaunch on the same
config directory the handles and the drawn islands have the dragged widths, and
`settings.json` holds them as `listWidth` and `panelWidth`.

#### `looks`

Ten states of the window, each at 560x480, 1024x640 and 1280x800, in light and
in dark: `idle`, `settings`, `ready-table`, `inspect-settings`, `done-proof`,
`failed`, `converting`, `stopped`, `plan-ready` and `plan-done`.

- The window has the requested size inside.
- No button of the top bar, the action bar or the status line lies outside it.
- No table hides rows above free room.

With `--shots` every state leaves a picture named
`looks-<state>-<width>x<height>-<theme>.png`, with the mouse away from every
button, for a visual comparison with the artboards of the
[contact sheet](../design/contact-sheet.md).

The scenario names a size that is larger than the screen and leaves it out. It
also leaves out the dark round while a contrast theme is on.

### Tables, Inspect and previews

#### `column-types`

- A CSV converts to JSON untouched. One separated by `~` converts after that
  separator is typed in Inspect. Both outputs equal the bytes of `iqleb convert`
  (with `--delimiter "~"` for the second).
- With the keyboard only, in English and in Arabic, `id` is read as Text and
  `when` as Text and then Date. The file converts to Parquet, and
  `iqleb inspect --json` reports `Utf8` and `Date32`.
- The mouse and then the keyboard choose each of the six types and the detected
  one again. The menu opens on the type in use, and the focus returns to the
  column's type button.
- The menu of one column and the menu of all columns stay inside the stage at
  560, 1024 and 1280 px. They start at the start edge of their button, the right
  edge in Arabic.

#### `inspect`

- The two files of `src/testing/writtenSamples.json` show the counts of
  differences recorded there in the view bar, in the Columns outline and as
  marked cells.
- In English and in Arabic, F6 reaches the stage, the Inspect panel and the
  outline. A drag, an arrow key, Home, End and Enter set the width of the outline
  and of the panel. The last of 40 columns, chosen in the outline, comes into
  sight in the table.
- At 560, 1024 and 1280 px in dark, light and Arabic, the arrow keys go through
  the three tabs and, above 560 px, the three table views. The panel stays inside
  the window, and the outline is drawn from 1280 px.

#### `previews`

Twelve files of the repository are each opened in light and in dark at 1280x800:
a PDF, a Word document, two decks, a video, a FLAC file, subtitles, a ZIP, a font
collection, a font, a 3D model and a photo.

- The stage draws what the file holds: the document, the slides with their hidden
  and chart marks, the streams, the cues, the folders, the faces, the facts, the
  picture, and the page of a picture that becomes a PDF.
- Inspect shows the outline, and a second view (Structure or Tags) only where
  there is one.
- F6 reaches the outline. End, Home and the arrows move through it, and Enter on
  the last row brings its target into sight, also the last of 40 headings.

Further files check long content, the outline and a video:

- In a Markdown and a Word file longer than the view, and in a PDF of three
  tables, every table and block of code has its whole height at 1280x800 and at
  560x480.
- The outline of a deck of about 250 slides stands still without a key. After End
  and Enter the focus stays on its last row.
- In a frame 1280 CSS px wide or more the outline is drawn, and in one just under
  that it is not. The scenario uses a saved width of 1278, because display scaling
  can round 1279 up to 1280.
- A video says nothing about an error, whether no target, a container or an audio
  format is chosen. Convert is disabled for WAV, which cannot carry the AAC sound
  of that video.

### After the conversion

#### `proof`

The new file and its check:

- A CSV with a 17-digit number, converted to Excel, shows that column as text, as
  the workbook holds it, so the table comes from the new file.
- The bar declares the check that `iqleb convert --verify` reports: rows and
  columns for the workbook, the size for a JPG, every pixel for a BMP. It lists
  what the check covers, and calls no JPG lossless or identical.
- A generated 1,000,000-row CSV shows "Checking the file…" before it is done.

Copying:

- Copy summary puts the files, the rows, the check and the version on the
  clipboard, and no folder. The scenario reads the clipboard back by pasting it
  into the search field.
- Copy in the terminal says "Copied" without moving.

Convert again:

- It starts from a finished, a stopped and a failed conversion and uses the
  current settings, while Copy summary keeps the compression the file was written
  with. Both Parquet files equal the bytes of `iqleb convert`.
- The app and the command line get the same limit there,
  `IQLEB_MEMORY_BUDGET_MB=640`, because the row groups of a large Parquet file
  follow the free memory
  ([Conversion Memory](../reference/formats/tabular/parquet-arrow.md#conversion-memory)).
- A past conversion of a workbook's second sheet, started again after a restart,
  waits for the sheet and leaves the file as it was.

In a workbook whose first sheet is hidden, the Sheet control names the sheet that
is shown, and the hidden one can be chosen.

#### `command-line`

The scenario uses a CSV whose name holds a space, an ampersand and an apostrophe,
with gzip chosen in Inspect.

- Copy as command copies the command that is shown.
- With the command-line tool on the path, the command runs in PowerShell, the
  Command Prompt and Git Bash, which must be installed in `Program Files`
  (Windows), or in `sh` and `bash` (Linux). Each writes the bytes that the window
  then writes. The command is passed to each shell as text, not pasted into its
  window.
- The tooltip shows the whole command. It says that the command-line tool is not
  part of this install only when `app_info` reports `cliInstalled` false.

#### `terminal`

At 560x480 and 1280x800, in dark, light and Arabic:

- Control with the backtick opens the terminal, and the same shortcut closes it.
- In light and Arabic, every choice of the header menus and of the table's menus
  can be clicked over the terminal. At 1280x800 the same holds for the heading of
  the settings beside Convert.
- The file is converted again, each time after the result was read back, until
  the log is full. The action bar and the terminal then lie inside the window.
- F6 and Tab reach the log, and Home, the down arrow and End scroll it.

A shortcut changed on the Keyboard page works after a relaunch, and the old one
does nothing. The terminal is open or closed as it was left.

#### `start-and-list`

- The [first light](../design/layout-and-screens/shell-and-frame.md#first-light),
  the glow behind the start screen, shows without a settings file and again after
  a restart.
- A damaged `settings.json` is kept beside the new one, and the status line names
  that file. After a restart it says nothing.
- Column types set to Text in Settings holds after a restart: a CSV shows `129.00`
  as it is written, and Inspect says that every column is read as text. Setting it
  back changes nothing else in `settings.json`.
- Of two conversions, one is removed from the list after its file name was copied.
  After a restart only the other is in the list beside the start screen, and both
  files are still on disk.
- With the original deleted, "Default app" and, on Windows, "Choose another app…"
  say that the file is no longer there, with its name and folder, and not that it
  is unchanged.

### Panels, keys and the system

#### `panels`

- F1 opens Help. The keys reach the text of each of its three tabs and scroll the
  long one to its end.
- About shows the version, the build and the publisher of `app_info`. For an
  installer, a zip or a `.deb`, it shows how that kind is updated, and its button
  asks before it opens the update page. For a Microsoft Store install, it says
  that updates come through Microsoft Store and has no button.
- The third-party notices are the whole `THIRD-PARTY-NOTICES.md` after its title
  and its line for developers. They scroll with the keys, and Back leads to About.
- The search says that nothing matches, in a window without empty space. Enter on
  the format it finds makes that format the target.

#### `keyboard`

The scenario uses keys only, except that a script sets the encoding. It records
every sentence of the live regions.

- A column is set to Text, the target is chosen and the file is converted twice.
  Its name is copied twice and both conversions are removed. Each of these actions
  is said, also when the words are those of the action before.
- 12,000,000 rows are stopped and then converted. The steps at 25, 50 and
  75 percent, the check of the new file and the end are said once each.
- A value too long for Excel, after 300,000 rows that fit, is refused.
- A file that is not UTF-8 is read after its encoding is chosen in Inspect.
- A folder run with a failed file, at 1024 px and heights of 600, 640 and 660 px,
  leaves the focus on the first fix, in sight above the bar.

After each action on a single file the page has said the sentences that the
scenario lists and no other. The focus is where the
[hand-off table](../design/motion-and-accessibility/semantics-and-keyboard.md#announcements-and-focus-hand-offs)
puts it, with its ring, not covered.

#### `missing-webview2`

Windows only, `SKIP` on Linux. The app is started twice with
`WEBVIEW2_BROWSER_EXECUTABLE_FOLDER`, once on an empty folder and once on a
runtime that lacks most of its files.

- Each time a native message box, read through UI Automation, names the Microsoft
  Edge WebView2 Runtime and its Evergreen Standalone Installer and holds no link.
- Closing it ends the app with exit code 1.

This simulates the missing runtime; the installed one stays in place.

#### `no-network`

- Windows: over the whole run, the CDP Network domain and the page's resource
  timing record no request to any host other than the app's own origin and the IPC
  host.
- Linux: the container has no network interface but `lo`, the app starts and
  converts a CSV to JSON, and resource timing records no request to another host.
  WebKitGTK has no Network domain over WebDriver, so on Linux the proof is the
  container having no network at all.

## What stays manual

CDP and WebDriver reach the page, not the operating system around it.

On Windows these stay named manual checks in the
[Windows 11 testing guide](../platform/win11-testing-guide.md):

- the native Open dialog
- the native folder dialog
- a real drag from Explorer
- the Explorer context menu
- Windows toasts

Xvfb with openbox is not a desktop session. The Linux run does not show the
following, which stay in the
[Linux validation checklist](../platform/linux/09-validation-checklist.md):

- a real GNOME, KDE or XFCE session, or Wayland
- a file manager opening the folder
- the native file dialogs
- drag and drop from a file manager
- desktop notifications
- how the desktop entry appears in a real applications menu

## Where it fits

The harness is not part of `cargo xtask preflight`. It is PR evidence for a
change under `src-tauri/**`: record the command, its summary line and the
build in the PR, and say which platforms it exercised.

## Implementation and tests

The scenarios in `scripts/e2e/scenarios/*.mjs` use only the following, so the
same scenarios run on both transports:

- the driver interface: `evaluate`, `click`, `hover`, `drag`, `press`,
  `waitFor`, `text` and `screenshot`
- the shared steps in `scripts/e2e/steps.mjs`
- the helpers `checks.mjs`, `samples.mjs` and `png.mjs` beside it

The pure parts have unit tests in `scripts/e2e/*.test.mjs`, which run in the
node-script-tests step: argument parsing, the DevTools wait, the WebDriver
requests, the PNG check, the sample files, the cleanup and the checks.
