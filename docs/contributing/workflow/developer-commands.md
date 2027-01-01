# Developer commands, product runners, and trying a merge

This page covers the `cargo xtask` commands that run the three Iqleb products, cleaning and low disk space, the build profiles, sharing a target directory, and testing a merge without committing it. It is part of the [contributor workflow](../workflow.md).

## Developer commands and product runners

One command runs or builds each product (CLI, Desktop, Explorer), all of them together, or cleans their output:

```sh
# CLI: run with forwarded arguments
cargo xtask run cli [-- <args>...]             # or: pnpm cli [-- <args>...]

# Desktop: build frontend assets and launch app
cargo xtask run desktop                        # or: pnpm desktop
cargo xtask run desktop --dev                  # or: pnpm tauri dev (hot reload)

# Explorer: build and stage shell extension
cargo xtask run explorer [--probe] [-- <files>]   # or: pnpm explorer

# All: build and verify CLI, Desktop, and Explorer in one invocation
cargo xtask run all                            # or: pnpm all / pnpm build:all
cargo xtask build-all

# Clean: purge node_modules/.vite, dist/, and the staging folders in target/
cargo xtask clean                              # or: pnpm clean
```

`--probe` reads the context menu of a sample picture from the staged extension, and file arguments that of those files. Both work on Windows only. Elsewhere the command builds and stages the extension and prints a note instead.

### Cleaning

Every `clean` mode removes a symbolic link as a link: it never follows one and never changes the permissions of its target. Before it deletes read-only files and directories inside the cleaned directory, it makes them writable for the owner only.

`cargo xtask clean --agent` recovers disk in a container with a small allowance. It deletes only `incremental` directories under `$CARGO_TARGET_DIR` (else `target/`), `core/fuzz/target` and `src-tauri/target`, then prints each path with its size and `freed <N> MiB; <M> GiB free on <mount>`. Cargo rebuilds the caches, so the next build in that tree is slower.

Two options change what `clean --agent` does. Without `--agent`, both are refused:

| Option | Effect |
| --- | --- |
| `--dry-run` | Prints the same lines and deletes nothing |
| `--deep` | Removes the whole target directories of a linked worktree, for example a finished one with its own `CARGO_TARGET_DIR`. It is refused in the primary checkout |

`clean --agent` protects directories that it must not delete:

- A `CARGO_TARGET_DIR` that is the repository root, an ancestor of it, a home directory or a symlink is refused, and symlinks are never followed.
- Only directories holding `CACHEDIR.TAG` or `.rustc_info.json` are treated as cargo target directories. A default one without the marker is skipped with a printed line. A `CARGO_TARGET_DIR` without it is an error that deletes nothing.

### Builds without incremental data

Try `clean --agent` first when disk is short. If free disk is still below the preflight's disk floor for the stages it will run ([Low disk](#low-disk)), export `CARGO_INCREMENTAL=0` (`$env:CARGO_INCREMENTAL = "0"` in PowerShell) for the session. Measured with the `iqleb-core` integration tests:

| | Incremental | `CARGO_INCREMENTAL=0` |
| --- | --- | --- |
| Target directory after a cold build | 3,260 MB | 1,501 MB |
| Time of the cold build | | About 25 s less |
| Rerun of the integration binary | 14 s | About 100 s |

Keep `debug = "line-tables-only"`: `debug = 0` loses `file:line` in backtraces.

### Debug information

Debug builds carry line tables for this workspace's crates and no debug info for dependencies, so that the many test binaries stay small. Backtraces still print `at path:line:col` for workspace frames. To take a debugger into a dependency:

```sh
cargo --config 'profile.dev.package."*".debug=2' test -p iqleb-core
```

In Windows PowerShell 5.1, inner quotes must be escaped for native executables:

```powershell
cargo --config 'profile.dev.package.\"*\".debug=2' test -p iqleb-core
```

A change to `[profile.dev]` makes the next debug build start from scratch and leaves the old files in place; delete `target/` once if disk is tight.

### Low disk

A full disk shows up as `could not compile ... integration` and `unclosed delimiter` (truncated source files), not as a disk error.

#### The disk floor of preflight

Every `cargo xtask preflight` run prints `free disk: <N> GiB on <mount>` first. The fast profile only prints it.

The full profile then stops with exit 1 before any build when free space is below the floor for the stages it will run. The message names `cargo xtask clean --agent` and `CARGO_INCREMENTAL=0`. The full profile checks again before the `test` step.

| Stages that will run | Floor | Basis |
| --- | --- | --- |
| workspace `test`, `clippy-features` or `fuzzing-build` | 10 GiB | A reported figure, not measured for this check: 8 to 10 GiB for a cold workspace test build |
| only `clippy`, `other-platform` or the xtask-only `test` | 7 GiB | Measured: `target/` at 5.9 GiB after a cold run and 6.4 GiB after a second run that added `other-platform` (of which the Windows target is 0.4 GiB) |
| no cargo stage (docs, frontend or `--skip` leave only node stages) | no check | |

