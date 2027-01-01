# CI pipeline gates

This page links the specifications of the gates, classifiers, static checks and PR verification scripts in CI and the local preflight, and describes the `node-script-tests` gate. For the overall pipeline, see [`ci/README.md`](README.md) and [`docs/ci.md`](../ci.md).

## Gate guides

| Guide | Covers |
|---|---|
| [`gates/ci-jobs.md`](gates/ci-jobs.md) | `changes`, `ci-ok`, `msrv`, `merge-check`, [diff skips](gates/ci-jobs.md#full-preflight-diff-skips), `api-surface`, `closure-copies`, `registration`, `unused-deps`, `unused-pub`, `alloc-lint`, `module-graph`, `supply-chain`, `python-mockdata`, `docs-lint`, `test-hygiene`, `conflict-markers`, and comment-only source diffs. |
| [`gates/pr-and-script-gates.md`](gates/pr-and-script-gates.md) | `pr-body-check`, `review-packet`, withheld hooks, `resolver-selfcheck`, `issue-yield`, label schema, `throughput-numbers`, `agent-issue`, the mutant time limit, `staged-guard`, README conversion matrix, fuzzing, and the cost of the sweep operators. |

## Resolver selfcheck

`scripts/ci/resolver-selfcheck.mjs` composes `pr-body-check`, `withheld-check`, `alloc-lint`, claims checks, and test-hygiene checks on the pushed head before review. Full specification and flags: [Resolver selfcheck](gates/pr-and-script-gates.md#resolver-selfcheck).

---

## `node-script-tests` — testing the scripts nothing else exercises

The `node-script-tests` job has no `changes` gate: it runs whenever `ci.yml` runs its jobs, and so on every pull request. Changes to the pipeline scripts are therefore always tested.

The job runs `node --test` with these suites:

- `scripts/bench-merge.test.mjs`
- `scripts/bench-sweep.test.mjs`
- `scripts/ci/change-impact.test.mjs`
- `scripts/ci/classify-changes.test.mjs`
- `scripts/ci/node-suites.test.mjs`
- `scripts/ci/repository-integrity.test.mjs`
- `scripts/ci/comment-only.test.mjs`
- `scripts/ci/test-shards.test.mjs`
- `scripts/ci/workflow-rules.test.mjs`
- `scripts/ci/staged-guard.test.mjs`
- `scripts/ci/light-commit.test.mjs`
- `scripts/ci/conflict-markers.test.mjs`
- `scripts/ci/test-hygiene.test.mjs`
- `scripts/ci/protected-paths.test.mjs`
- `scripts/ci/locked-tests.test.mjs`
- `scripts/ci/comment-gates.test.mjs`
- `scripts/ci/docs-lint.test.mjs`
- `scripts/ci/pr-body-check.test.mjs`
- `scripts/ci/pr-body-sweep.test.mjs`
- `scripts/ci/pr-body-attribution.test.mjs`
- `scripts/ci/pr-contract.test.mjs`
- `scripts/ci/review-packet.test.mjs`
- `scripts/ci/resolver-selfcheck.test.mjs`
- `scripts/ci/withheld-check.test.mjs`
- `scripts/ci/withheld-hooks.test.mjs`
- `scripts/ci/issue-yield.test.mjs`
- `scripts/ci/issue-forms-check.test.mjs`
- `scripts/ci/auto-label-map.test.mjs`
- `scripts/ci/throughput-numbers.test.mjs`
- `scripts/ci/frontend-audit.test.mjs`
- `scripts/gui-smoke-chrome.test.mjs`
- `scripts/gui-smoke-cleanup.test.mjs`
- `scripts/gui-smoke-matrix.test.mjs`
- `scripts/gui-smoke-parallel.test.mjs`
- `scripts/gui-smoke-wait.test.mjs`
- `scripts/png-diff.test.mjs`
- `scripts/contact-sheet.test.mjs`
- `scripts/prune-target.test.mjs`
- `scripts/e2e/args.test.mjs`
- `scripts/e2e/checks.test.mjs`
- `scripts/e2e/driver.test.mjs`
- `scripts/e2e/launch.test.mjs`
- `scripts/e2e/png.test.mjs`
- `scripts/e2e/samples.test.mjs`
- `scripts/e2e/webdriver.test.mjs`
- `scripts/linux/build-deb.test.mjs`
- `scripts/linux/deb-checks.test.mjs`
- `scripts/linux/e2e-deb.test.mjs`
- `scripts/agent-issue.test.mjs`
- `scripts/agent-worktree.test.mjs`
- `scripts/agent-worktree-clean.test.mjs`
- `scripts/watch-command.test.mjs`
- `scripts/watch-command-names.test.mjs`
- `scripts/watch-command-nested-wait.test.mjs`
- `scripts/watch-command-orphan.test.mjs`
- `scripts/merge-batch.test.mjs`
- `scripts/public-export.test.mjs`
- `website/test/build.test.mjs`
- `website/test/resolve.test.mjs`
- `scripts/merge-lock.test.mjs`
- `scripts/sweep-evidence.test.mjs`
- `scripts/diff-run.test.mjs`
- `scripts/diff-fixtures.test.mjs`
- `scripts/corpus-manifest.test.mjs`
- `scripts/corpus-classify.test.mjs`
- `scripts/corpus-run.test.mjs`
- `scripts/corpus-wpt-webvtt.test.mjs`
- `scripts/corpus-marker-sheets.test.mjs`
- `scripts/locales.test.mjs`
- `scripts/mutation-sweep.test.mjs`
- `scripts/mutation-sweep-output.test.mjs`
- `scripts/mutation-sweep-verify-body.test.mjs`
- `scripts/mutation-sweep-sample.test.mjs`
- `scripts/move-proof.test.mjs`
- `scripts/mutation-sweep-changed.test.mjs`
- `scripts/mutation-sweep-operators.test.mjs`
- `scripts/fork-merge-check.test.mjs`
- `.agents/policy/changed-files.test.mjs`
- `.codex/hooks/session-start.test.mjs`
- `.codex/hooks/smoke.test.mjs`
- `scripts/api-surface.test.mjs`
- `scripts/ci/closure-copies.test.mjs`

The comment-only suites need `rustfmt` on `PATH` (or `$RUSTFMT`), and the merged-mode tests need `cargo` with clippy. The `ubuntu-latest` image ships both.

### Registering a suite

`cargo xtask preflight` runs the same list as its `node-script-tests` step in the full profile. Two unit tests guard the list:

- One keeps it equal, in the same order, in the three lists: `NODE_SCRIPT_TESTS` in `xtask/src/preflight/steps.rs`, the `node --test` command of the job in `.github/workflows/ci.yml`, and this page.
- The other fails when a tracked or untracked unignored `*.test.mjs` file at any depth outside `node_modules` is missing from the preflight list. It names the file and the three lists.

No suite is excluded. An exclusion would need its reason recorded here.

### Suites that a change can affect

`scripts/ci/node-suites.mjs` computes which of these suites a change can affect, and defines the constants named below. CI runs the full list. Preflight runs only the selection ([diff skips](gates/ci-jobs.md#full-preflight-diff-skips)); it runs the full list with `--all-steps` and when the diff is empty or unknown.

`selectNodeSuites(paths)` is the interface for the change classifier. It returns `{ mode, reason, suites, skipped, because }`. `mode` is `all` or `selected`, and `because` maps each selected suite to the paths that selected it.

These rules select a suite:

- A suite owns itself and the scripts it imports. It also owns every tracked file under `scripts/`, `.agents/`, `.claude/`, `.codex/` or `.githooks/` that it or one of those scripts names in a string. In a hook or `.sh` file, any path with a slash counts, also after `$root/`. Imports and names are followed transitively.
- A suite that builds a path another way, or reads a file outside those folders, lists it in `DECLARED_INPUTS`. An entry is a path prefix, or a suffix when it starts with `*`.
- `INTEGRITY` suites check the repository itself and run for every change: `auto-label-map`, `classify-changes` and `repository-integrity`. Put a test that reads the real source tree in `scripts/ci/repository-integrity.test.mjs`, so that the slow suite of the script it exercises can be skipped.

Every suite runs in these cases:

- The diff is empty or unknown.
- A path matches `RUN_ALL`: `.gitattributes`, the workflows and composite actions, `package.json`, the Rust toolchain file, the sources in `xtask/src/preflight/` or the selector.
- A path has no owning suite, and is neither in a `PRODUCT` folder nor a `.md` file at the root.
- A file in one of the five tooling folders above was deleted or renamed.

### Running the selection

`node scripts/ci/node-suites.mjs --base origin/main` prints the selection. Without `--base` it reads the paths from standard input.

| Option | Effect |
|---|---|
| `--run all` | Runs every suite and prints `MISS` for a failed suite that the selection left out |
| `--run selected` | Runs the selection alone |
| `--run prose` | Runs the selection. When every changed path is an audited guide (`PROSE_GUIDES`), it leaves out the suites whose tests assert nothing about its text. `cargo xtask preflight --merged --affected` passes it for a change that it has proven to be inert contributor prose |
| `--trace` | With `--run`, also prints `UNDECLARED` for each repository file that a suite reads through Node and the selection does not know about |
| `--json` | Prints the result as JSON. With `--run` it adds the platform and the seconds per suite |

| Exit code | Meaning |
|---|---|
| `0` | Success |
| `1` | A suite failed, a `MISS` included, or the trace found an undeclared read |
| `2` | Usage or git error, such as `--trace` without `--run` |

The trace cannot see reads made by `git`, `cargo`, a shell, or a child process started with a replaced environment.

### Time and timeouts

`node --test` runs the files in parallel, one process each (default `--test-concurrency`), so the step lasts as long as its slowest file. A file whose tests each spawn `git` or `node` can limit its own time by running them in parallel. For example, `scripts/ci/test-hygiene.test.mjs` spawns asynchronously and runs its tests inside one `describe` with `concurrency: os.availableParallelism()`.

The `mutation-sweep` suites give their child processes this much time:

| Suite | Child timeout |
|---|---|
| `scripts/mutation-sweep-output.test.mjs`, `scripts/mutation-sweep.test.mjs`, `scripts/mutation-sweep-changed.test.mjs`, `scripts/mutation-sweep-verify-body.test.mjs` | `180 s` |
| `scripts/mutation-sweep-sample.test.mjs`, which replays up to 14 entries per `--verify-body` call | `240 s` |

`60 s` is too short on Windows when all suites run concurrently beside a `cargo` build. `scripts/mutation-sweep-output.test.mjs` streams `600,000,000` bytes (above V8's `MAX_STRING_LENGTH`) through `scripts/watch-command.mjs`, which on Windows polls `Win32_Process` via `powershell.exe` every `0.5 s` and at exit, so the suites compete for WMI and I/O.

---
