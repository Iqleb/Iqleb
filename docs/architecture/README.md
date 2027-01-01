# Architecture documentation

This directory holds the product boundaries, the design contracts and the architecture decision records of Iqleb.

## Product rules and contributions

| Document | Contents |
|---|---|
| [`product-boundaries.md`](product-boundaries.md) | What Iqleb does and does not do: offline use, no data edits, format families, approved cross-family routes, and the fences for media, fonts and archives. |
| [`public-promises.md`](public-promises.md) | What stays the same from v0.1.0 on: existing files, loss, JSON reports, exit codes, stable and beta routes, offline use, security reports, package identity and addresses. It also holds the statement on AI. |
| [`concurrency-and-hot-files.md`](concurrency-and-hot-files.md) | The files that many changes share, and how to coordinate edits to them. |

## Engine

| Document | Contents |
|---|---|
| [`notes.md`](notes.md) | Design reasons and invariants of the engine, the security guards, the readers and writers, and the platform integrations. |
| [`conversion-cancellation.md`](conversion-cancellation.md) | How a caller stops a conversion, what cancellation guarantees, and where the engine checks for it. |
| [`document-formats.md`](document-formats.md) | The contract for document and presentation formats: scope, family boundaries, fidelity profiles, unsupported content, diagnostics and dependencies. |
| [`slide-rendering.md`](slide-rendering.md) | The slide renderer: what it draws and reports, its limits, and how its fidelity is measured. |
| [`text-layout-contract.md`](text-layout-contract.md) | Layout rules, font fallback, limits and test corpus for the routes that write text into a PDF. |
| [`library-api-review.md`](library-api-review.md) | The public surface of the `iqleb-core` crate and the `unstable-api` feature. The list of public paths is [`library-api-surface.tsv`](library-api-surface.tsv). |

## Desktop app

| Document | Contents |
|---|---|
| [`desktop-ipc.md`](desktop-ipc.md) | The commands and events between the window and the Rust side of the app. |
| [`desktop-settings-file.md`](desktop-settings-file.md) | `settings.json`: location, locking, recovery and keys. |
| [`desktop-history.md`](desktop-history.md) | `history.json`: location, entry fields, the cap of 500 entries, what the window may reopen, privacy, and the rule of one conversion at a time. |

## Decision records

[`decisions/README.md`](decisions/README.md) lists every architecture decision record with its status and recheck triggers. Start a new record from [`decisions/0000-template.md`](decisions/0000-template.md).
