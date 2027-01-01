# Recipes

Part of the [desktop design system](../../DESIGN.md). This page gives the
steps for common changes to the user interface of the desktop app: which files
to edit, and which checks to run.

## 16. Recipes

Every UI change ends with the same checks:

```sh
pnpm test
pnpm build
pnpm gui-smoke
```

On Windows PowerShell, set `$env:CHROME` to your Chrome binary before running `pnpm gui-smoke` (see `CONTRIBUTING.md`).

Then take before and after images with screenshot mode
([section 17](review-and-maintenance.md#17-visual-review-screenshot-mode)) and attach them to the PR.
Run `pnpm typecheck` too when TSX changed.

### A brand color or ramp

- File: `src/styles/brand-tokens.css`. For a token with a dark value, edit both
  `[data-theme="dark"]` and the `:root:not([data-theme="light"])` block inside
  the media query. `website/build.mjs` copies the file, so the website changes
  too: run `node --test website/test/*.test.mjs`.
- Run `pnpm test`: the contrast test catches a semantic token that no longer
  passes.

### An app color

- File: `src/styles/tokens.css`.
- Change the `--v8-*` role. The aliases (`--canvas`, `--text` and the rest)
  are declared once in `:root` and follow it.
- The light value is in `:root`. The dark value is in both
  `[data-theme="dark"]` and the `:root:not([data-theme="light"])` block
  inside the media query, with the same value and line order. A token without
  a dark entry keeps its light value in dark.
- Use opaque `#RRGGBB` for anything used as text, a control edge, a focus ring
  or a progress fill. A fill or a hairline may be `rgba(r, g, b, a)`; write
  it in exactly that form so the contrast test can composite it.
- `--v8-frame` has copies outside the stylesheets. Update them in the same
  change:
  - `window_background_color` in `src-tauri/src/window.rs`, and its test, hold
    the light and the dark value.
  - gui-smoke SET-3 expects the dark value as the body background,
    `rgb(21, 21, 21)`.
  - `src/hooks/useSettings.systemTheme.test.tsx` expects both values.
- Run `pnpm test` (contrast and dark-identity guards), then screenshot mode in
  both themes.

### A new color token

- Add it to `:root` in `tokens.css`, and to both dark blocks if its dark value
  differs.
- For a `--v8-*` token, add at least one pair that names it to `PAIRS` in
  `contrast.test.ts`, as a foreground or as a layer of a background.
  Otherwise the completeness test fails. The font stacks, the shadows and the
  paint of the first light and the glow are exempt (`PAINT` in that test).
- Use it from component CSS through `var(--name)`.
- Run `pnpm test`.

### Spacing, radius or type

- Use these tokens:

  | For | Tokens |
  |---|---|
  | Spacing | The brand `--s-*` scale |
  | Radii | `--radius-control` (4px), `--radius-layer` (8px), `--radius-island` (12px), `--radius-pill` |
  | Type | The `--type-*` tokens (12, 13, 15 and 20px) |
  | Sizes | The [size tokens](tokens-and-typography.md#34-spacing-radii-and-sizes) |

- To change a value for the whole app, edit the token in `tokens.css`.
- `--type-headline`, `--type-title`, `--type-section`, `--type-body`,
  `--type-meta` and `--type-caption` also have Arabic values in the
  `:root:lang(ar)` block, and so has the size token `--data-row-h`. Update
  both. `--type-mono` has no Arabic override.
- Literal pixel values in component CSS are for local geometry only (icon
  sizes of one component, minimum heights, hairlines). Promote a value to a
  token once a second component needs it.
- Run `pnpm test`, `pnpm build`, `pnpm gui-smoke` and screenshot mode,
  including the Arabic state.

### An icon

- Take the outline icon from Tabler Icons; its MIT license is already in
  `public/licenses/TablerIcons-MIT.txt`. Save it as
  `src/assets/icons/<tabler-name>.svg` in the same one-line form as the
  existing files ([section 6](logo-and-icons.md#6-iconography)), with `stroke="black"`.
- In `src/styles/icons.css`, add
  `.icon--<name> { mask-image: url("../assets/icons/<tabler-name>.svg"); }`.
- Use it in JSX as `<span className="icon icon--<name>" aria-hidden="true" />`.
- For a pseudo-element icon instead, add the selector to the shared rule at
  the top of `icons.css`, give it a `mask-image`, and add it to the
  forced-colors block in the same file. Set its `content`, size and color in
  the stylesheet that owns the component.
- If the icon points in a direction, mirror it under `:root[dir="rtl"]` next
  to the chevron rule.
- Run `pnpm test`: the url guard needs every `url()` to name an existing file
  under `src/assets/`, and at least 60 `url()` values in total. Then run
  `pnpm build` and `pnpm gui-smoke`: ICON-1 fetches every mask URL and needs
  at least 8. When removing icons, check that both counts still hold.

### The logo or the app icon

- Edit `app-icon.svg` (regular) and `app-icon-small.svg` (optical), and the
  matching `REGULAR` and `OPTICAL` constants in `src/components/shell/Logo.tsx`
  (`Logo.test.tsx` checks the points and strokes).
- Run `node scripts/brand/icons.mjs`. It does the following:
  1. Runs `pnpm tauri icon app-icon.svg`.
  2. Deletes every top-level entry of `src-tauri/icons` that is not in its
     `KEEP` set, including `android`, `ios` and the unused `Square*Logo.png`
     sizes.
  3. Renders the optical master at 16, 24 and 32px and the regular master at
     48, 64, 256 and 1024px in a temporary directory.
  4. Writes `src-tauri/icons/icon.ico` as a PNG-in-ICO with six frames in the
     order 32, 16, 24 (optical) and 48, 64, 256 (regular). The 32px frame
     comes first because Tauri uses the first ICO entry as the default window
     icon.
  5. Copies the optical 32px render over `src-tauri/icons/32x32.png`, and
     writes the 1024px render to `app-icon.png`.
  6. Reads the ICO back, prints `icon.ico frames: ...`, and exits non-zero
     unless the frames are exactly 32, 16, 24, 48, 64 and 256, in that order.
- `KEEP` holds the icons that the Tauri bundle lists, `64x64.png` and the
  three files that the sparse package copies (`ASSETS` in `xtask/src/main.rs`).
  Add a file for the sparse package to both lists together.
- `icon.icns` is not byte-reproducible between runs. If the logo did not
  change, revert it with `git checkout -- src-tauri/icons/icon.icns`.
- The sparse package copies `StoreLogo.png`, `Square150x150Logo.png` and
  `Square44x44Logo.png` from `src-tauri/icons`. On Windows, pack it to check
  the manifest:

  ```powershell
  cargo xtask gen-sparse-package --publisher "CN=Your Test Cert" --out-dir target/sparse-package
  $makeappx = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\makeappx.exe" |
    Sort-Object FullName -Descending | Select-Object -First 1 -ExpandProperty FullName
  if (Test-Path target/iqleb-sparse.msix) { Remove-Item target/iqleb-sparse.msix }
  & $makeappx pack /d target/sparse-package /p target/iqleb-sparse.msix /nv
  ```

- `src-tauri/**` changes need a Windows manual test record (see
  [`src-tauri/AGENTS.md`](../../src-tauri/AGENTS.md)): check the icon in the
  taskbar, Alt+Tab, the title bar and the Explorer context menu at 100% and
  150% scaling.

### A UI string

- Add the key in every language with `node scripts/locales.mjs set`, with
  identical placeholders ([Adding a string](rtl-and-i18n.md#12-rtl-and-i18n)).
- If the wording depends on a number, write a plural message
  ([Plural messages](rtl-and-i18n.md#12-rtl-and-i18n)):
  - In English, write `"one {count} row|other {count} rows"`.
  - In every other language, write the categories its `Intl.PluralRules`
    lists.
  - Call `t(key, { count })` with a number, not a formatted string, or no
    form is picked.
- Keep the gui-smoke words from [section 12](rtl-and-i18n.md#12-rtl-and-i18n) out of shell
  text.
- For a notice title or body, also follow [A notice](#a-notice).
- Run `pnpm test` (i18n parity and plural categories), then `pnpm build` and
  `pnpm gui-smoke` (the translated-chrome checks).

### A notice

- Decide where it goes by what it affects
  ([Notices and messages](components-controls-and-feedback/controls-and-notices.md#notices-and-messages)),
  and use the function for that place:

  | What the notice is about | Function in `src/messages.ts` |
  |---|---|
  | A consequence of the chosen target | `railMessages` |
  | An issue with the file | `dataMessages` |
  | An issue with columns | `foundMessages`, plus `columnFlags` |
  | A fact about how the file was read | `backgroundFacts` |
  | Something only a conversion finds | `doneMessages` for the finished file stage, `batchRowMessages` for fan-out rows |

- Make sure that the finished file stage does not repeat what the notice
  token or the table already said.
- Add a `notice<Name>Title` key, and a `notice<Name>Body` key if it needs
  one, to every language. A title that counts something is a plural message
  with each locale's categories ([section 12](rtl-and-i18n.md#12-rtl-and-i18n)).
- Add the keys to `NOTICE_TITLE_KEYS` and `NOTICE_BODY_KEYS` in
  `src/messages.ts`, so that the copy budget test covers them: at most 45
  characters for the title and 90 for the body, in every locale and plural
  form. Put anything longer in `details`.
- If a key has a new placeholder, add a long sample value for it to `params`
  in that test.
- Return the message from the function you chose, with a stable `id`, and
  extend `src/messages.test.ts` with the case that produces it. Cover where it
  shows in `FilePanel.test.tsx`.
- Run `pnpm test`, `pnpm build` and `pnpm gui-smoke`, and review the
  `ready-notices` or `ready-pdf` screenshot state.

### A column type

- The type comes from the engine's `UiType` enum in `core/src/types.rs`,
  exported to `src/ipc.generated.ts`. Add it there first, then run
  `cargo xtask gen-ipc-contract`; never edit the generated file.
- In `src/components/table/types.ts`, add the type to `TYPE_KEYS` (its
  label key) and `TYPE_ICONS` (its icon name). Both are typed
  `Record<UiType, ...>`, so `pnpm typecheck` fails until both have it.
- Add the icon as in [An icon](#an-icon): the SVG in `src/assets/icons/` and
  an `.icon--<name>` rule in `src/styles/icons.css`.
- Add `columnType<Name>` to every language.
- In `preview.css`, add the type to the rules for its kind:
  - Numbers: the `[data-type="integer"]` and `[data-type="float"]` rules (end
    alignment, 20ch values, the header icon's `margin-inline-end: auto`).
  - Raw bytes or structures: the quieter rule of `binary` and `nested`.
- gui-smoke TBL-3 maps only `string` to a differently named icon; extend it if
  the new icon name differs from the type.
- Run `pnpm test`, `pnpm typecheck`, `pnpm build` and `pnpm gui-smoke`.

### A new screen or panel

- Put the component in `src/components/`. Reuse `.panel`, `.filehead`,
  the action bar faces (`src/components/bar/ActionBar.tsx`), `Notices`, `Facts` and `ErrorNotice` before
  adding classes.
- A control with a shortcut spreads `useBinding("<action>")` and gets a line
  in `KEYMAP` ([A keyboard shortcut](#a-keyboard-shortcut)). Every button
  needs an action: gui-smoke DEAD-1 and `noDeadControls.test.tsx` fail one
  that has no click handler and is not disabled.
- Give each new control a row in the
  [accessibility table](accessibility-table.md), and a new screen a row in its
  [list of screens](accessibility-table.md#screens).
- Put new CSS in the stylesheet that owns the area (table in
  [section 2](../../DESIGN.md#2-architecture)).
- For a new area that no stylesheet owns, add `src/styles/<name>.css` and
  name it in four places:
  - `index.css`, as an import at the right cascade position
  - `IMPORT_ORDER` in `design-system.test.ts`
  - the `@import` list of the `index.css` row in
    [section 2](../../DESIGN.md#2-architecture)
  - a row of its own in the same table
- Add the screen to gui-smoke and the docs. Two guards fail when one of these
  is missing:
  - a `shot("<state>")` call at the matching point in `scripts/gui-smoke.mjs`
  - the state in `SHOT_STATES` in `scripts/gui-smoke-shots.mjs`
  - a row in [section 8](layout-and-screens/workspace-stage-and-screens.md#8-screens)
  - a row in the mapping of [the contact sheet](contact-sheet.md#mapping)
- Check the test-coupled rules in [section 14](csp-selectors-and-guards.md#14-test-coupled-selectors-do-not-rename).
- Run the standard checks and screenshot mode.

### A conversion setting

- Add the option to the engine and the IPC contract first
  (`src-tauri/src/ipc_contract.rs`, then `cargo xtask gen-ipc-contract`).
- Add one row to `SETTINGS` in `src/settingsRegistry.ts`, with these parts:
  - its group
  - its level: `everyday` only when most conversions of the route need it. An
    Everyday row needs a `why` sentence, which Inspect shows.
  - the flag it mirrors
  - the IPC fields it sends
- In the same file, connect the row:
  - Add it to `routeSettings` for the routes that have it.
  - Add it to `HAND` when it is an Everyday row, so that the dot and Reset
    know its default.
  - Name that default in `DEFAULT_NAMES`, for the row's Adjust title. The
    type check fails until a drawn row has one.
- Draw the control once, in the option component of its kind, wrapped in
  `<SettingRow setting="<id>">`. Do not draw a second control in Adjust; it
  renders the same row.
- When the setting belongs on the plan line, add its words to `planParts`
  in `src/plan.ts` and a row to `ROWS` in `src/plan.test.ts`.
- Add the label, the `why` sentence and any plan words in every language with
  `node scripts/locales.mjs set`.
- `src/settingsRegistry.test.ts` fails until the option field has exactly
  one row and the row has a renderer; add its Options-Map verdict there.
- Describe the control under
  [Settings registry](components-controls-and-feedback/planning-settings-and-terminal.md#settings-registry)
  when it changes what a group shows.

### A keyboard shortcut

- Add the action and its default chord to `KEYMAP` in `src/keymap.ts`, in the
  `aria-keyshortcuts` spelling (`Control+Shift+E`, `F2`). Check it against
  `BROWSER_CHORDS` and the other defaults; the keymap test fails on a duplicate.
- Spread `{...useBinding("<action>")}` on the control that performs it. Do
  not write `aria-keyshortcuts` or add a `keydown` listener by hand, and do
  not print the key in a tooltip, a label or Help.
- Update the action list in `keymap.test.ts`, the table under
  [Keyboard shortcuts](motion-and-accessibility/semantics-and-keyboard.md#keyboard-shortcuts)
  and the control's row in the [accessibility table](accessibility-table.md),
  which names the chord and the action.

### A new island or region

- Render it as another child of `.frame__body` in `AppShell.tsx`, only when
  it has content, and give it `data-region="<name>"` so F6 reaches it.
- Update [Shell anatomy](layout-and-screens/shell-and-frame.md#shell-anatomy) and the region
  list in gui-smoke SHELL-1 and KEY-2.

### Layout breakpoints

Ask how much room the part has, not how wide the window is. The container
queries measure these boxes:

- `frame`: the width of the window's frame.
- `stage`: the room the stage has beside a list or a panel.
- `settings`: the width of the settings in Inspect.
- `term`: the terminal's own size.
- `error`: the error box's own width.

| Container | Stylesheet | Breakpoints |
|---|---|---|
| `frame` | `frame.css` | 400, 560 and 800px |
| `frame` | `sessions.css` | 560px, which lays the list over the stage |
| `frame` | `endpanel.css` | 560px, which lays the panel over the stage, and 1280px |
| `frame` | `inspect.css` | 1280px |
| `stage` | `shell.css` | 400px |
| `stage` | `bar.css` | 860, 720, 640, 480 and 360px |
| `stage` | `calm.css` | 640 and 480px |
| `stage` | `preview.css` | 860, 640, 400 and 360px, and heights of 400 and 480px |
| `stage` | `plan.css` | 860, 720, 640 and 520px |
| `stage` | `panels.css` | 540 and 360px, for the cards of a past run |
| `settings` | `inspect.css` | 296px, for the rows of Inspect |
| `term` | `terminal.css` | 72px high, 340px wide |
| `error` | `feedback.css` | 30rem wide |

A few rules ask the window:

| Query | Stylesheet |
|---|---|
| `min-width: 960px` | `shell.css`, the stage's padding |
| `max-width: 640px` | `preview.css` |
| `max-width: 480px` | `fanout.css` |
| `max-height: 560px` | `terminal.css` |
| `max-height: 400px` | `bar.css`, `inspect.css` |
| `max-height: 300px` | `calm.css` |

To change one:

- Update the tables above and
  [section 7](layout-and-screens.md#7-layout-and-shell). If a size token
  changes too, update
  [section 3.4](tokens-and-typography.md#34-spacing-radii-and-sizes).
- Run the standard checks and screenshot mode, which captures 560×480, 1024×640
  and 1280×800.

### A font or weight

- Take the woff2 from the `@fontsource-variable/<name>` package with
  `npm pack`, without adding a dependency. Save it in `src/assets/fonts/`.
- Add its license to `public/licenses/`.
- Add an `@font-face` rule to `src/styles/fonts.css` with
  `url("../assets/fonts/<file>.woff2")`, `font-display: swap` and the
  package's `unicode-range`.
- For a new family, add it to `--v8-sans` or `--v8-mono` in `tokens.css` and to
  the family list in gui-smoke's FONT-1 check.
- Record the file's size and sha256 in [section 4](tokens-and-typography.md#4-typography).
- Run `pnpm test`, `pnpm build` and `pnpm gui-smoke` (FONT-1 and CSP-1).

### An animation

- Use the `--dur-*` tokens and the curve `--ease`
  ([section 3.5](tokens-and-typography.md#35-motion-tokens)). Put `@keyframes` in
  `src/styles/motion.css`.
- Keep to one looping animation on screen, and check that the reduced-motion
  block in `motion.css` stops it (it disables every animation and transition;
  add a static fallback there if the end state matters).
- Run the standard checks. Screenshot mode already emulates reduced motion.

### The theme setting

The choices are Dark, Light and Match system. The stored default is `system`. The design canvas starts dark only because it is a web page, so it does not set the default.

#### Before the settings file is read

- `src/theme.ts` defines `Theme` (`"system" | "light" | "dark"`) and `THEMES`
  in menu order.
- Before React renders, `src/main.tsx` calls `applyTheme(storedTheme())`.
- `storedTheme()` reads the local-storage mirror `iqleb.theme`. It falls back
  to `"system"` when the value is missing or unknown, or storage throws.
- `applyTheme` sets `data-theme` on `<html>`, or removes it for Match system.

#### After the settings file is read

`useSettings` starts from `storedTheme()`. After `load_settings`, a valid
`theme` in the settings file replaces it. Unknown values are ignored.

A setting the user changes before `load_settings` resolves keeps the user's
value. Every other setting takes the loaded value:

- The hook records each changed field in a set, and the load skips those.
  Image, PDF and audio options are recorded per sub-field, and presets as one
  field.
- A call that leaves a value equal to the current one is not a change.
- Loaded presets are kept ahead of presets saved during the load.
- The load and the changes land in one render, so startup issues exactly one
  save of these settings, and it holds the merged values.

`theme` is a key of the `save_settings` patch, written right after `language`.
The Rust side stores any JSON key, so a new key of the patch needs no change
in `src-tauri` or the IPC contract.

#### When the theme changes

An effect calls three functions. Storage and window errors are ignored.

- `applyTheme` sets the attribute.
- `rememberTheme` writes `iqleb.theme`.
- `setWindowTheme` asks the native window to follow, with
  `getCurrentWindow().setTheme(theme)`, or `null` for Match system.
  `src-tauri/capabilities/default.json` grants `core:window:allow-set-theme`
  for this. It covers the macOS title bar, and system-drawn parts elsewhere.
  Linux needs [one more step](tokens-and-typography.md#36-theming).

#### The native window

- At startup, `restore_window` in `src-tauri/src/window.rs` applies the saved
  title-bar theme and a matching native-window and WebView background before
  `show()`. Match system and invalid saved values use the effective window
  theme.
- `follow_theme` sets the native background again on each `ThemeChanged`
  window event. On Linux that event
  [does not reach the app](layout-and-screens/shell-and-frame.md#the-window-frame),
  so there `keepWindowColour` in `src/theme.ts` does it.
- Tauri does not apply the background to the WebView layer on macOS.

#### The control

The Theme select on the Appearance page of the Settings panel lists `THEMES`
in the order Dark, Light, Match system, and the search lists the same three in
the same order. The locale keys are `themeDark`, `themeLight` and
`themeSystem` (`THEME_KEYS` in `src/components/settings/AppearancePage.tsx`).

#### Add a theme value

- Add it to `Theme`, `THEMES` and `isTheme` in `src/theme.ts`.
- Add a `theme<Name>` key to every locale and to `THEME_KEYS`.
- Give it token values in `tokens.css` under its own `data-theme` selector,
  and a `color-scheme` in `base.css`. The contrast test resolves only `:root`
  and `[data-theme="dark"]`, so a new block is not tested until the test
  learns to read it.
- `setWindowTheme` passes the value to Tauri's `setTheme`, which takes only
  `light`, `dark` or `null`. Map the new value there.
- Extend `useSettings.test.tsx` and gui-smoke SET-2 and SET-3.

#### Theme tests

| Test | Covers |
|---|---|
| `src/hooks/useSettings.test.tsx` | Hydration, the mirror and the patch |
| `src/hooks/useSettings.race.test.tsx` | Changes made during the load |
| `SettingsPanel.test.tsx`, `App.test.tsx` | The Appearance page; `baseSettings()` in `src/App.test.tsx` carries `theme` and `setTheme` |
| gui-smoke SET-2 and SET-3 | The built app |

### The language setting

The language uses the same early path as the theme, with its own mirror,
`iqleb.language`. The settings file is the source of truth, and the mirror
only decides what shows until the file is read.

#### The language of the first paint

`src/language.ts` defines `storedLang()`, `applyLang()` and `rememberLang()`.

- `storedLang()` reads the mirror. The value must be exactly one of `LANGS`'
  codes, so `ar-SA`, `AR` and garbage all fail.
- When the value is missing or fails, or storage throws, `storedLang()` follows
  the computer. It takes the one of `LANGS` with the language and script of
  `navigator.language` (`ar` for `ar-SY`), and `"en"` when there is none.
- So a first start opens in the computer's language, and the first save writes
  that language to the settings file.
- Before React renders, `src/main.tsx` calls `applyLang(storedLang())`, which
  sets `lang` and `dir` on `<html>`, and loads the messages of that language.
  The first paint is already in the user's language and direction.

#### After the language settings load

- `useSettings` starts from `storedLang()`, or from English, left to right,
  when its messages did not load. The settings file then keeps the chosen
  language.
- After `load_settings`, a valid `language` in the settings file replaces it,
  unless the user already changed the language during the load or the messages
  of that language do not load. An absent or invalid file value leaves the
  remembered one.
- When the mirror and the file disagree, the file wins and overwrites the
  mirror, and the window flips once.
- When `lang` changes, an effect calls `applyLang` and `rememberLang`, so a
  language chosen on the Appearance page updates the mirror. Storage errors
  are ignored.

Tests: `src/language.test.ts`, `src/hooks/useSettings.firstPaint.test.tsx`
and gui-smoke SET-4.
