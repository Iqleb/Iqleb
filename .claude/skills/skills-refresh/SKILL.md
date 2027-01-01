---
name: skills-refresh
description: Use monthly, after a Codex or Claude Code upgrade, or to audit Iqleb agent configuration against current guidance.
disable-model-invocation: true
---
<!-- AUTO-GENERATED — do not edit by hand. Run `cargo xtask gen-agent-skills`. -->

# Refresh the agent setup

Run this periodically — monthly, or after a Claude Code or Codex version
bump — to keep this repo's skills and per-vendor configuration aligned with
current official guidance.

1. Fetch each vendor's current official docs. This repo's own
   `.claude/README.md` and `.codex/README.md` each keep a primary-references
   section with the canonical URL list — follow that list rather than
   duplicating it here. Look for new or deprecated frontmatter fields, schema
   changes, and changes to permission, hook, or worktree behavior.
2. Diff the repo's configuration against that guidance: on the Claude side,
   `.claude/agents/*.md` and `.claude/settings.json` (validate against its
   `$schema`, then run `/doctor`); on the Codex side, `.codex/config.toml`,
   `.codex/hooks.json`, and `.codex/agents/*.toml` (record `codex --version`,
   run `codex doctor` and `codex features list`). Confirm every
   `.agents/skills/*/SKILL.md` still has only `name` and `description` in
   frontmatter, one trigger sentence under 120 characters, and that
   `cargo xtask gen-agent-skills --check` is clean.
3. Update only stale setup facts: deprecated fields, new recommended fields,
   changed URLs or version references. Keep shared Git, docs, verification,
   and learning policy aligned across vendors without copying a vendor-specific
   field into the wrong format.
4. Run `cargo xtask preflight`, `node .claude/hooks/smoke.mjs`, and
   `node .codex/hooks/smoke.mjs` to confirm nothing broke, then inspect the
   final diff. When agent files change, record in the PR what was checked by
   hand and by whom.

Never rewrite historical branch records, application code, or unrelated
documentation while doing this.
