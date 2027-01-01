# Canvas items left out

This page lists what the desktop app deliberately does not show, why, and what it shows instead. Read it before you add a control to the app, so that you do not build something that was left out on purpose. It is part of the [desktop design system](../../DESIGN.md).

The items listed here come from a design canvas and its working prototype, which runs in a browser. The canvas is not public, and you do not need it to build or change the app: the pages of this folder say how each screen looks.

| Section | What it holds |
|---|---|
| [Left out because the product is offline](#left-out-because-the-product-is-offline) | Updates, add-on management, connections and links |
| [Left out for other reasons](#left-out-for-other-reasons) | Controls, views and texts, by area of the screen |
| [Smaller differences that stay](#smaller-differences-that-stay) | Differences in layout and wording, by area of the screen |
| [Left out because the prototype is a web page](#left-out-because-the-prototype-is-a-web-page) | Workarounds that only a browser needs |
| [Phrases the app must not say](#phrases-the-app-must-not-say) | Wording that a test forbids |
| [Artboards that are not a screen of the app](#artboards-that-are-not-a-screen-of-the-app) and [Screens the canvas does not draw](#screens-the-canvas-does-not-draw) | The left-out marks of the [contact sheet](contact-sheet.md) |

## Left out because the product is offline

The desktop app converts files offline. It has no network code, no account and no controls for add-ons ([product boundaries](../architecture/product-boundaries.md)).

### Updates

| Not in the app | Reason | What the app shows instead |
|---|---|---|
| "Check for updates" on the About page, with its "You have the newest version" and "A newer version is ready" states | Looking for a newer version means asking a server | "How to update" on the [About page](components-dialogs-and-menus/start-settings-and-help.md#about-page): Iqleb never checks itself; a button opens the web browser at the update page after a confirmation |
| Download and install of an update from inside the window | It needs the network and a way to replace the running program | The same note; the person runs the new installer, unpacks the new zip or installs the new `.deb` package |
| The "Update automatically" switch in Settings, the "Turn on automatic updates?" dialog and the installer's question "Check for updates?" | An automatic update asks a server and downloads | No switch. "How to update" on the About page says how to bring a newer version to this computer |

### Add-ons

Iqleb never downloads or installs an [add-on](../reference/add-ons/README.md). A person installs one without Iqleb and manages it with `iqleb addons` on the command line.

| Not in the app | Reason | What the app shows instead |
|---|---|---|
| The add-on store, the Add-ons row of Settings and the "Get the add-on" action of a refusal | The store would fetch add-ons, and an add-on is code Iqleb did not ship | No row. A format Iqleb does not convert gets the [refusal block](components-controls-and-feedback/action-bar-and-progress.md#refusal-block), which names the reason |
| The "Add-ons and updates" button in the top bar, its panel, the catalog with "Search add-ons", the "Install {name}?" question and the switch that turns an installed add-on on | An add-on is code Iqleb did not ship | No button and no panel. The top bar holds the mark, Conversions, New conversion, the search, Help and Settings ([Shell anatomy](layout-and-screens/shell-and-frame.md#shell-anatomy)) |
| The version in the status line opening the Add-ons panel | There is no such panel | The version opens the [About page](components-dialogs-and-menus/start-settings-and-help.md#about-page) |
| The Media bridge, which hands a video or audio file to another program to decode | It runs code outside Iqleb and breaks the copy-only promise | Copy-only routes only; the About page says so |
| The refusal "This photo needs the Media bridge add-on", with its install action, and the folder plan's reason "Needs the Media bridge add-on" | The Media bridge is not built | The [refusal block](components-controls-and-feedback/action-bar-and-progress.md#refusal-block) with the reason the engine reports; a folder lists such a file with that reason |

### Connections and links

| Not in the app | Reason | What the app shows instead |
|---|---|---|
| The Connection row of Settings (proxy, offline switch) | There is no connection to set up | No row; the status line says where Iqleb runs |
| Iqleb Fetch, opening a file from an address | It downloads | Files are opened from the disk only |
| The managed strip ("Managed by your organisation") | No policy channel exists | Nothing |
| A link that opens the repository or a license in the browser | The window has no `opener` permission | The notices open [inside the app](components-dialogs-and-menus/start-settings-and-help.md#about-page); the only address Iqleb opens in the browser is the [update page](../../SECURITY.md#the-update-page) |
| The tooltip on the platform sentence that rules out every connection, and its longer form about update checks | The sentence is too broad: the system web view and network shares are outside Iqleb's control | "Iqleb’s own code contains no networking. Network folders still work." ([The window frame](layout-and-screens/shell-and-frame.md#the-window-frame)) |
| Inter and Roboto Mono loaded from Google Fonts | A web font is a network request | The same two families ship inside the app (`src/styles/fonts.css`, `src/assets/fonts`) |

## Left out for other reasons

### Window, top bar and status line

| Not in the app | Reason | What the app shows instead |
|---|---|---|
| The snap layouts Windows 11 shows over Maximize | Windows shows them only over its own title bar button | Win+Z and Win+arrow should still snap the window; this has no recorded check ([Custom window frame](review-and-maintenance.md#custom-window-frame)) |
| Dark as the theme of a first start | The prototype starts dark only because it is a web page; changing the default would repaint existing installs | Match system on a fresh profile; Dark and Light are one choice away ([Theming](tokens-and-typography.md#36-theming)) |
| 216px and 352px as the default widths of the side islands | A changed default would change the width in existing installs on update | The defaults 240px and 380px, and the prototype's limits (160 to 440px, 280 to 600px) |
| The width handles' names "Width of the list on the left" and "Width of the panel on the right", and widths kept in the browser's storage | The sides are the other way round in Arabic | "Width of the Conversions list" and "Width of the panel", kept in the settings file ([Width handles](layout-and-screens/shell-and-frame.md#width-handles)) |
| The Conversions button from the second conversion on | The app keeps its own default | The button from the first conversion on |
| "Runs on this PC" as a button that opens Settings | The sentence has no action of its own; Settings has its gear | The sentence is text with a tooltip, focusable so the keyboard can show it |
| The status line's note button "Show what happened in the terminal" | The engine reports nothing that would put a note there | The Terminal button; a plan that cannot list every file says so itself |
| The macOS "⌘" key labels | No key is printed outside the Keyboard page ([No printed keys](motion-and-accessibility/semantics-and-keyboard.md#keyboard-shortcuts)) | The Keyboard page draws the current chords, with Cmd and Option on macOS |
| The faint edge of an outlined button (`--v8-btn-edge`) | The edge of a control needs a contrast of 3:1, and this one has less than 2:1 | `--border-control`, the edge of a field ([Contrast](motion-and-accessibility/motion-contrast-and-focus.md#contrast)) |
| Selects the page draws itself, with a chevron | A native control brings the keyboard, screen-reader and right-to-left behavior of the system | Native `select` elements with the system's arrow, on Linux with a chevron of the page ([Fields and native controls](components-controls-and-feedback/controls-and-notices.md#fields-and-native-controls)) |

### Search

| Not in the app | Reason | What the app shows instead |
|---|---|---|
| The key cap at the end of the search field in the top bar | Only the Keyboard page prints a key, because a printed key is wrong on some layouts and goes stale when the shortcut is changed ([No printed keys](motion-and-accessibility/semantics-and-keyboard.md#keyboard-shortcuts)) | The field's text alone; the shortcut is announced through `aria-keyshortcuts` and listed on the Keyboard page |
| The row of key hints under the search results (move, choose, back) | Only the Keyboard page prints a key | No key hints; the keys are the standard ones of a list. While an open file waits for Convert, the line "Commands and options apply to the open file." stands there |
| The search as an icon in a wide window | The icon is for a window without room for the field | A field in a window wider than 800px, the icon at 800px and under ([Search](components-dialogs-and-menus/inspect-search-and-menus.md#search)) |
| A Convert row among the search's commands for one open file | The Convert button shows why it is blocked; a row could not, and a row that does nothing is a dead control | The Convert button and its shortcut; a plan that can start has a row |
| Open with and the More menu in the search | Not available | The two buttons at the end of the stage header ([Menu](components-dialogs-and-menus/inspect-search-and-menus.md#menu)) |

### Start screen

| Not in the app | Reason | What the app shows instead |
|---|---|---|
| The recent conversions and preset rows on the returning start | Past conversions live in the Conversions sidebar and presets in Settings → Presets | The centered start screen with its glow on every idle screen, the Conversions sidebar and Settings → Presets ([Returning start](layout-and-screens/shell-and-frame.md#returning-start)) |
| The light on the stage each time a file is dragged over it | The light shows whenever the start screen is shown | A 2px ring when a file is open, and on the start screen the words of what a drop would do ([Drag over](layout-and-screens/shell-and-frame.md#drag-over)) |

### Stage header and its menus

| Not in the app | Reason | What the app shows instead |
|---|---|---|
| The file name cut with an ellipsis so the header tools keep their place | A cut name hides the extension, and the header's rule is to wrap ([File stage](layout-and-screens/workspace-stage-and-screens.md#file-stage)) | The name wraps beside the tools row, which never shrinks |
| Only Inspect and More at the end of the stage header | Open with opens the original before converting and the result after it, and Choose another file stays beside it until the file is converted | Choose another file, Inspect, Open with and More; only Inspect and More while the file is being converted ([File stage](layout-and-screens/workspace-stage-and-screens.md#file-stage)) |
| "Choose another app…" in the Open with menu on Linux | An app chooser there needs the desktop portal over D-Bus, a new dependency | No such item; the file manager that "Show in folder" opens offers its own "Open with". Windows shows the item ([Open with menu](components-dialogs-and-menus/inspect-search-and-menus.md#open-with-menu)) |
| The apps listed by name in the Open with menu | Windows keeps that list one click away, behind "Choose another app…" | "Default app" and, on Windows, "Choose another app…" |
| The default app's name in the Open with menu | Iqleb does not ask the system which app is set | "Default app"; a missing app is reported after the attempt |
| App icons and "Copy path" in the Open with menu, and the menu itself on the done bar | Iqleb asks the system for no list of apps, and the path is in the terminal's command, which has a Copy button | "Open with" with a text label in the stage header, except while a file is being converted; Open and Show in folder on the done bar |
| A dot before each fact but the first | A fact that wraps would start its line with a dot | A dot after each fact but the last, so a line may end with one ([Meta line](components-controls-and-feedback/planning-settings-and-terminal.md#meta-line)) |
| A length as "1 h 4 min 31 s" or "38 min 42 s" | The header, the lists and the done bar write a length in one form | The clock form, "1:04:31" and "38:42" ([Facts line of the header](components-data-and-previews/reading-and-media-previews.md#facts-line-of-the-header)) |
| A view switch drawn as one lone segment | A choice of one is no choice | No switch while a family has one view in its present state ([Family views](components-data-and-previews/data-table-and-outline.md#family-views)) |

### Tables and column types

| Not in the app | Reason | What the app shows instead |
|---|---|---|
| Every column read as text at first | The app keeps its own default | Column types guessed for the target |
| The "Date format" list under a date column's type menu ("Guess", year first, day first, month first) | The engine reads one date grammar and has no format for one column | The six types the engine reads; a value that does not fit keeps the column as text and says so |
| A count of the values that do not fit a column's type ("N values in {column} aren't a number"), with the rest kept typed | The engine reads a column as one type, so one value that does not fit keeps the whole column as text | The notice "{column} is kept as text", which names the first line that does not fit |
| A 200-row sample behind the table views | The views draw the rows the preview already shows, so the two readings line up row for row | The rows shown, and every count worded as of the rows shown |
| Difference counts for the whole file ("N values are stored differently", "N empty cells become null") | Only the sampled rows are read twice; counting the file would need a second full read | "{count} of the values shown differ" |
| The view bar and a difference count over a finished conversion's read-back | The read-back is the result file, which has no second "as written" reading | The read-back table with the Columns outline and no counts |
| A per-column "type changes" hint in the outline's footer | The engine reports no per-column change beyond the two readings | The count of values shown that differ, per column |
| "A new workbook when one is full" | Iqleb does not write one file per part | "New sheet when one is full" and one sheet for each value of a column, both in one workbook ([Too many rows for one sheet](components-controls-and-feedback/action-bar-and-progress.md#too-many-rows-for-one-sheet)) |

### Documents and PDF

| Not in the app | Reason | What the app shows instead |
|---|---|---|
| A drawing of a document page or of a picture inside a document | The engine reports text blocks and the alternative text of a picture, not page images | The reading view, with a placeholder row for each picture the engine described ([Reading view](components-data-and-previews/reading-and-media-previews.md#reading-view)) |
| The mark "Picture left out" on a picture row for every target that cannot hold pictures | A mark only repeats a notice shown above Convert, and only a plain-text target has such a notice | The mark for a plain-text target; no mark for any other |
| Heading and paragraph counts for a PDF, and "as Word will get them" wording | The engine reports neither count, and the preview is what was read, not a rendering of the target | Pages, tables, pictures and scanned pages; captions that end "as it was read" |
| Heading and paragraph counts, and "Fonts: Not carried", in a PDF's Structure | The engine reports none of them for a PDF | Pages, Tables, Pictures and Scanned pages |
| Text recognition of a scanned page | Iqleb does not recognize text in images | The line "Page {n} is a scanned image", marked when the target cannot use it |
| A rail row for a PDF page outside the bounded preview that scrolls to it | The preview holds only the first pages the engine read | The row as plain text; only pages the preview holds lead somewhere |
| The claim "scaled down to fit, never up" under the pages on paper, and the prototype's shorter option lists | Labels come only from the `scale` the engine planned | "Scaled to {p}%", "Its own size" or "Fills the page" per page ([Pages on paper](components-data-and-previews/pdf-options-and-batches.md#pages-on-paper)); Original, A4 and US Letter, with any margin from 0 to 50 mm |
| A drawing of the pages of the written PDF, of a table printed to PDF, or of One PDF for all pictures | `plan_pdf_pages` plans one picture; the other routes have no page plan | The read-back facts of the written PDF; the page estimate for a table |
| Rotating or reordering the pages on paper, and scrolling the preview to a page | Iqleb converts and does not edit | The pages in the engine's order |

### Pictures, media and other formats

| Not in the app | Reason | What the app shows instead |
|---|---|---|
| The picture views Result, Original and Side by side before converting, and a result preview captioned "as JPG will hold it" with a live "about {size}" | The engine produces no converted picture before converting | The source picture, captioned "The file as it is". The three views are in Inspect once the result was written and read back ([Image preview](components-data-and-previews/reading-and-media-previews.md#image-preview)) |
| The zoom choices Fit and 100% | The thumbnail is at most 512px on the long side, so "100%" would not be the picture | The thumbnail at its own size, with the size in pixels in the caption |
| A Transparency row in the picture outline | The line of facts under the name already says it, and the engine cannot tell for every picture | "Has transparency" in that line, and the "Colour" row with the reported color type |
| Cue ranges in the Cues rail ("101 to 200 · 1 moved") and a count of letters that can’t be read | The engine reports counts per construct, not where the cues are | One row per construct with its count, or "Only text and times" |
| Cover art, waveforms, video frames, slide pictures, glyph samples and a rendered model in the rail or the views | The engine draws none of them | The facts the engine reported: streams, tags, slide marks, font facts and model counts |
| "Written as read, as 32-bit numbers" among the facts of a 3D model | A sentence written by hand, not a fact of the file | The counts the engine reported, and what the target keeps and leaves out |

### Inspect

| Not in the app | Reason | What the app shows instead |
|---|---|---|
| The Changes tab's empty sentence "Nothing changes on the way: the result holds what the file holds." | It promises more than the engine reports: an empty list means only that nothing was reported | "Nothing to note before converting." and, once converted, "The conversion reported no changes." ([Inspect panel](components-dialogs-and-menus/inspect-search-and-menus.md#inspect-panel)) |
| The File tab's closing line "Read in this window. The file itself is never changed." | "In this window" is the wording of a web page that reads the file itself; the app's engine reads it | "Iqleb only reads this file. It is never changed." |
| The File tab's "Read as" facts taken from the prototype's own parser | The prototype reads the file in the browser | The facts the engine reported: encoding and separator with their source, the sheet or table, and the header's facts |
| A Settings tab that stays while a conversion runs or is done | The settings of a conversion under way or finished cannot change it | The tab is there while the file is ready |
| The panel stacked under the stage at 860px and under, and the list hidden at 1100px and under | Two islands beside each other keep the file in view | The panel sits beside the stage, gives way from 380px to 280px in a window under 884px, and lies over the stage at 560px and under; under 1280px the list gives way to it ([End panel](layout-and-screens/workspace-stage-and-screens.md#end-panel)) |
| The list of columns under "Details and options", with "Find a column", "Show only set by you" and "Clear choices", and the group "Column · {name}" among the settings of Inspect | The type of a column is chosen at the column itself | The type icon in the header of each column, and the corner button for all of them ([Table menus](components-dialogs-and-menus/inspect-search-and-menus.md#table-menus)) |

### Conversion settings

| Not in the app | Reason | What the app shows instead |
|---|---|---|
| A pinned setting | Iqleb cannot pin a setting | A setting set by hand carries its dot on the [plan line](components-controls-and-feedback/planning-settings-and-terminal.md#plan-line-and-adjust) |
| Settings remembered for each route | Only the last target of each source format is remembered | The settings of the open file, and presets to use them again |
| "Messages" as a control of its own | A mailbox's messages are chosen like the tables of any input with several (`--message` is an alias of `--sheet`) | The Sheet row |
| Compression of a delimited-text result | The window has no control for it | The result is written uncompressed; the command line offers `--output-compression` |
| A file size limit for JPEG | The window has no control for a size limit | The Quality row; the command line offers `--max-size` |
| A choice of how an SVG is drawn | The window has no such setting | The SVG picture size row |
| JSON "Layout" and "Indent", and CSV "Quote every value" | The engine has no such option | The settings the route has; a route without any says "{from} → {to} has nothing to choose but where it is saved."; a stopped plan offers Convert the rest |
| zstd as Parquet's compression at first, and "Rows per group" as two choices | The app keeps its own defaults | Snappy, and a number field |
| The settings "Stop if anything is lost" and "Try without writing" of Inspect's Run group | Not available in the window; the settings registry holds the first as [`later`](components-controls-and-feedback/planning-settings-and-terminal.md#settings-registry) | Nothing in the window; the command line offers `--fail-on-loss` and `--dry-run` |

### Action bar

| Not in the app | Reason | What the app shows instead |
|---|---|---|
| The plan line in the text color | The text color marks a part that was set by hand | A muted line; a part set by hand has a dot and the text color ([Plan line and Adjust](components-controls-and-feedback/planning-settings-and-terminal.md#plan-line-and-adjust)) |
| "about 212 MB · about 40 s" beside Convert | The size of a result is known only once it is written, and a time only for the routes whose speed was measured | A time alone, such as "under 10 seconds", on those routes ([Size and time](components-controls-and-feedback/planning-settings-and-terminal.md#size-and-time)) |
| "0 problems" on the done bar | The app cannot promise that there are no problems | What was written, what was checked and "the original is unchanged"; "1 to look at" when there is a notice ([Action bar](components-controls-and-feedback/action-bar-and-progress.md#action-bar)) |
| A notice token as wide as its words | The plan line and Convert share its row | At most 400px, then an ellipsis; in a stage under 640px it fills the room that Convert leaves. The tooltip holds the whole title ([Notice token](components-controls-and-feedback/controls-and-notices.md#notice-token-and-before-you-convert)) |
| The bar's start indent in a 560px window | The words and buttons of the bar need the room | Under 640px the bar starts at the edge of the stage ([What gives way in the bar](components-controls-and-feedback/controls-and-notices.md#what-gives-way-in-the-bar)) |
| The plan line on a row of its own in a 560px window | A third row in the bar leaves too little of a 480px high window to the file | For a file, Settings, one click away in Inspect, and the same command in the search. A folder has no Inspect, so its bar still names the settings set by hand and where the files go ([What gives way in the bar](components-controls-and-feedback/controls-and-notices.md#what-gives-way-in-the-bar)) |

### Folders and several files

| Not in the app | Reason | What the app shows instead |
|---|---|---|
| "In Field survey 2026 (converted)", a new folder for the results of a folder | A folder follows the rule of one file: a result goes next to its original unless a folder is chosen | "Saved next to the originals", or the folder chosen under Save to ([Folder plan bar](components-controls-and-feedback/action-bar-and-progress.md#folder-plan-bar)) |
| Keep subfolders for several folders dropped together; one folder has the switch | A run mirrors one root, and Iqleb never guesses a common ancestor | A selection writes every result into the chosen folder, or next to its original |
| "Save all as ZIP" and the `-converted.zip` name of a folder plan | Results are written beside the originals or under Save to | The folder plan's bar says where the results were saved |
| The "Kinds" rail of a folder | A folder is a plan, not one file to outline | The kind rows of the [folder plan](components-data-and-previews/pdf-options-and-batches.md#folder-plan) |
| The folder plan's "Why" column ("Lossless", "Column types guessed per file"), its "about {size}", failures and losses counted before the run ("Transparency is lost in {count} pictures"), and "PDFs aren't converted in bulk" | No file is opened while planning, so none of it is known | Each kind's name, count, size and target; what was lost, checked or failed comes from the run; a PDF is a kind like any other |
| The settings beside each kind's target ("zstd compression") and the Inspect button of a folder plan | A folder has one Adjust, with each setting once for all its files | The plan line and "Settings for this folder"; boxes to tick and kinds that open to their files ([Folder plan](components-data-and-previews/pdf-options-and-batches.md#folder-plan)) |
| The tabs Failed, Waiting, Not started, Converted and Skipped of a folder run, "Convert the 225 not started", and the time it stopped in the header | One table of kinds stays before, during and after the run | Kinds that open, with "{done} of {total}" each, and above them the failed files with a fix for each; "Convert the rest" and "Try the failed files again" on the [bar](components-controls-and-feedback/action-bar-and-progress.md#folder-plan-bar) |
| Moving pictures up and down to reorder One PDF for all pictures | The plan lists files in path order and Iqleb does not edit | The pictures in the order the plan lists them, each marked with its page while every picture is one page, else with "Part of the one PDF", and the help line "in the order listed" |

### Terminal

| Not in the app | Reason | What the app shows instead |
|---|---|---|
| A terminal that takes typed commands, with the folder it works in beside its title, "From the window" behind a command and the link "open Windows Terminal in this folder" | Iqleb converts files; it runs no commands, so a line has only one source and there is no folder to work in | The [terminal](components-controls-and-feedback/planning-settings-and-terminal.md#terminal-log) lists only what the window does. Help's Command line tab shows the two commands as text |
| A progress bar line inside the terminal | The action bar and the status word show the progress; the terminal lists what happened | One line when a conversion starts and one when it ends |

### Packages and repository

| Not built | Reason | What exists instead |
|---|---|---|
| Downloading or bundling the WebView2 Runtime with the installer | A download needs the network, and a bundled runtime adds more than 100 MB ([WebView2 on Windows](../engineering/releases.md#webview2-on-windows)) | A computer without it gets a message that names the Microsoft Edge WebView2 Runtime, and Iqleb ends with exit code 1 |
| AppImage, `.rpm`, MSI, winget and ARM64 packages for Windows and Linux | Not available | The Windows installer and zip, and the `.deb`. The pages [macOS signing](../engineering/releases/macos-signing.md) and [Microsoft Store](../platform/microsoft-store.md) describe the packages for macOS and the Store and their state |
| Screenshots or a contact sheet kept in the repository | They grow every clone and go stale with each change | [The contact sheet](contact-sheet.md) is made when it is needed and attached to the issue it was made for; the repository keeps only the mapping |

## Smaller differences that stay

These differences from the canvas are in layout and wording. The last column names the artboards for a person who compares screens with the [contact sheet](contact-sheet.md).

### Differences in tables

| Not in the app | Reason | What the app shows instead | Artboard |
|---|---|---|---|
| "The caption never repeats the total" | The caption has to say whether the rows on screen are all of them | "All 2 rows" under a short table, "First 10 rows" under a longer one ([Data table](components-data-and-previews/data-table-and-outline.md#data-table)) | Table |
| 4px between the line under the header and the first row | A low window needs the height for its rows | The first row begins at the line ([Data table](components-data-and-previews/data-table-and-outline.md#data-table)) | Table |
| "Comma-separated", "UTF-8" and "Header row" beside the facts of a table | The header also holds four tools, and every family names its facts in one order | Format, rows, size and columns; the separator and the encoding are in the File tab of [Inspect](components-dialogs-and-menus/inspect-search-and-menus.md#inspect-panel) | Table, Var-Light |
| "Read order_id as" and a first row "Guessed: whole number" in the type menu | Each type needs one row only | "Type of order_id", with "Detected" beside the guessed type ([Table menus](components-dialogs-and-menus/inspect-search-and-menus.md#table-menus)) | Allt-Column |
| The tools beside the file name in a 560px window | Choose another file, Inspect, Open with and More do not fit beside a name | All tools on one row under the name ([File stage](layout-and-screens/workspace-stage-and-screens.md#file-stage)) | Var-Small |
| No box "Read every column as text" while Excel refuses a table | The button of the refusal and the box set the same thing, and only the box takes it back | Both ([Excel refusal](components-controls-and-feedback/action-bar-and-progress.md#excel-refusal)) | Refusal-Excel |

### Differences in the action bar

| Not in the app | Reason | What the app shows instead | Artboard |
|---|---|---|---|
| The name of the new file in the sentence of a running conversion, at the end of its row | The name is settled when the file is written: another file may take it before that | "The Parquet file appears when it’s complete. Cancel leaves nothing behind." ([Action bar](components-controls-and-feedback/action-bar-and-progress.md#action-bar)) | Flow-Running |
| A bar of two rows in every finished state | The proof says what was checked and is never cut, and a finished file has four buttons | A third row when the stage is narrower than its proof and buttons, and a fourth in a 560px window ([Action bar](components-controls-and-feedback/action-bar-and-progress.md#action-bar)) | States, Flow-Done |
| "zstd compression" and "120 row groups" among the facts of a finished Parquet file | The engine reports neither for the file it wrote | Format, size, columns and the original with its size; the plan line names the compression before the run | Flow-Done |
| A picture icon and the status "Waiting" for a HEIC file | The app does not read HEIC, and the file waits for nothing | The icon of a plain file, and "Can’t convert IMG_0412.heic" in the status line | Refusal-HEIC |

### Differences in documents and PDF

| Not in the app | Reason | What the app shows instead | Artboard |
|---|---|---|---|
| "1 scanned page" as a link and "Show page 7" | The [outline](components-data-and-previews/data-table-and-outline.md#outline) leads to the pages | "Page 7 is a scanned image" in the text, and the rows of the Pages outline | Fmt-PDF-Word |
| One sheet of a PDF’s tables at a time, with tabs under it | Every table found is on the stage without a click | The tables under each other, each with its name, page, rows and columns ([PDF tables](components-data-and-previews/reading-and-media-previews.md#pdf-tables)) | Fmt-PDF-Tables |
| The size in pixels under each page on paper, and "Pages 1 to 3 are scaled to 90% to fit inside it." under Margin | The scale differs from page to page, and one line of text keeps the next row of papers in a low window | "Page 1" and "Scaled to 90%" on one line under each page ([Pages on paper](components-data-and-previews/pdf-options-and-batches.md#pages-on-paper)) | Calm-Rest, Calm-Adjust |
| Guides, rulers, small pictures of the pages in the outline and "Fixed for TIFF → PDF" | The stage draws every page with its margin, and Inspect lists only what can be changed | The pages on paper with their scale in words, and the settings of the route | Inspect-Scan |

### Differences in media and other formats

| Not in the app | Reason | What the app shows instead | Artboard |
|---|---|---|---|
| "In the M4A", "In the FLAC file", "What TAR.GZ keeps" and "What STL keeps" | The engine reports what a target leaves out, not what becomes of each stream, tag or entry | The notice beside Convert and the Changes tab name what is lost, before converting too; left-out tags are marked in the list, and a model has the row "Left out" ([Stage previews](components-data-and-previews/reading-and-media-previews.md#stage-previews)) | Fmt-MOV-M4A, Fmt-WAV-FLAC, Fmt-ZIP, Fmt-OBJ-STL |
| Streams counted from 0, with the columns "Kind" and "Properties" | Pages, slides and rows are counted from 1 | "Video 1" and "Audio 1", with the columns "Stream" and "Detail" | Fmt-MOV-M4A |
| Cue times as the file writes them, "00:00:04,120" | Each subtitle format writes them in its own way | One form in every list, "0:00:04.120" | Fmt-SRT-VTT |
| The line under the heads of cues and fonts as wide as the stage | One rule for every short list, which the artboard Fmt-MOV-M4A also follows | The line ends with the last column ([Fact list](components-data-and-previews/reading-and-media-previews.md#fact-list)) | Fmt-SRT-VTT, Fmt-Fonts-WOFF2 |
| "What the ZIP holds" as facts in two columns | The number of files and the size of each folder say more than a list of names | A table of the first level with files and declared size | Fmt-ZIP |
| Slides of 62 by 35px with a hatched ground, a dashed edge around a hidden one, and "Slide text" | The words in a slide need the room, a contrast theme draws no hatching, and a run of text from many slides names none of them | Slides at least 96px wide that say in words what they hold, an amber edge and icon for a gray box, "Hidden" as a word ([Slide map](components-data-and-previews/reading-and-media-previews.md#slide-map)) | Fmt-Deck-PNG |
| A column of 112px for the names of facts | The longest name, "Image de couverture" in French, needs 128px | 140px in every language, and 112px in a window up to 640px wide, where that name takes two lines; in a stage under 360px wide the value stands under its name ([Key-value facts](components-data-and-previews/reading-and-media-previews.md#key-value-facts)) | Fmt-OBJ-STL |

### Differences in Inspect

| Not in the app | Reason | What the app shows instead | Artboard |
|---|---|---|---|
| Groups that fold | A folded group would hide a setting that was set by hand | Open groups | Inspect-Table |
| "Wrap text" | A cut cell has its whole text in its tooltip | The tooltip | Inspect-Table |
| One frame around Everyday and All | Every switch of Inspect looks the same | The switch of the [views](components-data-and-previews/data-table-and-outline.md#family-views) | Inspect-Table |
| A command on several lines | Copy gives the whole command | A command of one line | Inspect-Table |
| Settings that fade out where the list ends | A faded control looks like one that cannot be used | The list ends at the line over the sentence about a setting, and its scroll bar shows that there is more ([Inspect panel](components-dialogs-and-menus/inspect-search-and-menus.md#inspect-panel)) | Allt-Columns |
| "Set by you · the default is None" with Reset, and Save as preset, at the foot of Inspect | The setting says it itself, and Adjust has Save as preset | A dot with the tooltip "Set by you; the default is None", and Reset all under the last setting ([Inspect panel](components-dialogs-and-menus/inspect-search-and-menus.md#inspect-panel)) | Inspect-Scan |

### Differences in folder plans

| Not in the app | Reason | What the app shows instead | Artboard |
|---|---|---|---|
| Only the place of the results in the bar of a folder plan | A folder has no Inspect, so nothing else would say what was set by hand | The settings set by hand, the place, then the formats, on one line that opens Adjust ([Settings of a folder](components-controls-and-feedback/action-bar-and-progress.md#settings-of-a-folder)) | Batch-Plan |
| Selects of 92px in a folder plan | The longest choice, "Same as the others", is whole in every language | Selects as wide as that choice, up to 320px ([Folder plan](components-data-and-previews/pdf-options-and-batches.md#folder-plan)) | Batch-Plan |
| "754 converted", "4 failed" and "1,092 to go" in the header of a running folder, and "Files appear when each is complete" | A run has one sentence | "Converting 2 of 5…" in the bar, "{done} of {total}" beside each kind, and the rest in the tooltip of Cancel ([Folder plan bar](components-controls-and-feedback/action-bar-and-progress.md#folder-plan-bar)) | Batch-Running |
| "Copy report" after a folder run | Not available | The failed files with a reason and a fix each on the stage, and one line for each in the [terminal](components-controls-and-feedback/planning-settings-and-terminal.md#terminal-log) | Batch-Partial |

### Differences in Settings, Help, About and search

| Not in the app | Reason | What the app shows instead | Artboard |
|---|---|---|---|
| Shortcuts for Inspect, Open with, Show in folder, Copy as command, the files not started and a file in the results | Not available; Ctrl+R and Ctrl+F belong to the web page | Each is a button that Tab reaches; the [Keyboard page](components-dialogs-and-menus/start-settings-and-help.md#settings-panel) lists every shortcut there is | Shortcuts |
| The search under "Start" | It opens over every screen, not only the first | The search under "Panels" ([Keyboard page](components-dialogs-and-menus/start-settings-and-help.md#settings-panel)) | Shortcuts |
| The targets of the remembered kinds as plain text, and no button for the Conversions list | A target changed here needs no file of that kind, and the list keeps the names of files | Each target is a list to choose from, with "Forget this target" at its end; "Clear the conversions list" stands under the pages ([Settings panel](components-dialogs-and-menus/start-settings-and-help.md#settings-panel)) | Settings |
| "About" as the heading, and the open-source notices only behind a link | The heading repeats the words of the row that opened the page; the fonts and icons of the window are part of what the page is about | "About Iqleb", with the fonts, icons and ported code by name, and "Third-party notices" for the whole list ([About page](components-dialogs-and-menus/start-settings-and-help.md#about-page)) | About |
| "Installed", the link "Copy", "a year ago" and "Privacy statement" | Iqleb does not ask the system for whom it was installed; the facts are short; the date says enough; the page says what the statement would | Build, publisher, license, privacy and streams, with a build line that can be selected ([About page](components-dialogs-and-menus/start-settings-and-help.md#about-page)) | About |
| "Open the full guide", "Nothing is written yet." and "start a program by itself" | The guide is a web page; a kind of file can be set to convert as soon as it is dropped; no test holds the last sentence | "Iqleb only reads them." under the first step, and five things Iqleb never does ([Help panel](components-dialogs-and-menus/start-settings-and-help.md#help-panel)) | Help |
| "What converts to and from it" behind a format, "Convert to PDF (beta)" with "as table pages" among the commands, bold letters for what was typed, and an icon with lines of text for a file | The search lists the formats the open file converts to, and nothing else about a format | "Convert to PDF" under Formats, names in one weight and the plain file icon ([Search](components-dialogs-and-menus/inspect-search-and-menus.md#search)) | Palette |
| التفاصيل, التنسيقات, نصًا and أعداد | One thing has one word on every screen | تفحّص, الصيغ, كنص and أرقام ([Arabic](rtl-and-i18n.md)) | Var-Arabic |

## Left out because the prototype is a web page

The prototype runs in a browser, so it simulates what a browser cannot do and works around what a browser forbids. The app has the real engine and the real file system.

| In the prototype | Why the app does not have it | What the app shows instead |
|---|---|---|
| The example-file library on the start screen: "Example files, to walk through every kind:", the "Converts for real" mark and "Open the example" | The app opens the person's own files; it ships no sample data | Open files, Open a folder and a drop on the window ([Screens](layout-and-screens/workspace-stage-and-screens.md#8-screens)) |
| Simulated conversions, which end with "an example: nothing was written" | Every conversion in the app is real | The result the engine wrote, with its path, size and time |
| Saving through the browser: "Save the file…", "Save all as ZIP…", "Saved to your downloads", "Saved as one ZIP", "Copy the result" and "Saving isn’t available in this view" | A browser cannot write beside the original; the app can | The file is written beside the original or in the folder chosen under Save to; the done bar offers Show in folder |
| The terminal's lines for runs that did not happen and its bare-name command, `iqleb convert orders.csv --to parquet` | A browser has no files and no engine to log | The terminal lists only what the window did, and the command names every input and output by its absolute path, quoted for the platform ([Command line](components-controls-and-feedback/planning-settings-and-terminal.md#command-line-and-copy-as-command)) |
| The browser's limits: the 64 MB table limit, the 5,000 listed files and "can’t be read in the browser" | They are limits of a web page, not of the engine | The engine's own limits, each reported in the app's language when one is reached |
| Sentences about a web page: "Nothing is uploaded: the files are read in this window", "Converting in this window", and times in milliseconds | They describe a page that reads the file itself | "the originals are unchanged" under a running plan, and the duration the engine measured |
| "Remove from the list" dropping a run held in memory, example runs included | The app keeps its conversions in a file | The row and its stored history entries go; no file is touched ([More menu](components-dialogs-and-menus/inspect-search-and-menus.md#more-menu)) |

## Artboards that are not a screen of the app

[The contact sheet](contact-sheet.md) marks these artboards as left out, because the app has no screen to stand beside them:

| Artboards | Why no screen shows them |
|---|---|
| X1 to X4 and P1 to P8 | They are drafts of ideas; the other artboards draw the screens |
| The boards of add-ons and updates (Addons, Year, Conn-Fails, Refusal-Addons, Settings-On, Settings-Off, Settings-Managed) and Terminal-Typed | They draw what the tables above leave out |
| Calm-Audit, Calm-Bar, FirstLight, Glow, Icons, Inspect-Views, Keyboard, Motion, Options-Map and TopBar | They explain a rule or a part, not a screen; the rules are on the pages of this folder |
| Fmt-Photos-WEBP | A folder of photos is a [folder plan](components-data-and-previews/pdf-options-and-batches.md#folder-plan) like any other folder, without a grid of pictures |
| Var-Dark | It is Var-Light in the dark theme, and each artboard is compared in both themes |
| Installer | It is the window of the installer, not of the app; it is checked by hand for a release |

## Screens the canvas does not draw

No artboard shows these screens, so the [contact sheet](contact-sheet.md) marks them as left out. They follow the rules of these pages:

| Screen | Where its look is decided |
|---|---|
| A dropped file that cannot be opened, over the start screen or above the open file | [Notices and messages](components-controls-and-feedback/controls-and-notices.md#notices-and-messages) |
| The sentences that unreadable settings were kept aside and that settings could not be saved | [Settings notices in the status line](layout-and-screens/shell-and-frame.md#settings-notices-in-the-status-line) |
| A header whose facts wrap at 560px | [File stage](layout-and-screens/workspace-stage-and-screens.md#file-stage) |
| One picture, and a picture beside its result | [Image preview](components-data-and-previews/reading-and-media-previews.md#image-preview) |
| Every sheet, frame or slide as a file of its own | [Fan-out runs](components-data-and-previews/pdf-options-and-batches.md#fan-out-runs) |
| A table that is too long for one sheet | [Too many rows for one sheet](components-controls-and-feedback/action-bar-and-progress.md#too-many-rows-for-one-sheet) |
| A file that was found but could not be read, with its text options open | [File stage](layout-and-screens/workspace-stage-and-screens.md#file-stage) |
| A past conversion whose file is gone, or that failed in whole or in part | [Conversions list](layout-and-screens/shell-and-frame.md#conversions-list) |
| The File types page, the Appearance and language page and the Presets page of Settings | [Settings panel](components-dialogs-and-menus/start-settings-and-help.md#settings-panel) |
| The Command line and Formats tabs of Help | [Help panel](components-dialogs-and-menus/start-settings-and-help.md#help-panel) |
| The third-party notices | [About page](components-dialogs-and-menus/start-settings-and-help.md#about-page) |
| The What’s New banner above the start screen | [What’s New banner](components-dialogs-and-menus/start-settings-and-help.md#whats-new-banner) |

## Phrases the app must not say

`src/i18n.leftOutWording.test.ts` fails when a string of any language contains one of these whole phrases, in English or in its own words. A part of a phrase does not trip it: "update note" is fine. The phrases of every language are in `leftOutPhrases` of `src/locales/*/checks.json`; the table shows four of the languages.

| English | Arabic | Spanish | French |
|---|---|---|---|
| Media bridge | جسر الوسائط | Puente multimedia | Pont multimédia |
| Add-ons and updates | الإضافات والتحديثات | Complementos y actualizaciones | Modules et mises à jour |
| Update automatically | التحديث تلقائيًا | Actualizar automáticamente | Mettre à jour automatiquement |
| Converts for real | يحوّل فعليًا | Convierte de verdad | Convertit réellement |
| Save all as ZIP | حفظ الكل بصيغة ZIP | Guardar todo como ZIP | Tout enregistrer en ZIP |
| your downloads | تنزيلاتك | tus descargas | vos téléchargements |
| in the browser | في المتصفح | en el navegador | dans le navigateur |
| in this view | في هذا العرض | en esta vista | dans cette vue |

## Adding to this page

When the app deliberately leaves out a control, a view or a text that a reader could expect, add a row here in the same PR, with the reason and what the app shows instead.
