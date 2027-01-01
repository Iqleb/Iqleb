# Accessibility matrix, resize, scale and contrast

Part of [Motion and accessibility](../motion-and-accessibility.md). What
`gui-smoke` measures on every screen, which scenario each check decides, and
what still needs a person.

## Accessibility matrix

`shot("<name>")` marks a screen state in `scripts/gui-smoke.mjs`. After its pictures, if any are asked for, it calls `matrix.visit(name)` from `scripts/gui-smoke-matrix.mjs`. A visit works on the running app:

- It changes the language, the window size, the theme and the contrast, measures in the page, and puts everything back: language, theme, focus, scroll positions and the size of the window.
- Every visit runs with `prefers-reduced-motion: reduce`.
- A theme chosen in Settings is set aside for the visit, so the dark pass is dark on every screen.
- Nothing is loaded again, so a state is measured as the scenario left it.
- The language is changed with the same function the Appearance page calls.
- Names and roles are the ones the browser computes (`computedName` and `computedRole`), not the attributes in the markup.

The run ends with the time the matrix took and one line for each check, with the number of screens it measured. A check that met no screen, or not every screen the table names for it, fails. A failing check lists every different failure as state, size, language, element and what is wrong. The four languages in the table are English, Arabic, Spanish and French. The three sizes are 560 x 480, 1024 x 640 and 1280 x 800.

