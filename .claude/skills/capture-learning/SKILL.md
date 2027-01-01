---
name: capture-learning
description: Use when a verified problem is likely to recur or a repeated task could become a script, hook, skill, or subagent.
---
<!-- AUTO-GENERATED — do not edit by hand. Run `cargo xtask gen-agent-skills`. -->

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
