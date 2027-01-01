# Logo, app icon and iconography

This page describes the Iqleb mark with its master files and rules, and the icons of the desktop app. It is part of the [desktop design system](../../DESIGN.md).

## 5. Logo and app icon

The mark is two chevrons pointing at each other: green on the left, warm on the right. Warm is the input, green the output.

Rules for the mark:

- Keep clear space of at least a quarter of the logo size on every side.
- Never mirror it (that swaps input and output), recolor, rotate or outline it.
- Never put it on a tile or background shape, or set it on a busy background.
- It does not flip in right-to-left layouts.

To change the mark or regenerate the app icons, follow the recipe in [section 16](recipes.md#the-logo-or-the-app-icon).

### Where it appears

- The 16px mark opens the app's top bar as the button back to the start screen, named "Iqleb: back to the start screen" ([The window frame](layout-and-screens/shell-and-frame.md#the-window-frame)). The drawing itself is `aria-hidden` there, and the bar shows no wordmark.
- The About page draws the mark at 20px beside the name in Latin and Arabic ([About page](components-dialogs-and-menus/start-settings-and-help.md#about-page)). No other place in the interface draws it.
- The taskbar and Alt+Tab show the window icon from `src-tauri/icons` and the window title.
- The stage has no logo or wordmark; its only `h1` is a visually hidden "Iqleb".

### Master files

| Master | File | Stroke | Green points | Warm points | Used for |
|---|---|---|---|---|---|
| Regular | `app-icon.svg` | 72 | `112,128 208,256 112,384` | `400,128 304,256 400,384` | `Logo.tsx` above 20px, ICO frames 48 / 64 / 256, `app-icon.png`, and every other `src-tauri/icons` file except `32x32.png` and `icon.ico` |
| Optical | `app-icon-small.svg` | 64 | `64,96 192,256 64,416` | `448,96 320,256 448,416` | `Logo.tsx` at 20px and below, ICO frames 16 / 24 / 32, and `src-tauri/icons/32x32.png` |

Both use a 512 viewBox, round caps and joins, and no background. The optical master has a thinner stroke and a wider center gap so the mark does not read as an X at 16px.

Each chevron has a user-space linear gradient with stops at 0, 0.5 and 1 on the light, core and deep colors of its ramp. It runs diagonally from the chevron's top point to the spot level with its bottom point and directly below its inner vertex:

| Master | Green gradient | Warm gradient |
|---|---|---|
| Regular | 112,128 to 208,384 | 400,128 to 304,384 |
| Optical | 64,96 to 192,416 | 448,96 to 320,416 |

### Monochrome variants

These variants are for tray icons, notification badges and high-contrast contexts:

| File | Same geometry as | Color | Use |
|---|---|---|---|
| `app-icon-mono.svg` | `app-icon.svg` | `currentColor` | Above 24px |
| `app-icon-mono-small.svg` | `app-icon-small.svg` | `currentColor` | At 24px and below |

They keep the polylines, stroke widths, round caps and joins of their masters. They have no gradients, no fills and no defs, and stroke both chevrons in `currentColor`, so the host sets the color.

No platform surface uses them, and `scripts/brand/icons.mjs` does not render them, because the app has no tray icon and no notification badge.

### The logo component

`Logo({ size = 28 })` in `src/components/shell/Logo.tsx` draws the mark as inline SVG. It is always `aria-hidden`.

- It draws the optical geometry when `size <= 20`, otherwise the regular one.
- Gradient ids come from `useId()`, so several logos on one screen never share an id.
- Stop colors are set with `style={{ stopColor: "var(--iq-...)" }}`. React writes these through the CSSOM, which the CSP allows.

`Logo.test.tsx` checks the component, and `TopBar.test.tsx` checks the mark in the bar.

## 6. Iconography

Icons are Tabler Icons (outline set, MIT license, copyright Paweł Kuna; the text is in `public/licenses/TablerIcons-MIT.txt`), applied as CSS masks. Each icon is a same-origin SVG in `src/assets/icons/`, named after the Tabler icon. It is applied with `mask-image` and painted with `background-color: currentColor`, so it takes the text color of its element.

### Using an icon

To add an icon, follow the recipe in [section 16](recipes.md#an-icon). A new file also needs its name in the list of `src/styles/icons.test.ts` (`CANVAS_BATCH` for a glyph of the canvas), or the [icon guard](csp-selectors-and-guards/guards-and-gui-smoke.md#icon-guard) fails.

- In JSX: `<span className="icon icon--<name>" aria-hidden="true" />`. `.icon` is 1em square, so size it with `font-size` or `inline-size`/`block-size`.
- In CSS: add the pseudo-element to the shared mask rule at the top of `icons.css` and give it a `mask-image` there. Its `content`, size and color live in the stylesheet that owns the component.

| Place | Size |
|---|---|
| [Window controls](#window-glyphs) | 10px |
| Status line | 14px |
| Column flag of the data table | 14px |
| Content, and the type icons of the data table (`--icon-sm`) | 16px |
| Buttons of the top bar, and inside `.iconbtn` (`--icon-glyph`) | 18px |
| A file | 20px |
| Start screen | 32px |

### Classes and files

| Class or selector in `icons.css` | File | Used by |
|---|---|---|
| `.icon--settings` | `settings.svg` | The Settings button |
| `.icon--file-upload` | `file-upload.svg` | Open files on the start screen |
| `.notice[data-tone="warning"]::before`, `.icon--warning`, `.icon--alert-triangle` | `alert-triangle.svg` | Warning notices, a loss in the notice token and its popover, the settings-kept-aside row of the status line, the changed-column mark (`span.icon.icon--warning.data__mark.data__flag`) |
| `.error::before` | `alert-circle.svg` | Error box |
| `.icon--info`, `.icon--info-circle` | `info-circle.svg` | Notes in the notice token and its popover, "Not checked" in what the check covers, the About Iqleb rows of the search and of Help |
| `.notice__details > summary::before` | `chevron-right.svg` | Notice Details chevron |
| `.icon--circle-check` | `circle-check.svg` | The done face of the action bar (`span.icon.icon--circle-check.bar__mark`) |
| `.icon--file-import-lg` | `file-import-lg.svg` | The 32px glyph of the start screen (`.start__icon`) |
| `.panel > .muted:only-child::before` | `loader-2.svg` | Inspecting spinner |
| `.icon--integer`, `.icon--float`, `.icon--text`, `.icon--boolean`, `.icon--timestamp`, `.icon--date`, `.icon--binary`, `.icon--nested` | `number-123`, `decimal`, `abc`, `toggle-left`, `calendar-time`, `calendar`, `binary`, `braces` | Data table column types (`TYPE_ICONS` in `src/components/table/types.ts`; `string` columns use `.icon--text`) |
| `.icon--x` | `x` | Close button in an end panel's head |
| `.icon--<glyph>` for each [glyph of the canvas](#glyphs-of-the-canvas) | `<glyph>.svg` | The control, file family or state whose component names the glyph |
| `.icon--window-minimize`, `.icon--window-maximize`, `.icon--window-restore`, `.icon--window-close` | `window-*.svg` | The top bar's window controls |

### File format

Every Tabler file is one line with:

- a 24×24 viewBox, and `width` and `height` 24
- `fill="none"`, `stroke="black"`, `stroke-width="1.5"`, round caps and joins
- only the drawing paths

The stroke color does not matter; the mask uses only alpha.

One file differs: `file-import-lg.svg` holds the paths of `file-import.svg` with `stroke-width="1.25"`, because the design canvas draws the 32px start glyph with a thinner line.

### Glyphs of the canvas

Every glyph of the design canvas that the interface draws is bundled, beside the eight column-type glyphs:

| Group | Files |
|---|---|
| Actions and tools | `settings`, `layout-sidebar`, `plus`, `search`, `help`, `terminal-2`, `history`, `adjustments`, `adjustments-horizontal`, `dots`, `copy`, `refresh`, `keyboard`, `typography` |
| Arrows and marks | `arrow-right`, `arrow-left`, `chevron-down`, `chevron-right`, `x`, `check` |
| Files and places | `device-desktop`, `file-import`, `file-upload`, `folder`, `folder-open`, `file`, `file-off`, `file-spreadsheet`, `file-text`, `file-zip`, `presentation`, `music`, `movie`, `badge-cc`, `box`, `photo` |
| States | `circle-check`, `circle-x`, `alert-triangle`, `info-circle` |

`alert-circle` and `loader-2` have no class of their own: the error box and the inspecting line draw them with a rule.

These glyphs of the canvas have no file:

- `clock` and `signature`, which nothing draws.
- `puzzle`, `building`, `lock`, `shield-check`, `shield`, `world-x` and `equal`, which belong to features outside the product boundary.

`src/styles/icons.test.ts` pins this list, the file format, a mask rule for every file and a user for every icon class ([Icon guard](csp-selectors-and-guards/guards-and-gui-smoke.md#icon-guard)).

### Window glyphs

`window-minimize`, `window-maximize`, `window-restore` and `window-close` are drawn in-house, not Tabler. Each has a 10×10 viewBox, `width` and `height` 10, and one path with a 1px stroke and square caps. Every coordinate is on a half pixel, so each stroke fills whole pixels at 10px.

### First-light files

| File in `src/assets/light/` | What it is |
|---|---|
| `mask-a.svg` | The edge band mask of the first light at rest |
| `mask-b.svg` | The edge band mask while a file is dragged over the window |
| `grain.svg` | The 180px noise tile of the first light |

Each mask is a blurred rounded-rectangle stroke on a 1008×584 viewBox, stretched to the island. The design canvas inlines the three as `data:` URIs, which the CSP refuses, so the app has them as files that `stage.css` names.

### Right to left

Under `:root[dir="rtl"]` the glyphs that mean a direction or a side get `scale: -1 1`:

- `.icon--layout-sidebar` (Conversions)
- `.icon--help` (Arabic writes its question mark the other way round)
- `.icon--arrow-right`, `.icon--arrow-left` and `.icon--chevron-right`
- the notice Details chevron, which turns `-90deg` instead of `90deg` when open, so it points down in both directions

No other icon mirrors. The type icons, the column flag and the notice icons keep their shape in Arabic.

### Forced colors

All mask wiring stays in `icons.css`, next to its `@media (forced-colors: active)` block. There, `.icon` (including the column flag and the check mark of a menu) and the notice, error, inspecting and chevron pseudo-elements get `forced-color-adjust: none` and `background-color: CanvasText`.
