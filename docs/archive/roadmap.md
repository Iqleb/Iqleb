> Archived on 2026-09-06. This is a historical snapshot and is not maintained: its status, commands, task IDs and ownership describe an earlier workflow, and some files it names no longer exist. See the [contributor workflow](../contributing/workflow.md) for current rules.

# Iqleb — candidate features

The original planning document, **annotated with what actually shipped**.
Written once as a to-do list; nearly all of it is now built, so every item
carries a status line. The section numbers are load-bearing — code comments
and the phase docs cite §3.1, §4.3, §4.6, §4.11 and friends — so numbering and
titles stay exactly as they were even where the item is long done.

Deliberately **not** covered here: the Win11 context-menu test items and the
CI status — both are known and tracked elsewhere.

Every item respects the product line in the README: Iqleb converts files; it
does not edit data, run transforms, or touch the network.

Legend — **Effort:** S ≈ half a day · M ≈ 1–3 days · L ≈ a week or more.
**Impact:** how much it matters to a real user dropping a real file. These are
the *original estimates*, kept as written.

**Status:** `Done` · `Partly done` · `Blocked` (needs something no code change
provides) · `Open`.

## What is not finished

| Item | Status | Why |
|---|---|---|
| **2.1** Signed releases | Blocked | Build/sign/checksum pipeline is complete; it activates once an Azure Trusted Signing account, certificate profile, and OIDC app registration exist (REL-8, in progress) and their identifiers are set as `release` environment secrets. No certificate purchase — the signing key never leaves Azure's HSM. |
| **4.13** Platform reach | Partly done | winget and the Store are gated on 2.1 by design — both require a signed package. Linux packaging and file-manager integration need no certificate and are built (FTR-4), though not yet released — the CI outage means the job has never run. |

Everything else below is done. 2.1 clears once Azure Trusted Signing identity
validation and account setup finish (REL-8), which also unblocks the
winget/Store portion of 4.13 — its Linux portion never waited on that and is
built, pending a release run.

---

## 1. Speed

### 1.1 Stop reading big files twice in the GUI — Effort M · Impact High
**Status: Done** — `inspect` stops after the sample for streaming formats and
conversion progress is bytes-consumed / file-size (`BatchSource::bytes_read`;
see `core/tests/single_pass.rs`).

`inspect` scans CSV/JSONL to the end just to get a row count
([inspect.rs](../../core/src/inspect.rs)), then `convert` reads the
whole file again. On a multi-GB CSV the user pays for two full passes.
Fix: make `inspect` stop after the sample for streaming formats and switch
conversion progress from row-percent to **bytes-consumed / file-size** —
progress stays accurate and the pre-scan disappears. (Also a scalability
win: see 3.5.)

### 1.2 Pipeline read and write on separate threads — Effort M · Impact High
**Status: Done** — `pipelined()` in [convert.rs](../../core/src/convert.rs) runs the
reader on its own thread behind a bounded channel (`PIPELINE_DEPTH`).

`convert` drives the reader iterator and the writer on one thread, so parsing
stalls while Parquet compresses (worst with zstd/gzip) and vice versa. A
bounded channel with the reader on its own thread overlaps the two — typically
a 1.5–2× wall-clock win on CSV→Parquet with heavy codecs, with bounded memory
(channel depth × batch size).

### 1.3 Parallel batch conversion in the CLI — Effort S–M · Impact Med
**Status: Done** — the CLI takes multiple inputs and globs plus `--jobs N`
([cli/src/main.rs](../../cli/src/main.rs)), reusing `map_parallel`.

The context menu already converts a selection in parallel
(`map_parallel` in [shell_common/map.rs](../../src-tauri/src/shell_common/map.rs)); the
CLI takes exactly one input. Accept multiple inputs/globs plus `--jobs N`,
reusing the same batch machinery and per-file outcome reporting.

### 1.4 Benchmark harness — Effort S · Impact Med (enables the rest)
**Status: Done** — the [bench/](../../bench) crate with `criterion`.

