# Motion, contrast and focus management

Part of [Motion and accessibility](../motion-and-accessibility.md). This page covers the motion rules, reduced motion, the WCAG AA contrast of the color tokens, the focus rings, and where focus goes when a control or a screen disappears.

## 10. Motion

| Motion | Duration and easing |
|---|---|
| Colors of buttons and fields | `--dur-1`, `--ease-std` |
| Colors of the top bar, segmented items, tabs and the rows of the lists on the left; a width handle (opacity) | 120ms (`--dur-fill`), `--ease` |
| Data table edge fades (opacity) | `--dur-1`, `--ease-std` |
| Notice Details chevron rotation | `--dur-2`, `--ease-std` |
| Chevrons of the target list and the plan line | `--dur-fade`, `--ease` |
| Knob and track of a switch | `--dur-switch`, `--ease` |
| Progress width | `--dur-3`, linear |
| Drop ring on the stage (`bar-in`) | `--dur-fill`, `--ease`, once |
| Action bar row on a new face, Adjust and the notice popover as they open (`bar-in`) | `--dur-fade`, `--ease`, once |
| First light in (`light-in`) and out (`light-out`) | `--dur-light-in` with `--ease-light`; `--dur-light-out` with `--ease`; once each |
| First light drift (`light-drift-green`, `light-drift-red`) | 24s and 28s, ease-in-out, alternating, until the light leaves |
| Stage glow seam | Follows `--p`; no transition of its own |
| Stage glow at done (`glow-bloom`) and stopped (`glow-out`) | 2100ms; `--dur-gl-out`; `--ease`, once |
| Indeterminate bar (`slide`) | 1.2s, `--ease-std`, infinite |
| Inspecting spinner (`spin`) | 1s, linear, infinite |
| Terminal island open (`term-open`) and close (`term-close`), height | `--dur-panel`, `--ease`, once each; instant under reduced motion |

