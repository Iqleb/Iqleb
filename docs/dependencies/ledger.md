# Dependency ledger

This page lists the direct dependencies of Iqleb and the reason each one is used.
The rules for choosing one are in the [dependency policy](../engineering/dependency-policy.md#choosing-a-dependency).

## How to read and change a row

- Version is the release line in use. The exact requirement is in `Cargo.toml` or `package.json`.
- Used by names the crates whose own code calls the dependency. Uses in tests alone are left out, except in the table of build and test tools. `iqleb` is the desktop app, `iqleb-cli` is the command line and `iqleb-core` is the conversion engine. No shipped program contains `iqleb-bench` (benchmarks) or `xtask` (repository tools). The [project layout](../../CONTRIBUTING.md#project-layout) describes the others.
- Line counts and package counts are estimates of October 2026 for replacing the dependency with Iqleb's own code. A row without them has no such estimate.
- The graph is the full set of packages that Cargo builds, direct and indirect. A dependency that adds no crates is one that another dependency already brings in.

A listed dependency is an accepted one. Before you analyze a dependency, read its row and search the issues for `deps:` titles. Review a listed one again only when its major version changes or its use in the code changes materially.

The dependencies below were accepted without a separate analysis of whether to replace them. Each is widely used, and a review of all direct dependencies in October 2026 found no concrete problem with it, apart from the advisory in the `chrono` row:

- Rust: `arrow`, `bytes`, `calamine`, `chrono`, `clap`, `criterion`, `flate2`, `gif`, `image`, `libfuzzer-sys`, `memchr`, `parquet`, `proptest`, `pulldown-cmark`, `quick-xml`, `rusqlite`, `rust_xlsxwriter`, `serde`, `serde_json`, `tauri`, `tauri-build`, `tempfile`, `thiserror`, `tiff`, `zip` and `zstd`.
- npm: every package except `@tauri-apps/plugin-dialog`.

A pull request that adds, changes or removes a direct dependency edits this page:

1. Follow the [dependency policy](../engineering/dependency-policy.md#choosing-a-dependency) first. It says which evidence to record, and where, before any code depends on the package.
2. Add the row to the table that fits its use, in alphabetical order, and fill in every column. In the last column, say what the dependency does for Iqleb. Also say why it is not Iqleb's own code, unless the policy's rule on hard or security-critical code plainly covers it.
3. For a crate that no Iqleb code calls, use [Version floors](#version-floors) and name the release or advisory that the floor is for.
4. When the release line or the use of a dependency changes, update its row.
5. When a dependency is removed, delete its row. If it is replaced and banned in `deny.toml`, move the row to [Replaced crates](#replaced-crates) instead.

## Rust: tables, workbooks and databases

| Dependency | Version | Used by | Purpose and reason |
| --- | --- | --- | --- |
| `apache-avro` | 0.22 | `iqleb-core` | Official, maintained Avro parser and decompressor. Own code would be 1,800 to 2,500 lines that parse untrusted input, to drop 18 small crates. |
| `arrow` | 59 | `iqleb-core`, `iqleb-bench` | The columnar data model and the CSV, IPC and JSON readers; the core of the engine. |
| `bytes` | 1 | `iqleb-core` | Byte buffers shared with `arrow` and `parquet`; adds no crates. |
| `calamine` | 0.40 | `iqleb-core` | Excel and ODS reader; a large format surface that is hard to own. It keeps a byte order mark character at the start of an XLS or XLSB string. |
| `chrono` | 0.4 | `iqleb-core` | Date and time types shared with `arrow`. RUSTSEC-2026-0543 reports it as unmaintained. `deny.toml` ignores that advisory, because no fixed version exists and `arrow` requires `chrono`. The [dependency policy](../engineering/dependency-policy.md) says when to remove the ignore. |
| `csv` | 1.4 | `iqleb-core` | Reads exported cell text back for PDF and Markdown tables, and samples CSV records to find titles and code columns. Already in the graph through `arrow-csv`. |
| `num-bigint` | 0.4 | `iqleb-core` | Renders Avro decimals. Already in the graph through `apache-avro`, so the direct dependency adds no crates. |
| `orc-rust` (Git fork) | 0.9 | `iqleb-core` | ORC decoder; security-critical, and 8,000 to 15,000 lines to own. The [fork](https://github.com/ahed-jneed/orc-rust) is upstream v0.9.0 plus fixes on the `iqleb-orc09` branch, and is needed because upstream 0.9 lacks them. The comment above `orc-rust` in `Cargo.toml` lists the fixes, and the entry pins the exact commit. |
| `parquet` | 59 | `iqleb-core`, `iqleb-bench` | Parquet reader and writer; a core format. |
| `prost` | 0.13 | `iqleb-core` | Required to decode the `orc_rust::proto` types; adds no crates. |
| `quick-xml` | 0.42 | `iqleb-core` | XML tokenizer behind the OOXML readers; security-critical parsing. The 0.42 line is the one that `calamine` uses, so the graph builds one copy. |
| `rusqlite` | 0.44 | `iqleb-core`, `iqleb-bench` | SQLite input, with a bundled SQLite engine. |
| `rust_xlsxwriter` | 0.106 | `iqleb-core`, `iqleb-bench` | XLSX writer; a large format surface. |
| `serde` | 1 | `iqleb-formats`, `iqleb-addons`, `iqleb-addon-runner`, `iqleb-addon-author`, `iqleb-core`, `iqleb-cli`, `iqleb` | Serialization framework. |
| `serde_json` | 1 | `iqleb-addons`, `iqleb-addon-runner`, `iqleb-addon-author`, `iqleb-core`, `iqleb-cli`, `iqleb`, `xtask` | JSON parsing and output. |
| `zip` | 9 | `iqleb-core` | ZIP container access; security-critical decompression. Version 9 has the fixes for RUSTSEC-2026-0367, RUSTSEC-2026-0368 and RUSTSEC-2026-0369. |

## Rust: compression

| Dependency | Version | Used by | Purpose and reason |
| --- | --- | --- | --- |
| `brotli` | 9.1 | `iqleb-core` | WOFF2 fonts. |
| `bzip2` | 0.5 | `iqleb-core` | bzip2 streams. The pure-Rust backend of 0.6 needs a license exception and saves about 2 seconds of C build. In October 2026 no advisory covered 0.5. |
| `flate2` | 1 | `iqleb-core`, `iqleb-image` | gzip and deflate; security-critical compression. |
| `liblzma` | 0.4 | `iqleb-core` | XZ and LZMA. It is the maintained fork of `xz2` and bundles xz 5.8. |
| `lz4_flex` | 0.14 | `iqleb-core` | LZ4. The `orc-rust` fork, `arrow-ipc` and `parquet` use the same 0.14 line, so the graph builds one copy. |
| `snap` | 1.1 | `iqleb-core` | Snappy, including decompression of untrusted data; adds no crates. |
| `zstd` | 0.13 | `iqleb-core`, `xtask` | Zstandard; security-critical compression. |

## Rust: images and audio

| Dependency | Version | Used by | Purpose and reason |
| --- | --- | --- | --- |
| `filtra` | 0.1 | `iqleb-image` | SVG filters. |
| `gif` | 0.14 | `iqleb-image` | Walks GIF frames and writes GIF files. Already in the graph through `image`. |
| `image` | 0.25 | `iqleb-image`, `xtask` | Image codecs; security-critical decoding. |
| `png` | 0.18 | `iqleb-image` | PNG and APNG decoding with checksum checks. |
| `symphonia-bundle-mp3` | 0.6 | `iqleb-core` | MP3 decoding. |
| `symphonia-codec-vorbis` | 0.6 | `iqleb-core` | Vorbis decoding. |
| `symphonia-core` | 0.6 | `iqleb-core` | The types that `symphonia-bundle-mp3` and `symphonia-codec-vorbis` share. |
| `tiff` | 0.11 | `iqleb-image` | Reads multi-page TIFF files and writes TIFF files. Already in the graph through `image`. |
| `tiny-skia` | 0.12 | `iqleb-core`, `iqleb-image` | Draws slides in `iqleb-core` and SVG pictures in `iqleb-image`. |
| `usvg` | 0.51 | `iqleb-image` | SVG parsing, from [a pinned fork](../engineering/dependency-policy.md#usvg-comes-from-a-fork). |

## Rust: documents and text

| Dependency | Version | Used by | Purpose and reason |
| --- | --- | --- | --- |
| `encoding_rs` | 0.8 | `iqleb-core` | Legacy text and mail character sets. |
| `harfrust` | 0.16 | `iqleb-core` | Text shaping for PDF files and slides. |
| `html5ever` | 0.40 | `iqleb-core` | HTML input. |
| `icu_normalizer` | 2.4 | `iqleb-core` | Finds output names, and the names of pictures in RTFD folders, that differ only in Unicode form. |
| `icu_segmenter` | 2.4 | `iqleb-core` | Line and grapheme breaks. |
| `pulldown-cmark` | 0.13 | `iqleb-core` | CommonMark parser; hard to get right. |
| `subsetter` | 0.2 | `iqleb-core` | Font subsets in PDF output. |
| `unicode-bidi` | 0.3 | `iqleb-core` | Right-to-left text order. |

## Rust: engine, command line and add-ons

| Dependency | Version | Used by | Purpose and reason |
| --- | --- | --- | --- |
| `clap` | 4 | `iqleb-cli`, `xtask` | Command-line argument parsing. |
| `ctrlc` | 3.5 | `iqleb-cli` | Signal handling. Own code needs unsafe FFI on every system, which `iqleb-cli` forbids, and saves only 2 crates. |
| `glob` | 0.3 | `iqleb-cli` | File patterns. Most of its API is used, its matching rules are visible to users, and Tauri keeps it in the graph. |
| `indicatif` | 0.18 | `iqleb-cli` | Progress display. It handles console redraw on Windows, width truncation and thread-safe suspend. Own code needs unsafe FFI to save 5 small crates. |
| `libc` | 0.2 | `iqleb-addon-runner`, on Linux | The add-on sandbox. |
| `memchr` | 2 | `iqleb-core` | SIMD byte search; adds no crates. |
| `same-file` | 1 | `iqleb-cli`, on Windows | Tells whether two paths name the same file. Only two calls, but the standard library's way is unstable and FFI needs unsafe code. `walkdir`, through Tauri, keeps it in the graph. |
| `sysinfo` | 0.38 | `iqleb-core` | Measures the available memory that sets the default memory cap, and the free disk space for archives, add-ons and video. Few calls, but own code needs unsafe FFI that cannot be verified. `iqleb-core` enables the `disk` and `linux-tmpfs` features for the disk space. |
| `tempfile` | 3 | `iqleb-addon-runner`, `iqleb-core`, `iqleb-cli`, `iqleb` | Secure temporary files. |
| `thiserror` | 2 | `iqleb-core`, `iqleb-image` | Derives error types, with no runtime cost. |
| `winapi-util` | 0.1 | `iqleb-core`, on Windows | Reads the identity of a file (volume serial number and file index) as numbers that `iqleb-core` stores and compares; `same-file` does not expose them on Windows. It is the only safe, stable route to them. `same-file` and `walkdir` keep it in the graph. |

## Rust: desktop app

| Dependency | Version | Used by | Purpose and reason |
| --- | --- | --- | --- |
| `notify-rust` | 4 | `iqleb`, on Windows | Notifications. Own code would drop only 2 crates, and would have to build the XML of a Windows notification and handle an app without a registered application ID (AUMID), with no automated test coverage. |
| `tauri` | 2 | `iqleb` | The desktop shell. |
| `tauri-build` | 2 | `iqleb`, build script | The build script of Tauri. |
| `tauri-plugin-dialog` | 2 | `iqleb` | The official native file picker on three platforms. Own code would be about 400 lines of FFI that cannot be tested, to save 3 to 6 crates. The capability is limited to `dialog:allow-open`. |
| `tauri-plugin-opener` | 2 | `iqleb` | Shows a file in its folder on every system. Outside Linux it also opens files and folders, and the update page in the browser; on Linux the app uses `xdg-open` for those. It adds only two crates on Windows and macOS, and its path handling is not trivial to write again. |
| `windows`, `windows-core` | 0.62 | On Windows: `iqleb-shell-ext` uses both crates, `iqleb` uses only the `windows` crate | WinRT, COM and Win32 calls. Tauri 2.12 uses the same 0.62 line, so the graph builds one copy. `windows-core` is a direct dependency because the `#[implement]` macro expands to paths in it. |
| `windows-sys` | 0.61 | `iqleb`, on Windows | Raw Win32 calls. Already in the graph through `clap`, `tempfile` and `tauri`, so the direct dependency adds no crates. |
| `winreg` | 0.56 | `iqleb`, on Windows | Registry access. It is maintained and adds only itself. Own code would be about 200 lines of unsafe registry FFI. |

## Version floors

No Iqleb code calls these crates. Each entry in `src-tauri/Cargo.toml` is a version floor: it keeps a later update of `Cargo.lock` from returning to a yanked release, or one affected by an advisory, of a crate that Tauri brings in. The [dependency policy](../engineering/dependency-policy.md) says when each floor can be removed.

| Dependency | Version | Floor | Keeps out |
| --- | --- | --- | --- |
| `cookie` | 0.18 | 0.18.4 | Releases affected by RUSTSEC-2026-0594. The fix is in 0.18.3; the floor is one release above it |
| `field-offset` | 0.3 | 0.3.8, on Linux | The yanked releases 0.3.2 to 0.3.7 |
| `pin-project-lite` | 0.2 | 0.2.19 | The yanked release 0.2.17 |
| `tao` | 0.37 | 0.37.2 | Releases affected by RUSTSEC-2026-0717 |
| `url` | 2.5 | 2.5.9 | Releases affected by RUSTSEC-2026-0592 |

## Rust: build and test tools

None of these crates is part of a shipped program.

| Dependency | Version | Used by | Purpose and reason |
| --- | --- | --- | --- |
| `clap_complete` | 4 | `xtask` | Generates the shell completions for five shells. Own code would be about 900 lines, to save one crate. |
| `clap_mangen` | 0.3 | `xtask` | Generates the shipped man pages from the `clap` definition; a test fails when they drift. |
| `criterion` | 0.8 | `iqleb-bench` | Benchmarks. |
| `libfuzzer-sys` | 0.4 | `core/fuzz`, a separate workspace | Fuzz harness. |
| `proptest` | 1 | `iqleb-core`, tests | Property tests. |
| `resvg` | 0.51 | `iqleb-image`, tests | The reference SVG renderer. |
| `sha2` | 0.11 | `xtask` | SHA-256 for the release checksums and for other repository tools. It is cryptography, for which the policy prefers a vetted library, and it is only one crate. |
| `ts-rs` | 12 | `iqleb-formats`, `iqleb-core`, `iqleb` | Derives the types in `src/ipc.generated.ts` and honors the `serde` attributes. It is behind the `ts-export` feature. |

## Replaced crates

`deny.toml` [bans these crates](../engineering/dependency-policy.md#replaced-crates-are-banned), so they cannot return, directly or through another crate.

| Crate | Last version | Replacement | Reason |
| --- | --- | --- | --- |
| `thrift` | 0.17 | Iqleb's own Parquet wire types | `parquet` 59 does not use `thrift`. The Parquet guard, the check of a file's metadata before the decoder runs, has its own wire-format types, which also keeps `ordered-float` and `integer-encoding` out of the graph. |
| `xz2` | 0.1 | `liblzma` | Unmaintained since 2022, with a bundled xz 5.2. `liblzma` has the same API and decodes the same way. |

## npm: shipped with the desktop app

| Dependency | Version | Purpose and reason |
| --- | --- | --- |
| `@tauri-apps/api` | 2 | The bridge to the Rust side of the app (Tauri IPC). |
| `@tauri-apps/plugin-dialog` | 2 | Official typed binding of `tauri-plugin-dialog`; brings in no package that is not there already. |
| `react` | 19 | User interface framework. |
| `react-dom` | 19 | Renderer of the user interface. |

## npm: development tools

| Dependency | Version | Purpose and reason |
| --- | --- | --- |
| `@tauri-apps/cli` | 2 | Build tool of Tauri. |
| `@testing-library/dom` | 10 | Peer dependency of `@testing-library/react`. |
| `@testing-library/react` | 16 | Component tests. |
| `@types/react` | 19 | Type definitions. |
| `@types/react-dom` | 19 | Type definitions. |
| `@vitejs/plugin-react` | 6 | React transform for Vite. |
| `jsdom` | 31 | DOM for tests. |
| `typescript` | 5 | Type checker. |
| `vite` | 8 | Bundler. |
| `vitest` | 5 | Test runner. |
