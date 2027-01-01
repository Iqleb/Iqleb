# Use Iqleb as a library

Iqleb's conversion engine is the Rust crate `iqleb-core`. The command line
and the desktop app are two callers of it; a Rust program can be a third.
This page says what a caller needs to decide whether the crate fits, and where
the details are. The crate's own front page is
[`core/README.md`](../../core/README.md), which is also what crates.io and
rustdoc show. Two smaller crates have their own pages:
[`iqleb-formats`](../../core-formats/README.md), the format matrix, and
[`iqleb-image`](../../iqleb-image/README.md), the image reader and writer.

The crate is a library preview in v0.1. It is not published on crates.io yet.
Nothing in it is stable before 1.0: any public item can change or disappear in
any release. Bindings for other languages come after v0.1.0.

## Add the crate

```toml
[dependencies]
iqleb-core = "=0.1.0"
```

Pin the exact version. A caret requirement such as `"0.1"` takes `0.1.1`,
and a patch release of the preview may break a caller. Each release lists
what changed for callers under "Library (preview)" in its
[release notes](../../CHANGELOG.md).

Until the crate is published, Cargo cannot resolve that line. Name the `core`
folder of a checkout instead:

```toml
[dependencies]
iqleb-core = { path = "../Iqleb/core" }
```

Also copy the `usvg` line of `[patch.crates-io]` from Iqleb's `Cargo.toml` into
the `Cargo.toml` of your workspace. Without it, SVG files are read by the
upstream `usvg`, which has fewer limits
([why there is a fork](../engineering/dependency-policy.md#usvg-comes-from-a-fork)).

Building needs Rust 1.90 or newer and a C compiler, because SQLite and zstd
are compiled from bundled source.

## Convert a file

```rust
use std::path::Path;

use iqleb_core::{convert, ConvertOptions, IqlebError, OutputFormat};

fn main() -> Result<(), IqlebError> {
    let options = ConvertOptions {
        to: OutputFormat::Parquet,
        ..Default::default()
    };
    let report = convert(
        Path::new("orders.csv"),
        Path::new("orders.parquet"),
        &options,
        |_progress| {},
    )?;
    println!("{} rows", report.rows);
    for note in &report.notes {
        println!("note: {note}");
    }
    Ok(())
}
```

The same conversion is a program in the repository,
[`core/examples/csv_to_parquet.rs`](../../core/examples/csv_to_parquet.rs):

```sh
cargo run -p iqleb-core --example csv_to_parquet -- orders.csv orders.parquet
```

It prints the row count and one line per note, or the error followed by its
kind. The notes are the same ones the command line prints; see
[Conversion notes](notes.md).

## What the preview covers

With default features a caller reaches the preview surface and nothing else.
Its main entry points, without the option and result types they use:

| Area | Names |
|---|---|
| Inspect | `inspect`, `inspect_with`, `inspect_collection`, `sheets`, `sheet_names`, `Inspection` |
| Convert | `convert`, `convert_with`, `convert_with_cancellation`, `convert_with_resources`, `convert_on_existing`, `convert_to_writer`, `convert_to_writer_with_cancellation`, `ConvertOptions`, `ConvertReport`, `OnExisting` |
| Formats | `InputFormat` and `OutputFormat` (`ALL` lists every one), `Family`, `allowed_outputs`, `routes`, `route_maturity`, `default_output_path` |
| Errors | `IqlebError`, `Detail`, `RejectedCell` |
| Cancellation, progress, resources | `ConversionCancellation`, `Progress`, `ResourceArbiter`, `process_resources` |

The full list, one row per path, is
[`library-api-surface.tsv`](../architecture/library-api-surface.tsv): the
rows tagged `keep` are the preview. The Cargo feature `unstable-api` exposes
the rest of the engine for Iqleb's own command line and desktop app. It
carries no promise of any kind, and a caller outside this repository should
not turn it on.

## Add-ons

The library embeds Iqleb's own engine. It is not a way to add formats, and it has
no plugin interface: a format from outside comes only from an
[add-on](add-ons/README.md), a separate program that speaks a small protocol.

No function above uses an add-on, starts a process or opens the add-ons folder,
also when the user has turned add-ons on. A file only an add-on can convert is
refused as `missing-addon`. A caller who wants add-ons asks for them:

1. Turn on the Cargo feature `addons`. It turns on `unstable-api` too and carries no
   promise.
2. Open the user's store with `AddonStore::open_default`.
3. Call `resolve_addon` for one route of `ADDON_ROUTES`. It gives the add-on the user
   enabled, or the refusal.
4. Call `convert_with_addon` or `inspect_with_addon` with it.

The add-on runs in the same sandbox as in the command line, and only on Linux on
x86-64. To write an add-on, see the [author guide](add-ons/author-guide.md).

## What a caller should know

- Branch on `IqlebError::kind()`, a stable string per variant.
  The error enums are exhaustive in 0.1.x, so a release that adds a variant
  breaks a `match` without a wildcard arm.
- Errors and notes name a setting in plain words that
  match its field: the frame rate is `ConvertOptions::frame_rate`. A frame,
  page, slide, font, sheet or table is chosen with `ConvertOptions::sheet`. A
  flag in a parenthesis that ends "on the command line" is for users of
  `iqleb`; ignore it. A few reading errors still name a flag directly.
- Every call blocks its thread, and there is no async API.
- `convert`, `convert_with_cancellation` and `convert_with_resources` replace a
  file that is already at the output path, without asking and without a note. To
  keep it, pass `OnExisting::Refuse` or `OnExisting::Preserve` to
  `convert_on_existing` or `convert_with`: the call then fails with the kind
  `write-failed`.
- For several conversions, `convert_with` takes your own `ResourceArbiter`,
  a `ConversionCancellation` and `OnExisting` in one call.
- A canceled conversion to a path leaves the destination
  as it was; see [Conversion cancellation](../architecture/conversion-cancellation.md).
- A panic can reach the caller. Wrap a call on untrusted files in `std::panic::catch_unwind`
  and do not build with `panic = "abort"`.
- The crate opens no network connection and sends no telemetry;
  see [Product boundaries](../architecture/product-boundaries.md).

The reasoning behind each of these, with the code it was read from, is in the
[library API review](../architecture/library-api-review.md).
