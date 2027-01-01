# Repository skills

`cargo xtask gen-agent-skills` generates every file in this directory tree except
this page, from the canonical `SKILLS` array in `xtask/src/agent_skills/`. Never
hand-edit a generated file: the next run overwrites it, and
`cargo xtask gen-agent-skills --check` reports it as stale.

## Changing a skill

Edit the skill's `name`, `description`, `display_name`, `short_description`,
`default_prompt`, `claude_extra`, or Markdown body in `xtask/src/agent_skills/`,
then run:

```sh
cargo xtask gen-agent-skills
```

The command writes three files for each skill:

- `.agents/skills/<name>/SKILL.md`;
- `.agents/skills/<name>/agents/openai.yaml`, the Codex dispatch sidecar;
- `.claude/skills/<name>/SKILL.md`.

`cargo xtask gen-agent-skills --check` fails on drift and runs in the fast
preflight profile.

## What the files hold

The Markdown body is the same in both `SKILL.md` files, because both are rendered
from one source. The frontmatter holds `name` and `description`, and in the
`.agents/` file nothing else. In the `.claude/` file it can also hold a few
Claude-specific keys, such as `allowed-tools`, `disable-model-invocation`,
`argument-hint` and `paths`, which `claude_extra` declares for each skill.

## When Claude lists a skill

Claude lists the description of every model-invoked skill on every turn. Two keys
change that:

- `paths`, for a skill whose work is confined to a few paths: Claude lists it
  only while working on matching files. `ci-precheck` (the `core`, `cli`,
  `core-formats` and `xtask` crates) and `parquet-fuzz` (Parquet code, its tests
  and the fuzz crate) declare it. A skill needed before any file is opened, such
  as `choosing-dependencies`, declares none.
- `disable-model-invocation: true`: the skill is never listed and runs only when
  typed.
