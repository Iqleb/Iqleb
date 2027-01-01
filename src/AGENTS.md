# Frontend rules

These rules extend the root `AGENTS.md` for `src/**`.

Two guards keep `src/formats.generated.ts` current: xtask's
`generated_frontend_formats_are_up_to_date` test (inside
`cargo test --workspace`) and the fast preflight profile's `frontend-formats`
step. Never hand-keep a copy of the format matrix in `App.tsx`.

`App.tsx` remains the shared UI entry point. Use `gh issue list` and
`gh issue view <num> --comments` to check current ownership and dependencies,
then follow the
[hot-file rules](../docs/architecture/concurrency-and-hot-files.md).
Coordinate overlapping edits and keep each required hunk small. The
[product boundaries](../docs/architecture/product-boundaries.md) apply to
frontend features as well as the engine.

Before changing how the UI looks, read [`DESIGN.md`](../DESIGN.md). Style
components only with the semantic tokens in `src/styles/tokens.css`; color
literals and `var(--iq-*)` belong in the two token files, and
`src/styles/design-system.test.ts` and `contrast.test.ts` fail otherwise.
DESIGN.md lists the class names and roles that tests depend on, and has a
recipe for each common change (color, icon, logo, string, screen, font). For
visual review, set `GUI_SMOKE_SCREENSHOTS=<dir>` when running `pnpm gui-smoke`
and attach the before and after images to the PR. To compare against a local
baseline, set `GUI_SMOKE_BASELINE=<dir>` (`GUI_SMOKE_UPDATE_BASELINE=1` creates
it); see DESIGN.md section 17.

A new `shot()` state in `scripts/gui-smoke.mjs` needs its name in
`scripts/gui-smoke-shots.mjs` and in the table of
[section 8](../docs/design/layout-and-screens/workspace-stage-and-screens.md#8-screens),
both at the place where it is captured, and a row in
[the contact sheet](../docs/design/contact-sheet.md#mapping).
`src/docs.designCurrent.test.ts` and `scripts/contact-sheet.test.mjs` fail
otherwise; the first also fails when a design page names a file, a class or a
part that is gone.

Before claiming a frontend change works: `pnpm typecheck` proves the types
line up but never runs the app. `pnpm build && pnpm gui-smoke` actually drives
the built UI in headless Chromium with the Tauri host stubbed — run it, don't
assume typecheck was enough. On Windows `gui-smoke` needs
`$CHROME` set (see `CONTRIBUTING.md`). When it finds no browser it prints
`no Chromium found` and exits 0 without testing anything, or exits 1 when `$CI`
is set. Repository harnesses may load the
`.claude/settings.json` environment, but `cargo xtask preflight` simply
inherits the current process environment and does not parse that file; a raw
`pnpm gui-smoke` outside a configured harness therefore needs `$CHROME` set
explicitly.

Read and write interface strings with `node scripts/locales.mjs get <key>`,
`set` and `missing` instead of opening the files under `src/locales/`. The
layout and how to add a string or a language are in
[Locale files](../docs/design/rtl-and-i18n.md#12-rtl-and-i18n).
