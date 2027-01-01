# AI context ignore list

Some tracked files are large data that agents should not search or read:
fuzz corpora, fonts and generated listings. They must stay in Git, so
`.gitignore` cannot hide them. This page lists what each configured agent
client excludes, and why some other paths stay readable.

## Claude Code

Claude Code has no ignore file. Its documentation says a `.claudeignore` file
has no effect and names `Read` deny rules as the way to exclude files
([permissions](https://code.claude.com/docs/en/permissions)). These rules in
`.claude/settings.json` keep Claude's file tools, Grep, Glob and `@` mentions
away from:

| Entry | Tracked bytes (2026-12) | Kept current by |
| --- | --- | --- |
| `core/fuzz/corpus/**` | 7.9 MB | fuzz campaigns and scripts |
| `core/fonts/**` | 5.6 MB | vendored, see `docs/architecture/text-layout-contract.md#bundled-font-files` |
| `THIRD-PARTY-NOTICES.md` | 0.5 MB | `cargo xtask gen-third-party-notices` |
| `Cargo.lock` | 0.2 MB | Cargo, on a dependency change |

The settings file also denies reading `dev-cert/**`, the folder of the local
test certificate. Git does not track it, so it is not part of this list.

A `Read` deny rule also stops Claude's Read, Edit and Write tools, and the
`cat`, `head`, `tail`, `sed` and `tee` commands Claude Code recognizes. Use the
owning command, `git diff` or `git show` to change or inspect these files.
Compilers, tests and scripts still read them as usual, unless Bash sandboxing
is turned on (it is off by default): Claude Code then applies `Read` deny rules
to [sandboxed commands](https://code.claude.com/docs/en/sandbox-reference) too,
so `cargo` cannot read `Cargo.lock`. In practice:

- A new hand-written fuzz seed is written by a generator script or a shell
  command, not the Write tool.
- A dependency's locked version is read with `cargo tree` or `git diff`.

These paths are intentionally not denied:

- `core/tests/fixtures/`: a `Read` deny rule also blocks writing there, and
  defect fixes often need to add a regression fixture.
- `docs/changes/`: the folder is small, release steps remove fragments once
  assembled into `CHANGELOG.md`, and a `Read` deny rule would block the Write
  tool from creating required fragments.
- `.claude/worktrees/`: already in `.gitignore`, which Grep respects. Glob
  does not by default, so it can still list paths there
  ([tools reference](https://code.claude.com/docs/en/tools-reference)). A deny
  rule would block a session or verifier working inside a worktree there.

## Codex

Codex documents no context-ignore file; `.codexignore` is a feature request,
not a feature. Its filesystem deny-read permissions are a sandbox access
control that would also stop `cargo` and the tests from reading these files,
so `.codex/` adds nothing.

## Changing the list

Edit `AI_CONTEXT_IGNORE` in `xtask/src/agent_config_check/context_ignore.rs`,
the matching `Read(/...)` rule in `.claude/settings.json`, and the table above,
then run `cargo xtask agent-config-check`. It fails when an entry has no deny
rule, its path no longer exists, or the table above has no row for it.
