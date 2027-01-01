# Core engine rules

These rules extend the root `AGENTS.md` for `core/**`.

## Crates

- **`iqleb-core`** — the pure conversion engine. Tabular conversions route
  through Arrow record batches: readers turn an input file into a stream of
  batches, writers consume that stream. Document and Presentation content has
  its own backend-neutral canonical model; the registered PDF-to-DOCX path and
  every future rich adapter must never route through Arrow.
  `#![deny(unsafe_code)]` remains at the crate root. The only exceptions in
  shipped code are four narrowly scoped `#[allow(unsafe_code)]` functions:
  `replace_existing` and `move_noreplace` on Windows
  (`core/src/claim/claimed.rs`), `share_one_arena` on Linux with glibc
  (`core/src/address_space.rs`) and `keep_ignored_hangup` on Unix
  (`core/src/hangup.rs`). The others are in test code.
- **`iqleb-formats`** (lives in `core-formats/`) — the format enums and
  matrix constants shared by the Rust side and the generated frontend copy;
  `cargo xtask gen-frontend-formats --check` keeps that copy aligned.

## Setting names in messages

An error, a conversion note or an inspection note names the setting in plain
words and makes sense with its parentheses removed, because the command line,
the desktop app and library callers all show it. A command-line flag or an
`iqleb` command appears only inside a parenthesis that ends "on the command
line":

> writing MicroDVD needs a frame rate, for example 23.976 (--frame-rate 23.976 on the command line)

- The same holds for a setting that only the command line has, such as
  `--jobs` or `-o`: say the action in words and put the flag in the parenthesis.
- Do not tell a reader to choose all frames, slides, fonts, sheets or tables
  outside the parenthesis. Writing one file for each is done by the command
  line and the app. `convert` writes one file: with `SheetSelector::All`, a PDF
  can hold every frame or sheet, but most other targets get only the first.
- `core/tests/setting_names_in_messages.rs` scans the string literals of
  `core`, `core-formats`, `iqleb-image`, `addons` and `addon-runner`. The
  messages it still accepts are in the list at the top of that file; when one
  is reworded, remove its entry. It cannot see a flag that is assembled from a
  variable with another name than `flag` or `list_flag`.

## The gate

The pre-commit hook (`.githooks/pre-commit`) runs this from the repo root,
unless a comment-only or light commit already passed its own checks:

```sh
cargo xtask preflight --profile fast
```

That fast profile is commit/development feedback, not PR evidence. It covers
fmt, workspace clippy at lib/bin depth and with `--all-targets` for crates
with a staged `.rs` file, generated frontend formats and site data, generated
agent skills, the generated IPC contract with its tests, agent parity,
conflict markers, test hygiene, alloc-lint, the module graph, test
registration, docs-lint for a docs-only change, and typecheck when pnpm is
available. Outside a merge it skips the frontend-formats, site-data, IPC
contract and typecheck steps when every staged path is under `core/tests/`,
`cli/tests/`, `xtask/tests/`, `xtask/src/`, `docs/`, `scripts/`, `.agents/`,
`.claude/` or `.githooks/`, except the paths that those steps read
(`STEP_READS` in `xtask/src/preflight/path_skip.rs`); see
[`docs/ci/local-preflight.md`](../docs/ci/local-preflight.md).

## Test layout

- `core/tests/` — integration test sources grouped under the eight registries
  `core/tests/integration*.rs`, plus the standalone suites that need a process
  of their own ([Core test binaries](../docs/contributing/workflow/testing-and-placement.md#core-test-binaries)
  has the rule). `core/tests/common/mod.rs` provides
  shared helpers (`write_file`, `convert_to`, `inspect`). The full preflight
  runs the grouped and standalone suites together; a narrow run goes through
  `cargo xtask test` ([narrow Rust test runs](../docs/contributing/workflow.md#narrow-rust-test-runs)).
- A new `[[test]]` target in `core/Cargo.toml` also goes into `CORE_TEST_TARGETS` in
  `scripts/ci/classify-changes.mjs`; the fast pre-commit gate's `registration` step checks it.
- The sqlite folder-permission tests drop to uid 65534 on a copy of the test
  binary in the temp directory and need no chmod when run as root.
- `core/tests/release_warnings.rs` — runs a quiet `cargo check --release` of
  the library and fails if it prints anything. Clippy checks only the dev
  profile, where `#[cfg(debug_assertions)]` code is compiled in, so an item
  that only such code uses warns in release builds alone; gate the item the
  same way or declare it inside its use. Its first run in a fresh `target/`
  also checks every dependency in the release profile.
- `core/fuzz/` — `cargo-fuzz` targets. Requires a
  nightly toolchain; builds with ASan and `overflow-checks` on. No
  workflow runs the targets; campaigns are local. See
  `../docs/engineering/fuzz-runs.md` for budget rationale and per-run results.

## Parquet guard layers

The Parquet footer/metadata walk has two layers of defense against malformed
inputs:

1. **`parquet_guard/`** — the IDL-driven walk (the `idl` module's tables,
   run over the `protocol` slice reader and entered through `footer`) that
   rejects absurd `Statistics` lengths, huge declared lists, and misaligned
   fields before the decoder ever runs. `parquet_guard.rs` only declares the
   modules and re-exports the entry points other modules call. The
   `protocol` module defines its own Thrift compact wire types and errors;
   the guard depends on no Thrift crate, and its error `Display` text
   (`bad data`, `end of file`, ...) reaches `errorFields.innerMessage` but
   not the refusal sentence, so it is pinned by
   `parquet_guard/tests/wire_types.rs`.
2. **`check_page_headers`** — pre-flight that rejects page headers with
   `Statistics` lengths exceeding the file size, catching the page-header
   `read_bytes` OOM class that the footer walk alone cannot see.
   It also compares each data page with the schema's maximum levels
   (`parquet_guard/levels.rs`): sizes and level bytes on every page,
   and the level streams of the first data page of each column; a seed that
   puts its defect in that page is refused there (`the footer is damaged`),
   so a seed that must reach the decoder's panic guard puts it in a later
   page.

The `footer_walk` knockout seed is a footer whose row-group list declares
2,000,000,000 elements after a valid one-element schema. parquet 59.3.3
(`read_thrift_vec`, `remaining_bytes`) bounds a declared schema, key-value and
column-order list by the remaining footer bytes, so a schema-list seed does
not defeat the decoder and that part of the walk is redundant with
upstream; the walk stays for its own refusal sentence. The row-group list is
allocated unbounded by the decoder (`with_capacity(list_ident.size)`),
which is why that list carries the seed. If upstream bounds it too, change the
`footer_walk` manifest entry to assert the decoder returns an error instead.

Known residual: the desync-resync class — the
walk under-consumes by exactly the right amount for the trailing STOP run
to re-synchronize. This is a low-probability class; the `parquet_walk_diff`
target explores it under an ASan RSS cap (child process, not in-process).

## Fuzz targets of note

- **`parquet_read`** — footer-aware custom mutator (`fuzz_mutator!`) that
  flips bytes only in the metadata region, preserving `PAR1` magic/trailer.
- **`parquet_walk_diff`** — differential: the walk vs the bare decoder in an
  ASan RSS-capped child. A dead child = a Finding. Corpus is deliberately empty
  (committed seeds would red by design).

Never add a fuzz seed that panics or OOMs with the guards in place.
Every committed seed must replay cleanly through
`core/tests/malformed_inputs.rs` (`cargo test --workspace` covers it).
