# Claude Code setup

This directory is the shared Claude Code configuration for Iqleb. The lean
root `AGENTS.md` is the universal router; the one-line `CLAUDE.md` imports it for
Claude Code. Nested `AGENTS.md` files provide path-scoped rules, while procedures
live in on-demand skills and agents.

## What is enabled

- Rust and TypeScript code intelligence through the official
  `rust-analyzer-lsp` and `typescript-lsp` plugins.
- Sessions run on `opusplan`. The project sets no permission mode, and it does
  not allow `git push`, `gh api` or `node scripts/*`: whoever opens the
  repository decides these in their own user settings. No model is pinned, so
  the `opus` and `sonnet` aliases that `opusplan` uses resolve to the newest
  models.
- `maxEffortLevel` (Claude Code 2.1.267 or later) caps every model at
  `medium` except the models `modelSettings` exempts by canonical ID
  (`claude-sonnet-5-5`). Opus never runs above `medium`; for extremely
  complex work, turn on Ultracode (`/effort ultracode`) instead of raising
  effort. Sonnet's effort follows the task: each role agent sets its own
  (`reviewer` and `windows-shell` `high`, `docs-truth` `medium`), and a
  session can change it with `/effort`. A new Sonnet generation stays capped
  at `medium` until its canonical ID is added there.
- `reviewer`: one agent, two modes — a fresh-context, read-only review after
  substantive edits (review mode), or `/verify <branch-or-pr>`'s high-effort
  independent verification in a self-managed isolated worktree
  (independent-verification mode).
- `update-docs`: automatically checks whether a completed implementation made
  documentation stale, then delegates an evidence-based audit to `docs-truth`
  in a fresh context. `docs-truth` is read-only by default; it reports
  findings rather than editing unless explicitly granted edit scope.
- `capture-learning`: turns a verified problem likely to recur, or repeated
  work, into the smallest lasting repository fix (a script, hook, skill,
  subagent, or doc), shipped as its own issue and PR when the task allows.
- A status line showing model, branch/dirty state, remaining context, and cost.
- `Read` deny rules that keep large tracked data (fuzz corpora, fonts,
  generated listings) out of agent context; see
  [`docs/contributing/ai-context-ignore.md`](../docs/contributing/ai-context-ignore.md).
- A guard before Edit/Write that blocks hand-edits to the protected and
  generated files listed in `.agents/policy/changed-files.mjs`, also in a
  checkout reached through a symlink or junction. It first resolves the
  edited path's `.` and `..` segments, so a path that enters a link and
  climbs back out is judged where it lands. It then finds the checkout root
  among that path's own parent directories by comparing their real paths
  with Git's top level, and never resolves a link below that root, so a
  `dev-cert` symlink into a certificate store stays blocked. It matches
  those paths in any letter case on every platform, because the checkout's
  file system decides whether case matters: under Linux, a WSL checkout on
  `/mnt/c` or a bind mount from macOS or Windows ignores it.
