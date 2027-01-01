# Localization layout decision

This record states how the interface translations are stored and loaded, and why.

- Status: Accepted
- Date: 2026-12-23

## Context

The earlier layout kept every language together in shared locale files under `src/locales/parts/` and `src/locales/reasons/`, so each language made each of them longer. It was measured with 4 languages, and with 12 on a test branch:

| Measure | 4 languages | 12 languages |
|---|---|---|
| `src/locales` size | 956 KB | 2,588 KB |
| Largest shared file (the PDF reasons) | 87 KB | 198 KB |
| Files changed to add one language (Polish) | not measured | 49 |
| Main script of the built app | 1,533 KB (393 KB gzip) | 3,048 KB (795 KB gzip) |

Changing one string meant reading a file that carries all the other languages, and every user loaded every language at startup.

## What larger projects do

Read on 2026-12-23:

| Project | Layout | Source |
|---|---|---|
| VS Code | One folder per language, `i18n/vscode-language-pack-fr/`, whose `package.json` lists 95 JSON files, one per component | [French pack](https://github.com/microsoft/vscode-loc/blob/main/i18n/vscode-language-pack-fr/package.json) |
| Chromium | English in `.grd` files; the translations are one `.xtb` file per language for each `.grd` | [guide](https://www.chromium.org/developers/design-documents/ui-localization/), [`ui_strings.grd`](https://chromium.googlesource.com/chromium/src/+/main/ui/strings/ui_strings.grd) |
| Firefox | Fluent `.ftl` files under a locale folder such as `browser/locales/en-US/`, split by component; a document names the files it needs, and other locales serve as fallback | [Fluent tutorial](https://source.firefox.dev/docs/l10n/fluent/tutorial.html) |
| Android | One `res/values-<language>/strings.xml` per language, with the default file as fallback | [Localize your app](https://developer.android.com/guide/topics/resources/localization) |
| FormatJS | One JSON file per locale; a dynamic `import` loads only the current one | [Message distribution](https://formatjs.github.io/docs/getting-started/message-distribution) |
| i18next | Splits one language into several files (namespaces) by feature, so each part loads what it needs | [Namespaces](https://www.i18next.com/principles/namespaces) |
| Apple | The exception: a String Catalog keeps a whole string table, every language included, in one JSON file | [Apple forum answer](https://developer.apple.com/forums/thread/732260) |

The common pattern is translations as data, apart from code, separated by language and then by component, with English as the source.

- Apple's catalog is read through the Xcode editor, not as text. Users report an [18,000-line diff for a small change](https://developer.apple.com/forums/thread/820275), the same problem as in the earlier layout.
- VS Code is the closest match to Iqleb: a web interface in a desktop shell, with JSON per language and component.

## Product boundary check

Every locale file is bundled with the app and loaded from local disk. No network call, translation service at runtime or data editing is involved.

## Decision

1. There is one folder per language, `src/locales/<code>/`, with the same file names in every language. Each JSON file holds one area, such as `stage.json` or `reasons/pdf.json`. A file never holds two languages.
2. `en` is the source. The key type `TKey` is derived from the English files, which `src/locales/index.ts` imports by name.
3. Each folder has a `meta.json` with the language's label, direction, number and date format tags, full stop, and whether nouns are capitalized. The language list, `isRtl` and the formatters read it, so adding a language adds a folder and no hand-written code.
4. English is in the main script. Every other language is one separate chunk, loaded before the first render or before a language switch takes effect (`import.meta.glob`, with one chunk group per language in `vite.config.ts`).
5. Tests apply the same rules to every discovered folder. The wording they expect lives in that language's `checks.json`, not in tables inside test files, and is not part of the app.
6. `scripts/locales.mjs` reads and writes single keys across languages and lists missing ones, so nobody has to open whole files.

Points 3 and 5 make `Lang` a `string` instead of a union of codes. `isLang` still checks each value that comes from outside against the folders.

The decision adds no dependency.

## Alternatives

| Alternative | Why it was not chosen |
|---|---|
| Keep the earlier layout | Files, reading cost and startup size grow with every language. |
| One file per language | A language is 170 to 320 KB, too much to read for one string. |
| Every language in one catalog, as Apple does | It is the layout that caused the problem, and it needs an editor to be usable. |
| Translation management service | A paid or hosted process with no translators to use it yet. |
| Fluent, i18next, FormatJS or another ICU MessageFormat library | A new dependency and a rewrite of every string. The current placeholders and plural forms cover today's strings, and the layout is what these projects have in common, not the library. |
| Languages as downloadable packs | Needs a network or an installer path, and Iqleb is offline. |

## Consequences

- Every language except English left the main script, which made it smaller:

  | Languages | Earlier layout | One folder per language |
  |---|---|---|
  | 4 | 1,533 KB (393 KB gzip) | 830 KB (239 KB gzip) |
  | 12 | 3,048 KB (795 KB gzip) | 863 KB (242 KB gzip) |

- Each language adds about 4 KB to the main script, the list of its files, and one chunk of about 160 to 300 KB.
- Editing one string reads one language's file, at most 38 KB, or one line through the script.
- Adding a language is one new folder.
- The first switch to a language waits for a local chunk to load.
- A translation is not type-checked, so `src/locales/locales.test.ts` is what refuses a missing key, an extra key or a key in two files.
- The change of layout changed no string: the SHA-256 of each language's sorted message table is the same before and after.

## Recheck trigger

- When outside translators join, look at a translation platform again.
- When a string needs gender or nested plural rules that `pluralForms` cannot express, look at Fluent or ICU MessageFormat again.
