---
name: pr-ready
description: Use before opening or finishing a PR, pushing for CI, or claiming the merged tree is green.
disable-model-invocation: true
allowed-tools:
  - Bash
---
<!-- AUTO-GENERATED — do not edit by hand. Run `cargo xtask gen-agent-skills`. -->

# Check PR readiness

Do this after the commit through the gate and the independent review with
its fixes, before the tests on the merged result and the merge
(`docs/contributing/merging.md`).

1. Do not merge `origin/main` for the evidence; merge it only to resolve a
   conflict GitHub reports, never rebase a pushed branch, and never
   force-push without explicit user authorization.
   Only checking whether it merges: see `docs/contributing/workflow.md#trying-a-merge`.
2. Run `node scripts/ci/comment-only.mjs --base origin/main --merged`. If it
   accepts, paste its output. Otherwise
   the narrow tests of the change pass and their commands are in the body.
   A change that moves code (a split) also runs `node scripts/move-proof.mjs`
   and pastes its block (`docs/contributing/workflow.md#proving-a-code-move`).
   A PR that changes `Cargo.lock` or a `Cargo.toml` runs
   `cargo xtask merge-check --tests` (or `cargo test --workspace --lib`) on a
   Linux host and quotes the result; a Windows preflight alone is not
   evidence for it.
3. Read the canonical current Actions status in
   [`docs/ci.md`](../../../docs/ci.md#current-actions-status): its
   `Live checks` line alone says which checks, if any, run on a PR. Never
   dispatch a workflow or claim a check. Wait for each listed check, and no
   other, before the merge.
4. Confirm scope and acceptance criteria against the issue, and check open
   issues and PRs for overlap (`gh issue view <num>`, `gh issue list`, or your
   GitHub tooling). Follow `docs/architecture/concurrency-and-hot-files.md`
   and `docs/contributing/workflow.md` for ownership and coordination.
5. Confirm every user-visible change has the correct
   `docs/changes/issue-<num>.md` fragment, and that implementation changes did
   not leave stale docs.
6. For classifier-rejected `src-tauri`, `#[cfg(windows)]`, or sparse-package
   changes, record the exact manual or build evidence and do not imply unrun
   CI coverage.
7. Confirm the PR body uses `Closes #<num>` only if every acceptance criterion is met and `Refs #<num>` otherwise, with a `## Left undone` section naming a numbered issue per unmet criterion (`docs/contributing/workflow.md#closing-rules`), and the branch
   is `feature/issue-<num>-<slug>`. A hosted session on a branch its
   environment assigned keeps that branch and names `#<num>` in the PR title
   instead; never rename an assigned branch or push elsewhere.
8. Confirm the commits and the PR text you wrote carry no tool attribution
   (`AGENTS.md`).
9. Fill the three sections of the PR template and the parts the changed paths
   need (`docs/contributing/workflow.md#pr-body`), with a `mutation-sweep-v1`
   block listing the mutants when the PR needs a sweep, with the verdicts of
   the run made before the merge. Write no sha, job result or Evidence section.
10. After the last push, run `node scripts/ci/resolver-selfcheck.mjs --body <file>
    --no-evidence` and fix every `FAIL` (`docs/ci/gates.md#resolver-selfcheck`).

A PR is ready to merge when the review findings are fixed, the narrow
tests or the classifier pass, and all platform gaps, scope exceptions, and
documentation effects are explicit.
