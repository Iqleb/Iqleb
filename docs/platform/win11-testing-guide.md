# Windows 11 context menu — manual testing guide

This guide tests the
[Windows 11 context menu](windows-context-menu/5-windows-11-architecture-iexplorercommand--sparse-msix.md),
built on `IExplorerCommand` and a sparse MSIX package, on real Windows 11
hardware. It covers environment setup, build and packaging, registration,
functional checks and rollback. Install, uninstall and upgrade have
[their own guide](win11-lifecycle-testing.md).

Run this guide again after a change to `iqleb-shell-ext`, `src-tauri/src/shell/`,
the generation of the sparse-package manifest, or the register and unregister
scripts; see
[Re-testing after a code change](win11-testing-guide/08-part-6--functional-testing.md#re-testing-after-a-code-change).

## Last validation

| Date | What was checked |
|---|---|
| 2026-10-31 | Package registration and COM menu answers for all 155 `ItemType` entries of that build, and a sample of conversions |
| 2026-07-19 | The visual checks of Part 6 |

The records are in Part 6:

- [Validation record](win11-testing-guide/08-part-6--functional-testing.md#validation-record)
- [Compressed-input validation](win11-testing-guide/08-part-6--functional-testing.md#compressed-input-validation)
- [Linker-warning validation](win11-testing-guide/08-part-6--functional-testing.md#linker-warning-validation)

## Sections

- [Scope](win11-testing-guide/01-scope.md)
- [Before you start: create a System Restore Point](win11-testing-guide/02-before-you-start-create-a-system-restore-point.md)
- [Part 1 — Prerequisites (one-time)](win11-testing-guide/03-part-1--prerequisites-one-time.md)
- [Part 2 — Get the code](win11-testing-guide/04-part-2--get-the-code.md)
- [Part 3 — Create a local test certificate (one-time)](win11-testing-guide/05-part-3--create-a-local-test-certificate-one-time.md)
- [Part 4 — Build and package](win11-testing-guide/06-part-4--build-and-package.md)
- [Part 5 — Register the context menu](win11-testing-guide/07-part-5--register-the-context-menu.md)
- [Part 6 — Functional testing](win11-testing-guide/08-part-6--functional-testing.md), with the desktop app's [stage header menus](win11-testing-guide/08-part-6--functional-testing.md#stage-header-menus) and [table splitting](win11-testing-guide/08-part-6--functional-testing.md#splitting-a-table-for-excel)
- [Roll back](win11-testing-guide/09-roll-back.md)
- [Troubleshooting](win11-testing-guide/10-troubleshooting.md)
- [Reporting a failure](win11-testing-guide/11-reporting-a-failure.md)