`--skip test`, a diff-safe skip and `--all-steps` change the stages that will run, and so the floor. Two variables change the check:

| Variable | Effect |
| --- | --- |
| `IQLEB_PREFLIGHT_MIN_FREE_GIB=<N>` | Replaces the floor with `N` GiB for any run with a cargo stage; `0` turns the check off |
| `IQLEB_PREFLIGHT_DF_TIMEOUT_MS=<ms>` | Changes the 5-second limit of `df` |

Free space is read with `df -Pk`, killed after 5 seconds. It is reported as `free disk: unknown` when `df` is missing, fails or hangs (as on Windows). The run then continues and the `test` re-check is skipped.

#### Incremental data in the full profile

When `CARGO_INCREMENTAL` is not set, the full profile sets `CARGO_INCREMENTAL=0` for the cargo commands it starts. It prints `incremental builds: CARGO_INCREMENTAL=<value>` on every run.

Setting the variable yourself, to `0` or `1`, keeps your choice, except in an `--affected` run that selects tests by the [test map](../../ci/test-map.md): that run always sets `1`, as `cargo xtask test-map run` does. The fast profile never changes the variable.

A cold full run with incremental builds on wrote 53 GiB to `target/` (25 GiB of it incremental data) and filled a disk with 58 GiB free. The same run with them off peaked at 34 GiB.

