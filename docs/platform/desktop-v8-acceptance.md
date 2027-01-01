# Desktop acceptance record of 2026-12-26

This record says what was tried in the packaged desktop app on 2026-12-26, on which system, and what was not exercised. It covers an unsigned build of version 0.1.0. Where something was not tried, the record says so and why.

The scenario names are those of [Real-app tests](../engineering/real-app-tests.md#scenarios).

## Build and systems

| Item | Windows | Linux |
|---|---|---|
| Source | An unreleased build of version 0.1.0 | The same source |
| Package | `Iqleb_0.1.0_x64-setup.exe`, unsigned, SHA-256 `61f1e6edf5703c9d3ecc212993a51af5b27524ab60f0d1ad8316154cdc5145de` | `Iqleb_0.1.0_amd64.deb`, SHA-256 `788ce1154480be06ae298ca66e174591e41b1ab1d8476dc375585ee737c1ea39` |
| System | Windows 11 Home 26H2, build 26300.10251 | Ubuntu 24.04.5 LTS in a container |
| Web view | WebView2 159.0.4402.78 | WebKitGTK 2.52.6 |
| Settings | A fresh configuration folder for every scenario | The same |
| Language of the hand checks | English; Arabic where a mirrored layout had shown faults before | English |

## Scenarios

- A name in `code` is a scenario that ran in the packaged app. Only `looks` at 150% and in the contrast themes ran in a debug build that was older than the packages.
- "By hand" means a real mouse and real keys in the window. Most hand checks ran in earlier builds: that debug build on Windows, an older `.deb` on Linux. The packages above were checked again for the faults that those builds showed. The faults that remain in the packages are listed under [limits](#limits-of-the-tested-build) and [differences](#differences-between-the-tested-build-and-the-current-version).
- Every scenario passed. `refusal` passed on Windows only when it was repeated, because a tooltip did not open on a button that had come under the resting mouse.

| What was tried | Windows | Linux |
|---|---|---|
| Open files and a folder by button | pass: by hand, the dialogs for files and for a folder | pass: by hand, the dialogs for files and for a folder, opened with Ctrl+O and Ctrl+Shift+O |
| Open by drag and drop | not exercised: no file could be dragged out of Explorer. The window's part (ring, words, the plan after the drop, Convert on drop) passes with the app's own drag events | pass: by hand, a file and a folder dropped from a file manager; five files were held over the window and taken away again |
| Find the targets of a file | pass: `convert-csv`, `plain-text`, `column-types`, `panels` | pass: `convert-csv`, `plain-text`, `column-types`, `panels` |
| Save to and If it exists | pass: `saving`, `folder-plan`; another folder and Replace by hand | pass: `saving`, `folder-plan` |
| Progress | pass: `stop`, `keyboard`, `looks` | pass: `stop`, `keyboard`, `looks` |
| Done, with what was checked | pass: `proof` | pass: `proof` |
| Open, Open with, Show in folder | pass: `start-and-list`; six files in four programs, and one that no program opens, by hand | pass: `start-and-list`; five kinds, their results and a kind without a program by hand |
| An unsupported file (“Iqleb doesn’t convert HEIC”) | pass: `messages` | pass: `messages` |
| A malformed file | pass: `messages` | pass: `messages` |
| A folder that takes no new file | pass: `saving` | pass: `saving`; the folder is `/sys`, which takes no file even from root |
| A folder in which one file fails | pass: `folder-plan`; by hand, with the reason and its place in the file | pass: `folder-plan` |
| Stop, and convert again | pass: `stop`, `proof`, `keyboard`, `folder-stop` | pass: `stop`, `proof`, `keyboard`, `folder-stop` |
| A notice from before the run to the result | pass: `messages`, `plain-text` | pass: `messages`, `plain-text` |
| Pictures to PDF, one and several in order | pass: `pictures`; the order and the pages on paper by hand | pass: `pictures` |
| “Read every column as text” after a restart | pass: `start-and-list` | pass: `start-and-list` |
| A type set for one column and written | pass: `column-types` | pass: `column-types` |
| Copy as command, run in a shell | pass: `command-line` | pass: `command-line`; pasted into a terminal by hand |
| The whole way by keyboard | pass: `keyboard` | pass: `keyboard` |
| With a screen reader | not exercised: no listening test was done. With Narrator on, the texts it is given, their order and the focus were recorded for one file, a canceled one, two failures, a folder, Inspect and the terminal | fail: Orca speaks focus, names and menus, and none of the page's announcements. The [current version](#differences-between-the-tested-build-and-the-current-version) differs |
| Light and dark | pass: `looks`, `previews`; a change of the system's theme with the app open, and four starts in both themes by hand | pass: `looks`, `previews`; the change of the desktop's theme with the app open and dark starts through the settings portal by hand; a desktop that is dark only by the name of its GTK theme starts light (see the [limits](#limits-of-the-tested-build)) |
| A contrast theme | pass: `looks` and by hand in Night sky and Desert | not exercised: GTK has no contrast theme that the web view reports. The browser check draws every screen in forced colors |
| 150% and 200% scaling | pass: `looks` at 150%, by hand at 175%. 200% was not exercised, because Windows does not offer it for this screen | pass: `looks` at 200%. 150% was not exercised: GTK 3 scales in whole steps only |
| Windows of 560 and 1280 px | pass: `looks`, `terminal`, `inspect` | pass: `looks`, `terminal`, `inspect` |
| Arabic from right to left, Spanish, French | pass: `languages`, `settings-persist`; Arabic by hand | pass: `languages`, `settings-persist` |
| Install, use and remove the package | pass: installed for one person without administrator rights and removed again: no file, menu entry, shortcut or entry on the PATH is left | pass: by the build, on Ubuntu 24.04 and Debian 12 without a network |
| No request to the network | pass: `no-network` | pass: `no-network` |

## Screens beside the design

The screens were compared with the design canvas, which is not public. Each was compared in light and dark and in windows of 560, 1024 and 1280 px.

- "Matches" means that only the sample data and what the row names as "on purpose" differ.
- "Corrected" names a part that differed at first and was corrected.
- The mouse of the scenario rests in the middle of the status line. On Linux at 560 px that is "Terminal", which is therefore highlighted there.

| Screen | Windows | Linux |
|---|---|---|
| Start (`idle`) | Matches. On purpose: no first light in these pictures, the search as an icon only in a narrow window, "Add-ons and updates" left out | As on Windows |
| A table ready to convert (`ready-table`) | Matches. On purpose: Choose another file and Open with stand beside Inspect and More, the line of settings is muted, and at 560 px it is left out | As on Windows; the scroll bar of the table is thinner and lies over the edge of the last row |
| Inspect with its settings (`inspect-settings`) | Corrected: the head of the panel. On purpose: no list of columns, no groups that fold, and settings that do not fade out | As on Windows; the scroll bar of the table is thinner and lies over the edge of the last row |
| Converting (`converting`) | Matches. On purpose: the sentence does not name the new file | As on Windows |
| Stopped (`stopped`) | Matches. The design shows a folder run | As on Windows; the scroll bar of the table is thinner and lies over the edge of the last row |
| Refused by Excel (`failed`) | Corrected: the mark at 560 px. On purpose: at 1024 and 1280 px the refusal names Excel's limit and offers another format | As on Windows |
| Finished, with what was checked (`done-proof`) | Matches. On purpose: a third row, and a fourth at 560 px, where the proof and the buttons need it, and no "0 problems" on the bar | As on Windows; the scroll bar of the table is thinner and lies over the edge of the last row |
| A folder before the run (`plan-ready`) | Matches. Corrected: the gray of its counts. On purpose: no "Why" column, and selects as wide as their longest choice instead of 92 px | As on Windows; the tick boxes are those of the web view |
| A folder after the run (`plan-done`) | Corrected: the line and the marks of the failed files. On purpose: no tabs "Failed" and "Waiting", no "Copy report" | As on Windows; the tick boxes are those of the web view |
| Settings (`settings`) | Corrected: the space between its rows. On purpose: no row "Connection" and no strip for a managed computer | As on Windows |

The other screens, among them the Open with menu, the terminal, also in a small window, and the Arabic screens, were compared from the pictures of the browser check, not of the packaged app.

[Canvas items left out](../design/canvas-items-left-out.md) lists what the app leaves out of the design on purpose, with the reasons.

## What was not tried

The [table of scenarios](#scenarios) also marks two checks that were not exercised on Linux: a contrast theme and 150% scaling.

| What | Why, and what was tried instead |
|---|---|
| Dragging a file, five files and a folder out of Explorer | The test setup could not drag from Explorer. The window's own drag events were tried, and a file manager on Linux with a real mouse |
| 200% scaling on Windows | Windows offers the screen of the test computer at most 175%, which was tried by hand. More needs a custom value and signing out. The browser check measures six screens at 200%: the start screen without and with the list, a table, a finished conversion, Settings and a window that fills the screen |
| Listening to Narrator | No listening test was done. The texts a screen reader gets, their order and the focus were recorded |
| The Linux app on GNOME or KDE | The run was in a container with a small window manager |
| The terminal's shortcut on a German keyboard | It needs a hand check at such a keyboard. A test covers the key's place |
| The copied command pasted by hand into three shells | It needs a hand check. A scenario hands the copied command to each shell |
| Two screens with different scaling | It needs a second screen |
| Words read by native speakers | The eleven translations were written and compared by programs only |
| A signed package | No signing certificate was available |
| SmartScreen, Explorer's short menu, removal at a restart | They need a certificate, administrator rights and a restart |
| A computer without the WebView2 runtime and without a network | The test computer has the runtime. The scenario `missing-webview2` starts the app on an empty and on a damaged runtime folder |
| The release candidate itself | None existed. The tested packages are the unsigned build named above |

## Limits of the tested build

Limits that no longer apply are in the [next section](#differences-between-the-tested-build-and-the-current-version).

### Every system

- The "not allowed" pointer that shows after Cancel stays until the mouse moves, because the web view changes the pointer only then.
- The separator between two facts stays at the end of a line that breaks.
- Several files that were opened together carry the name of the first one in the list of conversions.
- The history stores 50 paths of a run. After a restart, a run with more results than that from several folders can name a folder that does not hold all of them.
- In German, Dutch and Polish the buttons of a finished conversion stand in two rows in a window of about 512 px. The window can only be that narrow on a screen that is smaller than its least width of 560 px, for example 1280 x 720 at 250%.
- On a screen that leaves the window less than about 400 x 256 px, the open terminal leaves only its own head in sight.
- The Arabic texts use two names for the program, "Iqleb" and "إقلب".
- No native speaker has read the translations into the eleven languages other than English.

### Windows

- "Copy as command" writes a command for PowerShell.
  - Git Bash reads it only when the path stands in quotation marks, as one with a space does. It drops the backslashes of any other path.
  - The Command Prompt reads it too, unless the path holds `$`, `%`, `^`, `!`, a backtick or a curly double quote.

### Linux

- A desktop that is dark only by the name of its GTK theme, without a settings portal or with one that gives no preference, sees a light window for up to 0.2 seconds at the start. Ubuntu and GNOME report the preference through the portal, so the start is dark there.
- GTK draws the list that a drop-down list opens. With Light chosen on a dark desktop, that list can be dark.
- On a desktop without a list of default programs, installing the package makes Iqleb the program for the kinds it reads, and "Default app" then opens a second window of Iqleb. An Ubuntu desktop brings such a list; this was not tried on one.
- After a mouse click on a button with an icon, the first Shift+Tab stays on that button.

## Differences between the tested build and the current version

The current version behaves differently from the tested build in these cases. This record covers only the tested build, and the table does not list every change to the conversion engine since.

| Case | Tested build | Current version |
|---|---|---|
| Enter in Narrator's scan mode on Windows | It can leave the window without the keyboard until you leave the window and come back | Iqleb notices that the page lost the keyboard and [takes it back](../design/motion-and-accessibility/semantics-and-keyboard.md#the-keyboard-that-windows-loses) |
| A click beside the "Choose another app…" dialog of Windows | The dialog closes and no window has the keyboard until the next click. Escape is not affected | When no window is in front afterward and the mouse is over Iqleb, Iqleb takes the keyboard back |
| The screen reader Orca on Linux | It speaks the focus, names and menus, and none of the sentences about a conversion | Iqleb announces those sentences itself. The [Linux page](linux.md#with-the-screen-reader-orca) names the versions of ATK and Orca that this needs |
| An opened PDF without a table | Iqleb proposes Excel, and the conversion is then refused with a sentence that names another format | Iqleb proposes no table format for it. The list of formats still offers them |
| A PDF that holds only drawings | Markdown writes an empty file, and Word does not say that the drawings are missing | Markdown is refused and no file is written. Word reports the drawings that it leaves out |
| A click in the list of formats beside Convert | It can choose another format than the one under the mouse: when the mouse goes straight up from the button, it crosses the cut row below the list's edge, and the list scrolls by a row | The list does not scroll when the mouse moves over it |
| A control that comes under a resting mouse | Its tooltip can fail to open, which made `refusal` fail once on Windows | The tooltip opens once the mouse moves |
| The table of a finished conversion in the smallest window | A second scroll bar can appear beside it | The table gives up height first |
| A data table that is cut between two rows | It can give no sign that more rows follow | A fade at its lower edge shows that it goes on |
| A tooltip that is open when files are dragged in | It stays over the dropped file | It closes |
| A value just chosen in a drop-down list | A tooltip can open over it | No tooltip opens there until the mouse moves on the control |
| The first press after a drop-down list was used with the mouse on Linux | It closes no popover and drags no edge | It works like any other press |
| Arrow keys after a mouse click on Linux | No focus ring shows where the keys move the focus | The ring shows |
| A list that a key scrolls under a resting mouse on Linux | The row under the mouse takes the place of the row of the key | The row of the key stays chosen |
| A drop-down list opened with the mouse on Linux | A tooltip can open behind the open list | No tooltip opens |
