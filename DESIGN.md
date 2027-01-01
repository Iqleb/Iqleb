# Iqleb desktop design system

This is the single reference for how the desktop app looks and behaves. The code is the source of truth: when this page and the code disagree, the code wins and this page gets fixed in the same PR.

## 0. Purpose and scope

Read this before changing anything under `src/**` that renders, the icon
masters or `src-tauri/icons`, or `scripts/gui-smoke.mjs`.

This design system is the brand source.
[`src/styles/brand-tokens.css`](docs/design/tokens-and-typography.md#31-brand-tokens)
defines the brand tokens, the app adds its own semantic layer on top in
`src/styles/tokens.css`, and `website/build.mjs` copies the brand tokens into
the [website](docs/engineering/website.md).

Related rules:

- [`src/AGENTS.md`](src/AGENTS.md): frontend rules and the checks to run.
- [`docs/architecture/concurrency-and-hot-files.md`](docs/architecture/concurrency-and-hot-files.md):
  shared hot files such as `src/App.tsx`.
- [`docs/architecture/product-boundaries.md`](docs/architecture/product-boundaries.md):
  the app is an offline converter, and the UI must not suggest otherwise.
- [`docs/design/canvas-items-left-out.md`](docs/design/canvas-items-left-out.md):
  design ideas that the app leaves out, each with its reason.

## 1. Principles

| Principle | What it means |
|---|---|
| Offline and quiet | Iqleb's own code contains no networking. Zero-tint grays: a darker frame that holds lighter islands, no cards and no panel shadows. The only decoration is light that says something: the first light behind the start screen, and the stage glow under the stage while a conversion runs. Nothing else blurs, glows or loops. |
| Color is a signal | The palette is grays everywhere, and color only for success and progress (green), a warning (amber), a failure (crimson) and the logo. The logo keeps the brand story, a warm file turned into a green result; its red-orange is never a status. |
| One primary action per screen | The first `button.primary` in DOM order is that action, filled monochrome: dark on light, light on dark. On the start screen it is Open files. |
| Two tinted surfaces | Only the blocking error box and a mark in a text ("Stays a picture") have a colored background. Notices are an icon and text; background facts are text alone. |
| Say it where it applies | What to know before converting is in the notice token beside Convert, a column that changes carries a mark in the table's header, and facts stand under the preview ([Notices and messages](docs/design/components-controls-and-feedback/controls-and-notices.md#notices-and-messages)). |
| Calm motion | Motion confirms a change. It never loops for decoration, and it stops under reduced motion. |
| Accessible by default | WCAG AA contrast (tested), a visible focus ring, keyboard paths, right-to-left layout and forced-colors support. |
| Every string in every locale | UI text exists in every language that has a folder in `src/locales/`. |

## 2. Architecture

`src/main.tsx` applies the stored theme, then imports `src/styles/index.css`,
which only imports the other twenty-three files in cascade order.

| Path | Contents |
|---|---|
| `src/styles/index.css` | Twenty-three `@import` lines: brand-tokens, tokens, fonts, base, icons, controls, feedback, frame, shell, stage, sessions, endpanel, inspect, bar, calm, glow, panels, preview, plan, fanout, terminal, menu, motion |
| `src/styles/brand-tokens.css` | The brand tokens, also used by the website |
| `src/styles/tokens.css` | The color roles (`--v8-*`), the type scale, radii and motion values, and the names the components use (`--text`, `--canvas` and others), each standing for one of those roles |
| `src/styles/fonts.css` | Five `@font-face` rules |
| `src/styles/base.css` | `color-scheme`, box sizing, element defaults, the `cv11` feature, `::selection`, focus ring and the `[data-quiet-focus]` rule, links, `.muted`, `.meta`, `.visually-hidden` |
| `src/styles/icons.css` | Every `mask-image` rule: `.icon`, `.icon--*` and the icon pseudo-elements, the right-to-left chevrons, and their forced-colors fallback |
| `src/styles/controls.css` | Buttons (`.primary`, `.ghost`, `.small`, `.iconbtn`), `.field`, native inputs and selects, `.check`, `.seg*` (the segmented control) and `.tabs*` (the tab list) |
| `src/styles/feedback.css` | `.notices`, `.notice*`, `.facts`, `.status-line`, `.error*`, `.progress__track`, `.progress__fill*`, `.badge` |
| `src/styles/frame.css` | `.frame*` (the window frame, its islands and the maximized state), `.topbar*`, `.winbtn*`, `.status*`, `.widthhandle` (the islands' width handles), the 560px container query and the forced-colors rules |
| `src/styles/shell.css` | `main.app` and its `--column` custom property, the `.app > .error` rule and the wide breakpoint |
| `src/styles/stage.css` | The stage island (`.stage`, its drag ring `[data-drop]`), the start screen (`.start*`), the file stage (`.filestage`) and the first light (`.light*`) with its more-contrast, forced-colors and print rules |
| `src/styles/bar.css` | The action bar: `.bar`, `.bar__*`, its sticky placement and the narrow and short window rules |
| `src/styles/glow.css` | The stage glow, `.glow`; the one file allowed to use `blur()` |
| `src/styles/panels.css` | `.panel`, `.filehead*`, `.filename`, `.past__*` (past-run provenance cards), and the line shown while a file is inspected |
| `src/styles/preview.css` | What the stage shows of a file: `.data*` (the data table) and `.typecard`, `.document-preview` and `.reading__*` (the reading view), `.pdftables*`, `.image-preview` and `.picpair*` (pictures), `.paper*` (pages on paper), `.factlist*`, `.kv*` and `.slidemap*` (the other families), `.refusal`, and the fade over hidden rows (`data-more-below`) |
| `src/styles/terminal.css` | The main column (`.frame__main`), the terminal island (`.term*`), the Terminal status toggle and the Inspect command line (`.inspect__command`); `@keyframes term-open` and `term-close` |
| `src/styles/inspect.css` | `.inspect__*` (the Inspect panel), `.viewbar*` (the view bar) and `.outline*` (the Inspect outline) |
| `src/styles/plan.css` | `.plan__*`: the folder plan's table, its bulk row and its failed files |
| `src/styles/fanout.css` | `.fanout*`: what a fan-out run changes in the plan's table, its row names, results and spacers |
| `src/styles/menu.css` | `.palette*` (the search), `.menu*`, `.tooltip*`, `.tooltip-anchor` |
| `src/styles/sessions.css` | The Conversions list (`.runlist*`) and the row of islands (`.frame__body`) |
| `src/styles/calm.css` | What the action bar holds: the plan line (`.planline*`), the target list (`.targetlist*`), Adjust (`.adjust*`), the notice token and its popover (`.ntoken*`, `.npop*`) and the one-line notices (`.nline*`) |
| `src/styles/endpanel.css` | `.endpanel*` (the end panel), `.setp`, `.set*`, `.switch`, `.routes*`, `.setnav*`, `.presetlist*`, `.presetnew`, `.key*` (the Settings pages), `.about*`, `.notices*`, `.help*`, `.formats` (About, the notices and Help) |
| `src/styles/motion.css` | `@keyframes slide`, `spin`, `bar-in`, `light-in`, `light-out`, `light-drift-green`, `light-drift-red`, `glow-bloom` and `glow-out`, and the reduced-motion rules |
| `src/styles/design-system.test.ts`, `src/styles/contrast.test.ts`, `src/styles/icons.test.ts` | The CSS and icon guards ([section 15](docs/design/csp-selectors-and-guards.md#15-guards)) |
| `src/assets/fonts/*.woff2` | Five vendored font files: Inter, Roboto Mono and Readex Pro (Arabic) |
| `src/assets/icons/*.svg` | Fifty-one Tabler icon masks at a 1.5 stroke and the four window glyphs |
| `src/assets/light/*.svg` | The masks and the grain of the first light |
| `src/platform.ts` | `platform()`: `windows`, `linux` or `macos`, read from the user agent until `loadAppInfo()` has the host's answer; `appInfo()` is that answer (version, release date) |
| `public/licenses/*-OFL.txt`, `public/licenses/TablerIcons-MIT.txt` | The three font licenses and the Tabler Icons license |
| `app-icon.svg`, `app-icon-small.svg`, `app-icon.png` | Logo masters and the 1024px render |
| `scripts/brand/icons.mjs` | Icon generation |
| `src/components/AppShell.tsx`, `src/components/controls/Tooltip.tsx` | Shell (with its three polite live regions) and tooltip |
| `src/components/panel/`, `src/components/settings/` | The end panel frame, the Help panel, the About and notices pages, and the Settings pages ([Settings panel](docs/design/components-dialogs-and-menus/start-settings-and-help.md#settings-panel), [Help panel](docs/design/components-dialogs-and-menus/start-settings-and-help.md#help-panel), [About page](docs/design/components-dialogs-and-menus/start-settings-and-help.md#about-page)) |
| `src/components/stage/StartScreen.tsx`, `FirstLight.tsx`, `StageHeader.tsx`, `StageGlow.tsx` | The start screen, the red-and-green edge glow on idle start screens, the file name and facts above a preview, and the glow under the stage ([Layout, shell and screens](docs/design/layout-and-screens.md#7-layout-and-shell)) |
| `src/components/bar/ActionBar.tsx` | The action bar and its faces: `ReadyFace` (also the stopped face), `ConvertingFace`, `DoneFace`, `FailedFace`, and `BarError` ([Action bar](docs/design/components-controls-and-feedback/action-bar-and-progress.md#action-bar)) |
| `src/motion.ts`, `src/paths.ts`, `src/dragOver.ts` | `GUARD_MS` and `usePointerGuard`, `LIGHT_OUT_MS`; `folderOf` and `cutPath` for a shown folder; `dragHeading`, the sentence for what is dragged over the window |
| `src/components/palette/Palette.tsx`, `items.ts` | The search opened from the top bar, and the rows it lists ([Search](docs/design/components-dialogs-and-menus/inspect-search-and-menus.md#search)) |
| `src/components/shell/Logo.tsx` | The mark as inline SVG; only the top bar and the About page render it ([section 5](docs/design/logo-and-icons.md#5-logo-and-app-icon)) |
| `src/components/stage/FanoutRun.tsx`, `WindowedRows.tsx` | The run of every sheet, frame, slide or font of one file, on the folder plan's table and the action bar; the table body renders every row up to 200 rows and only the rows near the viewport above that ([Fan-out runs](docs/design/components-data-and-previews/pdf-options-and-batches.md#fan-out-runs)) |
| `src/components/stage/FilePanel.tsx`, `src/components/table/DataPreview.tsx`, `src/components/stage/DocumentPreview.tsx`, `ImagePreview.tsx` | File head and meta line (`metaItems`), where each kind of notice goes, data table with its column flags, reading view, image thumbnail (`ImageThumbnail`, shared with the picture pair and the pages on paper) |
| `src/components/options/PdfOptions.tsx`, `src/hooks/usePdfPageEstimate.ts` | Image and table to PDF: page size, margin, table orientation, header repetition, sheet layout and the page estimate ([Combined PDF](docs/design/components-data-and-previews/pdf-options-and-batches.md#combined-pdf)) |
| `src/split.ts`, `src/components/options/SplitField.tsx`, `src/components/stage/SplitPreview.tsx`, `src/components/bar/RowQuestion.tsx`, `src/hooks/useSplitPlan.ts`, `useRowQuestion.ts` | A table split into Excel sheets: the setting, its preview, and the question before a table that is too long for one sheet ([Too many rows for one sheet](docs/design/components-controls-and-feedback/action-bar-and-progress.md#too-many-rows-for-one-sheet)) |
| `src/components/options/AudioOptions.tsx` | Audio targets: sample rate, channels, FLAC level and, where a route declares it, quality ([Audio options](docs/design/components-data-and-previews/pdf-options-and-batches.md#audio-options)) |
| `src/preview.ts` | `readingItems`: turns the engine's preview blocks into what the reading view renders (lists, tables, page labels, runs of scanned pages) |
| `src/messages.ts` | What each notice and fact says and which place it belongs to (`railMessages`, `dataMessages`, `foundMessages`, `columnFlags`, `backgroundFacts`, `doneMessages`, `batchRowMessages`, `diagnosticMessages`), and the budgeted key lists `NOTICE_TITLE_KEYS` and `NOTICE_BODY_KEYS` |
| `src/components/bar/Notices.tsx`, `ErrorNotice.tsx` | `Notices`, `Notice` and `Facts`; the error box with Dismiss for a file that could not be opened, and the line of a canceled read |
| `src/estimate.ts`, `src/eta.ts`, `src/hooks/useTimeLeft.ts` | Size and time: the estimate before converting and the time left while converting, both shown in the action bar ([Size and time](docs/design/components-controls-and-feedback/planning-settings-and-terminal.md#size-and-time)) |
| `src/storage.ts` | The Parquet or Arrow type a column is written as, for the column tooltip |
| `src/formats.ts`, `src/i18n.ts` | Format names (`formatShortName`); translation with plural forms (`makeTranslator`, `pluralForms`) |
| `src/theme.ts` | Theme storage and application |
| `src/coverStage.ts` | What is inert while a panel or the Conversions list lies over the stage |
| `src/keymap.ts`, `src/regions.ts`, `src/status.ts` | The shortcut registry and key matching; the F6 region cycle; the status word, its tooltip (`statusTitle`) and the window title for a phase |
| `src/hooks/useKeymap.ts`, `useWindowState.ts`, `usePhaseFocus.ts`, `useLostFocus.ts`, `useSettings.ts`, `useAnnounce.ts` | The one keyboard dispatcher and `useBinding`; the maximized state and the window title; focus after phase changes; focus after its control goes; persisted settings; text for the shell's live region |

### Layer rule

Color roles and brand tokens feed semantic tokens, and semantic tokens feed components.

- Component CSS never uses `var(--iq-*)` and never contains a hex, `rgb()`/`rgba()` or `hsl()`/`hsla()` color literal.
- Color keywords (`transparent`, `currentColor`) and forced-colors system colors (`CanvasText`, `Highlight`, `HighlightText`) are allowed.
- Guards enforce both rules for CSS, and the literal rule for non-test TSX too.
- The one exception is `Logo.tsx`: its gradient stops read `--iq-green-*` and `--iq-red-*` directly, and TSX is not checked for `var(--iq-`.

## 3. Tokens

Brand tokens, the color roles and the names the components use, the 12 / 13 / 15 / 20 type scale, spacing, the 4 / 8 / 12 radii and sizes, motion tokens and theming. See [Tokens and typography](docs/design/tokens-and-typography.md#3-tokens).

## 4. Typography

Inter, Roboto Mono and Readex Pro (Arabic): their roles and files. See [Tokens and typography](docs/design/tokens-and-typography.md#4-typography).

## 5. Logo and app icon

The logo and the app icon. See [Logo, app icon and iconography](docs/design/logo-and-icons.md#5-logo-and-app-icon).

## 6. Iconography

Tabler outline icons at a 1.5 stroke, the window glyphs and the first-light pictures. See [Logo, app icon and iconography](docs/design/logo-and-icons.md#6-iconography).

## 7. Layout and shell

Shell anatomy, the window frame (top bar, window controls, islands, status line), the first light, the stage glow, drag-over, the Settings button, workspace width, the file stage, the docked action bar and the window. See [Layout, shell and screens](docs/design/layout-and-screens.md#7-layout-and-shell).

## 8. Screens

The screens and what each shows. See [Layout, shell and screens](docs/design/layout-and-screens/workspace-stage-and-screens.md#8-screens).

## 9. Components

Buttons, fields, notices and messages, progress, the action bar, size and time, the meta line, the data table, the reading view, image preview, combined PDF, fan-out runs, the start screen, the end panel and Settings pages, Help, About, the search and the tooltip. See [controls, notices and feedback](docs/design/components-controls-and-feedback.md), [data table, previews and fan-out runs](docs/design/components-data-and-previews.md) and [start screen, Settings panel and dialogs](docs/design/components-dialogs-and-menus.md).

## 10. Motion

Motion rules and reduced motion. See [Motion and accessibility](docs/design/motion-and-accessibility.md#10-motion).

## 11. Accessibility

Contrast, focus, semantics and live regions, keyboard shortcuts and the F6 regions, data table keyboard, forced colors and target size. See [Motion and accessibility](docs/design/motion-and-accessibility.md#11-accessibility).

Every control and region of every screen has a row in the [accessibility table](docs/design/accessibility-table.md), with its role, name, keyboard, focus, announcement and minimum size. A new control needs a row.

## 12. RTL and i18n

Right-to-left layout and internationalization. See [Right-to-left layout and i18n](docs/design/rtl-and-i18n.md#12-rtl-and-i18n).

## 13. CSP and assets

The content security policy and asset rules. See [CSP, test-coupled selectors and guards](docs/design/csp-selectors-and-guards.md#13-csp-and-assets).

## 14. Test-coupled selectors: do not rename

Class names, roles and text that tests depend on. See [CSP, test-coupled selectors and guards](docs/design/csp-selectors-and-guards.md#14-test-coupled-selectors-do-not-rename).

## 15. Guards

The design-system, contrast, icon and docs guards and the gui-smoke checks. See [CSP, test-coupled selectors and guards](docs/design/csp-selectors-and-guards.md#15-guards).

## 16. Recipes

Step-by-step recipes for common UI changes. See [Recipes](docs/design/recipes.md#16-recipes).

## 17. Visual review: screenshot mode

Screenshot mode and comparing against a baseline. See [Visual review](docs/design/review-and-maintenance.md#17-visual-review-screenshot-mode). [The contact sheet](docs/design/contact-sheet.md) puts each screenshot beside the artboard it was built from; only a maintainer can make it.

## 18. Known gaps in testing

What has not been tested. See [Known gaps in testing](docs/design/review-and-maintenance.md#18-known-gaps-in-testing).
