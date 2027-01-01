# Right-to-left layout and i18n

Part of the [desktop design system](../../DESIGN.md). This page covers how the window mirrors for a right-to-left language, how names, numbers and sizes keep their order inside a sentence, and how strings and languages are added.

## 12. RTL and i18n

`main.tsx` sets `lang` and `dir` on `<html>` before React renders, from the remembered language, or the computer's on a first start ([The language setting](recipes.md#the-language-setting)). `useSettings` keeps them in step afterward. Arabic switches to `dir="rtl"`.

### What mirrors

| Part | In Arabic |
|---|---|
| Layout, top bar, action bar and menu | They mirror. |
| Window buttons | The logo sits at the right. Close is the button nearest the left edge, with Maximize and Minimize to its right. The top bar is a flex row, so this needs no rule of its own. It follows the page, not the system: a right-to-left Windows draws its own caption buttons the same way. macOS keeps its system buttons where the system puts them. |
| Stage glow | It fills from the start edge. |
| Icons that mean a direction or a side | They mirror: the sidebar, Help, both arrows, the chevron to the end and the chevron of the notice Details ([list](logo-and-icons.md#6-iconography)). |
| The first light and the other icons | They do not mirror. |
| Notices | The icon column and the chevron sit at the inline start, and the Dismiss button at the inline end of the error box. |
| [Width handles](layout-and-screens/shell-and-frame.md#width-handles) | They follow the direction of `<html>`. A drag toward the stage widens the island in both directions, so the same pointer movement that widens the list in English narrows it in Arabic. The arrow keys move the edge the way they point. |
| Segmented controls and tab lists | ArrowLeft chooses the next item and ArrowRight the previous one. `useRovingArrows` reads the group's computed `direction`, so this also holds for a group that sets its own `dir`. |
| Data table | The row-number gutter and the first column sit on the right, and the start edge fade follows the gutter. Text columns align right and numeric columns left. The header's arrow keys follow the screen ([Data table keyboard](motion-and-accessibility/semantics-and-keyboard.md#data-table-keyboard)). |

The direction-sensitive arrows are locale strings. `sizeTransition` (between the input and output sizes, as in the stage header), `inspectRoute` and `adjustTitle` (between two formats) carry `→` in every left-to-right language and `←` in Arabic.

### CSS rules

CSS uses logical properties for sides and offsets (`margin-inline-start`, `inset-block-end`, `text-align: start` and so on). A guard in `src/styles/design-system.test.ts` ([Design-system guards](csp-selectors-and-guards/guards-and-gui-smoke.md#design-system-guards)) fails on physical side properties, physical corner radii, bare `left`/`right`/`top`/`bottom`, and `left`/`right` values of `text-align`, `float` and `clear`.

The guard does not catch:

- Gradient directions. The data table's edge fades use `to right` and `to left`, and `preview.css` swaps them under `:root[dir="rtl"]`.
- `width`. The progress fill uses the logical `inline-size`, which `ActionBar.tsx` sets inline.

Two places work with physical coordinates:

- The tooltip's `top` and `left` are set through the CSSOM from the anchor's measured box, so they work in both directions.
- The edge-fade measurement uses `Math.abs(scrollLeft)`, because a right-to-left scroller reports negative offsets.

The middle dot between the items of a fact line, and between the fact and the limit of an Excel refusal, follows its item (`::after` with logical spacing), so a wrapped line starts with a dot in neither direction.

The meta line isolates each item (`unicode-bidi: isolate`), so a format name or a count keeps its own order inside an Arabic line.

### Where a name sits

File names (`.filename`, `.fanout__name`) use `unicode-bidi: plaintext` and `text-align: match-parent`, preceded by a `text-align: -webkit-match-parent` line for WebKit engines.

A name in the Conversions list (`.runlist__name`), in the outline of Inspect (`.outline__name`) and in the search (`.palette__option > bdi`) is a `<bdi>`. It takes its direction from its own text and its side from the row, through the same `text-align: match-parent` pair:

- A name that fits sits against the right edge of its column in Arabic and against the left edge in a left-to-right language, whatever its script.
- A name too long for the search wraps.
- A name too long for the list or the outline fills the column, keeps its own beginning and is cut at its own end, with the whole name in its [tooltip](components-dialogs-and-menus/inspect-search-and-menus.md#cut-text). The ellipsis is on the `<bdi>` itself, because on the box around it the page's direction would choose the end and take the name's beginning.

The build in About (`.about__build`) and the address of the update page (`.updatecheck__url`) run left to right and take their side the same way.

### Values in an Arabic table

Column names and values carry `dir="auto"`, so "Oslo" or "12.50" is laid out left to right while the cell stays right to left.

Logical margins resolve against the element's own direction, so `margin-inline-start: auto` on a `dir="auto"` Latin value would push it to the wrong side. The table therefore never positions a value with its own margins:

- `.data__value` is an `inline-block` placed by its cell's `text-align` (`start` for text, `end` for numbers), which uses the cell's direction.
- In a numeric header the icon, which inherits the page direction, gets `margin-inline-end: auto` to push the name to the end.

### Names taken from files

Names taken from files are drawn through these helpers. They change only what is drawn, never a path or a sheet value sent to the engine.

| Helper | What it does |
|---|---|
| `displayName` (`src/names.ts`) | Replaces the bidirectional controls U+061C, U+200E, U+200F, U+202A to U+202E and U+2066 to U+2069 with a visible escape such as `<U+202E>`. ZWJ, ZWNJ and right-to-left letters are untouched. |
| `shownName` (`src/shownName.ts`) | Takes the base name of a path, escapes it like `displayName`, and wraps it in U+2068 and U+2069 when the language is right-to-left. A name that starts with a bracket then keeps its own order inside an Arabic sentence: `stageLabel`, the image preview label, the files a sheets or frames run wrote. |
| `cutPath` (`src/paths.ts`) | Escapes the folder it shortens like `displayName`. |
| `errorBody` (`src/i18n.ts`) | Escapes every template parameter listed in `NAME_PARAMS` (`src/names.ts`) before interpolating it, a comma-separated list such as `available` as a whole. |

`baseName` splits on `\` only for Windows paths (`X:\`, `X:/` or `\\` prefix), so a backslash in a Linux or macOS file name stays.

### Isolates in Arabic strings

Arabic templates isolate every placeholder that can hold user text: a file, preset, sheet, table, column or key name, a typed option value, or a value read from the file. That includes an Arrow type string such as `Struct<total (USD): Int32>`, which carries the file's field names (`storedInAs` names it `{datatype}`, not the allow-listed `{type}`).

| Content | Isolate | Effect |
|---|---|---|
| A name or value | U+2068 (first strong isolate) | A Latin name stays left-to-right, and an Arabic name keeps its right-to-left order |
| A path, cell reference, extension or number, which is always Latin | U+2066 (left-to-right isolate) | The text reads left to right |
| `{path}`, `{name}`, `{column}`, `{dir}` and `{key}` in an error template | U+2066 | The isolation test requires U+2066 for these placeholders |

No Arabic string needs U+200F (RLM). A Latin run such as `--page`, or a number after a Latin word, is isolated instead.

`shownName` callers nest the name in two isolates, which renders the same as one.

#### Sentences that start with an isolate

An isolate counts as one neutral character. Whether it is skipped when the paragraph direction is picked depends on how the direction is set:

- `unicode-bidi: plaintext` skips it.
- `dir="auto"` and a `<bdi>` do not. Chromium takes the first strong letter there, also inside U+2066 or U+2068, so an Arabic sentence that starts with an isolated Latin name is drawn left-to-right.

A text drawn with `dir="auto"` or in a `<bdi>` therefore needs one of these:

- It follows the page direction instead, as the codec cell in `StreamList.tsx` does.
- When a `<bdi>` holds it, it is wrapped in U+2067 and U+2069, as the stream notes in `outlines.ts` are.
- It takes its direction from `sentenceDir`, as the notices do.

A notice sentence can also be an English engine sentence, so `sentenceDir` in `Notices.tsx` looks at the text. It returns `rtl` when one or more isolates come before the first letter outside them and that letter is Arabic, and `auto` otherwise. It covers the bodies and details of the notices list, the notice Details lines and the text of the changed line. An Arabic notice or reason sentence that starts with a Latin word or with the name of a construct therefore isolates that word with U+2066.

### Notices

- Facts carry `dir="auto"`, and notice Details lines the direction `sentenceDir` gives, because they hold column names, JSON keys and engine text in any script.
- In the notices list each line follows the page and isolates its text in a `<bdi>` inside the list item. The bullet and the alignment stay with the page, so in Arabic the bullets start at the right edge.
- A Details list of names shows at most 12, each cut to 40 characters (whole grapheme clusters) with `…`, then a translated `and N more` line.
- A Details list of engine sentences shows at most 12, each whole, then the same `and N more` line, because PDF-to-text and mail diagnostics have no engine cap.
- Separator names are translated ("semicolons"). Any other separator is shown in quotes.

### Numbers

Numbers follow the selected language. `makeTranslator` formats every numeric parameter through `src/numbers.ts`, which caches one `Intl.NumberFormat` for each language and number of decimals. No string interpolates a raw large number, and callers pass plain numbers.

| Language | Format |
|---|---|
| English | `en-US`: `1,204` |
| French | The CLDR narrow no-break space and comma decimal: `1 204`, `1,5 ko` |
| Spanish | CLDR grouping: `1204` below 10,000, `1.234.567` above |
| Arabic | `ar-u-nu-latn`: Latin digits, so that numbers match the Latin digits in the Arabic strings, with the grouping and decimal separators CLDR gives that locale |
| Every other language | The CLDR format of the `numberTag` in its `meta.json`: `1.204` in German, `1,204` in Japanese |

Arabic counts are not wrapped in extra bidi controls: they sit inside sentences where Latin digits resolve correctly. Only byte sizes need the isolation below.

### Sizes

Byte sizes take the language's decimal separator and never group. Each unit is 1024 times the one before it, and a size of 1024 bytes or more has one decimal. The unit labels come from the locale keys `sizeUnitBytes` to `sizeUnitTb`: `o`, `ko`, `Mo`, `Go` and `To` in French, and `B`, `KB`, `MB`, `GB` and `TB` in every other language.

Byte sizes are isolated left-to-right runs in Arabic. `formatBytes` in `src/state.ts` wraps every Arabic size in U+2066 and U+2069, so `12 B` reads number then unit wherever it lands: the stage meta line, the folder plan, the terminal island and the Conversions list. The Arabic `sizeTransition` and `videoPlanLargeFile` strings also isolate their sizes; the nested pair is balanced and harmless. Sizes in left-to-right languages carry no bidi controls.

A size in pixels is never grouped: `1920 × 1080 px` in every left-to-right language, and the word for pixels instead of `px` in Arabic. `pixelSize` in `src/stageFacts.ts` is the only place that writes one; it passes width and height as text to `outlinePixels`. A sentence takes the whole size as `{pixels}`, without an isolate around it, because the Arabic one brings its own around the numbers and the word for pixels follows it.

### Product name, version and platform

- The platform sentence in the status line has two keys: `statusRunsOn` ("Runs on this PC", Windows only) and `statusRunsOnLinux` ("Runs on this computer", every other platform). A key that ends in `Linux` must not say PC, Windows or Explorer in any language.
- The status line shows the bare version in a `dir="ltr"` span. Its name and tooltip are "Iqleb {version}, released {date}".
- In Arabic the product name is إقلب in every status-line string, the version is isolated with U+2066 and U+2069, and the date is written by `formatDate` ("12 مايو 2027").
- Each language on the Appearance page is written in its own script and tagged with its own `lang`.
- The names of the width handles say which island, never which side of the screen.

### Locale files

Each language is one folder, `src/locales/<code>/`, of JSON files with the same names and keys in every language:

| File | Holds |
|---|---|
| One file for each area of the window, such as `stage.json` and `plan.json` | The strings of that area |
| `reasons/` and `titles/` | One file for each engine module |
| `errors.json`, `errorBodies.json`, `errorDetails.json`, `noticeTexts.json`, `mediaOptions.json`, `common.json` | The rest |
| `meta.json` | The name, direction and format tags of the language, its full stop, and whether nouns keep their capital letter inside a sentence |
| `checks.json` | The wording the tests expect; it is not in the app |

English is in the main script. Any other language is its own script, loaded before the first render or before a switch shows. The reasons are in the [localization layout decision](../architecture/decisions/localization-layout.md).

Two commands read strings, so no locale file has to be opened whole:

- `node scripts/locales.mjs get <key>` prints one string in every language. `<key>` may end in `*`.
- `node scripts/locales.mjs missing` lists what a language lacks.

### Adding a string

Add the key with the script, English first, then every other language:

```sh
node scripts/locales.mjs set <key> en "<text>" --file <file>
node scripts/locales.mjs set <key> ar "<text>"
```

- Placeholder names are identical in every language.
- The i18n tests check key and placeholder parity, and the [unused string guard](csp-selectors-and-guards/guards-and-gui-smoke.md#unused-string-guard) checks that a module reads the key.
- Notice copy also has a length budget ([A notice](recipes.md#a-notice)).

### Adding a language

1. Copy `src/locales/en/` to `src/locales/<code>/`, where `<code>` is a BCP 47 tag.
2. Translate every file, `meta.json` and `checks.json` included.
3. If the bundled fonts do not cover the script, add a font and a `:lang()` rule in `tokens.css`, as Arabic has, or rely on the system's fonts, as Japanese, Korean and Chinese do ([Font files](tokens-and-typography.md)).

Apart from the font in step 3, nothing outside the new folder changes: the language list, the text direction, the number formats and the tests read the folder.

These keys of `checks.json` need more than a translation:

| Key | Holds |
|---|---|
| `sideWords`, `wholeFile`, `shownValues`, `readFromOriginal`, `tryAgainThenRestart` and, under `says`, `target` and `warningColour` | Regular expressions |
| `says` | The phrases that the tests expect, next steps among them |
| `sameAsEnglish` | True cognates |
| `fixedCount` | The counted messages without plural forms |
| `notConfirmed` | The words of `refusalPatent` that leave the patent claim open |
| `englishWords` | The English words that are also words of the language |

### Plural messages

A message whose wording depends on a number lists its forms in one string, separated by `|`. Each form starts with a CLDR plural category and a space:

```json
"rowCount": "one {count} row|other {count} rows",
```

Each locale gives exactly the categories that `Intl.PluralRules(lang).resolvedOptions().pluralCategories` lists:

| Languages | Categories |
|---|---|
| English, German, Dutch | `one`, `other` |
| French, Spanish, Italian, Brazilian Portuguese | `one`, `many`, `other` |
| Polish | `one`, `few`, `many`, `other` |
| Japanese, Korean, Chinese | `other` |
| Arabic | `zero`, `one`, `two`, `few`, `many`, `other` |

Rules for the forms:

- A form may leave out `{count}` ("one First row", Arabic "two عمودان"). The `other` form must have exactly the placeholders of the English `other` form, and no form may add one.
- French, Spanish, Italian and Brazilian Portuguese use `many` for whole millions. It repeats the `other` form and may add only "de" or "d’" after the number. The Italian forms add nothing.
- A message whose noun agrees with a number other than `count` (for example "{done} of {total} sheets converted") still receives that number as `count` at the call site (`count: total`) next to `done` and `total`, so every locale selects its form by the total. French says "{done} sur {total} feuilles converties" so the noun agrees with the total as well.
- A message that is the same for every number in a language (English "{count} failed", Arabic "عرض الكل ({count})") stays plain.

How a form is chosen:

- `pluralForms` in `src/i18n.ts` reads a message as plural only when it contains `|` or starts with `other `, and every part starts with `zero`, `one`, `two`, `few`, `many` or `other` and a space. Anything else is a plain message.
- `makeTranslator(lang)` picks the form with `Intl.PluralRules(lang)` when `count` is passed as a number, and falls back to `other`. A count passed as a string skips plural selection.
- It then interpolates with `count` formatted by `formatNumber(lang, count)` like every other numeric parameter, so grouping follows the language ("1,204 columns" in English, "1 204 colonnes" in French).
- `errorBody` selects the form of the keys listed in `COUNTED_BODY_FIELDS` from the string field named there, without formatting the number.

### Words to keep out of shell text

gui-smoke reads the text of the whole page, so a word in the top bar, the status line or a list on the left counts on every screen. Keep these words out of text that is always on screen:

- Some checks expect a word to be absent: "Document summary", "Sections", "PDF semantic summary", "Statistics cover", "distinct", "Convert every frame".
- Others wait until one appears: "Cancel", "Converting to", "Show in folder".

### Tests

| Test | What it checks |
|---|---|
| `src/i18n.arabicPathIsolation.test.ts` | Fails on a placeholder outside an isolate unless its name is in `NOT_USER_TEXT`, on a notice or reason sentence that starts with a Latin word outside an isolate, and on any U+200F in `MESSAGES.ar`. `NOT_USER_TEXT` holds numbers, Iqleb's own format, codec and option names, translated phrases, and `detail` and `innerMessage`, whose foreign text `errorForeignQuote` already isolates |
| `src/i18n.nameParamsCoverage.test.ts` | Fails when an error template adds a placeholder that is in neither `NAME_PARAMS` nor the non-name list |
| `src/i18n.islandWidths.test.ts` | Fails on "left" or "right" in any language in the names of the width handles |
| `src/platformWording.test.ts` | The wording of the keys that end in `Linux`, and the product name in the Arabic status line |
| `src/i18n.test.ts` | The plural category sets and the placeholders for every locale; that English says "1 column" and "1,204 columns", and Arabic "عمودان" and "5 أعمدة" |
| `src/i18n.countPlurals.test.ts` | The `many` form of every French, Spanish, Italian and Brazilian Portuguese message. It also lists the English messages that keep a fixed count on an allow-list, and fails for any other message with a count placeholder and no plural forms |
| gui-smoke SHELL-2 | The order of the top bar in both directions |
| gui-smoke, the second TBL-8 check | The positions of left-to-right values in an Arabic table |
| gui-smoke, the `name-alignment` checks | The positions of names in English and in Arabic, with a name of each script |
| gui-smoke, the `drawn-order` checks | The drawn order, not only the strings |

The `drawn-order` checks read each character's `Range.getClientRects()`. They assert that an Arabic error draws `/tmp/book.xlsx`, `\\server\share\x.csv` and `C:\x.csv` left to right, and that a file named `invoice<U+202E>vsc.pdf` is drawn in the order it is spelled in the file header, in English and Arabic.
