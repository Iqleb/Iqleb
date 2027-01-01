# Differential evidence, conformance corpus, moves, and mutation sweeps

Part of [Contributor workflow](../workflow.md). This page covers differential testing, the public conformance corpus, move proofs, and mutation sweeps.

## Differential evidence

A behavior-changing PR shows old versus new with `scripts/diff-run.mjs` instead of a one-off harness. Build the base binary from a clean worktree of `origin/main`, build the head binary, and write a case file:

```json
[{ "id": "c1", "args": ["convert", "{in}/a.csv", "-o", "{out}/a.parquet"],
   "inputs": { "a.csv": "path/to/a.csv" }, "stdin": null,
   "expect": "differs", "ignore": ["a.parquet"] }]
```

```sh
node scripts/diff-run.mjs --old base/iqleb --new head/iqleb --cases cases.json --out report.md
```

Commit the case file under the PR's test folder or paste it in the PR.

Each case runs against both binaries in fresh temp `{in}` and `{out}` directories, with a minimal environment. Standard input is closed, or fed from `stdin`, which is a string or a file path. `inputs` entries may be files or directories.

The script compares:

- the exit code;
- standard output and standard error, after replacing the temp directories, the binary path and `\r\n` with fixed placeholders. Memory-derived figures in refusals are normalized too;
- the SHA-256 of every file created in `{out}`, listed by relative path. A file that only one run creates counts as a difference.

`ignore` lists output paths left out of the hash comparison, for example a Parquet file with an embedded timestamp. Compare a decoded dump in another case instead.

The report gives `same`, `different` and `timeout` counts and a row per differing case, with an excerpt of up to 20 lines for each differing field.

| Exit code | Condition |
| --- | --- |
| 0 | Every case is as expected |
| 1 | Any unexpected difference or timeout, or a case marked `"expect": "differs"` that does not differ. An intended change is therefore recorded in the reviewed case file |
| 2, with a one-line message and the usage, before any case runs | An empty, unreadable or invalid case file, a `--timeout` that is not a positive number, a `--jobs` that is not a positive integer, or an `--out` whose directory is missing or not writable |
| 2, with a one-line message | A binary that cannot be started or an input that cannot be copied |

| Option | Effect |
| --- | --- |
| `--jobs N` | Runs cases in parallel |
| `--timeout <sec>` | Bounds each run (default 120) |
| `--keep` | Keeps the temp directories, with raw standard output and standard error, and lists them for differing cases, because normalization can hide a path leak |

### Comparing every fixture

```sh
node scripts/diff-fixtures.mjs --base-ref origin/main --damaged 1 --out report.md
```

This command builds the base ref and compares it with `HEAD` of the checkout, which is built in place, uncommitted changes included. It converts every fixture to each target that `formats --json` allows, and also runs `inspect --json` on it. The fixtures are those in `core/tests/fixtures`, `cli/tests/fixtures`, `core/fuzz/corpus` and each `--corpus <dir>`.

Each side is a binary (`--base-bin`, `--head-bin`) or a ref (`--base-ref`, `--head-ref`). A side without a binary is built, so `--base-ref REF --head-bin target/debug/iqleb` builds only the base and takes the head from the preflight's `test` step. Two binaries skip every build. `--self-check` runs base against base.

The base must be the `main` that the head merged (`git merge-base origin/main HEAD`). A newer `origin/main` as base reports unrelated changes as differences: a base three weeks of changes away from its head gave 8576 new refusals that did not come from the change under test.

The report header lists `profile`, `base` and `head`: the sha, with `+dirty` for a checkout with uncommitted changes. Identical binaries for a build that changes Rust sources exit 2 (`stale build`), whichever side was built or passed in.

| Profile | Use |
| --- | --- |
| `--profile dev` (default) | Compares two debug builds, which keep the same overflow checks and `debug_assert!`s on both sides |
| `--profile release-fast` | LTO off, 16 codegen units. A PR that changes arithmetic, buffer sizes or timing adds one such run and pastes its digest next to the dev digest |
| `--profile release` | The shipped profile |

On Windows the build copies `iqleb.exe`. The `diff-run` and `diff-fixtures` tests that spawn fake `/bin/sh` binaries are skipped there, since Windows cannot spawn them, and run on Linux and macOS.

