---
name: commit
description: Use to commit task-owned changes through the repository pre-commit gate without disturbing unrelated work.
disable-model-invocation: true
allowed-tools:
  - Bash
---
<!-- AUTO-GENERATED — do not edit by hand. Run `cargo xtask gen-agent-skills`. -->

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
