# Desktop app rules

These rules extend the root `AGENTS.md` for `src-tauri/**`.

Review changes to `shell-ext/` (COM, alongside related registry/process
`unsafe` in the Windows modules), the sparse-package manifest generation in
`../xtask`, and anything behind `#[cfg(windows)]` by hand and record what you
tested; do not imply automated coverage of OS-level surfaces that no check
exercised.

`gui-smoke` (`pnpm build && pnpm gui-smoke`) stubs the Tauri host, so it
cannot reach the OS-level surfaces: the native file dialog, real
drag-and-drop, or Explorer context-menu registration. Those need a manual
pass on real Windows 11 hardware — see
[docs/platform/win11-testing-guide.md](../docs/platform/win11-testing-guide.md) for the
functional checklist and
[docs/platform/win11-lifecycle-testing.md](../docs/platform/win11-lifecycle-testing.md) for
install/upgrade/uninstall. Say in the PR which of these you actually ran, not
just which you could have.

The real-app harness (`pnpm e2e --exe <built exe> --cli <built cli>`, see
[docs/engineering/real-app-tests.md](../docs/engineering/real-app-tests.md))
starts the built `iqleb-app.exe` on Windows and drives its real window over
CDP: launch and `app_info`, a CSV conversion compared byte for byte with the
CLI, an engine refusal, Stop, settings kept across a relaunch, the window
controls, every interface language and no network traffic. Run it as PR evidence
for a change here, on an exe built with `--features iqleb/custom-protocol`;
it does not reach the native Open and folder dialogs, a real drag from
Explorer, the Explorer context menu or Windows toasts, which stay manual.

Commands live in `src-tauri/src/commands/`, with `settings.rs`, `window.rs`,
`inputs.rs`, `known_outputs.rs`, and `error.rs` in `src-tauri/src/`. Touch the
specific module your change needs rather than routing everything through
`lib.rs`. `shell_common/` keeps the shared argv parsing, parallel mapping,
notification, and reporting concerns in adjacent modules; the test-only code
for `inputs`, `commands/options`, and `shell_common/report` lives in their
adjacent `tests.rs` and `*_tests.rs` submodules to keep the source modules
within the ~300-line guidance.

AppX refuses a same-identity, different-content package with `0x80073CFB`
rather than treating it as an update, so `register-context-menu` unregisters
the old package and retries by itself. If the error still appears, the retry
failed too: unregister by hand, then register again
([Re-testing after a code change](../docs/platform/win11-testing-guide/08-part-6--functional-testing.md#re-testing-after-a-code-change),
[Troubleshooting](../docs/platform/win11-testing-guide/10-troubleshooting.md)).

`iqleb-app.exe` is a windowed-subsystem binary, so drive it with
`Start-Process -Wait -PassThru`, never a bare `& $exe`, or a real failure
surfaces as a blank exit code.
