# Library API surface, preview tiers and the `unstable-api` gate

This page records which paths of `iqleb-core` a library caller can rely on, how the Cargo feature `unstable-api` hides the rest, and how the surface list was made and tagged. It is part of the [library API review of `iqleb-core`](../library-api-review.md).

## Stability promise of the preview

There is none before 1.0. Any public item can change or disappear in any release, including a patch release, and the release notes list breaking changes. To avoid surprises, pin the exact version (`=0.1.0`): a caret requirement such as `0.1` takes `0.1.1`.

- Only the paths tagged `keep` in the list are documented for callers, and only they are reachable with default features.
- Everything tagged `unstable` exists because the command line, the desktop app, the fuzz targets and the integration tests are separate crates. It sits behind the Cargo feature `unstable-api`, which carries no promise of any kind.

A change that affects library callers is recorded in a `docs/changes/` fragment whose first line is `Library:` instead of `Category:`. `cargo xtask release-notes` collects these fragments under "Library (preview)" in the release notes ([format](../../changes/README.md#library-fragments)). They are separate because the other fragments are written for people who convert files with Iqleb.

## `iqleb-formats` and `iqleb-image`

Both crates are packaged for crates.io only because `iqleb-core` depends on them. A caller may rely on nothing in either one:

| Crate | Use instead |
|---|---|
| `iqleb-formats` | The re-exports of `iqleb-core`, such as `InputFormat`, `OutputFormat`, `Family`, `allowed_outputs` and `routes` |
| `iqleb-image` | Image conversion through `iqleb-core`, which re-exports the option types `ImageOptions`, `PngPreset` and `SvgSize` |

The preview covers only the `iqleb_core` paths tagged `keep`, on the terms above. That an item is public in one of these two crates, or that `iqleb-core` re-exports it, does not make its path in that crate part of the preview. The README of each crate tells callers the same.

For 0.1.x the public surfaces of both crates stay as they are. This is to be revisited before 1.0. The consequences and reasons are:

- There is no list and no gate. Neither surface was reviewed for outside callers, no list of either is recorded, neither crate has an `unstable-api` feature, and `cargo xtask api-surface` compares `iqleb_core` alone. A public item added to either crate is therefore reachable on crates.io without a check.
- Items that only the workspace needs stay public, because an item that another crate names must be `pub`. `iqleb-core`, the desktop app, the Windows shell extension, the add-on crates and `xtask` use `iqleb-formats`. `iqleb-core` and the tests of `core/` and `cli/` use `iqleb-image`.
- Hiding those items takes a review of every public item and a gate like the one below. 0.1.x does without both.

## The gate

A caller who depends on `iqleb-core` with default features reaches only the paths tagged `keep`. This command gives their number:

```sh
awk -F'\t' '$3=="keep"' docs/architecture/library-api-surface.tsv | wc -l
```

They are the 152 `keep` items of the review, the five modules that hold some of them (`archive`, `audio`, `font`, `rich_content` and `video`), and the [paths added after the review](#paths-added-after-the-review).

### How each tag is applied

`hide` (64 paths) means not public in any build. Each was a re-export of an item in a private module. The re-export is gone, or is `pub(crate)` where the engine uses it. The three `slide_render` resolution constants are `pub(crate)`.

`unstable` means public only with the feature `unstable-api`:

- The crate root and the five mixed modules list their re-exports through the macro `unstable_use!` in `core/src/lib.rs`. It is `pub use` with the feature and `pub(crate) use` without it, so paths inside the crate do not change.
- `model`, `slide_render`, `subtitle` and the hidden modules `footer_mutator` and `walk_diff` hold no `keep` path and are declared twice under `cfg`: `pub mod` with the feature, `mod` without. A macro would be shorter, but rustfmt does not find a module that a macro declares, so `cargo fmt` would stop checking those files.
- `ods_charge` and `teardown` exist only with the feature.
- `font.rs` only lists re-exports. `FontFormat`, `detect`, `dropped_notes`, `member_count`, `read_font` and `write_font` are defined in the private module `font/format.rs`.

### What turns the feature on

- The workspace dependency line in the root `Cargo.toml` (`features = ["unstable-api"]`), which `cli`, `src-tauri`, `bench` and `addon-author` inherit. A new workspace crate gets the feature by writing `iqleb-core = { workspace = true }`.
- A self dev-dependency in `core/Cargo.toml`, for `core/tests/` and the unit tests.
- The features `fuzzing` and `addons`, which imply it. `core/fuzz` uses both.

### Add a public path

Add the path through `unstable_use!` unless it belongs to the preview. A path added with a plain `pub use` is reachable by default. The `api-surface` preflight step then fails until the row of the path is tagged `keep`.

Every new path needs a row in the list, and the step fails until the row exists. [Regenerate the list](#how-the-list-was-made), then tag the new row by hand: `unstable` for a path added through `unstable_use!`, `keep` for a path of the preview.

### The default build

Without the feature, the code that only the command line and the desktop app call is unused. In that configuration alone, the crate root allows `dead_code`, `unused_imports` and `clippy::enum_variant_names`, a lint that fires only for an enum that is not exported.

The `clippy-features` step of the full preflight lints this build with `cargo clippy -p iqleb-core --lib --locked -- -D warnings`. The `checks` part of the CI job `rust` runs that step through the preflight. `cargo xtask merge-check` does not lint this build: it runs only the first command of the step, which turns the feature on.

### How the gate is checked

`node scripts/api-surface.mjs <json> --check <list> --preview <default json>` compares the rustdoc JSON of the default build with the rows tagged `keep`, and fails on a path in one and not the other.

### Paths added after the review

Each has a `keep` row:

- `iqleb_core::RejectedCell`
- `iqleb_core::convert_with`
- `iqleb_core::TableSplit`
- `iqleb_core::SheetReport`
- `iqleb_core::plan_split`, `iqleb_core::SplitPlan` and `iqleb_core::PlannedSheet`
- `iqleb_core::MissingAddon`
- `iqleb_core::AudioTag`
- `iqleb_core::CuePreview`
- `iqleb_core::ModelInspection`
- `iqleb_core::archive::TopLevelEntry`
- `iqleb_core::font::FontMemberInfo`
- `iqleb_core::rich_content::PdfTablePreview`

## How the list was made

The list has one row for each public path that is reachable from the crate root `iqleb_core` through public modules and `pub use`. An item re-exported at the root and in a module has two rows.

Members of a type (fields, variants, methods) inherit the tag of the type. The `members` column holds the public fields or variants, and the `traits` column holds the non-blanket trait impls. An empty cell is written `-`. Function signatures, field types and constant values are not in the list.

To regenerate and check the list:

```sh
cargo fetch --locked
RUSTC_BOOTSTRAP=1 cargo rustdoc --locked -p iqleb-core --lib \
  --features unstable-api \
  --target-dir target/api-surface -- -Z unstable-options --output-format json \
  --document-hidden-items
cp target/api-surface/doc/iqleb_core.json target/api-surface/full.json
RUSTC_BOOTSTRAP=1 cargo rustdoc --locked -p iqleb-core --lib \
  --target-dir target/api-surface -- -Z unstable-options --output-format json \
  --document-hidden-items
cp target/api-surface/doc/iqleb_core.json target/api-surface/preview.json
node scripts/api-surface.mjs target/api-surface/full.json \
  --tags docs/architecture/library-api-surface.tsv \
  --toolchain "$(rustc -V)" \
  --out docs/architecture/library-api-surface.tsv
node scripts/api-surface.mjs target/api-surface/full.json \
  --check docs/architecture/library-api-surface.tsv \
  --preview target/api-surface/preview.json
```

In Windows PowerShell 5.1, which uses `$env:RUSTC_BOOTSTRAP`, `Copy-Item` and `` ` `` line continuations:

```powershell
cargo fetch --locked
$env:RUSTC_BOOTSTRAP = "1"
cargo rustdoc --locked -p iqleb-core --lib `
  --features unstable-api `
  --target-dir target/api-surface -- -Z unstable-options --output-format json `
  --document-hidden-items
Copy-Item target/api-surface/doc/iqleb_core.json target/api-surface/full.json
cargo rustdoc --locked -p iqleb-core --lib `
  --target-dir target/api-surface -- -Z unstable-options --output-format json `
  --document-hidden-items
Copy-Item target/api-surface/doc/iqleb_core.json target/api-surface/preview.json
Remove-Item Env:RUSTC_BOOTSTRAP
node scripts/api-surface.mjs target/api-surface/full.json `
  --tags docs/architecture/library-api-surface.tsv `
  --toolchain "$(rustc -V)" `
  --out docs/architecture/library-api-surface.tsv
node scripts/api-surface.mjs target/api-surface/full.json `
  --check docs/architecture/library-api-surface.tsv `
  --preview target/api-surface/preview.json
```

The list is made from the build with `unstable-api`, so it holds every path that the workspace can reach through that feature. The second build is the default one, which a caller gets.

The first `node` command regenerates the list in place. `--out` writes the file after the `--tags` input was read, so the tags survive, and a path that the old list does not have is tagged `untagged`. Before you run the second `node` command, open the list and replace `untagged` in the third column with `keep` or `unstable`. The columns are separated by tabs. The check does not report a row that still says `untagged` when its path is public only with `unstable-api`, so search the list for that word yourself.

Do not redirect standard output onto the list instead: the shell empties the file before the script reads the tags.

The second `node` command compares the list with the code:

| Exit code | Meaning |
|---|---|
| 0 | It prints `api-surface: ok (<n> paths, <m> with default features)`. The committed list equals what the code gives, and the default build reaches exactly the rows tagged `keep`. |
| 1 | It prints the rows or paths that differ. |
| 3 | The list was made with another rustdoc JSON `format_version`. |

Details of the build:

- Without `--document-hidden-items`, rustdoc JSON drops every `#[doc(hidden)]` item, so the flag is required.
- No nightly toolchain is needed: stable rustc with `RUSTC_BOOTSTRAP=1` accepts the unstable flags.
- The build works offline after `cargo fetch --locked`. It took 564 seconds with `CARGO_BUILD_JOBS=1` and a cold target directory. With two jobs and the dependencies already checked, the first build took 189 seconds and the second 6.
- The list is generated with `unstable-api` and debug assertions, and without `fuzzing` and `addons`. `iqleb_core::fuzz` and the paths that only `addons` exposes therefore have no rows.
- Line 1 of the list records the rustdoc JSON `format_version` and the compiler (`rustc 1.100.1`, format 61), because the `traits` column holds names that the compiler chooses, such as `StructuralPartialEq`.
- `.gitattributes` pins the file to LF, so a checkout with line-ending conversion compares equal.
- `scripts/api-surface.test.mjs` covers `scripts/api-surface.mjs`. The `node-script-tests` step runs it.

## The surface at the review

This section and the ones below give the counts of the review, which was made before the gate, when the crate had 797 public paths. Run today, the commands give the counts of the current list, which has no `hide` rows.

With `L=docs/architecture/library-api-surface.tsv` and `H='^iqleb_core::(footer_mutator|walk_diff|ods_charge|teardown)::'`:

```sh
awk -F'\t' 'NR>2 && $2!="module" && split($1,a,"::")==2' $L | wc -l
awk -F'\t' -v h="$H" 'NR>2 && $2!="module" && split($1,a,"::")>2 && $1!~h' $L | wc -l
awk -F'\t' -v h="$H" 'NR>2 && $2!="module" && $1~h' $L | wc -l
awk -F'\t' 'NR>2 && $2=="module"' $L | wc -l
awk -F'\t' 'NR>2{c[$3]++} END{for(k in c)print k,c[k]}' $L
awk -F'\t' 'NR>2 && $4=="doc-hidden"{print $1,$2,$3,$5}' $L
```

| Group | Paths |
|---|---|
| Root items (functions, types, constants, traits, one type alias) | 187 |
| Items of the 8 public modules `archive`, `audio`, `font`, `model`, `rich_content`, `slide_render`, `subtitle` and `video` | 586 |
| Items of the 4 `#[doc(hidden)]` modules | 12 |
| Module entries | 12 |
| All public paths | 797 |

The tags were 152 `keep`, 64 `hide` and 581 `unstable`.

Ten root paths carry `#[doc(hidden)]`:

- the modules `footer_mutator`, `walk_diff`, `ods_charge` and `teardown`
- the functions `archive_parses` (also `cfg(debug_assertions)`), `bounded_names`, `sqlite_is_shared`, `table_names_within`, `workbook_loads` and `workbook_part_reads`

All ten are tagged `unstable` and keep the `doc-hidden` flag in column 4. A caller learns nothing about them from rustdoc, and the list still records them.

At the review the crate root declared 33 private modules (`grep -cE '^mod [a-z_]+;' core/src/lib.rs`). On a later tree the command also counts the modules that are private only without `unstable-api` and those that exist only for tests.

`#[non_exhaustive]` appears nowhere in `iqleb-core`, `iqleb-formats` or `iqleb-image` (`git grep -c non_exhaustive -- core/src core-formats/src iqleb-image/src` prints nothing).

## Who uses what

The last segment of each non-module path was searched as a whole word with `git grep -lw`, first in the consumers (`cli/`, `src-tauri/`, `bench/`, `xtask/`, `tools/` and `core/fuzz/`), then in `core/tests/`.

A name that is also a local identifier counts as used. The numbers can therefore only overstate use, and they move when an unrelated file gains such a name. For example, `subtitle::MAX_SECTIONS` counts as used by a consumer because `xtask/src/pe_imports.rs` has a constant of that name.

The loop below writes one line per path with its tag and `consumer`, `tests` or `none`. The `awk` after it prints the nine numbers of the table:

```sh
awk -F'\t' 'NR>2 && $2!="module"{print $1"\t"$3}' $L |
while IFS="$(printf '\t')" read -r p t; do n=${p##*::}
  if git grep -qw -e "$n" -- cli src-tauri bench xtask tools core/fuzz; then u=consumer
  elif git grep -qw -e "$n" -- core/tests; then u=tests; else u=none; fi
  printf '%s\t%s\t%s\n' "$p" "$t" "$u"; done > uses.tsv
awk -F'\t' -v h="$H" '{g = ($1~h) ? "hidden-module" : (split($1,a,"::")==2 ? "root" : "module");
  c[g" "$3]++} END{for(k in c)print k,c[k]}' uses.tsv | sort
```

| Paths | Used by a consumer crate | Only by `core/tests/` | Nowhere outside `core/src` |
|---|---|---|---|
| 187 root items | 148 | 19 | 20 |
| 586 module items | 97 | 349 | 140 |
| 12 hidden-module items | 5 | 6 | 1 |

`core/tests/` is a separate crate from the library's point of view, so a path that only the tests use must stay `pub` unless the test moves into `src`. The consumer crates together name 148 of the 187 root items, so almost nothing at the root can become `pub(crate)`.

This table gives the number of files that name a public module. They were counted with `git grep -lE "iqleb_core::<module>\b|\b<module>::" -- cli` and the same for `src-tauri`. A local module of the same name also matches.

| Module | Command line | Desktop app |
|---|---|---|
| `archive` | 1 | 1 |
| `audio` | 4 | 2 |
| `font` | 2 | 2 |
| `rich_content` | 4 | 8 |
| `subtitle` | 1 | 0 |
| `video` | 3 | 3 |
| `model`, `slide_render` | 0 | 0 |

No module matched in `bench/`.

## Preview surface

The preview started from a seed set of 62 root paths: inspect, convert, options, errors, cancellation, progress and resources.

| Area | Items |
|---|---|
| Inspect | `inspect`, `inspect_with`, `inspect_collection`, `sheets`, `sheet_names`, `Inspection`, `ColumnInfo`, `ImageInspection`, `AudioInspection`, `VideoInspection`, `SubtitleInspection` |
| Convert | `convert`, `convert_with_cancellation`, `convert_with_resources`, `convert_on_existing`, `convert_to_writer`, `convert_to_writer_with_cancellation`, `ConvertOptions`, `ConvertReport`, `OnExisting` |
| Options | `CsvOptions`, `DelimitedOutputOptions`, `SheetSelector`, `Sheet`, `SheetKind`, `Codec`, `ImageOptions`, `PngPreset`, `SvgSize`, `PdfPageOptions`, `InputEncoding`, `LineEnding`, the row-group, image-quality, zstd and slide-DPI limits |
| Formats | `InputFormat`, `OutputFormat`, `Family`, `Maturity`, `Compression`, `allowed_outputs`, `routes`, `route_maturity`, `default_output_path`, `validate_output_path`, `output_path_exists` |
| Errors | `IqlebError`, `Detail` |
| Cancellation, progress, resources | `ConversionCancellation`, `Progress`, `ResourceArbiter`, `ResourceUsage`, `process_resources` |

The seed is not closed, because the options and results expose types from modules that the command line treats as internal:

- `ConvertOptions` has the public fields `audio: AudioOptions` and `video: video::VideoSelection`.
- `ConvertReport` holds `NoteDetail`, `DocumentConversionReport` and `ImageReport`.
- `Inspection` holds the inspections of each family.
- `IqlebError` and `Detail` carry about twenty payload types.

The list therefore tags `keep` every type that a seed item mentions in a public field, a variant payload or a public signature, followed to a fixed point. That added 90 paths, for 152 `keep` in all, of which 99 are root paths. For a reachable type, `keep` means that the shape of the type is part of what a caller can rely on in the preview, and no more.

`node scripts/api-surface.mjs <json> --tags <list> --closure` checks this. It prints `keep-tagged paths: <n>` and then each reachable type that no `keep` path names. At the review the only such type was `RejectedCell`, which a variant of `IqlebError` carries. It is now re-exported as `iqleb_core::RejectedCell`, so the command prints no unnameable type.

## No plugin interface

The preview has no trait that a caller can implement to add a format, a codec or a route, and none is planned. The public traits with an implementable role, such as `audio::PcmDecoder`, are tagged `unstable` and serve Iqleb's own crates. Formats from outside come only from an [add-on](../../reference/library.md#add-ons), which the functions behind the feature `addons` use when the caller names one.

## Reasons for the tags

[The gate](#the-gate) says how each tag is applied.

### `hide`

The 64 paths (2 at the root, 62 in modules) are not named by any consumer crate or by `core/tests/`, and not mentioned in a field, variant or signature of another public item. They are:

- the limit constants (`MAX_*`, `*_THOUSANDTHS`, `QUEUE_*`, `MICROS_PER_SECOND` and similar)
- a few helpers (`open_au`, `open_caf`, `build_plan`, `choose_audio_stream`, `list_streams`, `inspect_docx`, `read_mail_file`, `read_rtf_file`, `looks_like_ttml`, `mailbox_message_count`)
- `PdfTables`, `PdfTablesError` and `MarkupFileReadError`
- at the root, only `max_bytes_needs_image` and `validate_output_delimiter`

The other 18 root names that nothing outside `core/src` uses stay public:

- Payload types of `Detail` or `IqlebError`: `JsonOpen`, `ParquetStage`, `RaisedMetadataLimit`, `SheetMeasure`, `TextEncoding`, `TextUnit`, `ValueType`, `DialectProblem`, `OutputDelimiterProblem`, `UnsupportedCompressedInput`, `UnsupportedInputFormat` and `FixedWidthsError`.
- The preview name `ResourceUsage`.
- Names that are tagged `keep` or sit in kept signatures: `DeckPlan`, `SharedArchives`, `SharedSqlite`, `FanoutRefusal` and `DEFAULT_SLIDE_DPI`.

On the list of the review, two commands check the rule. `awk -F'\t' '$2=="hide"{print $3}' uses.tsv | sort | uniq -c` gives 64 `none`. The output of `node scripts/api-surface.mjs <json> --mentioned` holds none of the 64 paths.

### `unstable`

The 581 paths keep their path and are marked as outside the preview. Rust has no stability attribute on stable toolchains, so three ways to mark them were compared:

| Way | Cost | Result |
|---|---|---|
| The tag in the committed list and this page | No code moves and `Cargo.lock` does not change. Implementation files hold no doc comments in this repository, so there is no rustdoc banner, and a rustdoc reader sees no warning. | Not chosen as the gate. The list keeps the tags. |
| A `#[doc(hidden)]` module such as `iqleb_core::unstable` that re-exports the items | Every consumer path is rewritten: 436 lines in 111 files of `cli/`, `src-tauri/` and `bench/`, 100 files under `core/fuzz/` and 1,276 files under `core/tests/`, about 1,500 files in all | Not chosen |
| The Cargo feature `unstable-api`, which the command line and the desktop app enable | `core/tests/` needs a self dev-dependency on `iqleb-core`, which adds an edge to the `iqleb-core` entry of `Cargo.lock`. `core/Cargo.toml` is a [hot file](../concurrency-and-hot-files.md). | Chosen |

The line count comes from `git grep -h iqleb_core -- cli src-tauri bench | wc -l`, and the file counts from `git grep -l iqleb_core -- <directory> | wc -l`.
