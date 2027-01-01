# Selection criteria and evidence

This page records the criteria of the study, the candidates it examined and why each was or was not chosen.

The study used the criteria that the [format architecture](../../document-formats.md) requires:

- real API coverage
- release activity, adoption, maintenance and replacement cost
- license and minimum supported Rust version (MSRV) fit
- native packaging and supported platforms
- performance behavior
- handling of untrusted input

The [dependency selection gate](../../document-formats/6-dependency-selection-gate.md) lists the evidence a candidate needs in each area.

Versions and activity below are evidence observed on 2026-08-29, not promises about a future release. The MSRV comparisons use the Rust 1.89 floor that Iqleb had then; the floor is now 1.90.0. These external observations were to be rechecked no later than 2026-11-29. Only `pulldown-cmark` has a [recorded recheck](3-dependency-strategy.md#recheck-of-2026-12-22). This page does not treat web search as a permanent supply-chain approval.

| Candidate | Decision |
| --- | --- |
| `pulldown-cmark` 0.13.4 | Approved for the bounded Markdown adapter only |
| `docx-rs` 0.4.22 | Best DOCX evaluation candidate, not approved |
| `lopdf` 0.44.0 | Best low-level PDF semantic spike candidate, not approved |
| `pdfium-render` 0.9.3 | Refused as a direct dependency; a sidecar candidate only |
| `pptx` 0.1.0, `ppt-rs` 0.2.25, `msoffice_pptx` 0.2.1 | Not selected |
| LibreOffice command-line conversion | Candidate for the optional isolated fallback only; not implemented |

## pulldown-cmark 0.13.4

Decision: the study approved it only for the bounded Markdown adapter and its Markdown-to-DOCX composition. The [dependency strategy](3-dependency-strategy.md#pulldown-cmark) lists its current uses. The approval does not cover a general rendering backend or Markdown output; Iqleb's own serializer writes Markdown. The crate was [rechecked on 2026-12-22](3-dependency-strategy.md#recheck-of-2026-12-22) at 0.13.6.

- API: [`pulldown-cmark`](https://docs.rs/pulldown-cmark/0.13.4/pulldown_cmark/) is a mature pull-parser API for CommonMark with opt-in GFM extensions, including tables. The adapter consumes events directly and does not invoke an HTML renderer.
- License and portability: MIT; upstream declares Rust 1.71.1. Default features, including SIMD, are disabled, so this edge is pure Rust and below Iqleb's Rust floor.
- Hostile input: the parser does not supply Iqleb's model, fidelity policy, link policy or resource accounting. The adapter therefore bounds raw bytes, events, nesting, retained model text, diagnostics, links and output around the event stream.

Sources for the event-parser, feature, license and MSRV evidence: the [API documentation](https://docs.rs/pulldown-cmark/0.13.4/pulldown_cmark/) and the [upstream repository](https://github.com/pulldown-cmark/pulldown-cmark).

## docx-rs 0.4.22

Decision: the best DOCX evaluation candidate, not approved. It must sit behind Iqleb's preflight and pass corpus, fuzz and output-reopen tests before a dependency is proposed.

- API: [`docx-rs`](https://docs.rs/docx-rs/0.4.22/docx_rs/) reads packages with `read_docx` and `read_docx_with_options` and builds fresh packages with `Docx::pack`. Its 2026-07-21 release added read and write allocation improvements and streaming-pack improvements.
- Adoption: the project reports 831 commits, 544 stars and 114 forks.
- License and portability: MIT; upstream declares Rust 1.88, compatible with the 1.89 floor. Pure Rust avoids a native runtime.
- Coverage: the reader's OOXML coverage is explicitly non-exhaustive.
- Hostile input: the documented API does not provide the limits Iqleb requires for ZIP entries, relationships, XML depth, total text, cancellation or output atomicity. `with_image_previews(false)` is useful but not a security boundary.

Sources for the API and the current release: the [API documentation](https://docs.rs/docx-rs/0.4.22/docx_rs/) and the [changelog](https://github.com/bokuweb/docx-rs/blob/main/CHANGELOG.md).

## lopdf 0.44.0

Decision: the best low-level PDF semantic spike candidate, not approved. A spike uses strict load options and limits, and never calls unbounded extraction on hostile input.

- API: [`lopdf`](https://docs.rs/lopdf/0.44.0/lopdf/struct.Document.html) has mature low-level PDF load, strict-mode, metadata, bounded extraction and writer APIs. The 2026-07-10 release added `LoadOptions` and bounded extraction.
- Adoption: docs.rs reports about 2.2k stars and 280 forks.
- License and portability: MIT, Rust 1.88, pure Rust. It fits the source license and MSRV, subject to its resolved graph passing `cargo xtask deny`.
- Scalability: the project intentionally retains a whole PDF object graph in memory, so it cannot be the answer for large files.
- Hostile input: it exposes per-stream limits, but a reported 0.44.0 text-extraction defect is regression-corpus evidence, and its tracker notes an unmaintained optional font dependency.
- Coverage: reading order and tables remain application work, not an API guarantee.

Sources: the [load and bounded extraction API](https://docs.rs/lopdf/0.44.0/lopdf/struct.Document.html), the [0.44.0 release notes](https://docs.rs/crate/lopdf/0.44.0/source/CHANGELOG.md) and the reported [text-extraction defect](https://github.com/J-F-Liu/lopdf/issues/535).

## pdfium-render 0.9.3

Decision: refused as a direct dependency. The study kept it as a later sidecar candidate only, with a pinned PDFium build without V8 and XFA, and process isolation. The later [PDF page rendering decision](../pdf-page-rendering.md) selects no PDFium sidecar.

- API: [`pdfium-render`](https://docs.rs/pdfium-render/0.9.3/pdfium_render/) is a broad page, text, image and render API over Chromium's PDFium, with dynamic loading and documented link options for each target.
- License and packaging: the Rust bindings are MIT OR Apache-2.0, but the real renderer is a separately packaged C++ dynamic library with its own notices and update cadence.
- Performance: a reader API can avoid loading every byte at once, but rendering has output-size and font-dependent behavior.
- Hostile input: at the time of the study the project had an open issue reporting an unsound `Send`/`Sync` default. Direct in-process FFI would enlarge Iqleb's exposure to crashes and memory unsafety.

Sources for the isolation decision: the [dynamic-linking requirements](https://github.com/ajrcarey/pdfium-render/blob/master/README.md), the [dual license](https://github.com/ajrcarey/pdfium-render/blob/master/LICENSE.md) and the [open thread-safety report](https://github.com/ajrcarey/pdfium-render/issues/262).

## PPTX crates

Decision: no Rust PPTX crate is selected. Re-evaluate only with a representative corpus and a maintained ODP counterpart.

- API: [`pptx` 0.1.0](https://docs.rs/pptx/0.1.0/pptx/) and [`ppt-rs` 0.2.25](https://docs.rs/ppt-rs/0.2.25/ppt_rs/) both expose PPTX read and write APIs. `pptx` claims a small pure-Rust graph and MSRV 1.85. The older [`msoffice_pptx` 0.2.1](https://docs.rs/msoffice_pptx/0.2.1/msoffice_pptx/) release is from 2019 and documented as WIP.
- License and portability: `pptx` is MIT and `ppt-rs` is Apache-2.0; both are pure Rust.
- Adoption: their pre-1.0 versioning and limited adoption evidence are not a defensible long-lived OOXML foundation.
- Coverage: none supplies ODP parity.
- Hostile input: no independent evidence on hostile input, round-trip interoperability, presentation fidelity or resource limits was sufficient for Iqleb's gate.

### ODP search

The presentation screening found no Rust ODP reader or writer with enough maintenance and adoption evidence to evaluate as a production backend. That is a bounded-search result, not proof that no such crate exists. The similarly named [`odp-core`](https://docs.rs/odp-core/0.1.0/odp_core/) is for the unrelated Offering Discovery Protocol, not OpenDocument Presentation.

Before a future dependency proposal, run the ODP search again and record an API, corpus and package review for each candidate.

## LibreOffice command-line conversion

Decision: the study kept it only as the candidate for the optional isolated fallback, behind the neutral helper protocol. It is not bundled, downloaded automatically or invoked until the [helper contract](4-helper-and-packaging-contract.md) is implemented. No such helper is built. The later [presentation rendering decision](../presentation-rendering.md) does not use it for presentations.

- API: [`soffice --convert-to`](https://help.libreoffice.org/latest/en-US/text/shared/guide/convertfilters.html) documents Writer, Impress and PDF filter names, which makes it a practical local-helper candidate to test. The table of filters alone does not prove a particular source-to-target direction, semantic fidelity or output interoperability.
- License and packaging: LibreOffice is MPL-2.0/LGPLv3+ with further component notices. Official builds cover Windows, macOS and Linux variants, but an installer of hundreds of megabytes makes bundling a separate product-packaging project.
- Hostile input and performance: it is a full native office suite with startup cost, an import attack surface, and viewer and layout variability.
- Diagnostics: it cannot express Iqleb's semantic diagnostics by itself.

Sources for packaging: the [license page](https://www.libreoffice.org/licenses/) and the [current download matrix](https://www.libreoffice.org/download/).