- A merge guard before shell commands and GitHub merge tools. It refuses a
  merge while another session holds the merge lock; see
  [what the hook refuses](../docs/contributing/merge-lock.md#what-the-hook-refuses).
- A SessionStart hook that records the commit the Stop gate compares with. In a
  cloud session it also
  [installs what the checks need](../docs/contributing/cloud-sessions.md#session-start-hook).
- Rust formatting after Edit/Write, with hook-level path filters so non-Rust
  edits do not spawn a formatter process. `fmt-rust.mjs` runs
  `cargo fmt --manifest-path <package>/Cargo.toml` for the package of each
  edited file, found as the nearest `Cargo.toml` above the file: the same
  package selection and edition as the `fmt` step of the gate, which runs
  `cargo fmt -p <package> -- --check`, and it also reaches `core/fuzz`, which
  is no workspace member. It never passes `--all`, which cannot start on
  Windows in a checkout with a long root path. A failure, such as a
  file that does not parse in the middle of a refactor, is reported and does
  not block the edit.
- A Stop gate that runs clippy/typecheck only for relevant changes and caches
  a successful result until the code changes. A failed check blocks the stop
  and prints what to fix. A classifier-accepted
  comment-only source diff skips automatic formatting and those functionality
  checks. While `scripts/mutation-sweep.mjs` runs in the checkout, the gate
  reports that and skips its checks instead of asking for a fix to a mutant.
- Worktrees link nothing from the main checkout: run
  `pnpm install --frozen-lockfile` in a new one, because `git worktree remove`
  follows a linked `node_modules` junction and deletes the main checkout's
  copy. Each worktree builds its own `target` (cold first build, about
  11 GB) because a shared `target` lets cargo reuse another branch's build.
- Project auto memory is explicitly enabled for small machine-local learnings;
  stable team workflows belong in versioned skills.
- New branches use `feature/issue-<num>-<slug>`, or the branch a hosted
  session's environment assigns; active work and ownership come
  from `gh issue list` and `gh issue view <num> --comments`. Follow the
  [contributor workflow](../docs/contributing/workflow.md) and
  [hot-file rules](../docs/architecture/concurrency-and-hot-files.md).
  User-visible changes use `docs/changes/issue-<num>.md`, and PRs complete
  their implementation issue with `Closes #<num>` only when every criterion is
  met, else `Refs #<num>`.
  Commit and PR attribution strings are disabled, and project instructions
  forbid generated-by footers and AI co-author trailers.

## One-time machine prerequisites

Project settings prompt each developer to trust and install the two official
plugins. Their language servers must also be on `PATH`:

```sh
rustup component add rust-analyzer
npm install -g typescript-language-server typescript
```

Then restart Claude Code and confirm:

```sh
claude plugin list
rust-analyzer --version
typescript-language-server --version
```

A developer who cannot install either server can disable its plugin in the
gitignored `.claude/settings.local.json` without changing the shared setup.

## Agent use

- Let the main agent implement; delegate substantive second-pass review to
  `reviewer` in its default review mode.
- Invoke `/verify` for a branch or PR whose claims must be independently
  re-derived. `reviewer` switches to independent-verification mode, creating
  its own worktree before it reads anything about the target, so verification
  cannot switch or dirty the parent checkout.
- Use parallel agents for independent research. Parallel writers need separate
  worktrees and non-overlapping task-owned files.
- Let `update-docs` run when implementation changes affect documented facts.
- Keep experimental agent teams opt-in. The repository's one-task/one-branch
  workflow benefits more from explicit worktree isolation than a shared team
  task list.

## Maintenance and validation

Shared hook implementations live under `scripts/agent-hooks/`; the scripts in
`.claude/hooks/` are thin Claude Code adapters around them. Run
`/skills-refresh` monthly or after a Claude Code upgrade. At minimum:

```sh
claude --version
claude doctor
node --check scripts/agent-hooks/lib.mjs
node --check scripts/agent-hooks/guard-files.mjs
node --check scripts/agent-hooks/guard-merge.mjs
node --check scripts/agent-hooks/fmt-rust.mjs
node --check scripts/agent-hooks/gate-changed.mjs
node --check scripts/agent-hooks/smoke.mjs
node --check .claude/hooks/statusline.mjs
node --check .claude/hooks/fmt-rust.mjs
node --check .claude/hooks/gate-changed.mjs
node --check .claude/hooks/guard-files.mjs
node --check .claude/hooks/guard-merge.mjs
node --check .agents/policy/changed-files.mjs
node .claude/hooks/smoke.mjs
```

Primary references:

- <https://code.claude.com/docs/en/best-practices>
- <https://code.claude.com/docs/en/model-config>
- <https://code.claude.com/docs/en/permission-modes>
- <https://code.claude.com/docs/en/memory>
- <https://code.claude.com/docs/en/sub-agents>
- <https://code.claude.com/docs/en/slash-commands>
- <https://code.claude.com/docs/en/hooks>
- <https://code.claude.com/docs/en/worktrees>
- <https://code.claude.com/docs/en/statusline>
- <https://code.claude.com/docs/en/settings>
