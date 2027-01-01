---
name: verify
description: Use to independently verify a branch, commit, or PR from fresh evidence and runnable checks.
argument-hint: <branch-or-pr>
disable-model-invocation: true
context: fork
agent: reviewer
background: false
---
<!-- AUTO-GENERATED — do not edit by hand. Run `cargo xtask gen-agent-skills`. -->

# Independently verify work

1. Identify the target branch, commit, or PR and the base (normally
   `origin/main`). Do not switch or overwrite the user's active checkout.
2. Prefer a fresh, isolated worktree. If the current surface cannot place a
   subagent in that worktree, keep verification read-only in the current
   tree or start the whole verification chat in a worktree; state the
   limitation.
3. Verify from a fresh context given only the target and raw artifacts, not
   the author's intended conclusion. Codex spawns its `verifier` subagent; on
   Claude this skill already runs as the forked `reviewer` in
   independent-verification mode.
4. Inspect the actual diff and look first for unfinished deliberate
   mutations, temporary bypasses, or comments claiming a revert that the
   tree contradicts.
5. Run `node scripts/ci/comment-only.mjs --base origin/main --merged` first.
   Its accepted output establishes the limited supported-comment classification;
   otherwise re-run the command that proves each factual claim, including
   `cargo xtask preflight --merged` when its merged-tree precondition holds.
6. Check scope and acceptance criteria against the issue, ownership
   against `docs/architecture/concurrency-and-hot-files.md`, and the required
   `docs/changes/issue-<num>.md` fragment.
7. A reader change must carry the corpus replay digest from
   `node scripts/corpus/run.mjs` in its PR body
   (`docs/engineering/conformance-corpus.md`); re-run it when the claim matters.

Return CONFIRMED, REFUTED, or UNVERIFIABLE for each material claim with exact
commands and evidence. Do not modify source, stage, commit, reset, or clean
the target checkout.
