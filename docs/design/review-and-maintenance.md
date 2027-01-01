# Visual review, window frame and known gaps

This page says how to take and compare screenshots of the desktop app, why the app draws its own window frame, and what has not been tested. It is part of the [desktop design system](../../DESIGN.md).

## 17. Visual review: screenshot mode

Screenshot mode is part of gui-smoke. Set `GUI_SMOKE_SCREENSHOTS` to a directory and run it against a fresh build:

```sh
pnpm build
GUI_SMOKE_SCREENSHOTS=target/shots pnpm gui-smoke
```

In PowerShell:

```powershell
pnpm build
$env:GUI_SMOKE_SCREENSHOTS = "target/shots"
pnpm gui-smoke
```

gui-smoke needs a Chromium browser. On Windows, and wherever it finds none, set `$CHROME` to one ([how it looks for a browser](../../CONTRIBUTING.md#frontend-and-fuzzing-build)). Without a browser it prints that it is skipping, takes no pictures and still exits with 0, unless `$CI` is set.

The directory is created if missing. Without the variable, gui-smoke takes no screenshots. The [accessibility matrix](motion-and-accessibility/resize-scale-and-contrast.md#accessibility-matrix) runs on every state either way.

### What is captured

- A state is captured at 560×480, 1024×640 and 1280×800 unless its call names other sizes, in light and in dark, with `prefers-reduced-motion: reduce` emulated and a 200ms settle. That is six PNGs for a state at the three usual sizes.
- A `shot("<name>", sizes)` call captures only the sizes it names, which can be fewer or others, such as 320×1300 for `plan-failed-narrow`. `bar-beside-settings`, taken with the Settings panel open, has two calls, one for the usual sizes and one for 640×400, so it writes eight PNGs.
- One run wrote 1,578 PNGs for 273 states (counted 2026-12-23).
- The states are the `shot("<name>")` calls in `scripts/gui-smoke.mjs`. `SHOT_STATES` in `scripts/gui-smoke-shots.mjs` lists them in call order, and [section 8](layout-and-screens/workspace-stage-and-screens.md#8-screens) says what each one shows.
- Files are named `<state>-<width>x<height>-<scheme>.png`, for example `ready-tabular-1280x800-dark.png`.

### Using the images

By default the images are for review only. None are committed, so attach before and after sets to the PR.

[The contact sheet](contact-sheet.md) puts each image beside the artboard it was built from. Only a maintainer can make it, because the design canvas is not public.

### Comparing against a baseline

Compare mode is opt-in and local. Capture a baseline set on a tree you trust, then compare later runs on the same machine:

```sh
pnpm build
GUI_SMOKE_BASELINE=target/shots-baseline GUI_SMOKE_UPDATE_BASELINE=1 pnpm gui-smoke
GUI_SMOKE_BASELINE=target/shots-baseline pnpm gui-smoke
```

In PowerShell, set `$env:GUI_SMOKE_BASELINE` and `$env:GUI_SMOKE_UPDATE_BASELINE` first, and `Remove-Item Env:GUI_SMOKE_UPDATE_BASELINE` before comparing.

| Variable | Default | Effect |
|---|---|---|
| `GUI_SMOKE_BASELINE=<dir>` | not set | Compares each capture with `<dir>/<state>-<width>x<height>-<scheme>.png`. It works with or without `GUI_SMOKE_SCREENSHOTS` |
| `GUI_SMOKE_UPDATE_BASELINE=1` | not set | With `GUI_SMOKE_BASELINE`, writes the captures into the baseline directory instead of comparing |
| `GUI_SMOKE_DIFF_TOLERANCE` | 8, out of 255 | A pixel changed when any RGBA channel differs by more than this |
| `GUI_SMOKE_DIFF_MAX_RATIO` | 0.002, that is 0.2% | A capture fails when the changed share exceeds this |
| `GUI_SMOKE_DIFFS` | `target/shots-diff` | Each failed capture gets `<name>.diff.png` there: changed pixels in red over a dimmed copy of the capture. Attach the diffs to the PR |

- A size mismatch fails.
- A missing baseline file is reported as a failure, never skipped. Add missing files with one `GUI_SMOKE_UPDATE_BASELINE=1` run.
- Every failure is listed after the check summary, and gui-smoke exits non-zero. Without `GUI_SMOKE_BASELINE` the exit code is unchanged.
- The decoder in `scripts/png-diff.mjs` reads 8-bit RGB and RGBA PNGs, which is what Chromium writes. Interlaced or other formats fail with an error.

Baselines are not committed. Font rasterization differs across machines and operating systems, so a committed set would fail everywhere except where it was made. A per-machine tolerance loose enough to hide that would also hide real drift. Regenerate the baseline on the machine that compares.

## Custom window frame

On Windows and Linux the app has no system title bar (`"decorations": false`). It draws Minimize, Maximize or Restore and Close itself, and the window is dragged from the top bar ([The window frame](layout-and-screens/shell-and-frame.md#the-window-frame)). macOS keeps its system title bar.

The reason is the top bar, which holds New conversion, Help and Settings. A system title bar above it would stack two bars and could not follow the app's theme.

### Permissions of the frame

`src-tauri/capabilities/default.json` grants these permissions for the frame, each used by one control. `src-tauri/tests/capabilities.rs` pins them:

| Permission | Used by |
|---|---|
| `core:window:allow-start-dragging` | Dragging the window from the top bar |
| `core:window:allow-minimize` | Minimize |
| `core:window:allow-toggle-maximize` | Maximize and Restore |
| `core:window:allow-close` | Close |
| `core:window:allow-set-title` | The window title in the taskbar and Alt+Tab |

- Reading the maximized state and the double-click toggle on the drag region need no line of their own: `core:window:default` already grants `allow-is-maximized` and `allow-internal-toggle-maximize`.
- Two more window permissions are granted: `core:window:allow-set-theme` for the theme setting and `core:window:allow-set-background-color` for the [color behind the page on Linux](layout-and-screens/shell-and-frame.md#the-window-frame).
- No other window permission is granted: no resize, position, fullscreen, always-on-top or create.

What these permissions allow: script running in the web view could minimize, maximize, close, retitle, repaint or start a drag of Iqleb's own window, and switch it between light and dark. They give it no access to files, other windows, processes or the network.

### What is lost

Without the system title bar on Windows and Linux, these are missing:

- The Windows 11 snap-layout flyout on hovering Maximize. Win+Z and Win+arrow snapping should still work.
- The system menu on a right click of the title bar and from its icon. Alt+Space should still open it.
- The system's own caption buttons. Their look, their high-contrast drawing and their names in the user's Windows language come from the app.
- On Linux, the desktop's own decorations, including any buttons a desktop adds (always on top, shade) and its button order.
- The title text in the bar itself. The taskbar and Alt+Tab still show it.

### Not yet exercised

These checks of the frame on a built app have no recorded result, so what the list above expects of Win+Z, Win+arrow and Alt+Space is not confirmed. Run them before a release:

- Win+Z and Win+arrow snapping on Windows 11
- Alt+Space
- Listening to Narrator on the three buttons
- The resize borders of an undecorated window
- A second monitor
- GNOME and KDE on Linux

The [acceptance record](../platform/desktop-v8-acceptance.md) says what was tried in the packaged app.

### When to bring the system title bar back

Reconsider the custom frame in either of these cases:

- Tauri ships a Windows title-bar overlay that keeps the system caption buttons over app-drawn content.
- A check on a built app finds a resize, snap or assistive-technology defect that cannot be fixed in the app.

## 18. Known gaps in testing

- Some checks need a person or a device before a release: a file dragged out of the file manager on Windows, a screen reader by ear, 200% scaling on Windows and two screens with different scaling. [What was not tried](../platform/desktop-v8-acceptance.md#what-was-not-tried) lists them.