| Check | What it decides | Where |
| --- | --- | --- |
| A11Y-1 | Every text and control lies inside a landmark, and the hidden heading "Iqleb" inside `main`. Dialogs and live regions need no landmark | English and Arabic, three sizes in light, 1280 x 800 in dark |
| A11Y-2 | Every control has a name, and the name of a button, tab, menu item, option or switch [holds the words it shows](semantics-and-keyboard.md#semantics-and-live-regions). No two controls of one screen share a role and a name, unless they are rows of one list. In English, each control and each other Tab stop has a row in the [accessibility table](../accessibility-table.md) with the same name, role and keyboard use, and is not smaller than the row says | As A11Y-1 |
| A11Y-3 | One heading of level 1, and no level skipped | As A11Y-1 |
| A11Y-4 | The browser's accessibility tree reads `main`, then the heading "Iqleb", then the screen's own heading of level 2 | `idle` and `ready-table` |
| A11Y-5 | Tab, pressed as a real key, reaches every enabled control once and comes back, or stays on the only one, as in the search; no `tabindex` is above 0; no box is a Tab stop only because it scrolls; F6 visits the regions in order; the dark theme has the same Tab stops | English and Arabic, 560 x 480 and 1280 x 800, unless a menu or list is open |
| A11Y-6 | Enter opens each popover, menu, list, page and panel, and Escape gives focus back to the control that opened it | A scenario of its own, in English and Arabic |
| SIZE-1 | The document does not scroll sideways, and no control leaves the window | Four languages, three sizes |
| SIZE-2 | No text is cut without an ellipsis, and each shortened text is whole in a tooltip. The time a folder run took is not cut but [left out whole](../components-controls-and-feedback/controls-and-notices.md#what-gives-way-in-the-bar), and does not count | As SIZE-1 |
| SIZE-3 | The action bar keeps its buttons whole, and Convert is fully visible; the words beside them give way | As SIZE-1 |
| SIZE-4 | The list, the panel, the start screen and the terminal give way as the window narrows (below) | As SIZE-1 |
| SIZE-5 | At 320 px the page is one column: nothing overlaps, scrolls sideways or leaves the window, and the text of a failure is at least 12 characters wide | `idle`, `ready-table`, `stopped`, `failed`, `error` and `settings`, four languages |
| SCALE-1 | At a device scale of 1.25, 1.5 and 2 the islands, the 8 px gaps, the hairlines and the window glyphs measure the same CSS size as at 1, and nothing moves by more than 1 px. The gaps of the maximized window are not measured | `idle`, `returning-list-open`, `ready-table`, `done`, `settings` and `maximized`, 1024 x 640, English |
| SCALE-2 | With the text spacing of WCAG 1.4.12 nothing overlaps and no control is cut | `idle`, `ready-table`, `converting`, `done` and `failed`, four languages |
| CONTRAST-1 | With forced colors no shadow or picture is the only edge of anything, icons are `CanvasText`, progress is `Highlight`, the drag ring is a `Highlight` outline, the first light and the glow are off, and each selected, pressed or checked control still shows it | Every state, 1024 x 640, English |
| CONTRAST-2 | With more contrast the first light is at half opacity, the drag ring is a solid 2 px line, and muted text reaches 7:1 on an island | Every state, 1024 x 640, English, both themes |

### How the checks measure

- A11Y-5 records the order of F6 from the first F6 key down that the page gets, not from the end of the Tab walk. Chromium gives the focus back to the page asynchronously after Tab has passed the last control, and a late focus on the top bar before the first press would otherwise be counted as the first region. A failure says where the focus was at that first press.
- SIZE-2 does not look in a tooltip for words that only a screen reader hears. A tooltip follows its text one frame later, so SIZE-2 looks a second time once the page has come to rest.
- SIZE-5 and SCALE-2 measure a bar that sticks to the edge of the stage in its own place and against what is in view, because the page scrolls behind it.

### Screens without a picture

A screen that needs no picture is visited too:

- The scenario of A11Y-6 calls `matrix.visit`, in English, on the popovers, menus and pages it opens that no picture covers.
- After that it visits the open terminal, a maximized window and a file that is still being read.
- Then come the fourteen screens that show the controls no other screen shows, such as a folder's switches, the menu of every column and the settings of a drawing.

Three kinds of state are easy to forget, so each has its screens:

| State | Screens |
| --- | --- |
| A disabled control | Lossless in `image-settings`, Reset in `settings-keyboard` |
| A panel that is in the page but hidden or `inert` | The list and the outline behind an open panel, the stage under `about` at 560px |
| An open popover, menu, list or search | `ready-notices`, `adjust`, `more-menu`, `target-list`, `search` |

### Adding a screen or a control

- A new `shot()` is measured without further work.
- A new control, or a text that takes the focus while it is cut, needs a row in
  the [accessibility table](../accessibility-table.md), or A11Y-2 fails with the
  screen and the role it looked for. A text has the role "text".
- A box that scrolls and holds no control needs a `tabindex`, because a browser
  makes it a Tab stop of its own accord and A11Y-5 refuses that: `0` and a name
  when the arrow keys are to scroll it, else `-1`.
- A new popover or page needs one `opensAndCloses` line in the scenario of
  A11Y-6.

## Resize, scale and contrast scenarios

Iqleb has no zoom of its own, and the keys a browser would zoom with do
nothing. Larger text and controls come from the display scale of the system.

| Scenario | Decided by | What a person still checks |
| --- | --- | --- |
| The window is dragged from 1280 to 560 px wide | SIZE-1, SIZE-2, SIZE-3 | None |
| 560 px: the end panel lies over the stage, and the list does not open by itself | SIZE-4 | None |
| 1024 px: the end panel is beside the stage, and the list gives way to it | SIZE-4 | None |
| 1280 px: the list and the end panel are both beside the stage | SIZE-4 | None |
| 480 px high: the start screen scrolls and is not cut, and an open terminal leaves the action bar whole | SIZE-4 | None |
| 320 CSS px, as at 400 percent on a 1280 px screen | SIZE-5 and the `file-name-buttons` and `error-width` checks | None: the window itself cannot be this narrow |
| Display scale of 125, 150 or 200 percent | SCALE-1, by the device scale factor | Windows at 100, 150 and 200 percent and Linux at 200 percent, on seven screens: the window buttons, the resize edges and sharp hairlines belong to the system |
| Moving the window between two screens with different scales | None | Windows, once: nothing jumps, and an open popover stays at its button |
| A person widens letter, word and line spacing | SCALE-2 | None |
| A Windows contrast theme | CONTRAST-1, with the browser's own forced colors | Night sky and Desert, on seven screens: only the real theme has the colors a person chose |
| High contrast on Linux | None: WebKitGTK does not tell the page | GNOME High Contrast on seven screens, or "not exercised" with the reason |
| The system asks for more contrast | CONTRAST-2, and the more-contrast tests in `src/styles/contrast.test.ts` | None |
| The whole conversion by keyboard with a screen reader | A11Y-1 to A11Y-6 | One conversion with Narrator and one with Orca |

The seven screens are the start screen, a table that is ready, a running
conversion, the done and failed faces, Settings, and Inspect.

Scale and contrast are measured, not photographed. Pictures are taken only when
`GUI_SMOKE_SCREENSHOTS` is set, and only at a scale of 1
([screenshot mode](../review-and-maintenance.md#17-visual-review-screenshot-mode)).