### Damaged copies and the digest

`--damaged <seed>` adds, for every fixture, 8 truncated copies (lengths 0..599 or multiples of 1 KiB) and 3 one-byte flips (first 4 KiB, last 4 KiB, anywhere), each run like the fixture itself.

The copies are a pure function of the seed and the fixture, and live in a temp directory removed on exit. They stop at `--damaged-cases` (default 20000) or `--damaged-bytes` (default 64 MiB). A tracked file is never touched.

The report and the last standard output line carry `digest:`, the SHA-256 over the sorted per-case lines. A line holds the id and, for both sides, the exit code, the hashes of the normalized standard output and standard error, and the output hashes. The digest is therefore the same for any `--jobs`.

Quote `refs`, the `--damaged` seed, the `cases:` count and the digest in the PR body. The orchestrator re-runs the command with `--expect-digest <hex>` (16 to 64 digits), which exits 1 and lists the first differing cases on a mismatch.

### New refusals

The report carries `- new refusals: N`, counting the cases whose base exit code is 0 and head exit code is not 0. A case that timed out is counted under `timeout` instead. `diff-fixtures` repeats `new refusals: N` on its standard error line.

The section "Converted before, refused now" has one row per case: case id, fixture, damage tag (`-` for the undamaged fixture) and the first standard error line of the head. The listing stops at 50 rows and ends with "K more not listed"; `N` still counts every case.

`--fail-on-new-refusal` makes `diff-fixtures` exit 1 when `N` is above 0 or a case timed out, and 0 when the only differences are other ones. Without it the exit code is 1 on any difference or timeout, and 0 when there is none. An invalid option or a failed build exits 2 in both cases.

A reader PR quotes `N` from `--damaged 1 --fail-on-new-refusal`; the reviewer can rerun it with `--damaged 2`.

### Target directory of the builds

Both builds use one `CARGO_TARGET_DIR`: `--target-dir DIR`, else `$CARGO_TARGET_DIR`, else `<repo>/target`. The target directory is never deleted. The head is built first and each binary is copied out right after its own build, because the next build overwrites `<dir>/<profile>/iqleb`.

A ref other than a clean checkout of `HEAD` builds in a throwaway worktree that is removed afterward. A base built there costs about 36 s with a warm target directory against 381 s cold.

The cargo arguments are `cargo build --locked --workspace --features iqleb/ts-export --bin iqleb`, plus `--release` for the release profiles. This is the feature set of the preflight's `FULL_TEST_ARGS`, so the preflight's artifacts are reused, where `-p iqleb-cli` would build another feature set from nothing.

### Two trees in one target directory

Two trees built into one target directory are a hazard. Cargo names a workspace crate's artifact, and computes its fingerprint, from paths relative to the workspace root, so another checkout of the workspace writes the same `libiqleb_core-<hash>.rlib`. Freshness is then decided by comparing source modification times with that artifact:

- A throwaway worktree has just been checked out, so its build always replaces the artifact.
- The checkout's sources are older than the replacement, so its next build takes the other tree's library as fresh and links it.

A `cargo xtask preflight --merged`, a mutation sweep or a narrow test then runs base code under the head sha until `cargo clean -p <crate>` or an edit of the crate. Clippy has the same hole: it replays the other tree's cached diagnostics. A build can also fail: one release-fast run that shared a target directory without separation stopped at the base build with 748 errors in `iqleb-formats`.

