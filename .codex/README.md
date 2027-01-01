# Codex setup

This directory is the shared Codex configuration for Iqleb. It was checked
with Codex CLI 0.147.0. Repository skills live in `.agents/skills`; durable project rules
live in `AGENTS.md`, with nested `AGENTS.md` files providing native
path-scoped instructions.

## What is enabled

- No pinned model or reasoning effort for normal execution: `config.toml`
  leaves both to Codex.
- A read-only GPT-6 Astra/`xhigh` `planner` agent for difficult pre-edit plans.
- Plan-first behavior in `AGENTS.md`; use `/plan` when starting a new chat.
  Plan mode uses GPT-6 Astra (`gpt-6-astra`) with `xhigh` reasoning.
- Focused `code_reviewer`, `docs_truth`, `verifier`, and `windows_shell`
  agents.
- Shared skills for task startup, checkpoints, commits, preflight, PR
  readiness, independent verification, documentation updates, fuzzing,
  long-command watching, and reusable-learning capture.
- Stable Goals, hooks, Memories, multi-agent support, plugins, shell snapshots,
  live web search, and a native model/context/branch status line.
- Hooks that record the session baseline, block direct edits to protected or
  generated files, refuse a merge while another session holds the merge lock
  ([what the hook refuses](../docs/contributing/merge-lock.md#what-the-hook-refuses)),
  format Rust files touched by patches, and run cached
  clippy/typecheck checks before a turn stops. The file guard also checks each
  `*** Move to:` destination, and the formatter formats a moved file at its
  new path. Codex also applies an Add, Update or Delete file header indented
  by spaces or a tab, so both hooks read one too. Both find the checkout root
  the same way as
  [Claude's guard](../.claude/README.md#what-is-enabled), so a checkout
  reached through a symlink is covered too. The file guard also matches protected
  paths in any letter case, as Claude's does. A classifier-accepted
  comment-only source diff skips automatic formatting and those functionality
  checks. While `scripts/mutation-sweep.mjs` runs in the checkout, the Stop
  gate reports that and skips its checks instead of asking for a fix to a
  mutant, as Claude's does.
- New branches use `feature/issue-<num>-<slug>`, or the branch a hosted
  session's environment assigns; active work and ownership come
  from `gh issue list` and `gh issue view <num> --comments`. Follow the
  [contributor workflow](../docs/contributing/workflow.md) and
  [hot-file rules](../docs/architecture/concurrency-and-hot-files.md).
  User-visible changes use `docs/changes/issue-<num>.md`, and PRs complete
  their implementation issue with `Closes #<num>` only when every criterion is
  met, else `Refs #<num>`. Git/PR text has no generated-by or co-author
  attribution.
- No context-ignore list: Codex documents no ignore file, see
  [`docs/contributing/ai-context-ignore.md`](../docs/contributing/ai-context-ignore.md).

## One-time setup

Open the repository as a trusted project, then review the exact hook definitions
with `/hooks` and trust them. Codex intentionally re-prompts whenever a hook's
hash changes. Confirm the effective configuration after restarting the chat:

```sh
codex doctor
codex features list
```

The config enables project Memories. Keep small machine-local
observations there; stable team workflows belong in `.agents/skills`.

No worktree, Claude or Codex, links the main checkout's `node_modules` or
`target`: each installs its own dependencies, because `git worktree remove`
follows a linked `node_modules` junction and deletes the main checkout's copy,
and builds its own `target`, because a shared target lets cargo reuse another
branch's build. Configure a local environment setup script in the
ChatGPT desktop app when a fresh worktree needs dependencies; do not add those
large ignored directories to `.worktreeinclude`. On Windows, set `CHROME` in
that local environment when `pnpm gui-smoke` cannot discover Chromium automatically.

## Agent and skill use

- Plan non-trivial changes with GPT-6 Astra: in plan mode when you have
  already read the code, with `planner` when the plan needs many files you
  have not read; let the main agent implement.
- Delegate substantive second-pass review to `code_reviewer`.
- Use `$verify` when branch or PR claims need to be re-derived independently.
- Let `$update-docs` run whenever implementation changes invalidate docs.
- Let `$capture-learning` turn a verified problem likely to recur, or
  repeated work, into the smallest lasting repository fix, shipped as its
  own issue and PR when the task allows.
- Use parallel agents only for independent work; parallel writers require
  separate worktrees and disjoint file ownership.

## Maintenance

Shared hook implementations live under `scripts/agent-hooks/`; the scripts in
`.codex/hooks/` are thin Codex adapters around them. Run `$skills-refresh`
monthly or after a Codex upgrade. Validate locally with:

```sh
codex doctor
codex features list
node --check scripts/agent-hooks/lib.mjs
node --check scripts/agent-hooks/guard-files.mjs
node --check scripts/agent-hooks/guard-merge.mjs
node --check scripts/agent-hooks/fmt-rust.mjs
node --check scripts/agent-hooks/gate-changed.mjs
node --check scripts/agent-hooks/smoke.mjs
node --check .codex/hooks/session-start.mjs
node --check .codex/hooks/guard-files.mjs
node --check .codex/hooks/guard-merge.mjs
node --check .codex/hooks/fmt-rust.mjs
node --check .codex/hooks/gate-changed.mjs
node --check .agents/policy/changed-files.mjs
node .codex/hooks/smoke.mjs
node --test .codex/hooks/smoke.test.mjs
```

The smoke test runs the real `rustfmt`, but every Stop-gate check it triggers
must reach its own fake `cargo` and `pnpm`. On Linux and macOS,
`smoke.test.mjs` puts a logging `cargo` first on `PATH` and fails if the smoke
test runs it.

Skill descriptions are always-loaded dispatch metadata, so keep each one to a
single trigger sentence under 120 characters. Put flags, edge cases, and the
workflow in the `SKILL.md` body, which loads only after the skill triggers.

Primary official references:

- <https://learn.chatgpt.com/docs/models>
- <https://learn.chatgpt.com/docs/config-file/config-basic>
- <https://learn.chatgpt.com/docs/agent-configuration/agents-md>
- <https://learn.chatgpt.com/docs/agent-configuration/subagents>
- <https://learn.chatgpt.com/docs/build-skills>
- <https://learn.chatgpt.com/docs/hooks>
- <https://learn.chatgpt.com/docs/environments/git-worktrees>
- <https://learn.chatgpt.com/docs/customization/memories>
- <https://learn.chatgpt.com/docs/import>
