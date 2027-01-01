# iqleb-core

The conversion engine of [Iqleb](https://github.com/Iqleb/Iqleb): it
inspects a data file and converts it to another format, on the machine it
runs on. It is the same code the Iqleb command line and desktop app call.

> This crate is a preview in 0.1. Nothing in it is stable before 1.0: any
> public item can change or disappear in any release, including a patch
> release. Pin the exact version, `iqleb-core = "=0.1.0"`, and read the
> "Library (preview)" section of the release notes before you move the pin.
> Until 0.1.0 is on crates.io, name a commit instead:
> `iqleb-core = { git = "https://github.com/Iqleb/Iqleb", rev = "<commit>" }`.

Also copy the `usvg` patch line into your workspace, as
[Use Iqleb as a library](https://github.com/Iqleb/Iqleb/blob/main/docs/reference/library.md#add-the-crate)
describes.

## What it does

- `inspect` and `inspect_with` read a file's format, columns, sheets and row
  count without converting it.
- `convert` writes one input file to one output file. `ConvertOptions` names
  the target format and the per-format settings; `ConvertReport` carries the
  row count and the notes about anything the conversion changed or left out.
- `convert_with` does the same with a `ResourceArbiter`, a
  `ConversionCancellation` and `OnExisting` of your own, for a caller that
  runs several conversions and needs to cancel them or keep existing files.
- `convert_to_writer` streams a text output to a writer instead of a path:
  CSV, TSV, PSV, other delimited text, JSON, JSON Lines and plain text, and
  Markdown and HTML for a document input. It refuses every other output.
- `InputFormat::ALL` and `OutputFormat::ALL` list the formats it reads and
  writes; `allowed_outputs` and `routes` list which conversions exist.

## Example

```rust,no_run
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

`examples/csv_to_parquet.rs` is the same conversion as a program. Run it in a
clone of the repository:

```sh
cargo run -p iqleb-core --example csv_to_parquet -- orders.csv orders.parquet
```

## Errors

Every failure is an `IqlebError`. Its `Display` text is a sentence for the
person who chose the file. To branch in code, use `IqlebError::kind()`, a
stable string per variant, rather than matching every variant: the enum is
exhaustive in 0.1.x, so a release that adds a variant breaks an exhaustive
`match`.

## Limits

- Every call blocks the calling thread until the conversion ends, and a
  conversion starts threads of its own. There is no async API; run the call on
  your own worker thread.
- `ConversionCancellation` is cooperative. A canceled conversion to a path
  never replaces the destination. Bytes already written to a writer you passed
  are not taken back.
- The engine turns the panics it knows about into errors, which is not a proof
  that no input can panic. Wrap a call on untrusted files in
  `std::panic::catch_unwind`, and do not build with `panic = "abort"`.
- Readers refuse a file that would need more memory than the budget, which the
  engine measures from the machine or reads from the environment variable
  `IQLEB_MEMORY_BUDGET_MB`. A `ResourceArbiter` bounds how many conversions run
  at once; it does not lower that per-file budget.
- An output is staged next to its destination and renamed into place, and some
  conversions keep scratch files in the system temporary directory. A process
  that is killed can leave either behind.
- A C compiler is needed: SQLite and zstd build from bundled source. The
  minimum Rust version is 1.90.

## Offline

The crate opens no network connection and has no telemetry. It reads the input
you pass and, for a few formats, a companion file beside it, such as the `.mtl`
of a 3D model. It writes the output you pass. It also stages the output next
to its destination, uses the system temporary directory for scratch files,
reads environment variables whose names start with `IQLEB_`, and measures the
machine's memory.

## Features

No feature is on by default, and the preview needs none. `unstable-api` exposes
the internals that Iqleb's own command line and desktop app use; it carries
no promise at all and is not for other callers. `addons` lets a caller run the
add-ons that the user has enabled, only on Linux x86-64; it turns on
`unstable-api` and carries no promise either.
`fuzzing` and `ts-export` are for Iqleb's own tooling.

## More

[Use Iqleb as a library](https://github.com/Iqleb/Iqleb/blob/main/docs/reference/library.md)
has the longer guide. The crate is MIT licensed.
