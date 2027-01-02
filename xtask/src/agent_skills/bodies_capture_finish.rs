pub(super) const BODY_CAPTURE_LEARNING: &str = r#"
# Capture a learning

Fix the repository so the next agent, on any machine or vendor, avoids this
problem or this manual work. Run this after the task's own work is verified.

## Decide whether it qualifies

A command, test, code, or authoritative doc must show one of these:

- A problem likely to recur: a documented command, tool, or common path
  failed or misled in a way the next agent would also hit, or a recovery
  whose wrong order risks data loss, security exposure, or a broken
  repository.
- Repeated work: the same manual steps ran three or more times in this task,
  or linked issues or PRs show them recurring across tasks.

Skip what a capable model already does without being told: general
language, library, Git, or tool knowledge; reading compiler or test output;
fixing a typo; retrying a transient failure. Also skip one-off incidents,
secrets, machine-specific paths, and guesses. Keep what qualifies in the
repository, never in per-machine memory.

## Pick the smallest owner

Search `scripts/`, `xtask/`, `.githooks/`, `.agents/`, `.claude/`,
`.codex/`, `docs/`, and every `AGENTS.md` for an existing owner and extend
it before adding anything. Otherwise use the first that fits:

1. The cause itself: correct the misleading doc, script, or xtask message.
2. Deterministic steps: a Node `.mjs` script in `scripts/` or an `xtask`
   command, with a test wired per `docs/ci/environment.md#adding-a-check`.
   It costs no tokens until it runs.
3. A check tied to an event such as a commit, an edit, or a session start:
   a Git hook in `.githooks/` when it applies to every contributor, or an
   agent hook in both `.claude/hooks/` and `.codex/hooks/`, registered in
   `.claude/settings.json`, `.codex/hooks.json`, and `CODEX_HOOK_SCRIPTS`
   in `xtask/src/agent_config_check/hooks.rs`.
4. A procedure that needs judgment: a skill entry in
   `xtask/src/agent_skills/`, then `cargo xtask gen-agent-skills`.
5. Frequent, self-contained work whose context the main session does not
   need, or that must not share its assumptions: a subagent in both
   `.claude/agents/` and `.codex/agents/`, registered in `ROLE_PAIRINGS` in
   `xtask/src/agent_config_check/roles.rs`, `CODEX_SANDBOX_MODES` in
   `xtask/src/agent_config_check/permissions.rs`, and `AGENTS` in
   `xtask/src/agent_parity.rs`.
6. A fact or rule: the doc that owns the topic, or a nested `AGENTS.md` for
   a rule every change in that subtree must follow.

Write the verified path, the early check that avoids the failure, and a
command that validates it. Leave out task IDs, dates, and the story of the
failure. Delete or merge guidance that the change makes stale.

## Ship it

1. When the user's request for the originating task covers no GitHub
   write, or only an assigned branch, edit nothing: report the proposed
   change and issue text, and stop.
2. Search open and closed issues and PRs twice, for the exact error or
   refusal text and for the main file path, and comment on a match instead
   of filing. A duplicate is closed with the `duplicate` reason pointing at
   the original, never as completed. Otherwise file one issue for the session's learnings and run
   `node scripts/agent-worktree.mjs start <issue> <slug>`; never add it to
   the task's PR.
3. Inspect the diff for secrets, machine-specific values, and broader
   permissions. Run `cargo xtask preflight --merged`, plus
   `node .claude/hooks/smoke.mjs` and `node .codex/hooks/smoke.mjs` when a
   hook changes. When agent files change, record in the PR what was checked
   by hand and by whom.
4. Push, open, and merge only as far as that request covers. Never merge a
   change to a subagent prompt, tool list, sandbox mode, hook, permission
   rule, routing logic, or model or effort setting without the user's
   explicit go-ahead; open the PR and stop.

Report what qualified, what changed, and the evidence that it works.
"#;

pub(super) const BODY_CHECKPOINT: &str = r#"
# Checkpoint resumable progress

Sessions on this repo have been killed mid-task before — checkpoint
now so a fresh session, possibly not you, can resume without archaeology.

1. Inspect status and the diff to identify genuinely complete work.
2. Finish or revert any deliberate mutation, temporary sabotage, half-refactor,
   or other known broken intermediate. Never checkpoint through it — a broken
   state committed mid-flight reads as finished work to the next session.
3. Use `$commit` to stage only task-owned files and run the repository gate.
4. Write a commit message that states what is complete. Put the concrete next
   step and remaining risks in the handoff report, not vague history or AI
   attribution in the commit.
5. Skip the full merged-tree preflight unless completion or the user requires
   it; checkpointing should remain timely.

If exploration produced no meaningful file change, do not create an empty or
trivial commit.
"#;

pub(super) const BODY_CI_PRECHECK: &str = r#"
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
"#;

pub(super) const BODY_COMMIT: &str = r#"
# Commit through the gate

Make one or two commits per issue: one for the change and one for the
review's fixes. Iterate with narrow tests between them, not with commits; each
commit pays the gate (about 3.5 minutes).

