---
name: finish
description: Use when asked to finish or publish a completed Iqleb task: open its PR and merge it.
argument-hint: <issue-number>
disable-model-invocation: true
---
<!-- AUTO-GENERATED — do not edit by hand. Run `cargo xtask gen-agent-skills`. -->

# Finish a task

This workflow mutates remote GitHub state. Confirm the user's request covers
push, PR creation and merge before each action not already authorized. Do it
after the commit through the gate and the independent review with its fixes.
The session ends after the merge (`docs/contributing/merging.md`).

1. Do not merge `origin/main` for the evidence, or run the full preflight or
   `pr-evidence`. Merge
   `origin/main` only to resolve a conflict GitHub reports
   (`docs/ci.md#integrating-originmain`); never force-push without explicit
   authorization.
2. Use `$pr-ready`. A PR that needs a mutation sweep lists its mutants in
   the body's `mutation-sweep-v1` block; run them and record the verdicts
   before the merge.
3. Read `docs/ci.md`'s canonical current Actions status: its `Live checks`
   line alone says which checks, if any, run on this branch. Never dispatch a
   workflow, never claim a check, and wait only for a check that line lists.
4. Confirm the task's change fragment exists, or document why the change is
   internal.
5. Check scope against the GitHub Issue and
   `docs/architecture/concurrency-and-hot-files.md`, plus documentation truth
   and platform gaps. Anything touched outside task ownership should be the smallest
   possible hunk, called out explicitly rather than buried.
6. Push the branch and open a PR with the GitHub publishing workflow.
   Include `Closes #<num>` only if every acceptance criterion is met, else `Refs #<num>`,
   with a `## Left undone` section naming a numbered issue per undone
   criterion, and the sections of `docs/contributing/workflow.md#pr-body`,
   scope exceptions included. Changes under `src-tauri/**` or
   `#[cfg(windows)]` also need the manual-test record and the
   unexercised-platform note.
7. Add no tool attribution to commits or PR text (`AGENTS.md`).
8. Do not merge while a report is PARTIAL or FAILED, a test was changed so
   that it passes, or the PR's own verification found a regression
   (`docs/contributing/workflow.md#closing-rules`). When the line of step 3
   names `CI`, turn on auto-merge (`gh pr merge <num> --auto --merge`) and go on
   with step 9: the merge queue tests and merges the PR. Otherwise run
   the affected tests on the reviewed commit merged with current `origin/main`,
   then `gh pr merge <num> --merge --match-head-commit <reviewed sha>`
   (`docs/contributing/merging.md#what-a-merge-needs`), and post the results as a
   comment on the PR.
9. If `start` created your worktree, run
   `node <worktree>/scripts/agent-worktree.mjs finish <num>` from another
   checkout of this repository, never from inside the worktree, adding
   `--abandoned` when the user abandoned the task and the `--owner <id>`
   that `start` took, if any, and report its output lines. It refuses
   anything this session did not create and never touches the primary
   checkout. It also releases the session's claim on the issue; a session
   with no worktree runs `node scripts/agent-issue.mjs release <num>`.
10. Unless this task was itself a captured learning, check whether it met
    `$capture-learning`'s bar, and run it if it did.

After the merge, post `SESSION-DONE: merged #<pr>`, add `agent:done`, report
the PR URL, then end. When those tests fail, fix on the same branch, get a review
and test again (`docs/contributing/workflow.md#finishing-a-session`).
