# Tokens and typography

Part of the [desktop design system](../../DESIGN.md). This page lists the
design tokens of the desktop app (colors, type, spacing, radii, sizes and
motion), how the themes apply them, and the bundled fonts.

## 3. Tokens

### 3.1 Brand tokens

`brand-tokens.css` is the source of the brand tokens, for the app and for the
website. It holds three blocks:

- `:root`
- `[data-theme="dark"]`
- `@media (prefers-color-scheme: dark) { :root:not([data-theme="light"]) }`

A fixed `@supports not (transition-timing-function: linear(0, 1))` block
follows. It swaps `--ease-spring` for `cubic-bezier(0.34, 1.4, 0.64, 1)` in
engines that lack `linear()` easing.

| Group | Values |
|---|---|
| Green ramp `--iq-green-light / -core / -deep` | #7BF1A8 / #00C853 / #00875A |
| Warm ramp `--iq-red-light / -core / -deep` | #FFAF4B / #FF4B3E / #DE1163 |
| `--iq-sweep` | `linear-gradient(90deg, #00E070 0%, #00C853 26%, #9BD13C 46%, #FF7A3D 74%, #EA1E4B 100%)` |
| Surfaces and ink | `--iq-surface*`, `--iq-on-surface*`, `--iq-outline*`, `--iq-hero-*`, `--iq-text-*`, `--iq-ink-on-brand` and more |
| Radii `--iq-r-xs / sm / md / lg / xl / pill` | 4 / 8 / 12 / 16 / 28 / 999px |
| Spacing `--s-3xs / 2xs / xs / sm / md / lg / xl / 2xl / 3xl` | 4 / 8 / 12 / 16 / 24 / 32 / 48 / 64 / 96px |
| Easing | `--ease-std` `cubic-bezier(0.2, 0, 0, 1)`, `--ease-decel` `cubic-bezier(0, 0, 0, 1)`, `--ease-spring` a `linear(...)` spring |
| Families | `--font-display` Outfit, `--font-body` Inter, `--font-mono` Roboto Mono. No stylesheet reads them; the stacks the app uses are in [section 3.3](#33-type-tokens) |
| Axes | `--ax-display / title / body / label`, all `normal` |

To change one, follow [the recipe](recipes.md#a-brand-color-or-ramp).

### 3.2 Color roles and their aliases

`tokens.css` holds the color roles, prefixed `--v8-`:

- They are zero-tint grays. Color appears only for success, warning and
  failure, for progress and its glow, and in the logo.
- The one primary action is filled monochrome: light on dark, dark on light.
- A darker frame (top bar, status line, the gaps) holds lighter islands (the
  working areas).

| Role | Light | Dark | Use |
|---|---|---|---|
| `--v8-frame` | #E8E8E8 | `#151515` | The window frame and the search field in it |
| `--v8-win` | #FFFFFF | `#282828` | Islands: every working surface |
| `--v8-up2` | #FFFFFF | `#303030` | Floating: menus, cards, dialogs, popovers |
| `--v8-tx` | #1A1A1A | #ECECEC | Primary text |
| `--v8-cell` | `#333333` | #CCCCCC | Table cells, one step below the column names |
| `--v8-mut` | #5E5E5E | #A6A6A6 | Secondary text |
| `--v8-faint` | #6E6E6E | `#939393` | The dots between the parts of a line, the day labels of the Conversions list and the margin line on a paper, on an island only |
| `--v8-icon-dim` | `#767676` | `#858585` | Quiet icons, and the label of a Convert that cannot run |
| `--v8-line` | `rgba(0, 0, 0, 0.09)` | `rgba(255, 255, 255, 0.10)` | The hairline |
| `--v8-ctl` / `--v8-ctl-f` | `#808080` / `#808080` | #7A7A7A / #6A6A6A | Input, select and switch boundaries on an island / on the frame |
| `--v8-sw-on` | #4D4D4D | #B5B5B5 | A switch that is on, also under the pointer |
| `--v8-btn-edge` | `rgba(0, 0, 0, 0.22)` | `rgba(255, 255, 255, 0.2)` | The edge of a key cap and of a Convert that cannot run |
| `--v8-fill`, `--v8-hover` | `rgba(0, 0, 0, 0.04)` | `rgba(255, 255, 255, 0.06)` | Chips, key caps, the mark "Beta", slides, papers and the ground of a picture; hover |
| `--v8-sel` | `rgba(0, 0, 0, 0.07)` | `rgba(255, 255, 255, 0.10)` | Selection, a pressed toggle, the ring of a panel or list that lies over the stage |
| `--v8-press` | `rgba(0, 0, 0, 0.1)` | `rgba(255, 255, 255, 0.14)` | A button of the top bar while it is pressed |
| `--v8-track` | `rgba(0, 0, 0, 0.12)` | `rgba(255, 255, 255, 0.14)` | Progress track |
| `--v8-pri` / `--v8-pri-hover` / `--v8-on-pri` | #1A1A1A / `#333333` / #FFFFFF | #ECECEC / #FFFFFF / `#111111` | Primary button fill, hover and label |
| `--v8-focus` | #1A1A1A | #ECECEC | Focus ring |
| `--v8-text-sel` | `rgba(0, 0, 0, 0.12)` | `rgba(255, 255, 255, 0.2)` | `::selection` |
| `--v8-ok` | #03772F | #00C853 | Done, progress fill |
| `--v8-warn` / `--v8-warn-mark` | #9A5200 / #B86B00 | #FFAF4B / #FFAF4B | Warning text / warning icons and the edge of a slide with a mark |
| `--v8-warn-bg` | `rgba(154, 82, 0, 0.08)` | `rgba(255, 175, 75, 0.12)` | The ground of a mark in a text |
| `--v8-err` | #C8104F | #FF7189 | Failure |
| `--v8-err-bg` | `rgba(200, 16, 79, 0.08)` | `rgba(255, 113, 137, 0.12)` | The error box |
| `--v8-tip` / `--v8-tip-tx` | #1A1A1A / #FAFAFA | #3A3A3A / #ECECEC | Tooltip bubble, text |
| `--v8-pop-shadow` | `0 0 0 1px rgba(0, 0, 0, 0.1), 0 12px 32px rgba(0, 0, 0, 0.12), 0 2px 6px rgba(0, 0, 0, 0.06)` | `0 0 0 1px rgba(255, 255, 255, 0.10), 0 12px 32px rgba(0, 0, 0, 0.5), 0 2px 6px rgba(0, 0, 0, 0.35)` | Floating surfaces |
| `--v8-scrim` | `rgba(0, 0, 0, 0.2)` | `rgba(0, 0, 0, 0.6)` | The backdrop behind the search |
| `--v8-gl-green` / `--v8-gl-mid` / `--v8-gl-amber` / `--v8-gl-o` | `0, 135, 90` / `90, 140, 90` / `150, 128, 96` / 0.42 | `0, 200, 83` / `130, 190, 120` / `196, 178, 150` / 0.5 | The processing glow: channel triplets for `rgba()` and its opacity |
| `--v8-close` / `--v8-on-close` | #C42B1C / #FFFFFF | same | The window's Close button on hover |

These are the same in both themes, because the terminal stays dark:

| Role | Value |
|---|---|
| `--v8-t-bg` | `#282828` |
| `--v8-t-tx` | #ECECEC |
| `--v8-t-mut` | #A6A6A6 |
| `--v8-t-dim` | `#939393` |
| `--v8-t-line` | `rgba(255, 255, 255, 0.10)` |
| `--v8-t-hover` | `rgba(255, 255, 255, 0.06)` |
| `--v8-t-warn` | #FFAF4B |
| `--v8-t-err` | #FF7189 |
| `--v8-t-link-line` | `rgba(236, 236, 236, 0.42)` |

The glow triplet `--v8-gl-grey`, `161, 161, 161`, is also the same in both.

#### Names that differ from the design canvas

The roles come from the [design canvas](canvas-items-left-out.md). The CSS
guard bans the substrings `data:` and `-glow` in every stylesheet, so three
roles have another name here:

| On the canvas | In the stylesheets |
|---|---|
| `--v8-data` | `--v8-cell` |
| `--v8-glow-o` | `--v8-gl-o` |
| `--v8-glow-grey` | `--v8-gl-grey` |

The canvas roles `--v8-side`, `--v8-side-edge` and `--v8-term-edge` are left
out, because they are transparent or repeat `--v8-win`.

#### Aliases

The stylesheets also use the names below. Each is declared once, in `:root`,
as an alias of a role, so it follows the theme with the role.

- A guard checks that each alias points at a `--v8-` role, that no theme block
  redeclares it and that a stylesheet uses it.
- A change that removes the last user of an alias also deletes the alias.

| Alias | Role | Use |
|---|---|---|
| `--canvas` | `--v8-win` | Inputs and selects, the data table's frame, cells and edge fades |
| `--raised` | `--v8-up2` | Menus and type cards |
| `--fill-hover` | `--v8-hover` | Button and menu item hover; a hovered row and the chosen column of the data table, the checkbox and the target line of its caption |
| `--fill-selected` | `--v8-sel` | Pressed buttons, a button whose menu is open, a column's name and type button on hover, the bulk row of a plan |
| `--border` | `--v8-line` | The line under the header of the data table, of a plan's tables and of a run's, and between two groups of a menu; the rules and boxes in the reading view, the rule of a PDF table, the edge of a picture |
| `--border-strong` | `--v8-btn-edge` | The bar of a quotation, the edge of a paper |
| `--border-control` | `--v8-ctl` | Outlines of buttons, selects and inputs |
| `--text` | `--v8-tx` | Body text, titles, the data table's header, the reading view |
| `--text-secondary` | `--v8-mut` | `.muted`, the meta line, labels, captions, ghost and icon buttons, the size and state of a file in a plan, notice bodies |
| `--text-tertiary` | `--v8-mut` | Placeholders, the dots of the meta line, facts, row numbers, type icons, null marker, page labels, the struck part of a difference |
| `--text-accent` | `--v8-tx` | Links, the ticks and the dot in a plan, the fix of a failed file |
| `--focus-ring` | `--v8-focus` | Focus outline |
| `--action-bg` / `--action-bg-hover` / `--action-bg-pressed` | `--v8-pri` / `--v8-pri-hover` / `--v8-pri-hover` | Primary button fill and edge, checkbox and range accent |
| `--action-text` | `--v8-on-pri` | Primary label |
| `--progress-fill` | `--v8-ok` | Progress bars |
| `--warning-text` | `--v8-warn` | Warning notice icon, the warning mark of a plan's bar, the words of a mark in a preview (on a fact, a slide, a PDF table or a picture) |
| `--danger-text` | `--v8-err` | Error icon, a failed file and the heading over the failed files, the column and the cells an Excel refusal names |
| `--danger-surface` | `--v8-err-bg` | Error box |
| `--danger-border` | `color-mix(in srgb, var(--v8-err) 30%, transparent)` | The error box edge |
| `--tooltip-bg` / `--tooltip-fg` | `--v8-tip` / `--v8-tip-tx` | Tooltip bubble, label |
| `--selection-bg` | `--v8-text-sel` | `::selection` |
| `--shadow-raised` | `--v8-pop-shadow` | Menus and type cards |

#### First light and stage glow

| Token | Part |
|---|---|
| `--v8-fl-green`, `--v8-fl-red`, `--v8-fl-band`, `--v8-fl-rim` | The gradients of the first light, with a light and a dark set |
| `--v8-fl-band-drag` | The band while files are dragged over, also with a light and a dark value |
| `--v8-fl-blend` | The blend mode: `normal` in light, `plus-lighter` in dark |
| `--v8-fl-calm`, `--v8-fl-solid` | The masks of the first light |
| `--gl-paint` | The paint of the stage glow, built on `.glow` from the `--v8-gl-*` triplets, its seam `--p` and its direction `--gl-dir` |
| `--v8-gl-fade` | The mask that fades the glow downward |

These live in `tokens.css` because color literals are allowed only in the two
token files.

#### Rules behind these values

- Hover, selection, the hairline and the tinted surfaces are translucent, so
  one value works on an island, a floating surface and the frame. The contrast
  test composites each of them over the surface it sits on before it measures
  ([section 15](csp-selectors-and-guards.md#15-guards)).
- A translucent fill on a cell that scrolls over other cells needs an opaque
  layer under it. The hovered row of the data table paints `--fill-hover` over
  `--canvas` for that reason: its row-number cell is sticky.
- `--text-tertiary` points at `--v8-mut`, not `--v8-faint`. The faint gray is
  only for a bare island. Tertiary text also sits on hovered rows and floating
  surfaces, where the faint gray is below 4.5:1.
- Links and the menu check mark are the text color: green never means
  "interactive". A link keeps its underline.
- The tooltip is a dark bubble in both themes.

### 3.3 Type tokens

The scale is 12, 13, 15 and 20px in weights 400, 500 and 600. A guard reads
every `--type-*` token and fails on any other size or weight.

| Token | Value | Used for |
|---|---|---|
| `--v8-sans` | `"Inter", "Readex Pro", system-ui, sans-serif` | Everything |
| `--v8-mono` | `"Roboto Mono", "Readex Pro", ui-monospace, "SFMono-Regular", Menlo, Consolas, monospace` | Commands, paths, the terminal, `null`, storage types |
| `--ff-display`, `--ff-body` | `var(--v8-sans)` | Aliases, which the `--type-*` tokens read |
| `--ff-mono` | `var(--v8-mono)` | Alias, which `--type-mono` reads |
| `--type-headline` | `600 20px/28px` | The title of the start screen |
| `--type-title` | `600 15px/20px` | File name, the title of a panel, an outline, a refusal, a level-1 heading in the reading view |
| `--type-section` | `600 13px/20px` | The state and the failure on the action bar ("Converted to Parquet"), the name on the About page, the title of a type card, level-2 and deeper headings in the reading view |
| `--type-body` | `400 13px/20px` | Body text, buttons, inputs, menu items, lists, table cells, the reading view |
| `--type-meta` | `400 12px/18px` | `.muted`, `.meta`, the About page, field labels, notices, the error box, the second row of the action bar, small buttons, column names, row numbers, binary and nested cells |
| `--type-caption` | `400 12px/16px` | The status line, tooltips, the caption under a preview, group and day labels, hints, key caps, facts |
| `--type-mono` | `400 12px/20px` mono | Paths, commands, the address in the update-page question, the third-party notices, code in the reading view, null marker, storage types |

`:root:lang(ar)` raises the line heights and the data row height:

| Token | Value under `:root:lang(ar)` |
|---|---|
| `--type-headline` | 32px lines |
| `--type-title` | 24px lines |
| `--type-section`, `--type-body` | 22px lines |
| `--type-meta`, `--type-caption` | 20px lines |
| `--type-mono` | Unchanged |
| `--data-row-h` | 32px |

`body` sets `font: var(--type-body)` and `font-feature-settings: "cv11"`, with
antialiased smoothing and `text-rendering: optimizeLegibility`.

### 3.4 Spacing, radii and sizes

For spacing, use the brand `--s-*` scale directly.

Radii stay on 4, 8 and 12px. A guard fails on a literal pixel radius in
component CSS.

| Token | Value | Use |
|---|---|---|
| `--radius-control` | `--iq-r-xs`, 4px | Buttons, inputs, selects, the plan line, the notice token and its count, the rows of a menu and of the target list, tooltips, badges, the error box, a column's name and type button, the table and the bulk row of a plan, a slide, a page on paper, the boxes in the reading view, a picture, and the focus ring of `tabindex="-1"` targets |
| `--radius-layer` | `--iq-r-sm`, 8px | The type card, the target list, Adjust and the notice popover |
| `--radius-island` | `--iq-r-md`, 12px | The stage, the end panel, the Conversions list and the terminal |
| `--radius-pill` | `--iq-r-pill`, 999px | The progress track, the track of a switch, the dot of a file set on its own |

Sizes:

| Token | Value | Use |
|---|---|---|
| `--control-h` | 36px | Buttons, selects, text and number inputs |
| `--control-h-sm` | 32px | The action bar's rows, buttons and selects, the rows of the target list and of Adjust, `button.small` |
| `--icon-button` | 32px | `.iconbtn` (Help, Settings and the other icon buttons), the arrow that shows a kind's files in a folder plan |
| `--icon-glyph` | 18px | Icon inside `.iconbtn` |
| `--icon-sm` | 16px | Icons in the action bar and on the buttons of the start screen, chevrons, notice and error icons, the type icons of a table's header |
| `--icon-md` | 20px | The mark of the action bar, menu and file icons, the icons of the type menu, the ticks of a plan, the inspecting spinner |
| `--measure` | 800px | Workspace width, except for a file stage |
| `--progress-h` | 4px | Progress track height |
| `--data-head-h` | 32px | Data table header row |
| `--data-row-h` | 30px (32px under `:root:lang(ar)`) | Data table body rows |
| `--data-gutter` | 24px | Row-number gutter width; inline-start offset of the start edge fade and of the scroll padding |
| `--data-fade` | 16px | Width of the table's edge fades |
| `--focus-w` / `--focus-offset` | 2px / 2px | Focus ring |

- `--column` is not in `tokens.css`. `shell.css` sets it on `.app` to
  `--measure`. Every child of `main.app` but a file stage is capped at `--column`,
  and the top error box's margins are computed from it
  ([Workspace width](layout-and-screens/workspace-stage-and-screens.md#workspace-width)).
- The widths and heights at which the layout changes are literal in the
  queries, because custom properties do not work there.
  [Layout breakpoints](recipes.md#layout-breakpoints) lists them.

### 3.5 Motion tokens

One curve, `--ease` `cubic-bezier(0.2, 0, 0, 1)`; the first light comes in on
its own, `--ease-light` `cubic-bezier(0.2, 0.7, 0.2, 1)`. Nothing overshoots.

| Token | Value | For |
|---|---|---|
| `--dur-fill` | 120ms | Hover, press and selection: fill and text color; the drag ring |
| `--dur-fade` | 140ms | A new face of the action bar, Adjust and the notice popover as they open; the chevrons of the target list and the plan line |
| `--dur-switch` | 150ms | The knob and track of a switch |
| `--dur-panel` | 200ms | The terminal opening and closing |
| `--dur-light-out` | 240ms | The first light fading out |
| `--dur-progress` | 300ms | The progress line following real progress |
| `--dur-gl-out` | 400ms | The glow going gray and away after a stop |
| `--dur-light-in` | 1200ms | The first light dissolving in |

Three duration aliases:

- `--dur-1` and `--dur-2` are `--dur-fill`: the colors of buttons and fields,
  the table's edge fades, the chevron of notice Details. They run with the
  curve from the brand token `--ease-std`, which has the value of `--ease`.
- `--dur-3` is `--dur-progress`. Progress moves evenly.

### 3.6 Theming

- By default the OS decides. `@media (prefers-color-scheme: dark)` applies the
  dark values to `:root:not([data-theme="light"])`.
- `data-theme="dark"` or `data-theme="light"` on `<html>` overrides the OS.
  The theme setting on the Appearance page sets or removes it
  ([The theme setting](recipes.md#the-theme-setting)).
- While Match system is chosen, a change of the system theme repaints the open
  app at once, with no attribute and no restart. While Dark or Light is
  chosen, it does nothing (`src/hooks/useSettings.systemTheme.test.tsx`).
- `base.css` sets `color-scheme` to `light dark`, or to a single scheme under
  `[data-theme]`, so native controls and scrollbars follow. `index.html` has
  `<meta name="color-scheme" content="light dark">`.
- Each token file declares its dark values twice: once in
  `[data-theme="dark"]` and once in the media block. A guard fails if the two
  copies differ.

On Linux the window library takes "no theme" for light, also on a dark
desktop. Iqleb therefore treats Match system differently there:

- At the start it sets no theme (`src-tauri/src/window.rs`). The window takes
  the desktop's theme and its later changes from the desktop's settings
  portal.
- When Match system replaces Dark or Light, the window is given the theme of
  the desktop by name (`setWindowTheme` in `src/theme.ts`).

## 4. Typography

| Family | Role | File(s) |
|---|---|---|
| Inter | Everything in Latin script: titles, file names, labels, controls, menu, tooltips, meta line, table cells and column names | latin, latin-ext |
| Roboto Mono | Commands, paths, the terminal, `null` and storage types | latin, latin-ext |
| Readex Pro | Arabic, as the second family of both stacks | arabic |

The files are variable woff2 from the `@fontsource-variable/<name>` 5.3.0 npm
packages, taken with `npm pack`, so `package.json` and the lockfile do not
name them. Each hash below matches the file in its package. All three families
are licensed under the SIL Open Font License 1.1, and the license texts are in
`public/licenses/`.

| File | Weights | Bytes | sha256 |
|---|---|---|---|
| `inter-latin-wght-normal.woff2` | 100–900 | 48,256 | `3100e775e8616cd2611beecfa23a4263d7037586789b43f035236a2e6fbd4c62` |
| `inter-latin-ext-wght-normal.woff2` | 100–900 | 85,068 | `34b9c504cab7a73e37b746343a449132e56cf7b5481af2cb81dc74dcff25c956` |
| `roboto-mono-latin-wght-normal.woff2` | 100–700 | 32,796 | `b81cd55177300649be8f95b3b747d721ce607e8ed2856e25bd0c630cfd631faf` |
| `roboto-mono-latin-ext-wght-normal.woff2` | 100–700 | 22,916 | `4cc0d52e0fa37c28084e0cbce3589a8ab32dd21e6ea619489c5f7c6e8c43b922` |
| `readex-pro-arabic-wght-normal.woff2` | 160–700 | 22,864 | `b5815b71c48e513b5e65eb281dd53e5d6a556d6dac511a5d2cd00d628850d5c4` |

Total: 211,900 bytes (about 207 KiB). Every `@font-face` rule uses
`font-display: swap` and the `unicode-range` from the fontsource CSS, so a
subset loads only when its characters appear.

Japanese, Korean and Simplified Chinese have no bundled font: one such font is
several megabytes, many times all the files above. Their text falls through to
the system font that the web view picks for the `lang` of `<html>`, which also
selects the right Han glyph shapes. Windows 10 and 11 include fonts for all
three; a Linux desktop needs one, such as Noto Sans CJK.

Readex Pro comes from
`https://registry.npmjs.org/@fontsource-variable/readex-pro/-/readex-pro-5.3.0.tgz`
(registry integrity
`sha512-ebrEcz8sjzQk92x6K3WtYzOgEKTIDe5D+iPqef0YYvPdqCfxzVkRgpsog5POX4sWa7e4wccCQ1IhmMuRka2hZg==`).
Only its Arabic subset on the weight axis is bundled. Inter comes first in the
stack, so the Latin glyphs of Readex Pro would never be drawn.

Outfit is not bundled. The brand token `--font-display` names it, but no
stylesheet reads that token.

Rules:

- No `text-transform`. gui-smoke reads `innerText`, which follows it, and a
  guard bans the property.
- Counts, byte sizes and percentages use `font-variant-numeric: tabular-nums`:
  the meta line, the numbers and row numbers of a table, the progress label,
  the bytes line of a finished conversion and the action bar's figures.
- A date, a codec name or a sentence keeps the font's own spacing. Tabular
  figures also widen the hyphen, and "1899-12-30" would fall apart.
- Arabic uses Readex Pro through the stacks, the taller `:lang(ar)` line
  heights, and no letter spacing.
- File names use `unicode-bidi: plaintext` so each string picks its own
  direction. Column names, cell values, reading view blocks and facts carry
  `dir="auto"` for the same reason, and a notice Details line carries
  `dir="auto"` or `dir="rtl"`
  ([section 12](rtl-and-i18n.md#12-rtl-and-i18n)).