A `criterion` bench crate plus a small generated corpus (wide CSV, long
CSV, numeric-heavy, string-heavy, JSON, XLSX) so 1.1/1.2 and any codec
tuning are measured, not guessed. It runs locally now; wiring it into CI
waits on Actions reactivation — Actions was disabled repo-wide from
2026-08-05 (see [docs/ci.md](../ci.md) for the current status).

### 1.5 Expose zstd compression level — Effort S · Impact Low
**Status: Done** — `Codec::Zstd { level }`, validated against
`MIN_ZSTD_LEVEL..=MAX_ZSTD_LEVEL`, with a GUI field.

`--codec zstd` is fixed at the default level. `--codec zstd:7` (and a GUI
field under Advanced) lets users trade speed for size explicitly.

---

## 2. Security & trust

### 2.1 Signed releases + checksums — Effort M · Impact High
**Status: Blocked** — everything codeable is done:
[release.yml](../../.github/workflows/release.yml) builds, signs, checksums and
publishes, `cargo xtask sha256sums` generates the manifest, and
[docs/engineering/releases.md](../engineering/releases.md) documents verification. Signing switches
on automatically once the Azure Trusted Signing secrets documented there
exist (REL-8). **Finishing Azure identity validation and account setup is
the only remaining step**, and no release has been published yet.

The README says "no signed releases yet" and there's already a whole doc on
Smart App Control blocking unsigned binaries
([windows-smart-app-control.md](../platform/windows-smart-app-control.md)).
Authenticode-sign the app, CLI, and installer; publish a `SHA256SUMS` file
with each release. This is also the gate for winget/Store distribution
(see 4.13).

### 2.2 Fuzz the parsers — Effort M · Impact High
**Status: Done** — four `cargo-fuzz` targets in
[core/fuzz/fuzz_targets/](../../core/fuzz/fuzz_targets): the delimiter sniffer, CSV
inference, the JSON reader, and format detection. (SEC-2 later added four more
for the binary parsers, and FIX-7 added the two parquet targets, so that
directory now holds ten; see
`docs/parallel-work.md`.)

Every input is an untrusted file the user right-clicked. Add `cargo-fuzz`
targets for the delimiter sniffer ([sniff.rs](../../core/src/sniff.rs)), CSV
inference, the JSON reader, and format detection. Seed from the existing
test fixtures; run locally in spare cycles.

