# Library API from a caller's view, surface check and decisions

This page describes how the public API of `iqleb-core` behaves for a Rust caller, how `cargo xtask api-surface` checks the recorded surface, and which API decisions apply. It is part of the [library API review of `iqleb-core`](../library-api-review.md).

## Caller's view

These findings come from reading the code, unless a check is named. In the commands, `L=docs/architecture/library-api-surface.tsv`.

### Errors

`IqlebError` is one `thiserror` enum with 54 variants (`awk -F'\t' '$1=="iqleb_core::IqlebError"{print split($7,a,",")}' $L`).

- `Display` is the refusal sentence that users see.
- `source()` returns the `io::Error` of `Io`. `UnsupportedInputFormat`, `UnsupportedCompressedInput` and `MissingAddon` are transparent: `Display` and `source()` forward to the wrapped error, which has no source.
- `IqlebError::kind()` returns a stable string for each variant, and `IqlebError::KINDS` lists them.
- `fields()` returns the named fields of the variant as pairs.

`kind()` and `fields()` exist for the JSON output of the command line. They are the better way to branch than matching variants.

`IqlebError`, `Detail`, `InputFormat`, `OutputFormat` and `Family` are exhaustive in 0.1.x: none of them is `#[non_exhaustive]`. The compiler therefore points the command line and the desktop app at every match to update. The cost is that a caller that matches every variant breaks when one is added. A new variant is a breaking change that the preview allows, and the release notes list it under "Library (preview)".

To avoid that break, branch on `IqlebError::kind()` and `IqlebError::KINDS`, or end each `match` with a wildcard arm. The attribute is to be reconsidered before 1.0.

### Panics

The entry functions `convert*` and `inspect*` contain no `unwrap`, `expect` or `panic!`, but code below them does:

- `ResourceArbiter` unwraps its mutex and condvar waits.
- `read/guard/memory.rs` uses `expect` in three places (`grep -c '\.expect(' core/src/read/guard/memory.rs`).

`catch_unwind` guards these sites (`git grep -l catch_unwind -- core/src`, which also prints test files):

| Area | Guarded code |
|---|---|
| Pipeline | The batch pipeline (`convert/pipeline.rs`) and inspection sampling |
| Readers | Parquet, Arrow IPC, ORC, XLSX and SQLite, and the parallel text reader |
| Writers | Parquet and XLSX |
| Other paths | Vorbis, MP3, images and document security, and the check of an add-on's image output |

A panic at one of these sites becomes a refusal. The parallel JSON reader and the parallel CSV and JSON text writers also use `catch_unwind` on their worker threads, but do not turn the panic into a refusal themselves, so they are not in the table. The JSON reader raises the panic again on the thread that takes its results; the guard of the batch pipeline catches it only when that happens while the pipeline reads a batch. The writers format the same rows again on the thread that writes them, where a second panic is not caught by the writer.

This is a list of guarded sites, not a proof that no input panics. The command line wraps `convert_on_existing` in `catch_unwind` (`cli/src/batch/job.rs`). A library caller should do the same around every entry point, and must not use `panic = "abort"` for a process that converts untrusted files.

`in_recovered_region` lets a panic hook stay quiet inside a recovered site. The command line installs such a hook (`cli/src/app.rs`), and the library does not.

### Thread safety

- `ConvertOptions`, `ConvertReport`, `Inspection`, `IqlebError`, `ConversionCancellation`, `ResourceArbiter`, `Progress`, `SheetSelector`, `CsvOptions` and `InputFormat` are `Send + Sync`.
- `ClaimedFile` is `Send`.
- `SharedArchives` and `SharedSqlite` also compile as `Send + Sync`, but `SharedArchives` is bound to the thread that created it, because it adopts paths in a thread-local. Create and drop it on the thread that converts.
- The progress callback is `impl FnMut(Progress)` and is called on the calling thread.

The bounds were compile-checked with a throwaway file in `core/examples/` that is not committed. It holds one `fn send_sync<T: Send + Sync>() {}` call per type and is checked with `cargo check --locked -p iqleb-core --example <name>`.