A checkout whose commit gate builds with incremental data rebuilds the workspace crates once when a full run follows, because [cargo keeps the two settings' artifacts apart](evidence-and-sweeps.md#disk-use-of-the-wrappers-copies). Set the variable for the whole session to avoid that.

#### Recovering space

Recover space in this order, rerunning after each step:

1. Run `cargo xtask clean --agent` (incremental caches), then `cargo xtask clean --agent --deep` in a finished linked worktree.
2. Run `export CARGO_INCREMENTAL=0` (`$env:CARGO_INCREMENTAL = "0"` in PowerShell) for the session. [Builds without incremental data](#builds-without-incremental-data) gives the savings.
3. Run `node scripts/prune-target.mjs`, described below.
4. Run `cargo clean -p <crate>` for a crate you are not changing.
5. Delete extensionless executables under `target/debug/deps` (stale test binaries named `<name>-<hash>`); cargo relinks the ones it still needs.
6. As a last resort, set `CARGO_PROFILE_TEST_DEBUG=0` (`$env:CARGO_PROFILE_TEST_DEBUG = "0"` in PowerShell). It shrinks the test binaries but loses `file:line` in backtraces, for the reason in the `debug = 0` comment of the root `Cargo.toml`.

#### Pruning old units

`node scripts/prune-target.mjs` removes the unit folders under `debug/build` of `$CARGO_TARGET_DIR` (else `target/`) that no build used for two hours. `--hours <n>` changes the cut-off, `--target <dir>` the target directory.

Cargo never removes the units of an older tree, so they pile up after a merge of `main` or a long session. A cloud checkout with a built 30 GiB cache reached 54 GiB after one merge of 218 commits and one full preflight. The prune freed 28 GiB (413 units) with no rebuild afterward.

A unit it removes by mistake is built again, so the cost is time, never a wrong result. Two rules apply:

- Do not run it while a cargo command started more than the cut-off ago is still running.
- Keep the cut-off above the time since the last whole build. A narrow test touches few units: `--hours 0.2` after one removed 26 GiB of a cache that then took a warm-up to rebuild.

#### A crate missing from the cargo cache

A crate missing from the offline cargo cache is not a disk problem. In a fresh cloud container the first preflight can fail `third-party-notices`, `network-crates` or `test` on a crate such as `alloca v0.4.0` that `cargo metadata --offline` or `cargo tree --offline` cannot find.

Run `cargo fetch --locked` and rerun. The remote session-start hook does this when its offline probe misses a crate ([`Sandbox resources`](../../ci/host-resources.md#sandbox-resources)).

### Dependency optimization

The `dev` and `test` profiles build third-party dependencies at `opt-level = 2` (`[profile.dev.package."*"]` in the root `Cargo.toml`), because the engine tests spend their time there. The workspace crates stay at `opt-level = 0`: `"*"` does not match them, and optimizing `iqleb-core` makes every non-incremental rebuild of it about five times slower.

The `[profile.dev.package]` table after it returns 72 dependencies to `opt-level = 0`. Of these, 68 are macros, build tools and desktop UI crates whose code never runs in the engine; the other 4 are Arrow kernels that hardly run in a test.

Measured on one 4-CPU, 16 GB cloud machine with two build jobs and `CARGO_INCREMENTAL=0`:

| | All at 2 | With the table |
| --- | --- | --- |
| Cold workspace test build | 1,608 s | 903 s and 1,014 s (two runs) |
| Workspace test rebuild after a one-line `iqleb-core` change (mean of 3) | 243 s | 248 s |
| `integration_columnar` | 298 s, 295 s | 298 s, 300 s |
| `integration_text` | 195 s, 214 s | 191 s, 199 s |
| `integration_documents` (mean of 3) | 30 s | 29 s |

The rebuild is about 2% slower, probably because macros now expand unoptimized.

Most of a one-line rebuild is the compiler checking and generating `iqleb-core` and its test binaries, which the table does not touch; linking takes under a second per binary. With `CARGO_INCREMENTAL=1` the same rebuild takes 84 s, for about 5 GB more in the target directory.

Add a crate to the table only when it is slow to compile and the engine tests do not depend on its speed. Compare the affected test binary before and after by running the two versions alternately: whole runs on a cloud machine differ by 15% or more, and single binaries by more.

`cargo` prints a warning for an entry that matches no package, such as after an upgrade; remove or update it.

### Sharing a target directory

Reuse one `CARGO_TARGET_DIR` across sessions on the same host rather than starting each in an empty one. Several worktrees may share it, one after another.

`.cargo/config.toml` sets `IQLEB_CHECKOUT` to the path of the checkout. The workspace crates that build on no other one (`iqleb-addon-author`, `iqleb-formats` and `iqleb-image`) read it, as do the build scripts of `cli` and `src-tauri`. Cargo therefore builds the workspace crates again when another checkout built them last. Without that, cargo goes by file dates and can run the code of the other checkout.

Three limits apply:

- Do not run builds or tests of two worktrees at the same time in one target directory. The files have the same names, so one can replace a test program that the other has built and not yet run. Start them with `node scripts/watch-command.mjs --heavy`, which lets one run at a time. `cargo xtask preflight`, even when you start it directly, and a commit gate that runs the fast profile take [the build slot](../../ci/local-preflight.md#the-build-slot) automatically.
- Start cargo inside the checkout. With `--manifest-path` from another folder cargo does not read this configuration.
- Every checkout that shares the directory needs this configuration. After a build of an older branch, update the file dates in your own checkout: `git ls-files -z | xargs -0 touch -c`. Merge `origin/main` into the older branch to prevent it next time.

## Trying a merge

To learn whether a branch merges cleanly, run `git fetch origin main`, then `git merge-tree --write-tree HEAD origin/main` (git 2.38 or newer). It prints a tree id and exits 0 when the merge is clean, and exits 1 listing the conflicted paths when it is not.

To build or test the merged tree, run `git merge --no-ff --no-commit origin/main` in a throwaway worktree and `git merge --abort` afterward.

Neither command creates a merge commit, so neither runs the gate. The merge you commit still goes through the gate; `--no-verify` is not the way to skip it.

### When GitHub reports a conflict

GitHub's server-side merge ignores `merge=union` (see [hot files](../../architecture/concurrency-and-hot-files.md)), so a clean local `git merge-tree` does not mean GitHub will merge. When GitHub reports such a PR `dirty`:

1. Merge the base locally.
2. Run `cargo check -p iqleb-core -p iqleb-cli --tests` or `cargo xtask merge-check` on the merged tree.

Do not retry the API merge or `update_pull_request_branch`.

GitHub's `mergeable_state: unknown` is computed lazily and is never evidence in either direction. Run `git merge-tree` instead, which still cannot see a conflict that only a `merge=union` file hides.

### Conflicts in generated files

Resolve a conflict in a generated file on the hand-written source side first (`core-formats/src/`, `src-tauri/src/ipc_contract.rs`, `xtask/src/agent_skills/`, the CLI command definition). Then take either side of the generated file and regenerate it; never hand-merge its markers:

| Command | Files it owns |
| --- | --- |
| `cargo xtask gen-cli-docs` | `completions/` and `man/man1/` |
| `cargo xtask gen-frontend-formats` | `src/formats.generated.ts` |
| `cargo xtask gen-ipc-contract` | `src/ipc.generated.ts` |
| `cargo xtask gen-site-data` | `website/data/formats.json`. It keeps the `since` values already in the file, so take the side that has them |
| `cargo xtask gen-agent-skills` | `.agents/skills/**` and `.claude/skills/**` |

`docs/reference/cli.md` is hand-written, not generated, and is resolved by hand. For a conflict in a test registry, see [Registry files](testing-and-placement.md#registry-files).

In 247 merges, 2 conflicted in generated files, and `gen-cli-docs` reproduced the committed files byte for byte on both parents and the result.