### 2.3 Decompression-bomb guard for Excel input — Effort S–M · Impact Med
**Status: Done** — [dimensions.rs](../../core/src/read/dimensions.rs) counts `.ods`
`number-rows-repeated` runs, erroring before an OOM. `.xlsx`/`.xlsm` now use a
streaming reader, with a separate fixed 32 GiB declared-uncompressed-total ZIP
ceiling rather than a cell-grid pre-flight. `.xls`/`.xlsb` still use calamine
without a cheap grid-size pre-flight. The parenthetical below ("applies to 4.1
gzip inputs too") was *not* covered by this item; that half shipped later as
SEC-1, which added a decoded-byte ceiling in [read/mod.rs](../../core/src/read/mod.rs).

`.xlsx`/`.xlsm` are ZIP containers. Read the central directory before opening a
sheet and cap the archive's declared total uncompressed size with a clear "this
file expands to X GB" error. This is a fixed total-size ceiling, not the ratio
guard used by the compressed text inputs in §4.1.

### 2.4 Supply-chain checks: cargo-deny + Dependabot — Effort S · Impact Med
**Status: Done** — [deny.toml](../../deny.toml), `cargo xtask deny`, and
[.github/dependabot.yml](../../.github/dependabot.yml) (whose PRs are already
landing on `main`).

A `deny.toml` (advisories, licenses, duplicate versions) runnable via
`cargo xtask deny` locally today, in CI once Actions runs again — the
supply-chain job (SEC-3), like everything under `.github/`, waits on
Actions reactivation (see [docs/ci.md](../ci.md)).
Dependabot config runs independently of repository Actions workflows.

### 2.5 `#![forbid(unsafe_code)]` in the pure crates — Effort S · Impact Low
**Status: Done** — all three of `core`, `core-formats`, and `cli` forbid it,
quarantining unsafe in `shell-ext`.

`core`, `core-formats`, and `cli` should compile with unsafe forbidden,
quarantining all unsafe in `shell-ext` (COM requires it). Cheap, makes the
security story auditable at a glance.

### 2.6 Tighten the Tauri opener capability — Effort S · Impact Low
**Status: Done** — the wildcard is gone from
[capabilities/default.json](../../src-tauri/capabilities/default.json); a
`KnownOutputs` set in [known_outputs.rs](../../src-tauri/src/known_outputs.rs) gates `open_output_path`
and `reveal_output_path` to files the session actually produced.

[capabilities/default.json](../../src-tauri/capabilities/default.json) allows
`opener:allow-open-path` on `**`. The webview only ever opens/reveals the
file it just produced — route that through a dedicated Rust command that
checks the path against the session's outputs, and drop the wildcard.

---

## 3. Scalability

### 3.1 Streaming JSON array reader — Effort L · Impact High
**Status: Done** — [json.rs](../../core/src/read/json.rs) splits the top-level array
incrementally (`ArraySplitter`), keeps the 10k-row inference sample, and emits
batches like JSONL. See `core/tests/json_streaming.rs`.

The single biggest memory cliff: a `.json` file is parsed whole into a
`serde_json::Value` — peak RAM is several times the file size, so a 2 GB JSON
export fails on most machines. Parse the top-level array incrementally
(event/streaming parser), keep the existing 10k-row inference sample, emit
batches like JSONL does. Unlocks GB-scale JSON with flat memory.

### 3.2 Excel memory ceiling — Effort M · Impact Med
**Status: Done** — `.ods` repeat runs are pre-flighted before calamine can
expand them, while `.xlsx`/`.xlsm` now stream sheet XML instead of materialising
a `Range`. `.xls`/`.xlsb` remain whole-sheet readers without a cheap grid-size
pre-flight.

calamine still materialises `.xls`/`.xlsb`/`.ods` sheet ranges in memory
([excel.rs](../../core/src/read/excel.rs)). `.ods` gets a repeat-run pre-flight before
that expansion; `.xls` and `.xlsb` have no cheap grid-size pre-flight. SCL-1
(`docs/parallel-work.md`) replaced calamine for
`.xlsx`/`.xlsm` with two SAX passes over the sheet XML, so a workbook past the
old cell ceiling can convert without a full `Range`, subject to the fixed
32 GiB declared-uncompressed-total ZIP ceiling.

### 3.3 Graceful out-of-memory story — Effort S–M · Impact Med
**Status: Done** — one shared `IqlebError::NeedsMemory` kind (`needs-memory`)
surfaced across GUI/CLI, plus [docs/engineering/large-files.md](../engineering/large-files.md).

For the whole-file formats (JSON today, Excel), a documented size guidance
plus an upfront check beats an OS-level kill. One shared "this file needs
more memory than is available" error kind, surfaced in GUI/CLI/toast.

### 3.4 Multi-file batch in the GUI — Effort M · Impact High
**Status: Done** — the window accepts multi-drop and folders, with a per-file
outcome list (`BatchOutcome` / `BatchRow` in [App.tsx](../../src/App.tsx), backed by
the `convert_files` command).

The window accepts exactly one dropped file, while the context menu already
converts 20-file selections. Accept multi-drop (and a folder), show a per-file
outcome list, reuse the engine's per-file isolation. Closes the odd gap where
Explorer is more capable than the app itself.

### 3.5 Byte-based progress for streaming sources — folded into 1.1
**Status: Done** with 1.1. Same change, listed once.

---

## 4. New features

Ordered roughly by value-for-effort within the group.

### 4.1 Compressed text inputs: `.csv.gz`, `.tsv.gz`, `.jsonl.gz`, `.zst` — Effort S–M · Impact High
**Status: Done** — a `Compression` wrapper under the byte counter in
[read/mod.rs](../../core/src/read/mod.rs), with double-extension handling in
core-formats. See `core/tests/compressed_inputs/`.

The most common real-world export shapes after plain CSV. A transparent
decode wrapper where `open_after_bom` opens the file (flate2/zstd), plus
double-extension handling in [format.rs](../../core/src/format.rs). Pure win, no
product-scope questions.

### 4.2 Free input formats via calamine: `.xlsb`, `.ods` — Effort S · Impact Med
**Status: Done** — both are in `INPUT_EXTENSIONS` and the reader dispatch; see
`core/tests/ods_xlsb.rs`.

calamine 0.31 already parses both. Extension mapping + reader dispatch +
tests; LibreOffice users get on-board for almost nothing.

### 4.3 Graceful late-type-contradiction recovery — Effort M–L · Impact High
**Status: Done** — the recovery loop in `convert` and `inspect` re-runs with
the offending column widened to text and reports it. See
`core/tests/late_type_recovery.rs`.

Today a value past the 10k-row inference sample that contradicts the
inferred type **errors the whole conversion** — the most likely "it failed on
my real file" moment. Instead: restart the conversion once with the offending
column widened to string, and say so in the report. Turns the sharpest known
edge into a warning.

### 4.4 Convert every sheet at once — Effort S–M · Impact Med
**Status: Done** — `--sheet all` and a GUI "all sheets" choice, one output per
sheet. See `cli/tests/all_sheets.rs`.

`--sheet` selects one sheet; a multi-sheet workbook needs N runs. Add
`--sheet all` / a GUI "all sheets" choice producing one output per sheet
(`report-Sheet1.parquet`, …), reusing the existing selector plumbing.

### 4.5 CSV dialect overrides — Effort S–M · Impact Med
**Status: Done** — `--delimiter`, `--no-header`, `--all-strings`, mirrored as
GUI controls for the sniffed text formats. See `core/tests/csv_dialect.rs`.

Sniffing is good but not psychic. `--delimiter ';'`, `--no-header`, and
`--all-strings` (skip inference entirely — also the manual escape hatch for
4.3) on the CLI, mirrored as small controls in the GUI when the sniff is
uncertain.

### 4.6 Accept object-wrapped JSON arrays — Effort S–M · Impact Med
**Status: Done** — the reader detects a top-level wrapper and reports which key
it used, as a conversion note. See `core/tests/json_wrapped.rs`.

API exports are usually `{"data": [...], "meta": …}`, which today isn't a
tabular array. Auto-detect the single largest array-of-objects in a
top-level object (report which key was used). Combines well with 3.1.

### 4.7 stdin/stdout piping in the CLI — Effort M · Impact Med
**Status: Done** — `convert_to_writer` plus `--from`; Parquet/XLSX are
rejected up front as needing a seekable sink. See `cli/tests/piping_stdout.rs`.

`curl … | iqleb convert - --from csv --to jsonl > out.jsonl` makes Iqleb a
composable Unix tool. Needs `--from` (no extension to sniff) and a writer
path that skips the temp-file/rename dance for non-seekable stdout.

### 4.8 `inspect --json` — Effort S · Impact Low-Med
**Status: Done** — the human table goes to stderr so the JSON object owns
stdout. See `cli/tests/inspect_json.rs`.

Machine-readable inspection output (schema, row count, sheets) so scripts
can branch on a file's shape before converting.

### 4.9 Parquet→Parquet recompression — Effort S · Impact Low-Med
**Status: Done** — parquet→parquet is allowed when the codec or row-group size
differs.

"Same format" is currently excluded from
[`allowed_outputs`](../../core/src/format.rs), but snappy→zstd re-encode (or
row-group resize) is a legitimate *conversion*, not a transform. Allow
parquet→parquet when codec or row-group size differs.

### 4.10 Nested-data support (the remaining v1 limitations) — Effort L · Impact Med
**Status: Done**, both halves.

- **(a)** Parquet files with struct/list/map columns convert instead of
  erroring ([read/parquet.rs](../../core/src/read/parquet.rs),
  `core/tests/parquet_nested.rs`). The reader now *keeps* the nesting,
  normalizing each leaf to a taxonomy type, including binary. A decimal or
  dictionary leaf with no clean landing still JSON-encodes the whole column to
  text, which converts rather than erroring.
- **(b)** Nested JSON reads as real Arrow structs and lists
  ([read/json.rs](../../core/src/read/json.rs) infers the shape,
  [nested.rs](../../core/src/nested.rs) holds the shared machinery) and is written
  natively to Parquet/JSON/JSONL, with a flattening adapter JSON-encoding it
  for the flat grids (CSV, XLSX). See `core/tests/nested_json.rs`.

Nested data therefore round-trips: JSON → Parquet → JSON returns objects and
arrays, not escaped text.

Two halves, shippable separately: (a) read Parquet files with
struct/list/map columns by JSON-encoding those columns to strings — the
file converts instead of erroring; (b) real Arrow structs/lists for nested
JSON input. (a) is much cheaper and removes a hard failure.

### 4.11 Settings persistence — Effort S · Impact Low-Med
**Status: Done** — last target format, codec, and window size persist to a
small JSON in the app config dir.

Remember last target format, codec, and window size (a small JSON in the
app config dir — no plugin needed). Today every launch resets to
Parquet/snappy.

### 4.12 Arabic localization + RTL — Effort M · Impact Med (brand)
**Status: Done** — an i18n layer with an `ar` translation and RTL layout
([src/i18n.ts](../../src/i18n.ts)). Error *bodies* were finished separately by MTA-5:
the window composes them from each error's stable kind and structured fields
rather than displaying the engine's English, which stays as the CLI's wording
and as the fallback.

The app is named in Arabic but speaks only English. A tiny i18n layer
(the UI has ~30 strings), an `ar` translation, and RTL layout. Strong
identity move; also forces the string table hygiene any future locale
needs.

### 4.13 Platform reach — Effort L · Impact Med
**Status: Partly done.** Linux packaging and file-manager integration are
**built but not yet released** (FTR-4): a `release.yml` job producing a
`.deb`, an AppImage and a standalone CLI tarball, plus
Nautilus/Dolphin/Thunar "Convert with Iqleb" actions — none of which need a
certificate. No release has been cut, and the job has never executed —
Actions has been disabled repo-wide since 2026-08-05, pending
reactivation (see [docs/ci.md](../ci.md)); the desktop menus are likewise
unverified on real hardware. See
[`docs/platform/linux.md`](../platform/linux.md) for what is and isn't tested. winget and the
Microsoft Store remain gated on 2.1 by design — both require a signed package.
macOS distribution is a separate gate with its own signing requirements (Apple
Developer ID + notarization for Gatekeeper), not something 2.1's Windows
certificate unlocks.

Remaining dependency order: signed releases (2.1) → winget manifest → macOS
build of the existing Tauri app (core and CLI are already portable) →
Finder Quick Action. Each step is independently shippable; don't start the
later ones before 2.1 lands.

### 4.14 Post-convert verify flag — Effort S–M · Impact Low
**Status: Done** — `--verify` re-opens the output and compares row and column
counts against the report. See `core/tests/verify.rs`.

`--verify`: re-open the output, compare row count (and column count)
against the report before declaring success. Cheap trust signal for people
converting files they're about to delete the originals of.

---

## What's actually next

The original "if picking three today" list (4.1, 3.1, 2.1) is spent: the first
two shipped and the third is waiting on Azure account setup, not on
engineering.

1. **Finish Azure Trusted Signing setup** — the single unblocking action left
   for Windows distribution (REL-8: the workflow is wired and waiting, see
   [releases.md](../engineering/releases.md#how-signing-is-wired)). It
   completes 2.1 and opens the winget/Store portion of 4.13, and the Smart
   App Control pain is already documented first-hand. (macOS distribution
   has its own signing gate — see §4.13.)
2. **The rest of 4.13**, in the stated dependency order, once 2.1 lands — its
   Linux portion is built and needs a release run plus a pass on real desktop
   hardware, not a certificate; see [`docs/platform/linux.md`](../platform/linux.md).

There is no third item: every other line in this document is done.

Work that starts *after* this plan — security, maintenance, maintainability,
scalability, and new formats including images — lives in
`docs/parallel-work.md`, sized and sequenced so several
sessions can run at once. It also records where this document's annotations
were out of date — chiefly §4.13, which was blocked less completely than it
said. Those corrections have since landed: FTR-4 rewrote §4.13's status, and
this pass aligned the CI caveats in §1.4 and §2.4 with the measured run
history — Actions was disabled repo-wide from 2026-08-05 (see
[docs/ci.md](../ci.md) for current status), so the
local checklist is the only gate until then.
This one stays a record of what was planned and what shipped.