### Entry points, resources, cancellation and existing files

| Entry point | Arbiter | Cancellation token | Existing destination |
|---|---|---|---|
| `convert_with` | the caller's | the caller's | the caller's `OnExisting` |
| `convert` | `process_resources()` | a fresh token, never canceled | replaced |
| `convert_with_resources` | the caller's | a fresh token, never canceled | replaced |
| `convert_with_cancellation` | `process_resources()` | the caller's | replaced |
| `convert_on_existing` | `process_resources()` | the caller's | the caller's `OnExisting` |
| `convert_to_writer` | `process_resources()` | a fresh token, never canceled | not applicable |
| `convert_to_writer_with_cancellation` | `process_resources()` | the caller's | not applicable |

`convert_with` takes all three, so a caller with its own arbiter keeps cancellation and `OnExisting`. The other four entry points that write to a path are calls of it with the defaults of their row. `convert` and `convert_with_resources` pass a fresh token and `Replace`. `convert_with_cancellation` and `convert_on_existing` pass `process_resources()`.

The two `convert_to_writer*` entry points do not call `convert_with`. They have no destination path, so `OnExisting` does not apply, and they take no arbiter from the caller.

`inspect`, `inspect_with` and `inspect_collection` take neither an arbiter nor a cancellation token, and write no output. An inspection cannot be canceled through the API. To limit its memory, see [Memory budget and tuning](#memory-budget-and-tuning).

`OnExisting` has three values:

| Value | Destination exists when the output is published |
|---|---|
| `Replace` (default) | The staged output is renamed over it. |
| `Preserve` | It is kept, and the conversion fails with `WriteFailed`. |
| `Refuse` | It is kept, and the conversion fails with `WriteFailed`. |

`Preserve` and `Refuse` publish with a hard link that replaces nothing, or with a no-replace move where linking fails. They differ for a model conversion that writes a second file, the material library. `Preserve` keeps an existing library and still writes the model. `Refuse` fails when either file exists.

Skipping an existing file is behavior of the command line (`cli/src/batch/job.rs`, `cli/src/single.rs`), not of the library.

### Blocking

Every entry point blocks the calling thread. There is no async API: wrap the call in the caller's own task runner. `ResourceArbiter::map` and `map_conversions` run caller work in a pool.

`convert*` first asks the arbiter for a permit and may wait for it. The wait checks the caller's token, where the table above gives one, each time it wakes. It wakes when another conversion on the same arbiter reports progress or releases its resources, and, while a progress callback is running, at the end of the 250 ms limit below.

`inspect*` asks for no permit. It can still wait in one case: a workbook that is read whole instead of streamed, such as XLS, XLSB or ODS, is opened one at a time in the process, whether it is inspected or converted. That wait has no time limit and does not check a token.

Three refusals come from the arbiter, all with `NeedsMemory`:

- A conversion started from inside a progress callback fails at once.
- A permit that cannot be had because a progress callback is still running fails after 250 ms in which no callback finishes. The message contains "held by an active progress callback; retry this file".
- A file whose working set exceeds the arbiter's memory fails at once with an over-budget refusal. The reader alone is charged 128 MiB. The exception is an uncompressed delimited text file of at most 64 KiB that converts to a table format, PDF or Markdown: it needs 32 MiB, or 112 MiB for Parquet.

A conversion starts its own threads: the pipeline reader, the SQLite reader, the XLSX stream worker, and the workers that read or format in parallel. A cleanup thread can outlive a canceled or failed call, so a call that has returned does not promise that every thread has ended.

### Cancellation and progress

`ConversionCancellation` is clone-shared and cooperative. A canceled `convert*` that writes to a path never commits and leaves the destination as it was. See [Conversion cancellation](../conversion-cancellation.md).

`Progress` has `rows`, `bytes_read: Option<u64>`, `total_bytes`, `total_rows: Option<u64>` and `fraction() -> Option<f64>`. Callbacks are throttled to about every 100 ms, and the engine makes one final unthrottled call when it finishes.

### Writers

`convert_to_writer*` has its own contract:

- It accepts the text outputs `csv`, `tsv`, `psv`, `delimited-text`, `json`, `jsonl` and `plain-text`, Markdown for a table or document input, and HTML for a document input (`core/src/convert/stream.rs`). It refuses the rest with `UnsupportedStreamingOutput`. Of these outputs, a PDF input supports only `plain-text`.
- Every failure from the caller's writer is reported with the path "standard output", whatever writer was passed.
- `ConvertReport.output_bytes` is the number of bytes the caller's writer accepted.
- Bytes already written to the caller's writer are not rolled back when the conversion fails or is canceled. The promise that a canceled conversion never commits covers path outputs only.

### File-system side effects

A path conversion stages its output next to the destination (`TempOutput`) and commits it as `OnExisting` says. Failure and cancellation remove the stage.

A killed process leaves abandoned stages that nothing in the core reclaims (see [Conversion cancellation](../conversion-cancellation.md)). The only tools for that are `ClaimedFile`, `create_staged`, `lock_pending`, `remove_if_abandoned`, `remove_live_claims` and `SweepGate`, all tagged `unstable`. `remove_live_claims()` closes the claim registry for good: after it, `ClaimedFile::create` fails with "the run was interrupted".

Staging standard input in the temporary directory is behavior of the command line, not a library entry point.

### Memory budget and tuning

The core itself reads the tuning variables:

| Variable | Read by |
|---|---|
| `IQLEB_MEMORY_BUDGET_MB` | `configured_memory` in `convert/resources.rs`, which reads it again on every call, and through it `memory_budget` in `read/guard/memory.rs` and `process_resources()` |
| `IQLEB_CPU_BUDGET` | `process_resources()` |
| `IQLEB_PARQUET_JOBS` | the Parquet writer |
| `IQLEB_TEXT_PARALLEL_JOBS`, `IQLEB_TEXT_PARALLEL_MIN_BYTES`, `IQLEB_TEXT_PARALLEL_CHUNK_BYTES` | the parallel text reader |
| `IQLEB_STDIN_STAGE_MAX_BYTES` | the command line (`cli/src/piping/staging.rs`); the core only validates it in `invalid_tuning_environment` |

`process_resources()` reads the memory and CPU variables once into a `OnceLock`, so changing them after the first call does not change the process arbiter.

Without touching the environment, a library caller can pass `ResourceArbiter::new(cpu_slots, memory_bytes)` to `convert_with_resources` or `convert_with`, and can set `ConvertOptions::parquet_jobs`.

The decompression and size ceilings of each reader come from `memory_budget()`, which takes the first of these that exists and caps it at the usable address space:

1. `IQLEB_MEMORY_BUDGET_MB`
2. the memory total of the arbiter whose `map` runs the current batch thread
3. a measurement of available memory and cgroup limits

The same ceilings apply to `inspect*`. An arbiter passed to `convert_with_resources` or `convert_with` does not lower these ceilings. A memory budget that the caller sets is not built: it would change the plumbing in `core/src/read/guard/` and is not planned before v0.2.

### Features

Default features are empty. None of the features below is part of the preview.

| Feature | Purpose |
|---|---|
| `unstable-api` | Exposes the paths tagged `unstable`; see [The gate](surface-and-gate.md#the-gate) |
| `addons` | Exposes the functions that use [add-ons](../../reference/library.md#add-ons), and turns on `unstable-api` |
| `fuzzing` | Exposes `iqleb_core::fuzz`, and turns on `unstable-api`. `core/fuzz` enables it, and the `fuzz_conversions` test requires it. |
| `ts-export` | Derives `ts_rs::TS` on the desktop IPC types, for the generator only |

A C compiler is needed, because SQLite and zstd compile from bundled source. `liblzma` links a system liblzma 5.8 or newer found through pkg-config, and otherwise compiles its bundled source. On MSVC it always compiles the bundled source.

### Minimum Rust version

The minimum is 1.90.0, set as `rust-version` in the root `Cargo.toml` and inherited by every crate. The number is derived from the highest `rust-version` in the resolved dependency graph, which is that of tauri (`src-tauri`). `iqleb-core` alone was not measured against a lower floor.

Check it with `cargo xtask preflight --msrv`. The check skips with a message when the 1.90.0 toolchain is not installed, and a skipped check is not evidence.

`rust-toolchain.toml` pins `1.100.1` for contributor hosts, Docker builds and CI runners. That pin is separate from the 1.90.0 floor.

### Unsafe code

`#![deny(unsafe_code)]` holds at the crate root. These shipped exceptions are under `#[allow(unsafe_code)]`:

| Function | File | Call | Platform |
|---|---|---|---|
| `move_noreplace` | `core/src/claim/claimed.rs` | `MoveFileExW` | Windows |
| `replace_existing` | `core/src/claim/claimed.rs` | `ReplaceFileW` | Windows |
| `share_one_arena` | `core/src/address_space.rs` | `mallopt` | Linux with glibc |
| `keep_ignored_hangup` | `core/src/hangup.rs` | `signal` | Unix |

`git grep -n 'allow(unsafe_code)' -- core/src` also prints sites that are compiled only under `cfg(test)`.

## The check for the recorded surface

`cargo xtask api-surface`, and the `api-surface` step of the full preflight that calls it, fail when the public surface changes and the list is not updated. [CI gates](../../ci/gates/ci-jobs.md#api-surface--the-recorded-public-surface) has the rules of the step.

It builds the rustdoc JSON twice, as in [How the list was made](surface-and-gate.md#how-the-list-was-made), with stable Rust and `RUSTC_BOOTSTRAP=1`. The full preflight on Unix sets that variable only for rustdoc and uses the [shared target folder](../../ci/host-resources.md#one-build-for-several-steps). Then it runs `scripts/api-surface.mjs --check --preview`, which makes two comparisons:

- The path, kind, `doc-hidden`, `cfg`, `members` and `traits` of each row with the committed file. A path missing from the file is `untagged` and fails.
- The default build with the rows tagged `keep`.

The check catches:

- an added, removed or renamed public path
- a changed kind
- an added or removed public field or variant
- a changed set of derived traits
- a changed `doc-hidden` or `cfg` flag
- a path that the default build reaches and that is not tagged `keep`

It does not catch a changed function signature, field type, constant value or trait method body. A rendered signature column would widen it, at the cost of churn in the list on every refactor of a type name.

The step prints `SKIP api-surface - <reason>` when the JSON cannot be built (no registry cache offline, or a compiler that refuses the flags) or when the list was made with another `format_version`. A compile error is a failure.

Reasons for the design:

- It is a subcommand and a preflight step, not a `#[test]`. A test that prints `SKIP` still passes, while the skip of the step is a `SKIP  api-surface` line in the summary that `cargo xtask pr-evidence` refuses unless it is `[diff-safe]`. The preflight adds that mark when it skips the step because no changed path can affect the public surface, and such a skip is acceptable. A skip because the JSON cannot be built or the `format_version` differs has no mark, so it does not count as evidence. [CI gates](../../ci/gates/ci-jobs.md#api-surface--the-recorded-public-surface) lists the paths that make the step run.
- There is no fallback without a compiler. A scanner over `pub use` lists would see names but not re-export targets.
- It adds no dependency, and `cargo-public-api` is not used.

## Decisions

These decisions apply to 0.1.x.

| Subject | Decision |
|---|---|
| Preview surface | The paths tagged `keep`. The `unstable` paths are behind the Cargo feature `unstable-api`, and the 64 paths tagged `hide` are not public. [Reasons for the tags](surface-and-gate.md#reasons-for-the-tags) has the alternatives. |
| `#[non_exhaustive]` | `IqlebError`, `Detail` and the format enums stay exhaustive for 0.1.x. To be reconsidered before 1.0. |
| `error::RejectedCell` | Re-exported at the crate root, because a variant of `IqlebError` carries it. |
| Arbiter, token and `OnExisting` in one call | `convert_with`, from v0.1.0. |
| Memory budget set by the caller | No parameter before v0.2. |
| Breaking-change notes for library callers | A `Library:` fragment, collected under "Library (preview)" in the [release notes](../../changes/README.md#library-fragments). |
