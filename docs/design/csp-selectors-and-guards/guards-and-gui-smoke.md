# Design-system guards and gui-smoke checks

This page describes the tests that guard the styles, icons, texts and design docs of the desktop app, and the gui-smoke checks that run the built interface in a browser. It is part of [CSP, test-coupled selectors and guards](../csp-selectors-and-guards.md).

## 15. Guards

`pnpm test` runs every guard whose test file is under `src/`. To run one guard alone, give the path of its test file, for example:

```sh
pnpm exec vitest run src/styles/design-system.test.ts
```

### Design-system guards

`src/styles/design-system.test.ts` reads every stylesheet as text through `import.meta.glob("./*.css", { query: "?raw" })`. vitest returns real CSS text only for files that `test.css.include` in `vitest.config.ts` matches (`/\/src\/styles\/.+\.css/`). Keep that pattern if the folder moves.

| Test | What it checks | How to satisfy it |
|---|---|---|
| loads every stylesheet as text | The glob finds exactly the files in `IMPORT_ORDER` plus `index.css`, each longer than 40 characters | Add a new file to `IMPORT_ORDER` in the test and to `index.css` |
| imports the stylesheets in cascade order and nothing else | `index.css` is exactly the `@import "./<name>.css";` lines in `IMPORT_ORDER` | Keep `index.css` to imports only |
| keeps color literals inside the token files | No `#rgb`–`#rrggbbaa`, `rgb(`, `rgba(`, `hsl(` or `hsla(` in component CSS or in any non-test `src/**/*.tsx` | Add a token. In TSX, also avoid strings such as `#add` that look like hex |
| keeps brand tokens behind the semantic layer | No `var(--iq-` in component CSS (TSX is not checked; `Logo.tsx` uses brand tokens on purpose) | Map the brand token to a semantic token in `tokens.css` |
| uses logical properties only | No `margin-`, `padding-`, `border-`, `inset-`, `scroll-margin-` or `scroll-padding-` with `left/right/top/bottom`, no physical corner radii, no bare `left/right/top/bottom`, no `text-align`, `float` or `clear` set to `left/right`, in any CSS file | Use `-inline-start`, `-block-end`, `inset-inline`, `border-start-end-radius` and so on |
| avoids CSP-blocked, decorative and innerText-changing CSS | No `text-transform`, `backdrop-filter`, `blur(`, `-glow`, `data:`, `http:`, `https:` or `@import url(` in CSS, except `blur(` in `glow.css`; no `/*` comments in CSS; no `<style` or `dangerouslySetInnerHTML` in TSX | Put rationale in the design docs, not in CSS comments. See [Names that the substring ban excludes](#names-that-the-substring-ban-excludes) |
| points every url() at a bundled asset | At least 60 `url()` values, each an existing file under `src/assets/` written relative to `src/styles/` (`../assets/...`) | Add the file first, then reference it with that exact path |
| references only declared custom properties | Every `var(--name)` without a fallback is declared in some stylesheet | Declare the token, or fix the typo |
| declares identical dark values for the attribute and the media query | In each token file, the `[data-theme="dark"]` block (over 100 characters) equals the media-query block after whitespace is collapsed | Edit both blocks together, in the same order |
| declares every dark colour role in the light theme too | Every name in the `[data-theme="dark"]` block of `tokens.css` (more than 40 of them `--v8-*`) is also declared in `:root` | Add the light value first |
| keeps the earlier colour names as aliases of the canvas roles | Each earlier color name in `LEGACY_COLOR_TOKENS` is declared in `:root` with a value that reads a `--v8-*` role and holds no hex literal, and is not redeclared in the dark or Arabic block | Change the role, not the alias |
| names a stylesheet that uses each earlier colour name | `LEGACY_COLOR_TOKENS` names one stylesheet for each alias, and that file reads the alias with `var()` | Name another stylesheet the failure lists; when it lists none, delete the alias there and in `tokens.css` |
| draws every class that a stylesheet names | Every class in a selector is a whole word in a `className` of a non-test module, or in a constant of the same file that a `className` names; `.icon--*` belongs to the icon guard | Delete the rule in the change that removes its last element. A class put together at run time belongs in `BUILT_AT_RUN_TIME`, which counts only while a `className` still builds it |
| keeps type on the 12, 13, 15, 20 scale with weights 400, 500 and 600 | Every `--type-*` value in `tokens.css` (at least 13, the Arabic block included) | Pick a size and weight from the scale |
| reads every custom property that tokens.css declares | Every `--name` declared in `tokens.css` is read with `var()` in a stylesheet or a component | Delete the token in the change that removes its last reader |
| takes every font from a type token, so Arabic text gets its taller lines | Every `font:` in component CSS is one `var(--type-*)` or `inherit`; the one exception is `12px/1.7 var(--v8-mono)` in `terminal.css` | Use a type token |
| keeps radii on the 4, 8, 12 scale | `--radius-control`, `--radius-layer` and `--radius-island` read `--iq-r-xs`, `--iq-r-sm` and `--iq-r-md`, those are 4, 8 and 12px, and no component CSS has a literal pixel `border-radius` | Use a radius token |
| gives every masked icon a forced-colors fallback | Any CSS file containing `mask` also contains `@media (forced-colors: active)` | Keep mask rules in `icons.css` |

#### Names that the substring ban excludes

The test that avoids CSP-blocked CSS looks for substrings. A custom property therefore cannot be named `--…-data` or `--…-glow…`. Three canvas roles have other names in the code:

| Canvas role | Name in the code |
|---|---|
| `--v8-data` | `--v8-cell` |
| `--v8-glow-o` | `--v8-gl-o` |
| `--v8-glow-grey` | `--v8-gl-grey` |

### Contrast guard

`src/styles/contrast.test.ts` is described in [Contrast](../motion-and-accessibility/motion-contrast-and-focus.md#contrast).

To add a pair, add `["<fg>", "<bg>", TEXT]` (or `NON_TEXT`) to `PAIRS`, or add the background to one of the grouped lists there. Leave out the leading `--`.

- A background is one token or a stack of them, top first, joined by `/`: `"v8-hover/v8-win"` is the hover fill painted over an island.
- Each token must resolve to `#RRGGBB` or `rgba(r, g, b, a)` in the `:root` and `[data-theme="dark"]` blocks of the two token files.
- The lowest layer must be opaque.

Two fixtures that are too faint must stay below their minimum, one of them only once its translucent layer is composited. A checker that stopped measuring, or stopped compositing, therefore fails.

### Icon guard

`src/styles/icons.test.ts` reads every file under `src/assets/icons` and `src/assets/light`. It fails in these cases:

- The set of icon files differs from the [glyphs of the canvas](../logo-and-icons.md#6-iconography), the column types, the window glyphs, the 32px start glyph and the two icons that a rule draws. A file for a glyph that nothing may draw is such a difference.
- A Tabler file is not one line on the 24 grid with a 1.5 stroke.
- The 32px start glyph is not its 24px icon with a 1.25 stroke.
- A window glyph leaves the 10px grid or the half-pixel coordinates.
- A file has no `mask-image` rule, or a glyph of the canvas or the window has no `.icon--` class in `icons.css`.
- The interface draws an icon class without a mask rule, or `icons.css` has an icon class that nothing draws.
- A first-light file is missing or holds a script, a link or a `data:` URI.

### Reachability guard

`src/reachability.test.ts` reads every `.ts` and `.tsx` file under `src/` as text and follows their static `import` and `export … from` specifiers from `src/main.tsx`. It fails when a non-test module is not reached.

- Delete a module when its last user goes.
- Keep test-only helpers under `src/testing/`.

Test files, `src/testing/**`, `src/tests/**` and `src/vite-env.d.ts` are exempt.

### Unused string guard

`src/i18n.unusedKeys.test.ts` fails when no non-test module reads a key of `MESSAGES.en`, and names the locale files that hold it. Delete a string in every language in the change that removes its last reader.

A key counts as read when it stands in quotes, except as an `id`, or as `messages.<key>`. A key put together at run time is listed in `COMPOSED` by its prefix and the ends it can have. A prefix counts only while a module still writes it.

| Prefix | Ends |
|---|---|
| `reason`, `reasonTitle`, `captionConstruct`, `captionTiming` | The engine's own codes |
| `proof`, `summaryWord` | The counted nouns |

### Design docs guard

`src/docs.designCurrent.test.ts` reads `DESIGN.md` and every page under `docs/design/`, so a page cannot go on describing what is gone.

| Test | What it checks | How to satisfy it |
|---|---|---|
| name no path under src that is gone | Every `src/…` path on a page is a file or a folder; `*`, `**` and `<name>` stand for any part of it | Name the new file, or drop the line with the file |
| name no class that neither a stylesheet nor a component has | Every class of a selector in backticks, with or without its tag, is in a stylesheet or a component | Name the class that is drawn now |
| name what the new design replaced only where it was left out | The words in `GONE`, names of parts that the interface no longer has, stand only in [Canvas items left out](../canvas-items-left-out.md) | Describe the part that replaced it |
| describe every stylesheet and list them in cascade order | `DESIGN.md` has a row for each import of `index.css` and lists them all in the same order | Add the row in the change that adds the file |
| list the screens gui-smoke captures, in the order it captures them | The table in [section 8](../layout-and-screens/workspace-stage-and-screens.md#8-screens) and `SHOT_STATES` in `scripts/gui-smoke-shots.mjs` hold the same states, and the rows stand in the order of their first state | Add a new `shot()` state to both, at the place where it is captured |

`node --test scripts/contact-sheet.test.mjs` checks the mapping of [the contact sheet](../contact-sheet.md#mapping): every state in `SHOT_STATES` has a row there with an artboard or a left-out mark, and no row names a state that is gone. It also makes a small sheet and checks the page, its pairs and the exit code.

### gui-smoke checks

`scripts/gui-smoke.mjs` runs its checks against the built `dist/frontend/`, so build first:

```sh
pnpm build
pnpm gui-smoke
```

It needs a Chromium browser; on Windows set `$CHROME` (see [`CONTRIBUTING.md`](../../../CONTRIBUTING.md#frontend-and-fuzzing-build)). When it finds none, it prints a message, checks nothing and still exits with 0; with `$CI` set it fails instead.

To save a picture of every state, use [screenshot mode](../review-and-maintenance.md#17-visual-review-screenshot-mode).

gui-smoke lays out four languages: English, Arabic, Spanish and French. The unit tests read the texts of every language.

A failure prints the check's message and what the page held. The message says what the check decides; this section holds what the messages do not say.

#### Names of the checks

The prefix of a check names its area:

| Prefix | Area |
|---|---|
| IDLE, V8 | Start screen, first light, target list and settings of a route |
| SHELL, KEY | Window frame, status line and shortcuts |
| SET | Settings panel |
| RUNS, PROOF | Conversions list and the finished stage |
| TBL | Data table |
| FTR, MTA | Languages, engine errors and image options |
| SLD, FNT | One file for each slide, one file for each font |
| A11Y, SIZE, SCALE, CONTRAST | The [accessibility matrix](../motion-and-accessibility/resize-scale-and-contrast.md#accessibility-matrix) |
| FONT, ICON, CSP, GUARD | Fonts, icons, the policy and page errors ([section 13](csp-and-selectors.md#checks-in-gui-smoke)) |
| DEAD | Buttons without an action |
| Lowercase words, such as `stage-menu` | The checks of one subject. The rest of the name states the behavior |

#### Stubbed host answers

The stub that answers for the Tauri host gives these values unless a check seeds something else:

| Call | Answer |
|---|---|
| Every inspection | `fileBytes: 48213` |
| `file_sizes` | 48213 for each file |
| `app_info` | The version "0.1.0" on Windows |
| `image_thumbnail` | A PNG of 480×320, green above and yellow below |

#### Order of the run

- A state is captured in the order of `SHOT_STATES`. The check that compares the two counts for a whole run only.
- SET-1 runs with the language checks, not with the other settings checks.
- `load()` clears a theme that an earlier check stored, unless it is called with `keepTheme`, so that the light and the dark picture of a state show two themes.
- DEAD-1, the cut-text check, the theme check and the accessibility matrix look at every `shot()` state, so they report at the end of the run.

#### Parallel browsers

The run is split over several browsers, because on the machine where it was measured most of a run was waiting, not computing, and wall time is limited.

`scripts/gui-smoke-parallel.mjs` starts one worker process for each browser. Each worker runs `scripts/gui-smoke.mjs` from the top with its own Chromium, static server and profile. The script is cut into parts, each an `if (part())` block, and a worker runs a part only if it is the first to reach it.

The parallel script then merges what the workers collected, in the order of the parts, and prints the whole-run checks and the totals. It fails when a part ran nowhere or twice, or a worker ended early.

There is one worker for each processor, at most four, and no more than the free memory allows at 1.5 GB each with 2 GB left over.

| Variable | Effect |
|---|---|
| `GUI_SMOKE_WORKERS=<n>` | Sets the number of workers; `1` runs everything in one browser in the order of the script |
| `GUI_SMOKE_TIMINGS=1` | Also prints how long each part took and in which browser |

Measured for a whole run on four processors:

| | One browser | Split |
|---|---|---|
| Wall time | 1,661 s | 492 s |
| Peak memory | 1.2 GB | 3.9 GB |
| Processor time | 736 s | 786 s |

#### Time limits

The run has to hold while the machine does other work, such as a build. The number of browsers therefore stays low, and every wait for a condition is long:

| Wait | Limit |
|---|---|
| A page or an element | 45 s |
| A CDP call | 60 s |
| A language change | 30 s |

A wait ends as soon as its condition holds, so only a failing run takes longer.

#### Rules for a new check

- A part starts with `load()`, `openFile()` or a helper that calls one of them, so that it does not depend on what an earlier part left in the page or in the emulation.
- A declaration that two parts use stands above the first part.
- A check that measures time goes into `part({ quiet: true })`, which runs after the other workers have ended.
- A part is the unit of work, so the longest one bounds the run. Keep new parts near two minutes.
- The parts are claimed in the order of the script and no timing is stored. To shorten a run, measure with `GUI_SMOKE_TIMINGS=1` and cut a long part in two where the second half starts with `load()` or `openFile()`.

#### Keys and browser flags

Keys are real key presses through CDP (`Input.dispatchKeyEvent`). Chromium starts with two flags:

- `--enable-blink-features=ComputedAccessibilityInfo`, so the page can read the name and role that the browser computes for an element.
- `--blink-settings` for a mouse that can hover, so a screen looks the same on a computer that has none.

#### Cut-text check

The cut-text check finds its boxes by their computed `overflow`, not by a list of names, so a new cut text without a tooltip fails. It leaves out:

- `.bar__res`, whose later parts give way whole.
- `.term .ln` and `.term .ln__text`, which hold more than the text of the line.
- The plan line while Adjust is open: its tooltip is off then, and Adjust lists the same settings.

#### Accessibility matrix

A matrix check fails when it met no screen, or not every screen that `scripts/gui-smoke-matrix.mjs` names for it, so a renamed state cannot switch one off. Some screens that no picture needs are opened only for it, so that every row of the [accessibility table](../accessibility-table.md) is drawn once.
