---
name: task
description: Use to start a scoped GitHub Issue on a compliant branch.
argument-hint: <issue-number>
disable-model-invocation: true
---
<!-- AUTO-GENERATED — do not edit by hand. Run `cargo xtask gen-agent-skills`. -->

# Start a scoped task

Each `gh` command below is one way to reach GitHub; without `gh`, do the same
through your GitHub tooling.

1. Use `node scripts/agent-issue.mjs next` (the `status:ready` queue, which
   only the coordinator marks) to find work; take no issue it does not list.
   If no issue number or explicit task scope is supplied, ask which issue to
   take; do not choose ownership silently. GitHub Issues are the source for
   active work; do not recreate a local task registry. File an issue found
   mid-task with `node scripts/agent-issue.mjs file`, which searches for
   duplicates first and leaves the issue for the coordinator's intake.
2. Read the issue with `gh issue view <num> --comments`, including scope,
   acceptance criteria, dependencies, and current ownership. Read
   `docs/contributing/workflow.md`, `docs/architecture/product-boundaries.md`,
   and `docs/architecture/concurrency-and-hot-files.md`.
3. Check related open issues, `gh pr list --state open`, and `git branch -a`
   for overlapping ownership or an existing implementation. Confirm the
   issue is not already landed or blocked by a human-only dependency. Stop
   and report a real conflict. If no tool can reach GitHub, state which facts
   cannot be verified; do not infer current ownership from archived plans.
4. A local session runs
   `node scripts/agent-worktree.mjs start <num> <short-slug>`, which fetches
   `origin`, claims the issue on GitHub (it stops when the issue is taken,
   and warns and goes on when GitHub cannot be reached), creates the worktree
   `<repo>-issue-<num>` on `feature/issue-<num>-<short-slug>` from
   `origin/main`, and records the session as its owner. The session then works in that worktree. A session
   without `CLAUDE_CODE_SESSION_ID` or `CODEX_SESSION_ID` adds `--owner <id>`
   with an id unique to it. If offline, `start` stops at the fetch: create
   that worktree and branch by hand with `git worktree add -b` from the local
   `origin/main`, state that the base may be stale, and remove the worktree
   by hand after the merge, since `finish` refuses any worktree that `start`
   did not create. A hosted session whose environment assigns a branch keeps
   that branch instead, names `#<num>` in the PR title, and claims the issue
   itself with `node scripts/agent-issue.mjs claim <num>` (`--dry-run`
   without `gh`; `docs/contributing/workflow.md#choose-and-scope-an-issue`).
   Exit 4 means the issue is taken: stop and report it.
5. Never choose an AI tool, vendor, model, or agent name as a branch prefix;
   only an environment-assigned branch may carry one.
6. Restate the issue's acceptance criteria before editing.
7. Stay within issue scope. Record adjacent findings in a separate GitHub
   Issue when authorized, or report them for follow-up. Before filing, search
   open and closed issues for the exact error or refusal text and for the main
   file path, and comment on a match instead of filing; a duplicate is closed
   with the `duplicate` reason pointing at the original, never as completed.
   Use
   `docs/changes/issue-<num>.md` for user-visible changes and `Closes #<num>`
   or `Refs #<num>` in the implementing PR per
   `docs/contributing/workflow.md#closing-rules`; file a numbered issue for
   every unmet or re-scoped criterion (labelled `status:needs-owner`) and every
   adjacent finding.
8. A change to a reader (`core/src` input adapters) also replays the pinned
   public conformance corpus with `node scripts/corpus/run.mjs`; see
   `docs/engineering/conformance-corpus.md`. The PR body carries no digest.
9. A fix for a defect lists under `## Behavior and scope` of the PR body the
   other readers, commands, surfaces (CLI, desktop, piping) and platforms the
   same defect could reach, each fixed in the PR or filed with its issue
   number, or says why there are none
   (`docs/contributing/workflow.md#pr-body`). A defect class that returns a second time
   gets one class issue per `docs/contributing/workflow.md#defect-classes`.
10. Run narrow Rust tests as `cargo xtask test --test <binary> -- <filter>`,
   not `cargo test -p`, which builds a second feature set. Two runs typed by
   hand may keep `-p`: `cargo test -p xtask` in a tooling-only PR and
   `cargo test -p iqleb-formats`
   (`docs/contributing/workflow.md#narrow-rust-test-runs`).
