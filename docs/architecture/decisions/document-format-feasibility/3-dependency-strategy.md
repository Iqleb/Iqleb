# Dependency strategy

This page states how document and presentation dependencies are added and updated, and records the state of the resolved dependency graph.

## Adding a backend

The study itself adds no dependency and no shipped behavior, so it changes neither the manifests and lockfile nor the format matrix, the generated frontend formats, the command line, the desktop app or the release notes.

A change that adds a capability may propose one backend at a time, with:

- an exact version
- default features disabled unless justified
- MSRV evidence for all supported targets
- a `cargo xtask deny` result
- a license and native-notice review
- an update and removal plan

An upstream crate type must not cross the adapter boundary.

Source-only Rust candidates have a low native coupling cost but still need bounded allocation and cancellation tests. Native code moves to a helper; it is never linked into the core conversion process by default.

## quick-xml and Calamine

Iqleb's direct `quick-xml` edge, Calamine and `plist` (through Tauri) resolve to the single `quick-xml` 0.42.0 build in the root lockfile. `deny.toml` needs no exception for `RUSTSEC-2026-0194` or `RUSTSEC-2026-0195`, because both are fixed in 0.41.0; see the [recheck](#recheck-of-2026-12-22).

Recheck the resolved graph and reachability no later than 2027-03-06, and before any Calamine or `quick-xml` update. The workspace manifest asks for Calamine 0.40, and no recheck of that version is recorded here.

`quick-xml` 0.42 has two behaviors that the readers account for:

- It refuses XML that is not UTF-8. A workbook part with a stray non-UTF-8 byte is therefore refused as damaged rather than read around.
- It caps an `NsReader` at 128 namespace bindings by default. The ODS prefix rewrite raises the cap to one above its own 256-binding budget. The DOCX root check lifts it, because package validation already bounds the attributes of every element. The PPTX and ODP part readers lift it too.

## pulldown-cmark

The Markdown adapter was built on `pulldown-cmark` 0.13.4 with default features disabled. The lockfile read on 2026-12-22 has 0.13.6, and default features are still disabled.

The dependency is private to `iqleb-core`, which uses it for two things:

- the Markdown adapter
- resolving named XHTML entities in `core/src/document_security/xml/xhtml_entities.rs`

Iqleb owns all model mapping, diagnostics, link validation, resource budgets and output syntax. The dependency enables no HTML renderer, native library, helper, runtime download or general Markdown output. The approval in this study covers only the bounded Markdown input aliases and their DOCX target.

## zip

As checked on 2026-12-22, the root lockfile keeps one `zip` 9.9.0 build, shared by iqleb-core, Calamine 0.39.0 and `rust_xlsxwriter` 0.105.0. `zip` 9 fixes `RUSTSEC-2026-0367`, `-0368` and `-0369`, so `deny.toml` does not ignore them.

`zip` 9 returns entry names as a `Result`. Its only failure is a name that is neither UTF-8 nor CP437, which cannot occur. Each caller in iqleb-core still handles it:

| Caller | On an unreadable name |
| --- | --- |
| Scans over an archive's names | Skip the entry |
| The `.xlsb` reader, including the rewrite that copies entries | Use an empty name |
| The UTF-16 part rewrite (`core/src/read/excel/utf8_parts.rs`) and the `.xlsx` writer | Return the error |
| The document package checks (`core/src/document_security/package/directory.rs` and `core/src/rich_content/docx_write/verify.rs`) | Refuse the package |

## Recheck of 2026-12-22

The recheck found no reachable unfixed advisory. It did not cover the separate `core/fuzz/Cargo.lock`, and it ran no conversion.

It read the following:

- the output of `cargo tree --locked --workspace --target all -e normal,build -i <crate>`
- the sources of the locked crates
- the output of `cargo deny --locked check advisories` (cargo-deny 0.20.2, RustSec database `068bac9` of 2026-12-21), which reported `advisories ok`

Each crate below is a single build in the root lockfile.

| Crate | Direct dependents | Reachability of its RustSec advisories |
| --- | --- | --- |
| `calamine` 0.39.0 | iqleb-core | iqleb-core opens workbooks with it, so its parsers are reachable. `RUSTSEC-2026-0436` is fixed in 0.38.0 and `RUSTSEC-2026-0628` in 0.39.0. |
| `quick-xml` 0.42.0 | iqleb-core, Calamine, `plist` (through Tauri) | iqleb-core calls both the attribute iterator (`RUSTSEC-2026-0194`) and `NsReader` (`RUSTSEC-2026-0195`); both are fixed in 0.41.0. Calamine 0.39.0 uses its own attribute parser and no `NsReader`; `plist` 1.10.1 uses neither. |
| `zip` 9.9.0 | iqleb-core, Calamine, `rust_xlsxwriter` 0.105.0 | None of the three calls `extract` or `ZipStreamReader`, and only `deflate` and the features it enables are on. Every `zip` advisory is fixed in 9.0.5 or earlier. |
| `pulldown-cmark` 0.13.6 | iqleb-core | `RUSTSEC-2026-0414` and `RUSTSEC-2026-0433` need `ENABLE_WIKILINKS`, which iqleb-core never sets; they are fixed in 0.13.5 and 0.13.6. |
