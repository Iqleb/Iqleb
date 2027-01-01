---
name: parquet-fuzz
description: Use after changing Parquet or fuzz code, before a related PR, or when investigating a crash or corpus seed.
paths:
  - core/fuzz/**
  - core/src/**/parquet*
  - core/src/**/parquet*/**
  - core/tests/**/parquet*
  - core/tests/malformed_inputs*
  - core/tests/malformed_inputs/**
  - cli/tests/parquet*
  - xtask/src/damage_replay/parquet*
allowed-tools:
  - Bash
---
<!-- AUTO-GENERATED — do not edit by hand. Run `cargo xtask gen-agent-skills`. -->

# Validate Parquet fuzzing changes

Use a nightly Rust toolchain. The suite builds every target with ASan and
overflow checks. No workflow runs the targets, because its log would publish crash inputs; use
the local commands below. Manual campaigns run
600+ seconds. See
`docs/engineering/fuzz-runs.md` for the full budget-tier table and per-run
results.

```sh
cd core
rustup run nightly cargo fuzz run parquet_read -- -max_total_time=60
rustup run nightly cargo fuzz run parquet_walk_diff -- -max_total_time=60
rustup run nightly cargo fuzz run parquet_page_header -- -max_total_time=60
```

Never commit a seed that panics or OOMs with current guards. Every committed
seed must replay cleanly through `core/tests/malformed_inputs.rs`, covered by
`cargo test --workspace --locked`.

`parquet_read` preserves footer structure with its custom mutator.
`parquet_walk_diff` compares the IDL walk to the bare decoder in an ASan
RSS-capped child; a dead child is a finding and its corpus is deliberately
empty. Consult `core/fuzz/README.md` and `docs/engineering/fuzz-runs.md`
before classifying a result. Distinguish a new guard gap from a known
near-miss, arithmetic overflow in Iqleb, missing nightly tooling, and a
platform that cannot apply the Linux memory cap. Report the exact target,
duration, result, and corpus.
