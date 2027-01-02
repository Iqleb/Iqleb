---
name: ci-precheck
description: Use before committing, pushing, or opening a PR for Rust changes, to run the local checks.
paths:
  - core/**
  - cli/**
  - core-formats/**
  - xtask/**
allowed-tools:
  - Bash
---
<!-- AUTO-GENERATED — do not edit by hand. Run `cargo xtask gen-agent-skills`. -->

# Run the local CI precheck

For a branch that `node scripts/ci/comment-only.mjs --base origin/main --merged`
accepts, retain that output as the sole evidence and stop. Do not run tests,
builds, typechecks, manual tests, or a broad audit. The classifier rejects
protected generated, tool, and license markers and every non-comment change.
When documentation comments change, it also rejects doctests and unsupported
attributes or macros.

From the repository root run, in order, the first command once for each
workspace package (the `members` of the root `Cargo.toml`):

```sh
cargo fmt -p <package> -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
```

`cargo fmt --all` hands every target of the workspace to one `rustfmt` process
and fails with `os error 206` on Windows in a checkout with a long root path.
Use the workspace and `--locked`; plain clippy is not the same gate. The test
step has its own arguments, so run it only through `cargo xtask preflight`,
never as a hand-typed `cargo test`.
`cargo xtask preflight --merged` runs these commands and that test step
plus frontend, Node script suite and generated-file checks.
The merge queue runs the tests that the change can affect on the merged result
(`docs/ci/public-repository.md#what-runs-when`), so for a PR iterate with narrow tests and do
not run a full preflight only to merge
(`docs/contributing/workflow.md#one-check-of-the-merged-tree-run-last`).
It skips a step the diff against `origin/main` cannot reach and prints
`[diff-safe]` for it; `--all-steps` runs every step.

A cold run rebuilds the whole dependency graph more than once — clippy and
test builds don't share cargo's fingerprint cache. A full cold run leaves an
11GB `target/` and peaks around 20GB of disk; budget ~15GB free. Below that
it fails partway through with `os error 112` (disk full) instead of a clean
early error.
Below that budget, run `cargo xtask clean --agent` (add `--dry-run` to preview)
to drop incremental caches; it prints the space freed.

Call out platform limitations honestly. Windows cannot compile Linux-gated
paths, and local green results do not exercise macOS. Changes to Parquet
guards or fuzz targets also use `$parquet-fuzz`; changes to `src-tauri`,
sparse-package generation, or `#[cfg(windows)]` require the manual evidence
described in `docs/platform/win11-testing-guide.md`.

Read [`docs/ci.md`](../../../docs/ci.md#current-actions-status) for the
current Actions status. Do not replace required local command evidence with
"CI will catch it" when the canonical status reports no executable product
signal.
