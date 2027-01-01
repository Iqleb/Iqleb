# Why this guide exists

The Windows 10 registry verbs, the Windows 11 flyout and the `ItemType` blocks
of `AppxManifest` all render from `iqleb_formats::INPUT_EXTENSIONS`, so an image
extension reaches them without any Windows code of its own. That reasoning is
not evidence that Explorer draws the menu, and no automated check supplies it:

- Nothing in CI registers the package or checks what Explorer draws; see the
  [current Actions status](../../ci.md#current-actions-status).
- `scripts/windows/installer-lifecycle.ps1` checks registration only when
  someone runs it.
- `src-tauri/shell-ext/tests/probe.rs` covers only the handler, in process.
- `gui-smoke` stubs the Tauri host, so it cannot reach real drag-and-drop.

## Machine checks and human checks

Every check in this guide is labeled MACHINE or HUMAN:

- A machine check is a command whose output is pasted into the record.
- A human check needs someone to right-click, drag or restart, and is recorded
  as their report.

The record belongs in the pull request, under "Native manual evidence".

The two kinds are never merged, so no record implies that a machine tested what a
person did.

## Time and prerequisites

- Time: 15 minutes for the machine checks, plus the release build, and 20 to 30
  minutes for the human checks.
- Prerequisites: Parts 1 to 3 of
  [`win11-testing-guide.md`](../win11-testing-guide.md), which set up the
  toolchain, Developer Mode and the local development certificate.