A build started inside a checkout notices that another checkout built the workspace crates last, and builds them again ([sharing a target directory](developer-commands.md#sharing-a-target-directory)). The separation below is still needed: a tree that has no `IQLEB_CHECKOUT` line, such as an old base, is not protected by that check and is not noticed, and separate files save the rebuild.

#### Guarantee

A script of this repository that builds a tree other than the checkout it runs in never leaves an artifact the checkout's next build can take as its own.

`diff-fixtures.mjs` builds a worktree ref with `RUSTC_WORKSPACE_WRAPPER=/usr/bin/env`. Cargo runs rustc through that pass-through for workspace members only and, as its documentation states, gives their artifacts a different file-name hash. The two trees therefore share every third-party dependency and keep separate copies of every hashed workspace artifact (rlibs, binaries and test binaries under `deps/`).

On Windows, which has no such pass-through program, the ref builds in a target directory of its own inside the script's temp directory, removed on exit. That is a cold build each run.

`scripts/diff-run.mjs` and `scripts/corpus/run.mjs` build nothing. `scripts/fork-merge-check.mjs` builds the `orc-rust` fork, a different workspace. `scripts/mutation-sweep.mjs` edits the checkout in place and writes the original bytes back, which gives the file a newer modification time.

Building any other tree by hand with the checkout's `CARGO_TARGET_DIR` needs the same `RUSTC_WORKSPACE_WRAPPER` or a target directory of its own.

#### Artifacts without a hash

Two workspace crates are the exception: `iqleb-shell-ext` and the `iqleb` library of `src-tauri` are `cdylib` crates. Their `libiqleb_shell_ext.rlib`, `.so` and the like carry no hash and have one fingerprint for both trees, so the other tree's build overwrites them, wrapper or not.

They stay safe for a different reason. Each depends on a workspace crate, that crate's fingerprint differs under the wrapper, and cargo therefore reports `info of dependency iqleb-formats changed` and rebuilds them on each side's next build. The cost is one rebuild of those two crates and a relink of their dependents (`xtask`, `src-tauri`) after each `cargo xtask merge-check`. `diff-fixtures.mjs` does not build them.

A crate of that kind without a workspace dependency would not be protected: reproduced in a scratch workspace, the checkout ran the other tree's code. The xtask test `a_workspace_crate_with_an_unhashed_artifact_depends_on_a_workspace_crate` therefore fails when a workspace member with a `cdylib`, `dylib` or `staticlib` target has no such dependency.

On Windows a binary carries no hash either (`deps/xtask.exe`), so the same holds for it, and the test covers every member with a binary (`cli`, `src-tauri`, `src-tauri/shell-ext`, `xtask`, `bench`). Measured on Windows 11 in a scratch workspace, a binary without a workspace dependency ran the other tree's code after a wrapped build, and one with such a dependency was rebuilt on each side.

#### Wrapper of merge-check

`cargo xtask merge-check` uses the same `RUSTC_WORKSPACE_WRAPPER=/usr/bin/env` for its `cargo test` and `cargo xtask` steps on Unix.

On Windows it is its own pass-through. Each run copies the running `xtask.exe` to `iqleb-rustc-wrapper.exe` in the target directory and names that file as the wrapper. An `xtask` started under that file name runs its arguments as a command and exits with that command's status (`xtask/src/merge_check/wrapper.rs`).

- The file name is fixed because cargo hashes the wrapper's path. With the path of the running executable, which `preflight` and `merge-check` move aside to `xtask-running-<pid>.exe`, every run would write a new copy of the workspace artifacts.
- `xtask.exe` itself cannot be the wrapper, because the worktree's `cargo xtask` steps relink that file while other wrapped rustc processes still run from it.
- A copy that fails because another run is using the file leaves that run's wrapper in place.

`cargo clippy` sets `RUSTC_WORKSPACE_WRAPPER` itself, so the clippy steps of `merge-check` add `--cfg=iqleb_merge_check_tree` to the lint arguments. Clippy records `CLIPPY_ARGS` as an input of every workspace crate, and the checkout's next clippy run re-lints them.

A target directory per ref, keyed by commit, would give the same guarantee at a higher cost: a cold base build (381 s on 4 CPUs) and a second copy of every dependency in each session. The wrapper adds no build time, because a fresh worktree recompiles the workspace crates in any case.

#### Disk use of the wrapper's copies

The wrapper's copies stay in the shared target directory. The table was measured with `node scripts/diff-fixtures.mjs --base-ref origin/main` (dev profile, `CARGO_BUILD_JOBS=1`) on a target directory whose head build was already fresh, as `du -s target` before and after plus the size of the files the run wrote (`find target -type f -newer <marker>`):

| `CARGO_INCREMENTAL` | Base build | Written by the base build | Growth on a repeat run |
| --- | --- | --- | --- |
| `0` | 91 s | 720 MiB | 0 MiB (13528 MiB before and after: the copy replaces the previous run's) |
| unset (incremental on) | 115 s | 1611 MiB | 884 MiB (13528 to 14412 MiB, all under `debug/incremental`, which grew from 3799 to 4683 MiB) |

The first such build in a target directory adds the whole copy: 4933 to 6320 MiB (+1387 MiB, 966 MiB of it `debug/incremental`) with incremental compilation on.

Run it with `CARGO_INCREMENTAL=0`, or recover the incremental directories with `cargo xtask clean --agent` ([Low disk](developer-commands.md#low-disk)). Changing `CARGO_INCREMENTAL` between runs also rebuilds the head's workspace crates once, because cargo keeps the two settings' artifacts apart.

### Measured cost and a shape the damage misses

Two release-fast binaries, built in separate worktrees with separate target directories, were compared with `--base-bin` and `--head-bin`, `--damaged 1 --fail-on-new-refusal`, on Linux:

| Inputs | Cases | Same | Different | New refusals | Wall-clock time of the compare |
| --- | --- | --- | --- | --- | --- |
| repository fixtures | 25590 | 25590 | 0 | 0 | 3 min 03 s |
| fixtures plus the corpus cache | 34350 | 34339 | 11 | 0 | 4 min 56 s |

- Each release-fast build took 3 to 5 min cold.
- `node scripts/corpus/fetch.mjs` took 34 s on normal download hosts and fetched 1032 files. The corpus run covers all of them.
- The 11 differences of the corpus run are one file, the POI `clusterfuzz-testcase-minimized-POIHSSFFuzzer-4657005060816896.xls`, in its 10 conversions and the inspection. Only standard error differs; the exit codes match.

The head of this comparison had a known defect with a `.xls` workbook whose globals substream has no `EOF` record, and the command listed no new refusal for it: the fixtures and their truncations and flips do not reach that shape. To reach it, copy a valid `.xls`, drop the `EOF` record that closes the globals substream and leave the sheet substreams in place. `--damaged` has no such mutation kind; the case `xls_no_eof_globals` of the `valid_shapes` [corpus family](#seeded-generated-corpora) generates such a workbook.

### Seeded generated corpora

A PR that reports 50 or more generated inputs does not leave the generator in session scratch. It uses or adds a family of `tools/mockdata` and pastes the line the command prints, next to the `diff-fixtures` digest:

```sh
uv run --project tools/mockdata python -m mockdata corpus delimited --seed 1 --count 300 --out "$DIR"
node scripts/diff-fixtures.mjs --base-bin base/iqleb --head-bin head/iqleb --corpus "$DIR" --out corpus.md
```

In Windows PowerShell 5.1, replace `"$DIR"` with `"$env:DIR"` (after `$env:DIR = ...`) or a literal path outside the checkout (`base/iqleb.exe` / `head/iqleb.exe` when naming Windows binaries):

```powershell
uv run --project tools/mockdata python -m mockdata corpus delimited --seed 1 --count 300 --out "$env:DIR"
node scripts/diff-fixtures.mjs --base-bin base/iqleb.exe --head-bin head/iqleb.exe --corpus "$env:DIR" --out corpus.md
```

The `corpus` command prints:

```text
corpus delimited seed 1 count 300 digest <64 hex digits>
```

A reviewer runs the same command with the printed seed and count into an empty directory outside the checkout and compares both digests. Families, named cases and the digest recipe are in [mock-data.md](../../engineering/mock-data.md#seeded-defect-corpora). A one-off recipe under 50 files stays in the PR text.

## Public conformance corpus

A reader change is also replayed against real files from public test suites, not only generated ones. `scripts/corpus/manifest.json` pins each source by repository, full commit sha and per-file SHA-256. No corpus file is committed and none ships with the product. Sources, licenses and the selection are in [conformance-corpus.md](../../engineering/conformance-corpus.md).

```sh
node scripts/corpus/fetch.mjs                      # cache outside the repository, every sha256 verified
node scripts/corpus/run.mjs --base-bin base/iqleb --head-bin head/iqleb --out corpus.md
node scripts/corpus/run.mjs --single head/iqleb    # exit code, error kind and message per case,
                                                   # compared with scripts/corpus/expected.json
```

The cache defaults to the user cache directory (`$IQLEB_CORPUS_CACHE` overrides it). `fetch.mjs` refuses a cache inside the repository (exit 2) and any file whose hash differs from the manifest (exit 1).

`run.mjs` converts every cached file to every target `formats --json` allows, runs `inspect --json` on it, and classifies each case as `same`, `output changed`, `exit code changed`, `message changed` or `crash or timeout`.

| Exit code of `run.mjs` | Condition |
| --- | --- |
| 0 | Every case is `same`, or with `--single` every case in `expected.json` matches |
| 1 | Any other class, or with `--single` a case that differs from `expected.json` or did not run |
| 2 | An invalid option, a cache without a usable file, or another error that stops the run |

Quote the counts and `digest:` in the PR for a reader change. A crash or hang on a public file is an ordinary bug issue, not a security report.

## Proving a code move

```sh
node scripts/move-proof.mjs --base origin/main --keep <parent.rs> --new <dir> [--old <file>...]
```

This command prints the Markdown block for a split PR and exits 1 unless it ends `MOVE PROOF: IDENTICAL`. Invalid usage or a file that cannot be read exits 2. Paste the output in the PR. It reads Rust only.

| Option | Files |
| --- | --- |
| `--old` | A file at `--base` |
| `--keep` | A file present at both ends |
| `--new` | A file, a directory (every `.rs` file under it) or a glob, read from `--head` (default: the work tree). A new file with the same bytes as at base is skipped |

The proof compares the multiset of statement-level units, cut at `;`, `{` and `}`.

- Not a difference: a rustfmt rewrap, which is listed as rewrapped, and a trailing comma.
- Ignored: `use` and `mod name;` statements with the attributes in front of them, visibility prefixes, `//!` lines, and an inline `mod tests {` (or `*_tests`) wrapper with its closing brace.
- A difference: a changed, added or removed comment, and a function or `#[test]` name that is added, lost, renamed or duplicated.
- A `super::` that became `crate::`, or a match arm that rustfmt rewrote, shows up as residue to explain in the PR.

### Comparing the test names

Save `cargo test -- --list` at base and head and pass `--list-old <file> --list-new <file>`; the script never runs cargo. The listed names must match exactly, or by last path segment with `--strip-module-segments` (for tests that moved into a new module).

### Compiling instead of testing

For a PR that only moves code, a compile can replace the workspace `test` in `cargo xtask preflight`:

1. Save `cargo test -- --list` at base and head.
2. Save the proof, with `--base` the merge base and `--head HEAD`: `node scripts/move-proof.mjs ... --list-old <file> --list-new <file> > proof.md`.
3. Run `cargo xtask preflight --moved-only proof.md`.

The preflight then runs `cargo test --workspace --no-run` with the flags of the full test, and still runs the tests of `xtask`. It prints `test: moved-only [proof <sha>]`.

It falls back to the full `test` and prints why unless all of these hold:

- the proof has `TEST LISTS: LISTS-IDENTICAL` and ends `MOVE PROOF: IDENTICAL`;
- the proof's base is the merge base with `origin/main`, its head is `HEAD`, and the work tree is clean;
- the proof covers every changed path, apart from paths that cannot affect the test, such as docs;
- `other-platform` will run. A missing target or linker, `--skip other-platform` and `--allow-skip other-platform` each cause the fallback.

See [`ci-jobs.md`](../../ci/gates/ci-jobs.md#full-preflight-diff-skips).

## Mutation sweeps

`node scripts/mutation-sweep.mjs --list mutations.json` applies one mutation at a time and prints the Markdown table for the PR. The list is a JSON array of `{ "id", "file", "from", "to", "command" }`, with an optional `line`:

- `from` must occur exactly once in `file`, or on `line` when the entry gives one. Otherwise the verdict is `invalid`.
- `to` may be empty, which deletes `from`.
- `command` runs through `sh -c` in the repository root with standard input closed under `scripts/watch-command.mjs`.

Each distinct command runs unmutated first. A red baseline aborts the sweep with exit 2 and prints the names of the failing tests, or the last 20 lines when it finds none.

Start the sweep itself with `node scripts/watch-command.mjs --heavy -- node scripts/mutation-sweep.mjs ...`; the commands it runs inherit that hold.

A survivor needs a test or a written reason that the mutant is equivalent.

[`pr-body-check`](../../ci/gates/pr-and-script-gates.md#defects) says which PR bodies need a sweep.

| Exit code | Condition |
| --- | --- |
| 0 | The sweep finished. Without `--fail-on-survivor` this includes survivors and `compile-error` rows; `timeout` and `invalid` rows never change the exit code, so read the table |
| 1 | An `error: <message>` row, or with `--fail-on-survivor` a `survived` or `compile-error` row |
| 2 | Invalid options or list, or a red baseline |
| 130 or 143 | Stopped by SIGINT or SIGTERM |

`--verify-body` has [its own exit codes](#replaying-the-block-of-a-pr).

### Options

| Option | Effect |
| --- | --- |
| `--timeout <sec>` | Limit of one run (default 900) |
| `--margin <sec>` | Default 300. A mutant run is killed after `min(--timeout, 3 x baseline + --margin)` seconds, where the baseline is the unmutated run of the same command |
| `--only <id,...>` | Runs only these ids |
| `--out <file>` | Also writes the output to a file |
| `--root <dir>` | Directory that the files and commands are relative to (default: the repository root) |
| `--fail-on-survivor` | Exits 1 when any mutation survived or is a `compile-error` |

### Verdicts

| Verdict | Meaning |
| --- | --- |
| `killed` | Non-zero exit, with failing tests counted from cargo output |
| `survived` | The command passed with the mutant in place |
| `timeout` | The run reached its limit |
| `invalid` | The mutation could not be applied |
| `compile-error` | The mutant did not build |
| `error: <message>` | The run itself failed, for example because a log cannot be read or a child cannot be spawned |

A `compile-error` row is a finding, not a kill: the mutant says nothing about the tests. The log of such a run shows `error[E`, `could not compile`, or a failed build (a `Compiling` line, no `Running` line and no failing test). Change the mutation until it compiles.

`pr-body-check` refuses a table row with that verdict unless the row says `removed` or `invalid`. It also refuses every entry of the `mutation-sweep-v1` block whose verdict is not `killed` or `survived`, unless a `Removed mutants: <id>, <id>` line lists its id. With `--pending` it also accepts `not run` ([sweep block claims](../../ci/gates/pr-and-script-gates.md#sweep-block-claims)).

Any exception while a mutant runs is caught: the original bytes are restored, the row reads `error: <message>`, the later mutants still run and the exit code is 1.

A run's output is read from the end only: the last 64 KiB of the log. A run that printed more is marked `output truncated` in the failing-tests column and keeps its verdict (`killed` when the command failed), and failing tests are counted in the kept tail.

The list file and the `--changed-since` diff are read whole. Git output over 256 MiB stops the sweep with exit 2.

### Restoring the files

The original bytes of the file are restored after every run, on SIGINT and SIGTERM, and at the next start from `<os tmp>/iqleb-mutation-sweep/<sweep>/<id>.orig`, so uncommitted edits in the mutated file survive. Never revert a mutation with `git checkout --`.

`<sweep>` is root hash, pid and start time. Only a backup whose sweep process has died is restored, so concurrent sweeps do not disturb each other.

While it runs, the sweep holds the marker `<git dir>/iqleb-mutation-sweep/<pid>` and removes it on exit, including on SIGINT, SIGTERM and errors. The agents' Stop gate (`scripts/agent-hooks/gate-changed.mjs`) skips its checks while a marker names a live process, so it does not ask for a fix to a mutant, and ignores a marker whose process has died.

### Incremental builds

A list with three or more mutants whose command calls `cargo` builds with `CARGO_INCREMENTAL=1`, also where the environment sets `0`, as many cloud sessions do. Otherwise every mutant compiles its whole crate again. A command that sets the variable itself (`CARGO_INCREMENTAL=0 cargo test ...`) keeps its value. A shorter list keeps the setting of the environment, because the first incremental build costs more than it saves there.

When the sweep ends, it deletes the incremental caches it added to the target directory (`$CARGO_TARGET_DIR`, else `$CARGO_BUILD_TARGET_DIR`, else `target/`) and leaves older ones alone. A later sweep does this for a sweep that was killed, and for a cache that a compiler wrote to in the last 15 minutes.

A cache that another build added there after the sweep started counts as added too; losing it costs one slower build.

### The mutation-sweep-v1 block

After the table the sweep prints a fenced `mutation-sweep-v1` block: one JSON array with, per mutation, `id`, `file`, `line` (when the list gave one), the full unclipped `from` and `to`, `command` and the `verdict` the run produced. Paste it into the PR unchanged instead of retyping the table. `--out` writes it to the file too, and the array runs again as a `--list` file.

### Replaying the block of a PR

`--verify-body <file|->` re-runs a PR body's block. It reads the body (`-` is standard input), extracts the fenced `mutation-sweep-v1` block, runs the selected entries through the same sweep, and prints `<id>: MATCH` or `<id>: DIFFERENT (claimed killed, got survived)` per entry. The files are restored byte for byte as in every sweep.

| Exit code | Condition |
| --- | --- |
| 0 | Every replayed entry is a `MATCH` |
| 1 | Any `DIFFERENT` |
| 2 | Invalid options, the block is missing or is not a JSON array of entries with `id`, `file`, `from`, `to`, `command` and `verdict`, or the baseline is red |

By default it replays every entry not claimed `killed` plus a seeded sample of 5 claimed `killed` entries:

| Option | Effect |
| --- | --- |
| `--sample <n\|all>` | Sets the sample size; `all` replays everything |
| `--seed <n>` | 0 to 4294967295, default random. Makes the pick repeatable |
| `--only <id,...>` | Restricts the set the sample is drawn from |

It prints `mutation-sweep: seed <n>, replaying <ids>` on standard error, so a rerun with that seed replays the same ids.

`--verify-body` cannot be combined with `--list`, `--changed-since`, `--cmd` or `--dry-run`. `--sample` and `--seed` need `--verify-body`.

### Generating mutations from a diff

`--changed-since <ref> --cmd <command>` replaces `--list`. It mutates the lines that `git diff -U0 <ref>...HEAD` adds or changes in non-test, non-generated `.rs` files. Renames are followed. No line to mutate exits 0 with a message, and an unresolvable ref exits 2.

It skips:

- deletions, comments and attribute lines;
- a file that a `#[cfg(test)]` or `#[cfg(all(test, ...))]` `mod name;` in its parent declares, directly or through a `#[path]` or a test-only parent;
- a file with `#![cfg(test)]`;
- the lines of an inline `#[cfg(test)]` item or a `#[test]` function;
- a line that is a `use` or a `const NAME: &str`, or holds `format!`, `write!`, `writeln!`, `print!`, `println!`, `eprint!`, `eprintln!`, `panic!`, `assert*!`, `debug_assert*!`, `unreachable!`, `todo!` or `unimplemented!`.

Code under `#[cfg(not(test))]` and `#[cfg(any(test, ...))]` is mutated. String and char literals and `//` tails are masked before matching. A string that spans lines and an `if` condition that spans lines are not recognized.

The swap operators come first, each used when it is found once on a line: `==`/`!=`, `&&`/`||`, `<`/`<=`, `>`/`>=`, `+`/`-` and `true`/`false`.

The further operators follow in this order. Each applies only when it is found once on the line, except where a maximum is given:

1. `!` removed.
2. `.min(` and `.max(` swapped.
3. The one integer literal other than 0 on a line that has `<`, `>`, `..`, `min`, `max`, `take`, `skip` or `len()` moved to n+1 and n-1 (n-1 only above 1).
4. The condition of an `if` or `else if` line (not `if let`, not a let chain) replaced by `false`.
5. A one-line call statement `path(args);` or `path(args)?;` deleted.
6. `break;` turned into `continue;`.
7. `saturating_add`, `saturating_sub` or `saturating_mul` turned into the `wrapping_*` call, and `saturating_mul` also into `saturating_add`.
8. A one-line match arm `Pattern => expr,` that is not the last arm and does not start with `_` or `|` deleted, so it falls to the wildcard. Without a wildcard the row is `compile-error`.
9. One alternative dropped from an arm pattern `A | B | C =>` or a `matches!(x, A | B)`: first, middle and last, at most 3 per pattern.
10. `a.div_ceil(b)` for a path or call receiver and operand turned into `a / b`, parenthesized where precedence needs it.
11. Each `.max(<number>)` or `.min(<number>)` removed, at most 3 per line.
12. The condition of an arm guard `Pattern if cond =>` replaced by `false`.

Swapped arguments and an `if` condition replaced by `true` are left out, because measured mutants of both kinds were mostly compile errors or equivalent.

A diff is capped at `--max-mutants <n>` (default 150) and, with `--max-per-100 <n>`, at n per 100 changed lines that are not blank, comments or attributes. The cut keeps the order above and is reported on standard error as `capped at N of M`.

`--dry-run` prints the generated table and `mutation-sweep-v1` block with the verdict `not run`, runs no baseline and no mutant, and exits 0.

Hand mutants are still needed for swapped arguments, indices and cache keys, dropped multipliers, a `while` turned into `if`, and anything that spans lines.

### Number of generated mutants

Measured with `--dry-run --max-mutants 100000` on 40 consecutive first-parent merges of `main`: 994 mutants, in 21 of the merges. Operators 7 to 12 of the list above contribute 133 of them, every one on a non-test added line and none on a comment or string.

Measured with `--dry-run` on three merged diffs, counting non-test added Rust lines from `git diff -U0`, with the swap operators alone and with operators 1 to 6 added:

| Added lines | Swap operators | With operators 1 to 6 | Mutants per 100 lines |
| --- | --- | --- | --- |
| 268 | 31 | 75 | 11.6 to 28.0 |
| 31 | 3 | 4 | 9.7 to 12.9 |
| 126 | 6 | 11 | 4.8 to 8.7 |

Generating the list took about 0.1 s each. The run time grows with the mutant count, at one test run per mutant.

Two small diffs were run for real, with `--root` a worktree at the merge and a scratch `CARGO_TARGET_DIR`:

| Command | Target directory | Mutants | Result | Time |
| --- | --- | --- | --- | --- |
| `cargo test -p iqleb-core --lib read::` (the 31-line diff) | cold | 4 | 2 killed (`==` to `!=`), 2 survived | 799 s |
| `cargo test -p iqleb-core --test csv_header_columns_budget` | warm | 1 | killed (`.min(` to `.max(`) | 50 s for the baseline and the mutant |

The two survivors are `false` to `true` and the deleted statement `attributes.with_checks(false);` in `xml_attributes.rs`, which only changes the cost of the duplicate-attribute check, not any output.

None of the 5 was a `compile-error`. Two small diffs give too few mutants to rate each operator: the compile-error and equivalence rates of the `if` condition, statement, `!` and constant operators are unmeasured on a larger diff.

### Time of a sweep

Name the narrowest `--lib` and `--test` filters that reach the changed code. A full preflight test command per mutant is far slower (916 s recorded for the `test` step), and a command that does not reach the code leaves the mutants alive.

Measured on one reader PR with 4 CPUs, a debug build and a scratch `CARGO_TARGET_DIR`. The diff adds 173 lines under `core/src/read`: 57 in `formula.rs` and 116 in the test-only `formula/overrun.rs`. The sweep ran 40 mutants, 12 in `formula.rs` and 28 in `overrun.rs`. That is 23 per 100 changed lines, or 21 per 100 for the 57 `formula.rs` lines alone.

| Command | Target directory | Time of the sweep | `formula.rs` mutants killed |
| --- | --- | --- | --- |
| `cargo test -p iqleb-core --lib read::excel::xls::formula && cargo test -p iqleb-core --test integration_documents xls_formula` | warm | 349 s for the baseline and 40 mutants, 8.5 s per run | 11 of 12 |
| `cargo test -p iqleb-core --test integration_documents xls_formula` | cold | 1,016 s | 4 of 12 |

These 40 mutants include a file that only a `#[cfg(test)] mod` declares. The sweep skips such files: on the same diff it generates 16 mutants, all in `formula.rs`.

The sweep passes the command to `sh -c`, where `&&` works. To run the first command by hand in PowerShell 5.1, run the two `cargo test` commands separately or use `;` with `$LASTEXITCODE` checks, since `&&` is invalid there.