The durations behind these names are in [Motion tokens](../tokens-and-typography.md#35-motion-tokens).

### Motion rules

- At most one looping animation is on screen at a time. The spinner shows only while inspecting, the indeterminate bar only while converting, and the first light only on the start screen.
- Menus, the target list, the search, tooltips, type cards, the end panel and the Conversions list appear and go without an animation.
- A control that appears where another was ignores pointer clicks for `GUARD_MS` (500 ms, `src/motion.ts`). The keyboard is never delayed ([Action bar](../components-controls-and-feedback/action-bar-and-progress.md#action-bar)).
- These effects are not allowed: particles, `backdrop-filter`, and any blur, glow or moving gradient other than the [first light](../layout-and-screens/shell-and-frame.md#first-light) and the [stage glow](../layout-and-screens/shell-and-frame.md#stage-glow).

### Reduced motion

Under `prefers-reduced-motion: reduce`, every animation and transition is switched off:

- The indeterminate fill becomes a static full-width bar at 45% opacity.
- The first light shows still.
- The action bar changes face without a fade.
- The stage glow moves in ten steps and does not bloom.

## 11. Accessibility

### Contrast

The minimum is 4.5:1 for text and 3:1 for non-text: control edges, icons, the focus ring and the progress fill. `src/styles/contrast.test.ts` resolves every pair below from the token files, in light and in dark, and checks the WCAG ratio against the minimum.

A background is one color or a stack, written top first with `/` in the test and with "over" here: the hover fill on an island is `--v8-hover` over `--v8-win`. Fills, hairlines and tinted surfaces are translucent in the canvas palette, so the test paints each stack from the opaque layer up before it measures. A translucent foreground is painted over its background the same way.

#### Canvas roles

| Foreground | Backgrounds | Min |
|---|---|---|
| `--v8-tx` | `--v8-frame`, `--v8-win`, `--v8-up2`; `--v8-fill`, `--v8-hover`, `--v8-sel`, `--v8-press`, `--v8-text-sel`, `--v8-warn-bg` and `--v8-err-bg` over `--v8-win`; `--v8-hover` and `--v8-sel` over `--v8-up2` and over `--v8-frame` | 4.5 |
| `--v8-cell` | `--v8-win`; `--v8-hover` and `--v8-sel` over it, and `--v8-fill` over each of those; `--v8-sel` over `--v8-up2` | 4.5 |
| `--v8-mut` | `--v8-frame`, `--v8-win`, `--v8-up2`; `--v8-fill` over `--v8-win`; `--v8-hover` over `--v8-win` and over `--v8-up2`; `--v8-err-bg` over `--v8-win` | 4.5 |
| `--v8-faint` | `--v8-win` only | 4.5 |
| `--v8-ok`, `--v8-warn`, `--v8-err` | `--v8-win`, `--v8-up2`, `--v8-hover` over `--v8-win`; `--v8-warn` and `--v8-err` also on their own tinted surface, `--v8-warn` there over `--v8-sel` too | 4.5 |
| `--v8-on-pri` | `--v8-pri`, `--v8-pri-hover` | 4.5 |
| `--v8-tip-tx` | `--v8-tip` | 4.5 |
| `--v8-on-close` | `--v8-close` | 4.5 |
| `--v8-t-tx`, `--v8-t-mut` | `--v8-t-bg`, `--v8-t-hover` over it | 4.5 |
| `--v8-t-dim`, `--v8-t-warn`, `--v8-t-err` | `--v8-t-bg` | 4.5 |
| `--v8-icon-dim`, `--v8-warn-mark`, `--v8-sw-on` | `--v8-win`; `--v8-warn-mark` also on `--v8-frame` and on `--v8-warn-bg` over `--v8-win` and over `--v8-sel` | 3 |
| `--v8-ctl` | `--v8-win`, `--v8-up2` | 3 |
| `--v8-ctl-f` | `--v8-frame` | 3 |
| `--v8-focus` | `--v8-frame`, `--v8-win`, `--v8-up2`; `--v8-hover`, `--v8-sel` and `--v8-err-bg` over `--v8-win` | 3 |
| `--v8-ok` as the progress line | `--v8-track` and `--v8-line` over `--v8-win` | 3 |
| `--v8-t-link-line`, the underline of a link in the terminal | `--v8-t-bg` | 3 |
| `--v8-tx` at the opacity `frame.css` gives it, a width handle's bar | `--v8-frame` | 3 |
| `--v8-line`, `--v8-btn-edge` | `--v8-win`, `--v8-up2` | 1.2 |
| `--v8-t-line` | `--v8-t-bg` | 1.2 |
| `--v8-up2` over the scrim | `--v8-scrim` over `--v8-win` | 1.2 |

The last three rows only separate surfaces and carry no meaning, so the test asks no more than that they can still be seen.

`--v8-faint` and `--v8-ctl` are tuned for an island. The canvas keeps faint text off hover and floating surfaces, and gives a field on the frame its own edge, `--v8-ctl-f`.

#### Earlier names

The stylesheets also use these names:

| Foreground | Backgrounds | Min |
|---|---|---|
| `--text`, `--text-secondary`, `--text-tertiary`, `--text-accent` | `--canvas`, `--raised`, `--fill-hover` over each | 4.5 |
| `--text` | `--fill-selected` and `--selection-bg` over `--canvas` | 4.5 |
| `--text`, `--text-secondary`, `--danger-text` | `--danger-surface` over `--canvas` | 4.5 |
| `--action-text` | `--action-bg`, `--action-bg-hover`, `--action-bg-pressed` | 4.5 |
| `--warning-text`, `--danger-text` | `--canvas`, `--raised`, `--fill-hover` over `--canvas` | 4.5 |
| `--tooltip-fg` | `--tooltip-bg` | 4.5 |
| `--border-control` | `--canvas`, `--raised` | 3 |
| `--focus-ring` | `--canvas`, `--raised`; `--fill-hover`, `--fill-selected` and `--danger-surface` over `--canvas` | 3 |
| `--progress-fill` | `--border` over `--canvas` (the track), `--canvas` | 3 |

#### Muted text on a darker fill

In dark, `--v8-mut` falls to 4.43:1 on the selected fill and to 4.19:1 on a chip over the hover fill. Text that is muted at rest therefore takes `--v8-cell` in these places:

- An open plan line.
- The "+N" of a hovered or open notice token.
- The target and the quiet notes of a current row in the two lists on the left.
- The hint of the marked line in the search.
- "Beta" in the chosen target.
- A page mark, caption or row number that the outline marks on the stage.
- "Clear selection" in the plan's selected-files bar.
- A key cap in a hovered or open row of the Keyboard page.

`contrast.test.ts` and `rules.test.ts` name each rule.

#### Colors outside the minimums

These colors are deliberately not held to 4.5:1 or 3:1 as a foreground, because they are decorative or paired with text that carries the meaning:

| Color | Why it is allowed |
|---|---|
| `--border`, `--border-strong` (`--v8-line`, `--v8-btn-edge`) | Decorative edges: dividers, the rule under a table's header, the line beside a page label, a quotation's bar and a sheet of paper. Their words carry the meaning. One control has no other edge: Convert while it cannot be pressed, and a control that cannot be used needs no contrast. The test asks only for 1.2:1 |
| `--action-bg` as the primary button's edge on `--canvas` | The button's label, `--action-text` on `--action-bg`, is tested |
| `--danger-border` | A `color-mix()` edge on the error box; the icon and title carry the meaning |
| The first light and the stage glow (`--v8-fl-*`, `--v8-gl-*`) | Gradients behind or under the stage that carry no text; the light is halved under `prefers-contrast: more`, and both are switched off in forced colors |

#### More contrast

Under `prefers-contrast: more`:

- `tokens.css` gives muted and faint text the cell color, and the terminal's two muted roles `#CCCCCC`, so all of them reach 7:1 on their island in both themes. The rule is `:root:root`, which outweighs both dark blocks.
- `stage.css` halves the first light and draws the drag ring as a solid 2px line.

#### What else the contrast test checks

- Focus in the terminal, the width handles, more contrast, key caps, and the text on a selected fill.
- Its own compositing.
- Two made-up pairs that must stay below their minimum: `#767676` text on white under a half-black veil, which passes if the veil is not composited, and a `#A6A6A6` edge on `#808080`. A checker that stopped measuring or stopped compositing fails here.
- Completeness. The last test fails when a `--v8-*` name in `:root` of `tokens.css`, or one of the eleven earlier text, edge, ring and fill names, appears in no pair, as a foreground or as a layer of a background. Exempt are the names of what is no surface, text or edge color (`PAINT`): the two font stacks, the shadows, and the paint of the first light and the stage glow.
- More than 100 `:root` declarations, so a parsing failure cannot pass silently.

A tested value must be `#RRGGBB` or `rgba(r, g, b, a)`; `color-mix()` is not allowed for a tested token.

### Focus

Focus moves by itself only when the control that had it is gone or can no longer hold it. The explicit moves, such as opening a panel, are listed under [Panels, search and the error box](#panels-search-and-the-error-box). Focus that survives a change of screen, for example in a text setting in Inspect, stays where it is.

#### Focus ring

Every focusable element shows the 2px `--focus-ring` outline on `:focus-visible`, 2px outside the element (`--focus-offset`). Some elements draw it elsewhere, because something would cut or cover it there:

| Where | Ring | Reason |
|---|---|---|
| The data table's column headers, their buttons and truncated values; the target sentence under a table; the marked choice of the Convert to list; a cut text on the action bar; the rows of the Conversions list and of the outline; the terminal's log and the links in it; everything in the status line, which ends with the window | Inset | Something would cut it outside |
| The body of a panel whose tab is only text: the scrolling `.endpanel__body`, for the Help text and the third-party notices inside it too | Inset, drawn by the body | No side of it scrolls away or is cut |
| The scroll region of a data table, a fact list and the PDF tables | Around its frame, outside the box (`.data__frame:has(> .data__scroll:focus-visible)`) | Sticky cells and edge fades would cover a ring drawn inside |
| The slide map | Inside | Its slides are not positioned, so none of them covers it |

The pages on paper would cover a ring drawn inside, so `.paperpages` keeps the usual ring outside its box, as a text does. It also has a `scroll-margin-block-end`: the browser brings a region that gets the focus into view without its sideways scrollbar, and in a short window the action bar would then cover the lower side of the ring.

The terminal stays dark in both themes, so `.term` sets `--focus-ring` to `--v8-t-tx`. The log's ring sits 2px inside the island, because that light ring would merge with the light frame at the island's edge.

#### When the screen changes

`usePhaseFocus(phaseScreen(phase), workspace)` runs when the screen changes. It also runs when another row of the Conversions list comes on screen in the same phase, for example with Alt+Up or Alt+Down from one open file to the next, so a control that only the first file had hands focus on.

It acts only when focus was lost: the active element is `body`, missing, or detached from the document. It never moves focus on first render.

It focuses the first of these that exists, and adds `tabindex="-1"` to an element that is not natively focusable. The first is in the panel; the others are looked up in `main.app`:

1. The same setting in the panel on screen, when the lost control was a setting in Inspect. An unread file and a readable one each draw their own Inspect, so without this the first encoding that reads would take the focus out of the list of encodings.
2. `[data-focus="done"]`: Show in folder; on a finished plan, Convert the rest after a stop, Try the failed files again after a failure, or else Convert another; on a finished fan-out run, Convert another.
3. `[data-focus="progress"]`: Cancel.
4. `[data-unread] .filename`: an unread file, so that Enter does not dismiss its failure.
5. `[data-focus="file"]`: Convert, or the list of targets while none is chosen. On the failed face it is Try again, or the button to choose a folder or Dismiss when trying again is not offered.
6. `.filename`.
7. `[data-focus="start"]`: Open files.

The change into `inspecting` is different. There the hook acts only when the keyboard started the read, and after the setting it looks only for `[data-focus="reading"]`: Cancel, or the line that says an unread file is being read again. A pointer-led read, a drop and the re-read of an open file leave focus alone.

`phaseScreen` (`src/state.ts`) says what counts as a screen:

| Phase | Screen |
|---|---|
| Most phases | The phase name |
| A plan | The phase name, `started` and `finished` |
| Sheets and frames | The phase name and `finished`, so a fan-out run that finishes moves focus from its unmounted Cancel to Convert another |
| A past conversion | The phase name and the entry's id |

A refused file replaces the start screen while the phase stays `idle`, so `usePhaseFocus` does not act. `RefusalBlock` focuses its own button, Choose another file, when it appears or shows another file, under the same guard: only when the active element is `body`, missing or detached. It follows the quiet-focus rule below, with its own record of the last input.

#### When a control disappears

`useLostFocus` (`src/hooks/useLostFocus.ts`) catches every other lost control, for every region of the frame. It remembers which control holds focus and where focus belongs when that control goes.

- After a render it acts only when the control can no longer hold focus and nothing else holds focus. `reachable` in `src/regions.ts` decides the first part: the control is gone, not drawn, or inert under an island.
- It runs after `usePhaseFocus` and gives focus through it, so the quiet-focus rule is the same.
- The last places of a control of the stage are the buttons marked `file`, `done` and `progress`: Convert on a ready file or plan, Show in folder after a conversion, and Cancel while one runs. So a choice or a Dismiss that removes its own control leaves the focus there.
- When none of the control's places is on screen and an island covers the stage, focus goes to the first control of that island, which in the Conversions list is the current row.

The places are in the [hand-off table](semantics-and-keyboard.md#announcements-and-focus-hand-offs). A new hand-off is a line in `homeOf`, not another hook.

Close, Escape and the other explicit hand-offs of `AppShell` go through its `handOff(close, target)`, which keeps the hook out until the target has focus, so focus moves once.

#### Quiet focus

Focus that Iqleb moves after a pointer action shows no ring. `usePhaseFocus` listens for `pointerdown` and `keydown` on `document` (capture phase) to know which one came last; before any input it counts as a pointer.

- When a pointer action led to the change, the focus target gets `data-quiet-focus`. `base.css` removes the outline from `[data-quiet-focus]:focus-visible`, and the control's tooltip stays shut too.
- The attribute goes when any key is pressed, which brings the ring back on the same element, or when focus leaves it.
- A change led by the keyboard shows the ring at once.
- The search gives focus back by the same rule when it closes, and a page of the end panel (`PanelPage`) gives focus to its first control by it.
- When the clipboard refuses, `copyText` copies from a hidden field and gives focus back with the attribute set only for that moment: the ring stays, and the button's tooltip does not open over the message that follows.

#### Controls that cannot be used

A control never disables itself while it holds focus. Cancel on a single conversion and on a plan use `aria-disabled="true"` and ignore the click, and so do Reset all shortcuts and the shortcut editor's Turn off and Reset.

#### Panels, search and the error box

- An end panel moves focus into itself when it opens, and back to its top bar button (the gear or Help) on Esc, Close or its shortcut. A page moves focus to its first control, and Back to the row it came from ([End panel](../components-dialogs-and-menus/start-settings-and-help.md#end-panel)).
- The search keeps focus in its field while it is open and gives it back to the control that had it when it closes ([Search](../components-dialogs-and-menus/inspect-search-and-menus.md#search)).
- About, opened from the version in the status line, gives focus back to the version.
- Dismiss on the error box moves focus before the box unmounts, to the first of these that exists:

  1. `[data-focus="start"]`: Open files on the start screen.
  2. `[data-focus="file"]`: Convert when a file is ready.
  3. `[data-focus="done"]`: Show in folder after a conversion, the plan's or fan-out run's main button once it has finished, as in [the list above](#when-the-screen-changes).
  4. An enabled `.panel .primary`.
  5. An enabled `.panel button`.

#### Focus tests

- `contrast.test.ts` holds the terminal's ring to 3:1 on `--v8-t-bg` and on a hovered link.
- gui-smoke checks that no ring in the terminal or on a failed file's fix is cut.
- gui-smoke "focus-ring" reads the pixels of all four sides of the ring around a data table, a fact list, the PDF tables, a text, the slide map and the pages on paper, scrolled and not, in Light and Dark.
- gui-smoke checks Dismiss on the error box in the idle case.
