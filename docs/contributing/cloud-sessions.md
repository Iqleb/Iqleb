# Unattended cloud sessions

This page describes how a Claude Code cloud session or routine works on this repository with no one watching. The rules of [`AGENTS.md`](../../AGENTS.md) and [`workflow.md`](workflow.md) apply unchanged; this page lists only what differs in the cloud and what a maintainer sets up once.

## What the cloud provides and withholds

The repository is cloned with its `.claude/settings.json`, hooks, skills and agents. The gitignored `settings.local.json` under `.claude` and `~/.claude` stay on a local workstation, so nothing in them applies.

An idle container can be restarted, which ends every background job. A script of several steps has to be safe to run again.

A cloud session cannot send a message to a session on a local computer. Write what another session must know as a comment on the issue or PR.

### Session start hook

`CLAUDE_CODE_REMOTE=true` marks the session. On that marker, [`session-start.sh`](../../.claude/hooks/session-start.sh):

- sets `core.hooksPath` to `.githooks` when it is unset;
- installs the GTK/WebKit libraries, `node_modules` and `cargo-deny`;
- checks the Rust version;
- installs the `x86_64-pc-windows-gnu` target, `mingw-w64` and `strace`;
- fetches the locked crates into the cargo cache;
- starts the [build warm-up](#build-warm-up).

The SessionStart hook is canceled after 600 seconds.

### Rust version

The image's Rust can be older than a local checkout's (1.97.0 against 1.100.1 on 2026-12-13). The hook reads the Rust version from the first line of `docs/architecture/library-api-surface.tsv` and, when the active one differs, runs `rustup update` (17 s measured, stopped after 300 s).

It warns, naming both versions, when they still differ, because preflight then skips `api-surface`, and clippy and rustfmt can disagree with the merge gate's host. When the list cannot be read, it says so without a warning.

### Build warm-up

A new machine has no `target/`, and the platform keeps none between sessions (measured in four fresh sessions). When its other steps succeeded, the hook starts the builds every later cargo command needs in the background and returns, so the session starts at once. The builds are `xtask`, clippy, and the workspace's test binaries in three stages: `integration` first, then `integration_documents` with `integration_columnar`, then all others.

When a cargo command of the session waits for the build directory, the warm-up stops its running stage within about a second, lets the command go first, and then runs the stage again. Cargo keeps every crate that was already finished.

| Name | Purpose |
|---|---|
| `target/.iqleb-warm` | Appears when the warm-up is done (19 minutes on a 4-CPU machine, one stop included) |
| `target/.iqleb-warm.log` | Holds the output and names each stop |
| `IQLEB_WARM_CACHE=0` | Turns the warm-up off |

The warm-up builds with `CARGO_INCREMENTAL=0` and, after `xtask`, `CARGO_BUILD_JOBS=2` unless the environment sets them. A session without `CARGO_INCREMENTAL=0` builds the workspace crates once more for itself, and then repeats faster. A narrow `integration` test after an edit of `core/src/lib.rs` took:

| `CARGO_INCREMENTAL` | First run | Later runs |
|---|---|---|
| Not set to `0` | 80 s | 15 s |
| `0` | About 63 s | About 63 s |

### Builds and memory

The VM has modest CPU and RAM compared to a local desktop. One cargo-heavy command runs at a time, through `node scripts/watch-command.mjs`.

A `git commit` runs the pre-commit gate, which on a cold `target/` takes longer than a foreground tool call may. Run it in the background through `watch-command.mjs`, without a `timeout` of your own.

`cargo xtask` builds without the conversion engine. Only `gen-cli-docs` needs it, for the CLI's command definition: it runs `xtask` again with the `cli-docs` feature, so its first run in a new `target/` takes minutes.

### Disk

The session disk holds about 70 GiB.

- A full preflight builds with incremental builds off unless `CARGO_INCREMENTAL` is set. `--affected`, if it can narrow the tests, and `cargo xtask test-map run` turn incremental builds on, whatever the variable says.
- `node scripts/prune-target.mjs`, run by hand before a full run or after a merge of `main`, removes the build units that no build used for two hours, such as those of older trees ([Low disk](workflow/developer-commands.md#low-disk)).
- A batch gate leaves about 30 GiB in the batch worktree's `target/`. Before a full sweep, delete the main checkout's `target/` when the disk is short: both together with a sweep's own build can fill a session's disk.

### GitHub access

GitHub is reached through a proxy that holds the credentials.

- The proxy rejects GraphQL, so `gh pr ...` and `gh issue ...` fail. Use `gh api` (REST), the built-in GitHub tools, or the scripts that call `gh api` only, such as [`scripts/agent-issue.mjs`](../../scripts/agent-issue.mjs). A doc that names `gh pr view` or `gh pr create` means the same read or write through one of those, as the `gh` rule in `AGENTS.md` says.
- The proxy refuses to push `refs/verify/*` (HTTP 403), so a sweep run in the cloud is [not recorded](merging.md#sweep).
- The proxy also refuses to delete a branch (HTTP 403), so leave merged branches and do not let a script stop on that step.

[`scripts/merge-batch.mjs`](../../scripts/merge-batch.mjs) reaches GitHub through `gh api` only. Its optional sweep covers Linux only there ([merging](merging.md#sweep)): `pe-imports`, the tests that only Windows compiles, and anything that needs the Windows shell or installer do not run there. Wine and a GNU cross-build do not work for them.

## Permission mode

`bypassPermissions` is not offered in cloud sessions. Start an unattended session in Auto mode.

In Auto mode a classifier approves routine actions and blocks risky ones (force push, `git reset --hard`, piping a download into a shell). A blocked action is not run and the session carries on, so it does not stall waiting for an approval. Narrow `permissions.allow` rules in `.claude/settings.json` still apply in Auto mode; broad ones such as `Bash(*)` are dropped.

Permission settings are the maintainer's to change. The project file:

- sets no `defaultMode`. `"defaultMode": "auto"` or `"bypassPermissions"` in a project settings file takes no effect;
- allows routine local git and test commands (`git fetch`, `git checkout`, `git merge`, `git add`, `git commit`, `node --test`);
- denies destructive commands (`git push --force`, `git reset --hard`) and edits to protected or generated files;
- does not allow `git push`, `gh api` or `node scripts/*`, because everyone who opens the repository would inherit them. To run them without a prompt, set them and the mode in your own user settings file, in your home folder.

The shared Codex settings, `.codex/config.toml`, set no `sandbox_mode` for the same reason. Set yours in the `config.toml` in `~/.codex`.

## Secrets

Never commit a token. A Claude OAuth token (`CLAUDE_CODE_OAUTH_TOKEN`), a GitHub token or an API key goes in the cloud environment's settings, as one of:

- an environment variable, which every command in the session can read;
- a network secret, which the proxy attaches to requests for the hosts it names and the VM never sees.

On a local workstation the same values stay in user environment variables.

## Ending work without a person

An unattended session never ends a turn on `QUESTION:`, because no one is there to answer it. Where `AGENTS.md` would ask, it does one of these instead:

- takes the documented default (the stop rule's default, the issue's text, an owner `DECISION:` comment);
- records the choice and its reason as a comment on the issue and proceeds;
- hands over a decision only the owner may make (a dependency without a `DECISION:`, enabling Actions, a permission change).

To hand over such a decision, the session:

1. posts the question on the issue;
2. adds `status:needs-owner` and removes `status:ready` and `status:in-progress` through the REST labels API;
3. runs `node scripts/agent-issue.mjs release <issue>`, which keeps `status:needs-owner`, so `agent-issue.mjs next` does not offer the question to the next session.

It ends an implementation the usual way: commit through the pre-commit gate, independent review, push, open the PR through the REST API, and merge it through the same API as [`merging.md`](merging.md#what-a-merge-needs) describes.
