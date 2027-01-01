---
name: preflight
description: Use to run and report the full merged-tree checklist, or to verify a PR.
argument-hint: "[--skip <step>]..."
disable-model-invocation: true
---
<!-- AUTO-GENERATED — do not edit by hand. Run `cargo xtask gen-agent-skills`. -->

# Run preflight

First classify the merged branch from the repository root:

```sh
node scripts/ci/comment-only.mjs --base origin/main --merged
```

When it accepts, retain its output as the sole evidence and stop. It recognizes
a strict supported prose-comment diff; do not run functionality checks, builds,
typechecks, manual tests, or a broad audit. When it rejects, run:

```sh
cargo xtask preflight --merged <optional repeated --skip step>
```

An implementation session does not run it for a merge, which needs only the
affected tests on the merged result (`docs/contributing/merging.md`). When a
change needs every test, run it once,
last, after the independent review, the mutation sweep and the merge of
`origin/main`
(`docs/contributing/workflow.md#one-check-of-the-merged-tree-run-last`).

If `--merged` refuses because `origin/main` is not merged into `HEAD`, fetch
and merge it once, then rerun (`docs/ci.md#integrating-originmain`). Do not remove the flag merely to
obtain a pass. If any step fails, fix the cause and rerun the whole command
unless the user explicitly requested a narrower diagnostic.

The typecheck and frontend steps run alongside the Cargo steps; their output
is held back and printed under `=== node lane output ===` after the Cargo steps
finish, so look there for a failure in one of them. `node-script-tests` and
then `gui-smoke` run after both lanes.

Its clippy step passes `--all-targets`, as does CI. The pre-commit hook runs
the fast profile, which passes the flag only for the crates a staged `.rs`
file belongs to, so a lint like `clippy::items_after_test_module` in a crate
you did not touch can pass the hook and still red preflight on a file your
branch never touched. Check `git diff origin/main -- <file>`
before assuming it's your regression — an empty diff means it's pre-existing
and will red the next preflight too until fixed.

A cold run rebuilds the whole dependency graph more than once and peaks
around 20GB of disk, above the 11GB one worktree's built `target/`
occupies — see `$ci-precheck` for why. Check free space before a
from-clean run.

Run a narrow Rust test as `cargo xtask test --test <binary> -- <filter>`
(`cargo xtask test --no-run` warms the set), never `cargo test -p`: it adds the
preflight's own arguments, so it reuses the artifacts the preflight builds.
Two runs typed by hand may keep `-p`: `cargo test -p xtask` in a tooling-only
PR, which the preflight itself runs for a docs and tooling diff, and
`cargo test -p iqleb-formats`, a crate with no default dependencies.

When it passes, reproduce the block headed
`=== preflight summary — paste this into the PR body ===` exactly, including
per-step timings. Paste that block into the PR body or provide it to the
reviewer without paraphrasing, dropping skips, or substituting a stale run.
A failed `test` step lists up to 20 failing test names per test binary under
`FAIL  test` (`failed: <binary>::<name>`, then `+N more` when truncated, or
`no failing test names found` for a compile error or timeout); check that list
against a clean `origin/main` before calling the failure pre-existing.
Read [`docs/ci.md`](../../../docs/ci.md#current-actions-status) for the current
Actions status and whether this local evidence substitutes for a CI checkmark.