1. Inspect `git status`, `git diff`, and `git diff --cached`. Read the scoped
   GitHub Issue (`gh issue view <num>` or your GitHub tooling) and follow
   `docs/contributing/workflow.md`. Determine exactly which changes belong
   to the issue and leave unrelated user work untouched.
2. Confirm the tree is not in a deliberately broken mutation or half-refactor
   state. Do not checkpoint through sabotage or a known failing intermediate.
3. Stage only task-owned files. Never use a broad stage command when
   unrelated changes are present.
4. Use a concise conventional subject that describes the outcome, with no
   tool attribution; `.githooks/commit-msg` rejects it.
5. Run `git commit` normally. The hook first accepts eligible staged
   comment-only source diffs; otherwise it delegates to
   `cargo xtask preflight --profile fast`: formatting, workspace clippy at
   lib/bin depth, generated frontend and skill parity, cross-tool agent
   parity, and TypeScript checks when `pnpm` is available. Diagnose failures
   and retry after fixing them.
6. Treat that fast result as commit/development feedback, not PR evidence.
   Before the merge, the merge queue runs the affected tests on the merged result
   (`docs/ci/public-repository.md#what-runs-when`).
7. Never use `--no-verify` unless the user explicitly authorizes a
   deliberately broken WIP checkpoint, and never use destructive Git recovery
   to discard user work.
8. After success, report the branch, commit hash, subject, verification
   result, and whether the working tree is clean.

Install the hooks once per clone with `git config core.hooksPath .githooks`.
Remote Claude sessions run `.claude/hooks/session-start.sh`, which sets
`core.hooksPath` to `.githooks` when it is unset and leaves configured paths
unchanged.

## When a step fails

1. **`fmt`** — run `cargo fmt -p <package>` for the package the step names,
   then re-check. `cargo fmt --all` formats every package in one call, but on
   Windows in a checkout with a long root path it fails with `os error 206`.
2. **`clippy`** — fix the warning or add a documented `#[allow(clippy::…)]`.
3. **`frontend-formats`** — `src/formats.generated.ts` is stale; run
   `cargo xtask gen-frontend-formats` to regenerate, then re-check.
4. **`agent-skills`** — a skill's generated copy is stale; run
   `cargo xtask gen-agent-skills` to regenerate, then re-check.
5. **`agent-parity`** — a fact drifted between paired Claude/Codex agents;
   restore the missing shared fact, then rerun `cargo xtask agent-parity`.
6. **`typecheck`** — run `pnpm typecheck` for the TypeScript diagnostics.
7. **`COMMIT-MSG GATE FAILED`** — delete the attribution lines it names from
   the message and commit again.
"#;

pub(super) const BODY_FINISH: &str = r#"
# Finish a task

This workflow mutates remote GitHub state. Confirm the user's request covers
push, PR creation and merge before each action not already authorized. Do it
after the commit through the gate and the independent review with its fixes.
The session ends when auto-merge is on; the merge queue merges the PR.

1. Do not merge `origin/main` for the evidence, or run the full preflight or
   `pr-evidence`. Merge
   `origin/main` only to resolve a conflict GitHub reports
   (`docs/ci.md#integrating-originmain`); never force-push without explicit
   authorization.
2. Use `$pr-ready`. A PR that needs a mutation sweep lists its mutants in
   the body's `mutation-sweep-v1` block; run them and record the verdicts
   before auto-merge.
3. Read `docs/ci.md`'s canonical current Actions status: its `Live checks`
   line alone says which checks, if any, run on this branch. Never dispatch a
   workflow, never claim a check, and wait for no check that line does not list.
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
8. Do not turn on auto-merge while a report is PARTIAL or FAILED, a test was changed so
   that it passes, or the PR's own verification found a regression
   (`docs/contributing/workflow.md#closing-rules`), or when the head is not the
   reviewed commit. Otherwise run
   `gh pr merge <pr> --auto --merge --match-head-commit <reviewed sha>` and go on:
   the merge queue tests and merges the PR.
9. If `start` created your worktree, run
   `node <worktree>/scripts/agent-worktree.mjs finish <num>` from another
   checkout of this repository, never from inside the worktree, adding
   `--abandoned` when the user abandoned the task and the `--owner <id>`
   that `start` took, if any, and report its output lines. It refuses
   anything this session did not create and a branch that is not merged yet:
   leave that worktree and name it in the report. It never touches the primary
   checkout. It also releases the session's claim on the issue; after a refusal,
   or with no worktree, run `node scripts/agent-issue.mjs release <num>`.
10. Unless this task was itself a captured learning, check whether it met
    `$capture-learning`'s bar, and run it if it did.

Then post `SESSION-DONE: auto-merge #<pr>`, add `agent:done`, report the PR URL
and end. When `CI` or the queue fails, run `gh pr merge <pr> --disable-auto` before
any push, fix on the same branch, get a review and turn on auto-merge again as in
step 8 (`docs/contributing/workflow.md#finishing-a-session`).
"#;
