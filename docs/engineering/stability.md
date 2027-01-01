# When the readers are stable

This page defines "the readers are stable" as a set of measurements. Each one has the exact command that produces its number and a row in the [status table](stability/status-and-replays.md#status). The criteria bound the rate at which new reader defects turn up. They do not claim that no unknown bug remains.

## What is not claimed

- Absence of unknown bugs. A criterion below can pass while a reader still has a defect nobody has found. The criteria bound how fast findings arrive, not how many exist.
- A guarantee for any input outside the recorded corpus, the hostile replay cases, the fuzz targets and the mutation sets named here.
- Anything about the writers, the desktop app or the document converters other than the readers listed in the [hostile replay table](stability/hostile-replay.md#cases-per-reader).

## Exit criteria

All nine criteria must hold on the same day. A criterion that is not recorded in the status table counts as not met.

| # | Criterion | Command |
|---|---|---|
| 1 | 30 consecutive days with at least 15 merged reader fixes and zero new P0, P1 or P2 issues filed against the readers | `git log` and `node scripts/ci/issue-yield.mjs --issues <file>`; see [Counting fixes and issues](#counting-fixes-and-issues) |
| 2 | Hostile replay: 100 percent of cases pass, per reader, on Linux, macOS and Windows runs recorded locally | `cargo xtask hostile-replay` |
| 3 | Conformance corpus: every file of the pinned manifest (1,032 on 2026-12-30) gives the same result as the pinned baseline, or its difference is listed and accepted | `node scripts/corpus/run.mjs --base-bin <baseline iqleb> --head-bin <head iqleb> --out corpus.md` |
| 4 | Fuzz smoke: at least 60 minutes per full-read target without a finding, and at least one 8-hour run per target inside the 30 days | `cargo xtask fuzz-smoke --per-target-seconds 3600` |
| 5 | Mutation sweep: no unexplained survivor in `core/src/read/guard/**`, `core/src/read/parquet_guard/**` and the shared `Budget` | `node scripts/mutation-sweep.mjs --list <mutations.json>` over those paths |
| 6 | Allocation lint: allowlist count at or below 160, and falling | `cargo xtask alloc-lint --summary` |
| 7 | At most 10 open P3 reader bugs and 0 open P2 reader bugs | `node scripts/ci/issue-yield.mjs --issues <file>`; see [Counting fixes and issues](#counting-fixes-and-issues) |
| 8 | Damage replay: 0 value changes per format at seed S, with the seed and digest recorded | `cargo xtask damage-replay --seed S` |
| 9 | Producer replay: every (producer, format) pair converts within its memory and time bounds | `cargo xtask producer-replay --require-all` |

### Reading the results

- Criterion 2: the final line reads `hostile-replay: N passed, 0 failed in T s`. A platform without a replay prints `SKIP` with its reason, and a skip is recorded as not met.
- Criterion 3: the digest and the difference list of the report go in the status table. See [Public conformance corpus](conformance-corpus.md).
- Criterion 4: the 8-hour runs are logged in [Fuzz runs log](fuzz-runs.md).
- Criterion 5: the `mutation-sweep-v1` block is stored with the pull request. See [Mutation sweeps](../contributing/workflow/evidence-and-sweeps.md#mutation-sweeps).
- Criterion 6: the summary prints the allowlist entries per crate and mechanism, and `total N`. The allowlist is `.agents/policy/alloc-lint-allowlist.txt`, and it only shrinks. `cargo xtask alloc-lint` without `--summary` fails when a raw file-sized allocation is outside the allowlist.
- Criterion 8: the command prints `damage-replay: 0 value change(s) at seed S`. Every `VALUE CHANGE` counts, also one that is classified and explained. The run uses the default budget of 2,000 flips per file.
- Criterion 9: the final line reads `producer-replay: N passed, 0 failed, K known refusals, 0 skipped in T s`. The criterion is not met while a pair fails, while a known refusal is listed or while a producer is skipped. Each fixed over-refusal adds its pair to the list.

### Counting fixes and issues

Criteria 1 and 7 need a person to read a list, because no command separates reader fixes and reader bugs exactly.

Merged reader fixes:

```sh
git log origin/main --first-parent --merges --since='30 days ago' --format='%h %s' -- core/src/read iqleb-image/src
```

The command lists the merged pull requests that touch reader source. The list is an upper bound, because a feature or a refactor counts too, so only the fixes in it are kept.

New and open issues can be counted in two ways:

- From an issue export, `node scripts/ci/issue-yield.mjs --issues <file>` needs no `gh` and no network. Its line `days since the last reader-format P0, P1 or P2` is the clock of criterion 1. Its line `open now: P0 .., P1 .., P2 .., P3 .., P4 .., none ..` counts all open issues, not only those of readers, so the reader titles are read from the export for criterion 7. See [Issue yield](../ci/gates/pr-and-script-gates.md#issue-yield).
- From GitHub, `gh` lists the issues, and a title that names a reader counts. `gh` needs a token that can use the GraphQL API. Without one, the issue search of the REST API does the same read.

```sh
gh issue list --state all --search 'created:>=YYYY-MM-DD in:title "[P0" OR "[P1" OR "[P2"' --json number,title
gh issue list --state open --search 'in:title "[P2]" OR "[P3]"' --json number,title,labels
```

The first command serves criterion 1 and the second serves criterion 7.

## Topic guides

| Guide | Covers |
|---|---|
| [Hostile-input replay](stability/hostile-replay.md) | Hostile replay cases per reader, guard reachability, mutation checks and the recorded Windows run. |
| [Status, damage replay and producer replay](stability/status-and-replays.md) | Current status of each criterion, the replay of damaged files and the replay of files from real producers. |
