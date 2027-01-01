# Fuzz runs log

This page describes the time budgets for running the `cargo-fuzz` targets, the local routine, and how to handle a finding. The results are in the [topic guides](#topic-guides).

A near-miss is a panic that Iqleb's error guards recover. A set of near-misses that stays the same from run to run is the sign of a clean target. A new crash, a new out-of-memory (OOM) result or a near-miss at a new source location means that the boundary of a guard has moved.

## Budget tiers

Each tier serves a different signal, and none replaces another. Every tier runs locally with `cargo xtask fuzz-smoke`.

No workflow runs the fuzz targets, because its log and artifacts would publish crash inputs. CI only [compiles them](../ci/gates/pr-and-script-gates.md#fuzzing-compiled-in-ci-run-locally).

| Tier | Duration | When | Purpose |
|---|---|---|---|
| Weekly sweep | 300 s for every target | Local, in spare cycles | Finds inputs that need coordinated mutations, such as oversized counts in a Parquet page header, which take hundreds of seconds to reach from a random seed. The Parquet pre-flight refuses that class, so 300 s runs explore page-data decoding and the value-level paths. |
| Campaign | 600 s or more | Local, in spare cycles | Finds rare classes: the desync-resync residual of the Parquet footer walk, panics in page-data decoding, and edge cases of the encoding layer. Run it periodically and log the results. A near-miss set that grows here is the trigger to add a corpus seed. |

### Why longer runs find more

Longer runs find rarer inputs for two reasons:

- The search escapes local maxima in code coverage.
- The search reaches inputs that require several coordinated mutations.

The two OOM crashes that led to the Parquet page-header checks needed runs of about 300 s. The desync-resync class needs more coordination still: the footer walk must under-consume by exactly the right amount for the trailing run of STOP bytes to re-synchronize.

### What a clean run does not show

The `document_security` target drives the checks for OOXML packages, for XML and relationship parts, and for the raw PDF and its parsing budget. It calls these checks directly and not through a conversion. A clean run of it does not show that a document format is supported. It also does not prove a hard in-process timeout or network isolation by the operating system.

### Evidence for v0.1.0

For v0.1.0, the recorded runs and replays are the parser evidence. They are sufficient for that release. The 600 s sweep of every target is not part of them. It is still to be run, on a local machine. The scope, its limits and the open Windows checks are in [Parser evidence for v0.1.0](fuzz-runs/release-candidate-evidence.md#parser-evidence-for-v010).

## Local smoke routine

The fuzz signal comes from `cargo xtask fuzz-smoke` on a local Linux machine. The command, its flags, the RSS limit and the artifact directory are described in [`core/fuzz/README.md`](../../core/fuzz/README.md#bounded-local-campaign-cargo-xtask-fuzz-smoke).

The nightly routine is:

```sh
node scripts/corpus/fetch.mjs
cargo xtask fuzz-smoke --minutes 90
```

`--minutes` is the total across the targets that run: every file in `core/fuzz/fuzz_targets/`, unless `--targets` narrows the set. For the weekly tier, use `--per-target-seconds 300` instead.

After a run, add one row to the [run log](fuzz-runs/run-log-and-targets.md#run-log) for each target whose results moved:

- the date, the target and the tier `local (<N>s)`
- the printed runs, exec/s and coverage
- a dash for crash/OOM when the command exited 0
- a dash for near-miss, which means not recorded, unless you ran the target directly

`cargo xtask fuzz-smoke` does not print near-misses. To see them, run `cargo +nightly fuzz run <target> <temporary corpus>` from `core/`. It prints `iqleb: recovered panic at <file>:<line>:<column>: <message>` once per source location. Put the number of locations in the near-miss column and the locations in the notes of the run log.

libFuzzer stops at the first crash, so a run reports one crash class per target.

The command and its tests are exercised on Linux only. On Windows, the input of a Rust panic is not kept. See [Platforms](../../core/fuzz/README.md#platforms).

### Handling a finding

A non-zero exit means a crash, an OOM, a timeout or a stack overflow, unless the command reports wrong arguments, a missing tool, or a target that it could not build or start. The command prints only the target and a generic class. It keeps the minimized input in `$IQLEB_FUZZ_ARTIFACTS`, outside the repository (mode 0700).

Treat every such finding as a possible memory-class vulnerability:

- Report it through private vulnerability reporting, as [`SECURITY.md`](../../SECURITY.md) describes. Do not open a public issue.
- Do not paste the input, a stack trace or the crash site into a pull request or the run log.
- Commit the input as a regression seed only after the fix has shipped.

A finding that is only a defect in the wording of a refusal can be made public once that is confirmed.

## Topic guides

| Guide | Covers |
|---|---|
| [`fuzz-runs/run-log-and-targets.md`](fuzz-runs/run-log-and-targets.md) | The run log, overflow checks, plateau detection, seed refreshes and notes on each target. |
| [`fuzz-runs/release-candidate-evidence.md`](fuzz-runs/release-candidate-evidence.md) | The parser evidence for v0.1.0: a run of every target, the replays and the map from shipped routes to targets. |
| [`fuzz-campaigns.md`](fuzz-campaigns.md) | Results of the campaigns of 600 s and longer on the media, archive, image, font and reader targets, one row per target. |
