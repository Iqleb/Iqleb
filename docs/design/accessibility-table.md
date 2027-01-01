# Accessibility table

Part of the [desktop design system](../../DESIGN.md). One row for each control
and region of every screen: what a screen reader hears, how the keyboard
reaches it, where focus goes after it is used, what is announced, and the
smallest size it is drawn at.

How the pieces work together (live regions, focus hand-offs, F6, roving
focus) is in
[Semantics and keyboard](motion-and-accessibility/semantics-and-keyboard.md).

## How to read it

| Column | What it says |
| --- | --- |
| Role | The role a screen reader hears. "text" is a Tab stop that is no control: it takes the focus so that the keyboard can read it whole or scroll it, and its name is its text. Most are Tab stops only while they are cut. |
| Accessible name | The English text, with its key in `src/locales/en/`. The other languages use the same key. |
| Keyboard | "Tab stop", "One Tab stop, then arrow keys" for a group that Tab enters once, or "Not a Tab stop". A shortcut is the default in `src/keymap.ts`, with the action it belongs to. On macOS, Cmd stands in for Control and Option for Alt. |
| Focus after use | Where focus is once the control has done its work. |
| Announcement | What the shell's polite live region says, by locale key, unless the cell names a status or an alert. |
| Minimum size | The smallest box the control is drawn in, width by height, in English at the three window sizes the [accessibility matrix](motion-and-accessibility/resize-scale-and-contrast.md#accessibility-matrix) uses. "none" means that no size is checked. |

In an accessible name:

- A word in braces is filled in.
- "in parts" means the name is put together from the words the control shows,
  after a key from those words and the name of the file in its row.
- "from the file" means the name comes from the file.
- A setting set by hand adds `setByYou` to its name.
- The words that begin a line start with a capital letter on the screen, so
  gui-smoke compares names without case.

For a minimum size:

- The check allows a width 2 percent less, because text is not equally wide on
  every system.
- A control under 24 px in one direction has free space around it, as WCAG
  2.5.8 allows.

## Keeping it true

Change a control and its row together. Three checks guard this page.

`src/accessibilityTable.test.ts` fails in these cases:

- A row names a key that English does not have, quotes another text than
  English has, or gives a shortcut that is not the default.
- An action of the keymap has no row.
- A component gives a button, a field or a list a name that no row holds.

`src/i18n.unusedKeys.test.ts` fails on a key that no code reads. So a control
whose name is its own cannot go and leave its row behind.

The [A11Y-2 check](motion-and-accessibility/resize-scale-and-contrast.md#accessibility-matrix)
of `gui-smoke` reads this file too. It fails when a screen draws a control
that has no row here, or one that is smaller or reached in another way than
its row says.

## Screens

The innermost element decides which screen a control belongs to.

| Screen | Element |
| --- | --- |
| Top bar | `.topbar` |
| Conversions list | `.runlist` |
| Outline | `.outline` |
| Width handles | `.widthhandle` |
| Start screen | `.start` |
| What’s New banner | `.whatsnew` |
| Reading a file | `.inspecting__actions` |
| Error box | `.error` |
| Refused format | `.refusal` |
| File stage | `.filestage` |
| Stage header | `.filehead` |
| Header menus | `.filehead .menu__pop` |
| Data table | `.data` |
| Column type menus | `.app > .menu__pop` |
| Views | `.viewbar` |
| Action bar | `.bar` |
| Target list | `.targetlist__list` |
| Adjust | `.adjust` |
| Setting rows | `.adjust__row` |
| Before you convert | `.npop` |
| Inspect | `.endpanel:has(> .inspect__body)` |
| Settings | `.endpanel:has(> .endpanel__page):not(:has(.help))` |
| Keyboard page | `.keys` |
| Presets page | `.presetlist, .presetnew` |
| Help | `.endpanel:has(.help)` |
| Search | `.palette` |
| Update question | `.updatecheck` |
| Folder plan | `.plan__table:not(.fanout)` |
| Failed files | `.plan__failed` |
| One result per part | `.fanout` |
| Terminal | `.term` |
| Status line | `.status` |

## Controls and regions

| Screen | Control | Role | Accessible name | Keyboard | Focus after use | Announcement | Minimum size (px) |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Top bar | Bar | banner | none | F6 (`nextRegion`) and Shift+F6 (`previousRegion`) go to its mark | Takes no focus | none | none |
| Top bar | Mark | button | "Iqleb: back to the start screen" (`startScreenName`) | Tab stop | Open files | none | 32 x 32 |
| Top bar | Conversions | button, `aria-pressed` | "Conversions" (`conversions`) | Tab stop; Control+B (`toggleConversions`) | Stays on it | none | 32 x 32 |
| Top bar | New conversion | button | "New conversion" (`newConversion`) | Tab stop; Control+N (`newConversion`) | Open files | none | 32 x 32 |
| Top bar | Search field, an icon in a narrow window | button | "Search files, formats and commands" (`searchPlaceholder`) | Tab stop; Control+K (`search`) | The text field of the search | none | 32 x 28 |
| Top bar | Help | button, `aria-pressed` | "Help" (`help`) | Tab stop; F1 (`help`) | First control of the panel; closing it, stays on it | none | 32 x 32 |
| Top bar | Settings | button, `aria-pressed` | "Settings" (`settings`) | Tab stop; Control+, (`settings`) | First control of the panel; closing it, stays on it | none | 32 x 32 |
| Top bar | Window buttons | group | "Window" (`windowGroup`) | Not a Tab stop | Takes no focus | none | none |
| Top bar | Minimize | button | "Minimize" (`windowMinimize`) | Not a Tab stop | Unchanged | none | 46 x 40 |
| Top bar | Maximize or restore | button | "Maximize" (`windowMaximize`), "Restore" (`windowRestore`) | Not a Tab stop | Unchanged | none | 46 x 40 |
| Top bar | Close the window | button | "Close" (`close`) | Not a Tab stop | Unchanged | none | 46 x 40 |
| Conversions list | List | navigation | "Conversions" (`conversions`) | F6 goes to its current row | Takes no focus | none | none |
| Conversions list | Day | region | "Today" (`dayToday`), "Yesterday" (`dayYesterday`) | Not a Tab stop | Takes no focus | none | none |
| Conversions list | Row | button, `aria-current` | "{name} {target} {state}", "{name} {state}" (in parts) | One Tab stop, then arrow keys; Alt+ArrowUp (`previousConversion`) and Alt+ArrowDown (`nextConversion`) from anywhere | Stays on it | "{name} · {format} · {state}" after Alt+ArrowUp or Alt+ArrowDown; "{name} · {state}" when a conversion that is not on screen stops | 224 x 44 |
| Outline | Outline | navigation | "Columns" (`outlineColumns`), "The picture" (`outlinePicture`), "Pages" (`outlinePages`), "Outline" (`outlineDocument`), "Slides" (`outlineSlides`), "Streams" (`outlineStreams`), "Cues" (`outlineCues`), "Folders" (`outlineFolders`), "Families" (`outlineFamilies`), "The font" (`outlineFont`), "The model" (`outlineModel`) | F6 goes to its current row | Takes no focus | none | none |
| Outline | Row | button, `aria-current` | "{row}" (in parts; a column with differences adds "{count} differ", `outlineDiffer`) | One Tab stop, then arrow keys | Stays on it | none | 224 x 32 |
| Outline | Row that leads nowhere | text | "{row}" (in parts) | Tab stop while it is cut | Stays on it | none | none |
| Width handles | List | separator | "Width of the Conversions list" (`widthList`) | Tab stop; arrow keys, Home, End and Enter set the width | Stays on it; the list's current row when a narrow window removes it | none | 8 x 568 |
| Width handles | Outline | separator | "Width of the outline" (`widthOutline`) | Tab stop; arrow keys, Home, End and Enter set the width | Stays on it | none | 8 x 728 |
| Width handles | End panel | separator | "Width of the panel" (`widthPanel`) | Tab stop; arrow keys, Home, End and Enter set the width | Stays on it | none | 8 x 568 |
| Start screen | Start screen | region | "Drop files or a folder" (`startTitle`), "Drop to open {name}" (`dragOpenOne`), "Drop to open the folder {name}" (`dragOpenFolder`), "Drop to open {count} file", "Drop to open {count} files" (`dragOpenMany`) | Not a Tab stop | Takes no focus | none | none |
| Start screen | Open files | button | "Open files" (`startOpenFiles`) | Tab stop; Control+O (`open`) | Convert, once the file is read | "Opened {name}" (`saidOpenedFile`), or "Opened a selection: {files}, {size}, {convert}, {skipped}" (`saidOpenedSelection`) for several files | 118 x 32 |
| Start screen | Open a folder | button | "Open a folder" (`startOpenFolder`) | Tab stop; Control+Shift+O (`openFolder`) | Convert, once the folder is read | "Opened {name}: {files}, {size}, {convert}, {skipped}" (`saidOpened`), or "No files to read." (`saidNoFiles`) for an empty folder | 139 x 32 |
| Start screen | Supported formats | button | "Supported formats" (`startFormats`) | Tab stop | The Formats tab of Help | none | 106 x 24 |
| Start screen | Drag-over veil | none, `aria-hidden` | none | Not a Tab stop | Takes no focus | "Drop to open {name}" (`dragOpenOne`), "Drop to open the folder {name}" (`dragOpenFolder`) or "Drop to open {count} file", "Drop to open {count} files" (`dragOpenMany`), once for each drag | none |
| What’s New banner | Banner | region | "What’s new in Iqleb {version}" (`whatsNewTitle`) | Not a Tab stop | Takes no focus | none | none |
| What’s New banner | Dismiss | button | "Dismiss" (`dismiss`) | Tab stop | Open files | none | 70 x 36 |
| Reading a file | Cancel | button | "Cancel" (`cancel`) | Tab stop | The control the earlier screen gives focus to | "Reading {name}…" (`reading`), as a status | 77 x 36 |
| Error box | Text | alert | none | Not a Tab stop | Takes no focus | The text itself, at once; "{name}: {reason}" (`saidUnread`) for a file | none |
| Error box | Try again | button | "Try again" (`tryAgain`) | Tab stop | Convert, once the file is read | "Opened {name}" (`saidOpenedFile`) | 79 x 32 |
| Error box | Choose another file | button | "Choose another file" (`chooseAnother`) | Tab stop | Convert, once the file is read | "Opened {name}" (`saidOpenedFile`), or "Opened a selection: {files}, {size}, {convert}, {skipped}" (`saidOpenedSelection`) for several files | 138 x 32 |
| Error box | Ask whether a newer version supports it | button, `aria-haspopup="dialog"` | "Check if a newer Iqleb supports .{extension}…" (`updateCheckSupports`), "Check for updates" (`updateCheck`) | Tab stop | Cancel of the question | none | none |
| Error box | Dismiss | button | "Dismiss" (`dismiss`) | Tab stop | Open files, Convert, or Show in folder | none | 70 x 32 |
| Refused format | Block | status | "Iqleb doesn’t convert {format}" (`refusalTitle`) | Not a Tab stop | Takes no focus | The block itself, when it appears | none |
| Refused format | Choose another file | button | "Choose another file" (`chooseAnother`) | Tab stop | Convert, once the file is read | "Opened {name}" (`saidOpenedFile`), or "Opened a selection: {files}, {size}, {convert}, {skipped}" (`saidOpenedSelection`) for several files | 155 x 36 |
| Refused format | Ask whether a newer version supports it | button, `aria-haspopup="dialog"` | "Check if a newer Iqleb supports .{extension}…" (`updateCheckSupports`) | Tab stop | Cancel of the question | none | none |
| File stage | Stage | region | "Convert {name}" (`stageLabel`), "Conversion of {name}, failed" (`stageFailedLabel`) | F6 goes to its first control | Takes no focus | none | none |
| File stage | Sheet or table | combobox | "Sheet" (`sheet`), "Table" (`table`) | Tab stop | Stays on it | "Reading {name}…" (`reading`), as a status | 180 x 36 |
| File stage | Split into sheets | combobox | "Split into sheets" (`splitSheets`) | Tab stop, once a split is chosen | Stays on it; Convert when "One sheet" is chosen | The number of sheets and rows (`splitSheetCount`, `rowCount`), as a status | 180 x 36 |
| File stage | Why the split is refused | alert | none | Not a Tab stop | Takes no focus | The line itself, at once; it also describes the select | none |
| File stage | Text preview | region | "Text preview" (`documentTextPreview`) | Tab stop; arrow keys scroll it | Stays on it | none | none |
| File stage | Wide table of a text | group | "Table" (`table`) | Tab stop while it is wider than the text; arrow keys scroll it | Stays on it | none | none |
| File stage | Picture | image | "Preview of {name}" (`imagePreview`) | Not a Tab stop | Takes no focus | none | none |
| File stage | Slides | region | "Slides of {name}" (`slideMapOf`) | Tab stop; arrow keys scroll it | Stays on it | none | none |
| File stage | Pages on paper | region | "Pages of {name} on paper" (`pagesOnPaperOf`) | Tab stop; arrow keys scroll it | Stays on it | none | none |
| File stage | Page on paper | image | "Page {page} of {name}" (`pageOfName`) | Not a Tab stop | Takes no focus | none | none |
| Stage header | Choose another file | button | "Choose another file" (`chooseAnother`) | Tab stop | Open files | none | 156 x 28 |
| Stage header | Start over | button | "Start over" (`startOver`) | Tab stop | Open files | none | 94 x 28 |
| Stage header | Convert again | button | "Convert again" (`convertAgain`) | Tab stop; Control+Shift+Enter (`convertAgain`) | Cancel; Convert when the file needs a choice first | "Converting {name}" (`progressAria`) | 121 x 28 |
| Stage header | Show in folder | button | "Show in folder" (`showInFolder`) | Tab stop | Stays on it | none | 144 x 28 |
| Stage header | Inspect | button, `aria-pressed` | "Inspect" (`inspect`) | Tab stop | The selected tab of Inspect; closing it, stays on it | none | 68 x 28 |
| Stage header | Open with | button, `aria-expanded` | "Open with" (`openWith`) | Tab stop | First item of its menu | none | 105 x 28 |
| Stage header | More | button, `aria-expanded` | "More" (`more`) | Tab stop | First item of its menu | none | 28 x 28 |
| Header menus | Menu | menu | "Open with" (`openWith`), "More" (`more`) | Escape and Tab close it | The button that opened it | none | none |
| Header menus | Default app | menuitem | "Default app" (`openWithDefault`) | Not a Tab stop; arrow keys in the open menu | Open with | none | 248 x 32 |
| Header menus | Choose an app | menuitem | "Choose another app…" (`openWithChoose`) | Not a Tab stop; arrow keys in the open menu | Open with | none | 248 x 32 |
| Header menus | Show in folder | menuitem | "Show in folder" (`showInFolder`) | Not a Tab stop; arrow keys in the open menu | The button that opened it | none | 248 x 32 |
| Header menus | Show or hide every file | menuitem | "Show every file" (`planShowEvery`), "Hide every file" (`planHideEvery`) | Not a Tab stop; arrow keys in the open menu | More | none | 208 x 32 |
| Header menus | Copy the file name | menuitem | "Copy the file name" (`copyFileName`) | Not a Tab stop; arrow keys in the open menu | More | "Copied the file name" (`copiedFileName`) | 208 x 32 |
| Header menus | Remove from the list | menuitem | "Remove from the list" (`removeFromList`) | Not a Tab stop; arrow keys in the open menu | More of the conversion now shown, or Open files | "Removed {name}" (`removedFromList`) | 208 x 32 |
| Data table | Table | region | "Preview of {name}" (`previewOf`), "Preview of {name}, every column read as text" (`previewOfAllText`), "First rows of {name}, read back from the file" (`readBackLabel`), "Tags of {name}" (`tagsOf`), "Facts about {name}" (`factsOf`) | Tab stop; arrow keys scroll it | Stays on it | none | none |
| Data table | Tables of a PDF | region | "Tables of {name}" (`pdfTablesOf`) | Tab stop; arrow keys scroll it | Stays on it | none | none |
| Data table | Sheets of the new workbook | region | "Sheets of the new workbook" (`splitPreviewLabel`) | Tab stop; arrow keys scroll it | Stays on it | none | none |
| Data table | Types of every column | button, `aria-expanded` | "Column types for every column" (`typesCorner`) | Tab stop | The menu's checked item, else its first | none | 24 x 24 |
| Data table | Column type | button, `aria-expanded` | "{column}: {type}. Change the type" (`typeButton`), "{column}: {type}, detected. Change the type" (`typeButtonDetected`), "{column}: {type}, set by you. Change the type" (`typeButtonSet`) | One Tab stop, then arrow keys | The menu's checked item, else its first | none | 24 x 24 |
| Data table | Column name | button | "{column}, {type}" (in parts), and ", can’t be written to Excel" (`cantBeWrittenToExcel`) where that is so | One Tab stop, then arrow keys | Stays on it | none | 24 x 24 |
| Data table | Value that is cut off | cell | "{value}" (from the file) | One Tab stop, then arrow keys | Stays on it | none | none |
| Data table | Sentence under the table | button, `aria-expanded` | "{format} gets numbers and dates" (`captionColumnarTyped`), "{format} readers see only text" (`captionColumnarText`), "{app} gets number and date cells" (`captionCellsTyped`), "{app} gets text cells" (`captionCellsText`), "{format} gets each column’s guessed type" (`captionOtherTyped`), "{format} gets every value as text" (`captionOtherText`), "{format} keeps every value as written" (`captionTextKept`), "{format} gets values as their types spell them" (`captionTextTyped`), "Types set by the file" (`typesSetByFile`) | Tab stop | Stays on it | none | 126 x 24 |
| Data table | Every column as text | checkbox | "Read every column as text" (`allStrings`) | Tab stop | Stays on it | "Every column is read as text" (`typesNowText`) or "Column types detected" (`typesNowDetected`) | 16 x 16 |
| Column type menus | Menu | menu | "Type of {column}" (`typeMenuOf`), "All columns" (`typesAllColumns`) | Escape and Tab close it | The button that opened it | none | none |
| Column type menus | Type | menuitemradio, `aria-checked` | "Text" (`columnTypeString`), "Whole number" (`columnTypeInteger`), "Decimal number" (`columnTypeFloat`), "True or false" (`columnTypeBoolean`), "Date" (`columnTypeDate`), "Date and time" (`columnTypeTimestamp`), "{type} Detected" (in parts) | Not a Tab stop; arrow keys in the open menu | The column's type button | "{column} is now {type}" (`typeNowIs`) | 248 x 32 |
| Column type menus | Every column | menuitemradio, `aria-checked` | "Every column as text" (`typesEveryText`), "Detect types" (`typesDetect`), each with its hint, "{choice} {hint}" (in parts) | Not a Tab stop; arrow keys in the open menu | The corner button | "Every column is read as text" (`typesNowText`) or "Column types detected" (`typesNowDetected`) | 248 x 32 |
| Column type menus | One column | menuitem | "Change type…" (`typeChange`) with the type, "{change} {type}" (in parts) | Not a Tab stop; arrow keys in the open menu | First item of that column's menu | none | 248 x 32 |
| Views | View | radiogroup | "View" (`viewLabel`) | Not a Tab stop | Takes no focus | none | none |
| Views | One view | radio, `aria-checked` | "As stored" (`viewStored`), "As written" (`viewWritten`), "Differences" (`viewDifferences`), "Result" (`pictureViewResult`), "Original" (`pictureViewOriginal`), "Side by side" (`pictureViewBoth`), "Structure" (`viewStructure`), "All pages" (`viewAllPages`), "One page" (`viewOnePage`), "Streams" (`outlineStreams`), "Tags" (`viewTags`) | One Tab stop, then arrow keys | Stays on it | none | 50 x 28 |
| Action bar | Bar | group | "Conversion" (`barLabel`) | Not a Tab stop | Takes no focus | none | none |
| Action bar | Target | button, `aria-expanded` | "Convert to: {target}. Choose target" (`targetChoose`), "Convert to: {target}, beta. Choose target" (`targetChooseBeta`), "Convert to: not chosen. Choose a format" (`targetChooseUnset`), "Choose another format" (`chooseAnotherFormat`) | Tab stop; Control+T (`target`) | The chosen format in its list | none | 65 x 32 |
| Action bar | Plan line | button, `aria-expanded` | "Settings: {parts}, {saved}. Change them" (`planAria`), "Saved next to the original. Change the settings" (`planAriaBare`), "{place}. Change where it is saved" (`planAriaPlace`), "{parts}, {saved}. Change where it is saved" (`planAriaFixed`) | Tab stop | First setting in Adjust | none | 71 x 32 |
| Action bar | Notice token | button, `aria-expanded` | "Before you convert: {title}" (`noticesTokenOne`), "Before you convert: {title}, {count} more" (`noticesTokenMany`); after a folder run "What changed: {title}" (`changedTokenOne`), "What changed: {title}, {count} more" (`changedTokenMany`) | Tab stop | The popover it opens | none | 117 x 32 |
| Action bar | Convert | button | "Convert" (`convert`), "Convert {count} table", "Convert {count} tables" (`convertTables`), "Convert {count} sheet", "Convert {count} sheets" (`convertSheets`), "Convert {count} frame", "Convert {count} frames" (`convertFrames`), "Convert {count} font", "Convert {count} fonts" (`convertMembers`), "Convert {count} slide", "Convert {count} slides" (`convertSlides`), "Convert {count} file", "Convert {count} files" (`convertFiles`) | Tab stop; Control+Enter (`convert`) | Cancel | "Converting {name}" (`progressAria`), or "Nothing to convert: every file is skipped." (`planNothing`) or "Nothing to convert: this folder has no files." (`planNoFiles`); "Converted {name} to {format}." (`saidConverted`) when it ends; a failure is the alert on the bar | 76 x 32 |
| Action bar | Progress | progressbar | "Converting {name}" (`progressAria`), "Counting rows" (`countingRows`) | Not a Tab stop | Takes no focus | "{percent}%" (`percentShown`) at 25, 50 and 75 percent, and "Checking the file…" (`checkingFile`) | none |
| Action bar | Cancel | button | "Cancel" (`cancel`), "Cancelling…" (`cancelling`) | Tab stop; Escape (`cancel`) | Convert; Convert the rest for a folder | "Stopped. No new file was saved; the original is unchanged." (`stoppedLine`), or "Stopped after {done} of {total} file", "Stopped after {done} of {total} files" (`planStopped`) for several files | 69 x 32 |
| Action bar | Too many rows for one sheet | alert | none | Not a Tab stop | Takes no focus | The rows, what a sheet holds and the sheets needed, at once | none |
| Action bar | Split by a column | button | "Split by a column" (`splitByColumn`) | Tab stop | Split into sheets on the stage | none | 120 x 32 |
| Action bar | Continue on more sheets | button | "Continue on more sheets" (`splitContinue`) | Tab stop | Cancel | "Converting {name}" (`progressAria`) | 170 x 32 |
| Action bar | Failure line | alert | none | Not a Tab stop | Takes no focus | The line itself, at once | none |
| Action bar | Try again | button | "Try again" (`tryAgain`) | Tab stop; Control+Shift+Enter (`convertAgain`) | Cancel | "Converting {name}" (`progressAria`) | 83 x 32 |
| Action bar | Choose where to save | button | "Choose a folder…" (`saveToChoose`) | Tab stop | Convert, once a folder is chosen | none | 135 x 32 |
| Action bar | Read every column as text | button | "Read every column as text" (`allStrings`) | Tab stop | Cancel | "Converting {name}" (`progressAria`) | 190 x 32 |
| Action bar | Dismiss | button | "Dismiss" (`dismiss`) | Tab stop | Convert; Show in folder after a conversion; Cancel while one runs | none | 70 x 32 |
| Action bar | Show in folder | button | "Show in folder" (`showInFolder`) | Tab stop | Stays on it | none | 108 x 32 |
| Action bar | Open | button | "Open" (`open`) | Tab stop | Stays on it | none | 59 x 32 |
| Action bar | Copy summary | button | "Copy summary" (`copySummary`), "Copied" (`copied`) | Tab stop | Stays on it | "Copied" (`copied`), as a status | 136 x 32 |
| Action bar | Summary to copy by hand | textbox | "Couldn’t copy to the clipboard. The summary is selected below, ready to copy." (`copyManual`) | Tab stop | Goes to it when copying is refused | "Couldn’t copy to the clipboard. The summary is selected below, ready to copy." (`copyManual`), as an alert | 502 x 108 |
| Action bar | What was checked | button, `aria-expanded` | "rows and columns checked by reading the file back" (`claimCounts`), "every value checked by reading the file back" (`claimValues`), "every pixel checked by reading the file back" (`claimPixels`), "size checked by reading the file back" (`claimSize`), "text and tables checked by reading the file back" (`claimDocument`), "text and structure checked by reading the file back" (`claimMarkdown`) | Tab stop | Stays on it | none | 290 x 18 |
| Action bar | More that changed | button, `aria-expanded` | "{count} more change", "{count} more changes" (`changedMore`) | Tab stop | Stays on it | none | 39 x 32 |
| Action bar | Where the files were saved | text | "{folder}" (from the file), "Saved next to the originals" (`planSavedNext`) | Tab stop while it is cut | Stays on it | none | none |
| Action bar | Convert again | button | "Convert again" (`convertAgain`) | Tab stop; Control+Shift+Enter (`convertAgain`) | Cancel | "Converting {name}" (`progressAria`) | 106 x 32 |
| Action bar | Convert another | button | "Convert another" (`convertAnother`) | Tab stop | Open files | none | 119 x 32 |
| Action bar | Convert the rest | button | "Convert the rest" (`planConvertRest`) | Tab stop | Cancel | "Converting {name}" (`progressAria`); "Converted {done} of {total} file", "Converted {done} of {total} files" (`planConverted`) when it ends | 127 x 32 |
| Action bar | Try the failed files again | button | "Try the failed files again" (`planRetryFailed`) | Tab stop | Cancel | "Converting {name}" (`progressAria`); "Converted {done} of {total} file", "Converted {done} of {total} files" (`planConverted`) when it ends | 176 x 32 |
| Action bar | Ask whether a newer version supports it | button, `aria-haspopup="dialog"` | "Check if a newer Iqleb supports .{extension}…" (`updateCheckSupports`), "Check for updates" (`updateCheck`) | Tab stop | Cancel of the question | none | none |
| Action bar | Change and convert again | button | "Change and convert again" (`planChangeAgain`) | Tab stop; Control+Shift+Enter (`convertAgain`) unless the run was stopped | Convert | none | 176 x 32 |
| Action bar | Selected files | group | "Selected files" (`planSelection`) | Not a Tab stop | Takes no focus | none | none |
| Action bar | Format of the selected files | combobox | "Convert the selected files to" (`planBulkTo`) | Tab stop | Stays on it | "{count} file set to {format}", "{count} files set to {format}" (`planSaidSet`) | 122 x 32 |
| Action bar | Skip the selected files | button | "Skip" (`planSkip`) | Tab stop | Stays on it | "{count} file skipped", "{count} files skipped" (`planSaidSkipped`) | 50 x 32 |
| Action bar | Follow their kind | button | "Follow their kind" (`planBulkFollow`) | Tab stop | Stays on it | "{count} file follows its kind again", "{count} files follow their kind again" (`planSaidFollow`) | 119 x 32 |
| Action bar | Clear selection | button | "Clear selection" (`planBulkClear`) | Tab stop | The checkbox of every file | none | 111 x 32 |
| Target list | List | listbox | "Convert to" (`convertTo`), "Choose another format" (`chooseAnotherFormat`) | One focus stop while it is open; arrow keys, Home, End and letters choose | The target button, also after Escape | none | none |
| Target list | Format | option, `aria-selected` | "{format}" (from the file) | Not a Tab stop; arrow keys in the open list | The target button | none | 238 x 32 |
| Adjust | Popover | dialog | "Settings for {from} to {to}" (`adjustLabel`), "Settings for this folder" (`planSettingsTitle`), "Settings for these files" (`planSettingsTitleFiles`) | Escape closes it | The plan line | none | none |
| Adjust | Reset | button | "Reset" (`adjustReset`) | Tab stop | The popover | none | 31 x 24 |
| Setting rows | Keep subfolders | switch, `aria-checked` | "Keep subfolders" (`planKeepSubfolders`) | Tab stop | Stays on it | none | 40 x 20 |
| Setting rows | One PDF for all pictures | switch, `aria-checked` | "One PDF for all pictures" (`planOnePdf`) | Tab stop | Stays on it | none | 40 x 20 |
| Setting rows | Every frame in the one PDF | switch, `aria-checked` | "Put every frame in the PDF, one per page" (`allFramesInPdf`) | Tab stop, while One PDF is on and a picture can hold several frames | Stays on it | none | 40 x 20 |
| Adjust | All settings | button | "All settings in Inspect" (`adjustAllSettings`) | Tab stop | The selected tab of Inspect | none | 148 x 32 |
| Adjust | Preset name | textbox | "Preset name" (`presetName`) | Tab stop; Control+S (`savePreset`) opens it, Enter saves | The first setting, once it is saved | "Saved preset “{name}”." (`presetSaved`), or why the name is refused, as a status | 197 x 36 |
| Adjust | Save as preset | button | "Save as preset" (`presetSave`) | Tab stop; Control+S (`savePreset`) | The preset name, then the first setting | "Saved preset “{name}”." (`presetSaved`), as a status | 130 x 32 |
| Setting rows | Save to | combobox | "Save to" (`saveTo`) | Tab stop | Stays on it | none | 176 x 28 |
| Setting rows | Path of the new file | text | "{path}" (from the file) | Tab stop while it is cut | Stays on it | none | none |
| Setting rows | If it exists | combobox | "If it exists" (`ifExists`) | Tab stop | Stays on it | none | 176 x 28 |
| Setting rows | Compression | combobox | "Compression" (`compression`) | Tab stop | Stays on it | none | 176 x 28 |
| Setting rows | Zstandard level | spinbutton | "zstd level ({min}–{max}, higher = smaller file, slower)" (`zstdLevel`) | Tab stop | Stays on it | none | 176 x 28 |
| Setting rows | Row group size | spinbutton | "Row group size ({min}–{max})" (`rowGroupSize`) | Tab stop | Stays on it | none | 176 x 28 |
| Setting rows | Sample rate | combobox | "Sample rate" (`audioSampleRate`) | Tab stop | Stays on it | none | 176 x 28 |
| Setting rows | Channels | combobox | "Channels" (`audioChannels`) | Tab stop | Stays on it | none | 176 x 28 |
| Setting rows | FLAC level | combobox | "FLAC compression level" (`audioFlacLevel`) | Tab stop | Stays on it | none | 176 x 28 |
| Setting rows | AU encoding | combobox | "AU encoding" (`audioAuEncoding`) | Tab stop | Stays on it | none | 176 x 28 |
| Setting rows | Picture quality | slider | "Quality ({min}–{max}, higher = better image, larger file)" (`imageQuality`), "Quality (not used by {format})" (`imageQualityIgnored`) | Tab stop | Stays on it | none | 129 x 16 |
| Setting rows | PNG compression | combobox | "PNG compression" (`pngPreset`) | Tab stop | Stays on it | none | 176 x 28 |
| Setting rows | Lossless | checkbox | "Keep every pixel exactly (lossless)" (`imageLossless`), "{format} has no lossless mode" (`imageLosslessUnavailable`) while it is disabled | Tab stop | Stays on it | none | 16 x 16 |
| Setting rows | Page size | combobox | "Page size" (`pdfPageSize`) | Tab stop | Stays on it | none | 176 x 28 |
| Setting rows | Margin | spinbutton | "Margin (0–{max} mm)" (`pdfMargin`) | Tab stop | Stays on it | none | 176 x 28 |
| Setting rows | Orientation | combobox | "Orientation" (`pdfOrientation`) | Tab stop | Stays on it | none | 176 x 28 |
| Setting rows | Header row on every page | checkbox | "Repeat the header row on every page" (`pdfRepeatHeader`) | Tab stop | Stays on it | none | 16 x 16 |
| Setting rows | Tables of an HTML page | checkbox | "Read the tables on the page" (`readHtmlTables`) | Tab stop | Stays on it | "Reading {name}…" (`reading`), as a status | 16 x 16 |
| Setting rows | Sheet or table | combobox | "Sheet" (`sheet`), "Table" (`table`) | Tab stop | Stays on it | none | 176 x 28 |
| Setting rows | Split into sheets | combobox | "Split into sheets" (`splitSheets`) | Tab stop | Stays on it | none | 176 x 28 |
| Setting rows | Sheets of a PDF | combobox | "Sheets" (`pdfSheets`) | Tab stop | Stays on it | none | 176 x 28 |
| Setting rows | Size of a drawing | textbox | "Picture size" (`svgSize`) | Tab stop | Stays on it | none | 176 x 28 |
| Setting rows | Text encoding | combobox | "Text encoding" (`inputEncoding`) | Tab stop | Stays on it | "Reading {name}…" (`reading`), as a status | 176 x 28 |
| Setting rows | Fixed-width layout | textbox | "Fixed-width layout" (`fixedWidths`) | Tab stop | Stays on it | none | 176 x 28 |
| Setting rows | Text marks | textbox | "Separator" (`delimiter`), "Quote" (`quote`), "Escape" (`escape`), "Comment marker" (`comment`) | Tab stop | Stays on it | "Reading {name}…" (`reading`), as a status | 176 x 28 |
| Setting rows | No header row | checkbox | "First row is data, not column names" (`noHeader`) | Tab stop | Stays on it | none | 16 x 16 |
| Setting rows | Column types | combobox | "Column types" (`settingColumnTypes`) | Tab stop | Stays on it | none | 176 x 28 |
| Setting rows | Every part | checkbox | "Convert every frame" (`allFrames`), "Put every frame in the PDF, one per page" (`allFramesInPdf`), "Convert every font" (`allMembers`), "Convert every slide" (`allSlides`), "Keep the fonts already written if the run fails or is cancelled" (`keepPartialMembers`), "Keep the slides already written if the run fails or is cancelled" (`keepPartialSlides`) | Tab stop | Stays on it | none | 16 x 16 |
| Setting rows | Streams to copy | combobox | "Video stream" (`videoStreamVideoField`), "Audio stream" (`videoStreamAudioField`) | Tab stop | Stays on it | none | 176 x 28 |
| Setting rows | Camera and location data of a video, or of the photos in a document, presentation or email | checkbox | "Remove camera and location data" (`imageStripMetadata`) | Tab stop | Stays on it | none | 16 x 16 |
| Before you convert | Popover | dialog | "Before you convert: {title}" (`noticesTokenOne`), "What changed: {title}" (`changedTokenOne`) after a folder run | Tab stop; arrow keys scroll it, Escape closes it | The notice token | none | none |
| Before you convert | What to do about a notice | button | "{action}" (from the file), such as "Read it with {name}" (`noticeSeparatorAction`) | Tab stop | The popover while notices are left, else Convert | none | 127 x 24 |
| Inspect | Panel | complementary | "Inspector" (`inspector`) | F6 goes to its first control; Escape (`closePanel`) closes it | The Inspect button | none | none |
| Inspect | Tabs | tablist | "Inspector sections" (`inspectTabs`) | Not a Tab stop | Takes no focus | none | none |
| Inspect | Tab | tab, `aria-selected` | "Settings" (`settings`), "Changes" (`inspectChanges`), "Changes {number}" (`inspectChangesCount`), "File" (`inspectFile`) | One Tab stop, then arrow keys | Stays on it | none | 21 x 40 |
| Inspect | Page of a tab | tabpanel | "Settings" (`settings`), "Changes" (`inspectChanges`), "Changes {number}" (`inspectChangesCount`), "File" (`inspectFile`) | Tab stop while it holds no control; arrow keys scroll it | Stays on it | none | none |
| Inspect | Close | button | "Close Inspect" (`inspectClose`) | Tab stop; Escape (`closePanel`) | The Inspect button | none | 28 x 28 |
| Inspect | Find a setting | textbox | "Find a setting" (`inspectFind`) | Tab stop | Stays on it | "No setting matches “{query}”." (`inspectNoMatch`), as a status | 224 x 28 |
| Inspect | Settings shown | radio, `aria-checked` | "Everyday" (`inspectEveryday`), "All" (`inspectAll`) | One Tab stop, then arrow keys | Stays on it | none | 35 x 28 |
| Inspect | Reset all | button | "Reset all" (`inspectResetAll`) | Tab stop | Find a setting | none | 47 x 24 |
| Inspect | Command line | group | "The same conversion as a command" (`commandLineTitle`) | Not a Tab stop | Takes no focus | none | none |
| Inspect | Command | text | "iqleb convert {arguments}" (from the file) | Tab stop; arrow keys scroll it | Stays on it | none | none |
| Inspect | Copy as command | button | "Copy as command" (`copyAsCommand`) | Tab stop | Stays on it | "Copied the command" (`copiedCommand`) | 28 x 28 |
| Inspect | What to do about a notice | button | "{action}" (from the file), such as "Read it with {name}" (`noticeSeparatorAction`) | Tab stop | The selected tab | none | 127 x 24 |
| Settings | Panel | complementary | "Settings" (`settings`), "Settings: {page}" (`settingsPage`) | F6 goes to its first control; Escape (`closePanel`) closes it | The control that opened it | none | none |
| Settings | Back | button | "Back to Settings" (`settingsBack`), "Back to About Iqleb" (`aboutBack`) | Tab stop | The row that led to the page | none | 91 x 28 |
| Settings | Close | button | "Close settings" (`settingsClose`) | Tab stop; Escape (`closePanel`) | The control that opened it | none | 28 x 28 |
| Settings | Save to | combobox | "Save to" (`saveTo`) | Tab stop | Stays on it | none | 354 x 60 |
| Settings | If it exists | combobox | "If it exists" (`ifExists`) | Tab stop | Stays on it | none | 354 x 60 |
| Settings | Finder menu, on a Mac | switch, `aria-checked` | "Convert with Iqleb in Finder" (`finderMenu`) | Tab stop | Stays on it | "The Finder menu couldn’t be changed." (`finderMenuFailed`), as a status | 40 x 20 |
| Settings | Remember targets | switch, `aria-checked` | "Remember the target for each kind of file" (`settingsRemember`) | Tab stop | Stays on it | none | 40 x 20 |
| Settings | Remembered targets | table | "Remembered targets" (`routesTitle`) | Not a Tab stop | Takes no focus | none | none |
| Settings | Target of a kind | combobox | "Target for {from}" (`routeTarget`) | Tab stop | Stays on it; after Forget the next kind's target, else Remember targets | none | 116 x 28 |
| Settings | Convert on drop | switch, `aria-checked` | "Convert {from} to {to} as soon as it is dropped" (`routeOnDrop`) | Tab stop | Stays on it | none | 40 x 20 |
| Settings | Column types | combobox | "Column types" (`columnTypesSetting`) | Tab stop | Stays on it | none | 182 x 28 |
| Settings | Links to pages | navigation | "More settings" (`settingsMore`), "Open-source notices" (`aboutNotices`) | Not a Tab stop | Takes no focus | none | none |
| Settings | Link to a page | button | "File types" (`settingsFileTypes`), "Appearance and language" (`settingsAppearance`), "Keyboard" (`settingsKeyboard`), "Presets" (`startPresets`), "Third-party notices" (`aboutNoticesOpen`) | Tab stop | First control of the page | none | 354 x 32 |
| Settings | About Iqleb | button | "About Iqleb" (`aboutTitle`) | Tab stop | First control of the page | none | 77 x 32 |
| Settings | Clear the conversions list | button | "Clear the conversions list" (`clearConversions`) | Tab stop | Stays on it while the list keeps a row, else the About Iqleb row | "Cleared the conversions list." (`conversionsCleared`), "Cleared past conversions. Conversions from this session stay in the list." (`pastConversionsCleared`) or "Nothing was cleared: a newer version of Iqleb wrote this list." (`conversionsNotCleared`) | 163 x 32 |
| Settings | Check for updates | button, `aria-haspopup="dialog"` | "Check for updates" (`updateCheck`) | Tab stop | Cancel of the question | none | 120 x 28 |
| Settings | Dismiss the age reminder | button | "Dismiss reminder" (`aboutBuildAgeDismiss`) | Tab stop | Check for updates | none | 120 x 28 |
| Settings | Theme | combobox | "Theme" (`theme`) | Tab stop | Stays on it | none | 182 x 28 |
| Settings | Language | combobox | "Language" (`language`) | Tab stop | Stays on it | none | 182 x 28 |
| Settings | Third-party notices | region | "Third-party notices" (`aboutNoticesOpen`) | Tab stop; arrow keys scroll it | Stays on it | "Reading the notices" (`noticesReading`), as a status | none |
| Keyboard page | Shortcut | button, `aria-expanded` | "{action} {keys}" (in parts) | Tab stop | The field for the new shortcut; closing it, stays on it | none | 30 x 24 |
| Keyboard page | Editor | group | "New shortcut for {action}" (`kbNewFor`) | Escape closes it | The shortcut's row | none | none |
| Keyboard page | New shortcut | button | "Press the new shortcut" (`kbPress`) | Tab stop; takes the next keys pressed | The shortcut's row, once the keys are taken | "{action} is now {keys}." (`kbChanged`), or why the keys are refused, as a status | 196 x 28 |
| Keyboard page | Turn off | button | "Turn off" (`kbTurnOff`) | Tab stop | The shortcut's row | "{action} has no shortcut now." (`kbNowOff`), as a status | 71 x 32 |
| Keyboard page | Reset | button | "Reset" (`kbReset`) | Tab stop | The shortcut's row | "{action} is now {keys}." (`kbChanged`), as a status | 58 x 32 |
| Keyboard page | Use it here | button | "Use it here" (`kbUseHere`) | Tab stop | The shortcut's row | "{action} is now {keys}." (`kbChanged`), as a status | 87 x 32 |
| Keyboard page | Reset all shortcuts | button | "Reset all shortcuts" (`kbResetAll`) | Tab stop | Stays on it | "Every shortcut is back to its default." (`kbAllReset`), as a status | 131 x 32 |
| Presets page | Apply | button | "Apply {name}" (`presetApplyNamed`) | Tab stop | Stays on it | "Applied preset “{name}”." (`presetApplied`), or why it is refused, as a status | 59 x 32 |
| Presets page | Rename | button | "Rename {name}" (`presetRenameNamed`) | Tab stop | The preset's name | none | 72 x 32 |
| Presets page | Delete | button | "Delete {name}" (`presetDeleteNamed`) | Tab stop | The first preset's Apply, else Back to Settings | "Deleted preset “{name}”." (`presetDeleted`), as a status | 62 x 32 |
| Presets page | Preset name | textbox | "Preset name" (`presetName`) | Tab stop | Rename of that preset, once it is saved | "Renamed to “{name}”." (`presetRenamed`), or why the name is refused, as a status | 233 x 28 |
| Presets page | Save as preset | button | "Save as preset" (`presetSave`) | Tab stop | Stays on it | "Saved preset “{name}”." (`presetSaved`), or why the name is refused, as a status | 110 x 32 |
| Help | Panel | complementary | "Help" (`helpTitle`) | F6 goes to its first control; Escape (`closePanel`) closes it | The control that opened it | none | none |
| Help | Close | button | "Close help" (`helpClose`) | Tab stop; Escape (`closePanel`) | The control that opened it | none | 28 x 28 |
| Help | Tabs | tablist | "Help topics" (`helpTopics`) | Not a Tab stop | Takes no focus | none | none |
| Help | Tab | tab, `aria-selected` | "Start" (`helpTabStart`), "Command line" (`helpTabCli`), "Formats" (`helpTabFormats`) | One Tab stop, then arrow keys | Stays on it | none | 30 x 30 |
| Help | Page of a tab | tabpanel | "Start" (`helpTabStart`), "Command line" (`helpTabCli`), "Formats" (`helpTabFormats`) | Tab stop; arrow keys scroll it | Stays on it | none | none |
| Help | Links to places | navigation | "Where things are" (`helpPlaces`) | Not a Tab stop | Takes no focus | none | none |
| Help | Link to the search | button | "Search {name}" (`helpSearchTitle`, in parts) | Tab stop | The text field of the search; closing it, stays on it | none | 354 x 44 |
| Help | Link to a page of Settings | button | "Keyboard shortcuts {name}" (`helpKeysTitle`, in parts), "About Iqleb {name}" (`aboutTitle`, in parts) | Tab stop | First control of the page | none | 354 x 44 |
| Help | Link to the terminal | button | "Terminal {name}" (`terminal`, in parts) | Tab stop | The Terminal item of the status line; Help closes | none | 354 x 44 |
| Search | Search | dialog | "Search" (`search`) | Escape goes back from a list of values, then closes it | The control that opened it | none | none |
| Search | Text field | combobox | "Search files, formats and commands" (`searchPlaceholder`), "Values of {option}" (`paletteValues`) | Tab stop, the only one, so Tab stays on it; arrow keys move the choice | Stays on it | "{option}: {value}" (`paletteChanged`) after a value is chosen, or "Nothing matches “{query}”." (`paletteNothing`), as a status | 388 x 35 |
| Search | Results | listbox | "Results" (`paletteResults`), "Values of {option}" (`paletteValues`) | Not a Tab stop | Takes no focus | none | 500 x 108 |
| Search | Result | option, `aria-selected` | "{result}" (in parts) | Not a Tab stop; arrow keys from the text field | Where the command leads, else the control that opened the search | "{option}: {value}" (`paletteChanged`) for a setting | 473 x 34 |
| Update question | Question | dialog | "Check for updates" (`updateCheck`) | Escape closes it | The button that asked | "Your web browser could not be opened. Copy the address and open it yourself." (`updatePageFailed`) as an alert when it cannot open | none |
| Update question | Cancel | button | "Cancel" (`cancel`) | Tab stop | The button that asked | none | 60 x 28 |
| Update question | Open | button | "Open" (`open`) | Tab stop | The button that asked | none | 60 x 28 |
| Folder plan | Plan | region | "Plan for {name}" (`planRegion`) | Tab stop; arrow keys scroll it | Stays on it | none | none |
| Folder plan | Every file | checkbox, `mixed` for some | "Select every file" (`planSelectEvery`) | Tab stop | Stays on it | none | 20 x 20 |
| Folder plan | Every file of a kind | checkbox, `mixed` for some | "Select all {kind}" (`planSelectKind`) | Tab stop | Stays on it | none | 20 x 20 |
| Folder plan | One file | checkbox | "Select {name}" (`planSelectFile`) | Tab stop | Stays on it | none | 20 x 20 |
| Folder plan | Show the files of a kind | button, `aria-expanded` | "Show the {count} file", "Show the {count} files" (`planShowFiles`), "Hide the {count} file", "Hide the {count} files" (`planHideFiles`) | Tab stop | Stays on it | none | 32 x 32 |
| Folder plan | Ask whether a newer version supports it | button, `aria-haspopup="dialog"` | "Check if a newer Iqleb supports .{extension}…" (`updateCheckSupports`), "Check for updates" (`updateCheck`) | Tab stop | Cancel of the question | none | none |
| Folder plan | Format of a kind | combobox | "What {kind} become" (`planWhatKind`) | Tab stop | Stays on it | "{kind} become {format}" (`planSaidKind`) or "{kind} are skipped" (`planSaidKindSkipped`) | 230 x 36 |
| Folder plan | Format of a file | combobox | "What {name} becomes" (`planWhatFile`) | Tab stop | Stays on it | none | 230 x 36 |
| Folder plan | Open alone | button | "Open alone {name}" (`planOpenAlone`, in parts) | Tab stop | Convert of that file | "Opened {name}" (`saidOpenedFile`) | 91 x 32 |
| Folder plan | Open a result | button | "Open {name}" (`open`, in parts) | Tab stop | Stays on it | none | 56 x 32 |
| Folder plan | Show a result in its folder | button | "Show in folder {name}" (`showInFolder`, in parts) | Tab stop | Stays on it | none | 108 x 32 |
| Folder plan | More that changed for one file | button, `aria-expanded` | "{count} more change", "{count} more changes" (`changedMore`) | Tab stop | Stays on it | none | 39 x 24 |
| Failed files | Table | table | "{count} file failed", "{count} files failed" (`planFailedHeading`) | Not a Tab stop | Its first button, when a run ends with failures | "{count} file failed", "{count} files failed" (`planFailedHeading`), after the sentence that ends the run | none |
| Failed files | Try again | button | "Try again {name}" (`tryAgain`, in parts) | Tab stop | Cancel | "Converting {name}" (`progressAria`); "Converted {done} of {total} file", "Converted {done} of {total} files" (`planConverted`) when it ends | 57 x 20 |
| Failed files | Choose another format | button | "Choose another format {name}" (`planChooseFormat`, in parts) | Tab stop | The file's format in the plan | none | 142 x 20 |
| Failed files | Open alone | button | "Open alone {name}" (`planOpenAlone`, in parts) | Tab stop | Convert of that file | "Opened {name}" (`saidOpenedFile`) | 70 x 20 |
| One result per part | Open a result | button | "Open {name}" (`open`, in parts) | Tab stop | Stays on it | none | 56 x 32 |
| One result per part | Show a result in its folder | button | "Show in folder {name}" (`showInFolder`, in parts) | Tab stop | Stays on it | none | 108 x 32 |
| Terminal | Terminal | region | "Terminal" (`terminal`) | Control+&#96; (`toggleTerminal`) | The Terminal item when it closes with focus inside | none | none |
| Terminal | Hide | button | "Hide" (`terminalHideShort`) | Tab stop | The Terminal item in the status line | none | 68 x 28 |
| Terminal | Lines | log, not live | "Terminal" (`terminal`) | Tab stop; arrow keys scroll it | Stays on it | none | none |
| Terminal | Line that is cut | text | "{line}" (from the file) | One Tab stop, then arrow keys, while it is cut | Stays on it | none | none |
| Terminal | Copy a command | button | "Copy" (`terminalCopy`) | Tab stop | Stays on it | "Copied" (`copied`), as a status | 49 x 20 |
| Terminal | Show an output in its folder | button | "{name}" (from the file) | Tab stop | Stays on it | none | 92 x 20 |
| Status line | Line | contentinfo | "Status" (`statusLabel`) | F6 goes to its first item | Takes no focus | none | none |
| Status line | What Iqleb is doing | text | "{state}" (in parts) | Tab stop while it is cut | Stays on it | none | none |
| Status line | Dismiss the note about kept or unsaved settings | button | "Dismiss" (`dismiss`) | Tab stop | The Terminal item | none | 56 x 24 |
| Status line | Terminal | button, `aria-pressed` | "Terminal" (`terminal`) | Tab stop; Control+&#96; (`toggleTerminal`) | Stays on it | none | 80 x 20 |
| Status line | Where Iqleb runs | text | "Runs on this PC {explanation}", "Runs on this computer {explanation}" (in parts) | Tab stop | Stays on it | none | none |
| Status line | Version | button | "Iqleb {version}" (`statusVersion`), "Iqleb {version}, released {date}" (`statusVersionReleased`), "{label}. A newer version may be available." (`statusVersionOld`) while the age reminder shows | Tab stop | First control of About Iqleb | none | 37 x 20 |
