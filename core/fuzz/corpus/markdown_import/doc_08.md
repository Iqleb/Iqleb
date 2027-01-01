# Dependency strategy

1. **DOC-1 adds none.** `Cargo.toml` and `Cargo.lock` remain untouched. The
   format matrix, generated frontend formats, CLI, GUI, and release fragments
   remain untouched because there is no shipped behavior.
2. A later capability PR may propose **one backend at a time**, with exact
   version, default features disabled unless justified, MSRV evidence for all
   supported targets, `cargo xtask deny`, a license and native-notice review,
   and an update/removal plan. An upstream crate type must not cross the
   adapter boundary.
3. As rechecked on 2026-10-19, Iqleb's direct `quick-xml` edge, Calamine
   0.37.0 and `plist` (through Tauri) resolve to the single `quick-xml` 0.42.0
   build in the root lockfile (#3245). The 0.41 upgrade removed both former
   `deny.toml` exceptions:
   `RUSTSEC-2026-0194` was reachable through Calamine 0.31's checked
   attribute iteration, while `RUSTSEC-2026-0195` required `NsReader` or
   `NamespaceResolver`, which Calamine 0.31 did not invoke. Recheck the
   resolved graph and reachability no later than 2026-12-06, and before any
   Calamine or `quick-xml` update. `quick-xml` 0.42 refuses XML that is not
   UTF-8, so a workbook part with a stray non-UTF-8 byte is refused as
   damaged rather than read around, and it caps a `NsReader` at 128 namespace
   bindings by default: the ODS prefix rewrite raises the cap to one above
   its own 256-binding budget, and the DOCX root check lifts it, because
   package validation already bounds the attributes of every element.
4. Source-only Rust candidates have a low native coupling cost but still need
   bounded allocation and cancellation tests. Native code moves to a helper;
   it is never linked into the core conversion process by default.
5. MD-1 adds `pulldown-cmark` 0.13.4 with default features disabled. The
   dependency is private to `iqleb-core`'s Markdown adapter; Iqleb owns all
   model mapping, diagnostics, link validation, resource budgets, and output
   syntax. No HTML renderer, native library, helper, runtime download, or
   general Markdown output is enabled by this dependency. MD-2 registers only
   the bounded Markdown input aliases and their DOCX target.
6. As checked on 2026-10-19, the root lockfile keeps one `zip` 9.0.5 build,
   shared by iqleb-core, Calamine 0.37.0 and `rust_xlsxwriter` 0.100.0
   (#3245). `zip` 9 fixes `RUSTSEC-2026-0367`, `-0368` and `-0369`, so
   `deny.toml` no longer ignores them. `zip` 9 returns entry names as a
   `Result`; its only failure is a name that is neither UTF-8 nor CP437,
   which cannot occur, so iqleb-core treats such a name as empty where it
   only compares names and propagates the error where it copies one.
