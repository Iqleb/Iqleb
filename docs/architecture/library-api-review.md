# Library API review of `iqleb-core`

Iqleb is also offered as an importable library, as a preview in v0.1. The Rust crate `iqleb-core` comes first. The crate was written for the command line and the desktop app, so its public surface was reviewed as a library API. These pages and the committed list [`library-api-surface.tsv`](library-api-surface.tsv) record the result: one decision for each public path, and the findings from a caller's view.

The tags of the list are in force in the code: see [The gate](library-api-review/surface-and-gate.md#the-gate). `cargo xtask api-surface` and the preflight step of that name compare the list with the code. Both run `scripts/api-surface.mjs --check`. To regenerate the list and tag a new path, see [How the list was made](library-api-review/surface-and-gate.md#how-the-list-was-made).

To use the crate, start with [Use Iqleb as a library](../reference/library.md).

## Topic guides

| Guide | Covers |
|---|---|
| [`library-api-review/surface-and-gate.md`](library-api-review/surface-and-gate.md) | The stability promise of the preview, the roles of `iqleb-formats` and `iqleb-image`, the `unstable-api` gate, the surface list, who uses what, and the reasons for the tags |
| [`library-api-review/caller-review-and-checks.md`](library-api-review/caller-review-and-checks.md) | What a caller must know about errors, panics, threads, resources and files, the `cargo xtask api-surface` check, and the API decisions |
