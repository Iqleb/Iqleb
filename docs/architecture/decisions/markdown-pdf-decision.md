# Markdown-to-PDF architecture decision

This record states why Iqleb does not convert Markdown to PDF, which libraries were evaluated, and what an implementation must prove first.

Status: deferred. The libraries were rechecked on 2026-09-05.

## Decision

Implementation is deferred. The evaluated Rust libraries provide useful PDF primitives or typesetting, but no evaluated composition has established all of Iqleb's required layout, resource, font, Unicode and right-to-left (RTL), and fidelity guarantees. This is a production-readiness decision, not a claim that pure-Rust semantic PDF generation is impossible.

The intended profile is semantic PDF: newly laid-out fixed pages with selectable logical text, supported structure, links and local images. It must not claim pixel-faithful output or reuse the editable-DOCX fidelity label.

LibreOffice, PDFium, a browser and runtime network access are excluded from this direction, including as fallback mechanisms.

No Document-family input has a PDF target, `.md`, `.markdown`, `.docx` and `.pdf` included. This record adds no PDF output, placeholder target, dependency, font bundle or converter.

Iqleb does write PDF from images, comic archives, tables and presentations. The [text layout decision](text-layout-shaping-font-policy.md) covers the text in PDFs made from tables and presentations. That in-house layout is not part of the evaluation below.

## Evaluation evidence

The evaluation of 2026-09-05 used versioned API documentation and downloaded published crate sources. `cargo info <crate>@<version> --verbose` inspected metadata for printpdf 0.12.8, Krilla 0.8.2 and 0.6.0, and Typst/typst-pdf 0.14.2 without changing the workspace manifests or lockfile.

No candidate converter was built or rendered. The findings are API and source evidence, not measured resource, visual or interoperability results. Re-evaluate these exact findings before selecting any newer or older release.

MSRV is the minimum supported Rust version. Iqleb's is 1.90.0.

| Candidate | What is available | Why it does not clear this gate |
|---|---|---|
| [Krilla 0.8.2](https://docs.rs/krilla/0.8.2/krilla/) | Font embedding/subsetting, glyph drawing, images, annotations, and PDF validation facilities; MIT OR Apache-2.0. | Its [text API](https://docs.rs/krilla/0.8.2/krilla/surface/struct.Surface.html#method.draw_text) draws a single line with one script/font and no bidi resolution or fallback. `draw_glyphs` delegates those responsibilities to the caller. Iqleb would still need bounded line breaking, mixed-script shaping, table layout, and pagination. Its declared Rust 1.92 exceeds Iqleb's MSRV. |
| [Krilla 0.6.0](https://docs.rs/krilla/0.6.0/krilla/) | The older writer used by typst-pdf 0.14.2 is a plausible compatibility option. | The published [surface implementation](https://github.com/LaurenzV/krilla/blob/f2a370f2f56d2ba3ccef549eba5d2327242a40fd/crates/krilla/src/surface.rs) has the same single-line/bidi/fallback boundary. Its crate metadata does not declare an MSRV; compatibility of a selected full graph needs a build. Downgrading alone does not provide the missing layout engine. |
| [printpdf 0.12.8](https://docs.rs/printpdf/0.12.8/printpdf/) | MIT, declared Rust 1.88; embedded fonts, Unicode glyph mappings, URI annotations, image XObjects, and experimental HTML/CSS pagination through Azul. | The available layout path does not expose an Iqleb aggregate allocation/work/page budget. Its serialization and layout error handling also need explicit adaptation, described in [printpdf](#printpdf). Those gaps are not resolved merely by choosing page dimensions or enabling text layout. |
| [Typst and typst-pdf 0.14.2](https://docs.rs/typst/0.14.2/typst/) | Apache-2.0, declared Rust 1.89; a full typesetter and PDF exporter, including bidi layout and embedded fonts. It is a credible alternative to building a layout engine around a writer. | The inspected compiler returns a complete document and offers no per-call allocation, page, or work budget. Its five-pass convergence cap does not bound work within each pass. A restricted input mapping, closed resource provider, pinned fonts, and tested resource envelope remain unproven for Iqleb. |
| [pdf-writer 0.15.0](https://docs.rs/pdf-writer/0.15.0/pdf_writer/) | Typed low-level PDF object/stream serialization. | It builds an internal output buffer and leaves text processing, font policy, layout, and pagination to the caller. It does not reduce the unimplemented layout responsibilities identified for Krilla. |

The package metadata is screening evidence only. No complete dependency graph, native-code surface, font redistribution package, supported-platform build or supply-chain gate has been approved for any of these candidates as the writer for this route. Reopening also requires the existing [backend-selection gates](document-format-feasibility.md), including maintenance, licensing, portability, packaging, performance and replacement cost.

### Krilla with Parley

Krilla's [Parley example](https://github.com/LaurenzV/krilla/blob/f2a370f2f56d2ba3ccef549eba5d2327242a40fd/crates/krilla/examples/parley.rs) shows that another Rust library can supply complex text layout and line breaking. That is a credible composition to investigate. The example draws on one manually created page and does not establish bounded multi-page layout.

### printpdf

The published sources show these problems:

- In the [serializer](https://github.com/fschutt/printpdf/blob/c8e14eaa6e4cebe5b11b55a21c08cee7b5600363/src/serialize.rs), `to_lopdf_doc` creates random trailer IDs on every serialization, and `serialize_pdf` discards the `save_to` I/O result.
- The [HTML entry point](https://github.com/fschutt/printpdf/blob/c8e14eaa6e4cebe5b11b55a21c08cee7b5600363/src/lib.rs) turns layout errors into warnings alongside `Ok(pdf)`.

Consequently a wrapper cannot treat an `Ok` result as complete output, or a size-limited sink as a reliable refusal, without extra handling. Random IDs concern byte reproducibility; they are not evidence of nondeterministic pagination.

These are potentially repairable integration problems:

- Deterministic resource IDs, metadata control and checked serialization through the underlying object graph could address them.
- The public [font-pool hook](https://github.com/fschutt/printpdf/blob/c8e14eaa6e4cebe5b11b55a21c08cee7b5600363/src/html/mod.rs) makes a curated cache plausible, but the supplied builders still scan host fonts. A host-independent construction must be demonstrated.

Those mitigations still need verification and do not establish a bound on the layout engine's intermediate allocations or work.

### Typst

The [compiler implementation](https://github.com/typst/typst/blob/b33de9de113c91c184214b299bd7a8eb3070c3ab/crates/typst/src/lib.rs) caps repeated layout at five attempts and warns on non-convergence. A custom `World` can restrict source, file, font and date inputs. That makes an offline adapter plausible, but resource access control and convergence limits are different from a measured and enforced layout budget.

An adapter must follow two rules:

- User Markdown is never interpreted as Typst code. Only owned semantic content may reach the adapter.
- Non-convergence is refused, for a deterministic pagination profile.

## Required profile before implementation

An implementation may reopen this decision only with a concrete composition that meets every requirement below. A warning-only ASCII export or image omission does not satisfy the Unicode/RTL and image minimums.

### Bounded layout

- Use fixed page geometry and explicit limits on input and model text, blocks, paragraph length, glyphs, table dimensions, font bytes, decoded image pixels, pages, retained layout memory and output bytes.
- Charge work before expansion. Refuse oversize content and impossible-to-fit items without truncation or retry loops.
- Verify cancellation and cleanup through layout and serialization.

Existing Markdown input limits alone do not bound a new writer's intermediate work.

### Deterministic pagination

- Pin fonts, fallback order, shaper, line-break rules, page geometry and writer settings.
- Establish rules for headings, paragraphs, table rows, images and explicit page breaks.
- Repeated fresh-process runs must produce identical page counts and content placement despite host font, locale, path and time changes.
- Check byte reproducibility separately, including metadata, object IDs and subset naming.

### Embedded fonts and Unicode/RTL

- Package an explicitly licensed, versioned local font set that covers the declared scripts and styles. Never discover or download fallback fonts.
- Shape with script segmentation, Unicode bidi resolution, grapheme-safe line breaks, and logical-text mappings for ligatures and combining marks.
- Refuse missing glyphs or unsupported scripts with locations.
- Verify embedded font programs and extraction, rather than treating UTF-8 storage or an RTL flag as rendering proof.

### Links and images

- Preserve allowed inert HTTP(S) and simple mail links, with rectangles that follow wrapped and reordered glyphs.
- Resolve only explicitly permitted local image bytes through a bounded resolver. Refuse traversal, unexpected symlinks and reparse points, unsafe schemes, remote resources and decompression excess.
- Define aspect-ratio scaling and page-fit rules for PNG and JPEG.
- Never fetch links or images.

### Fidelity diagnostics

- Report the semantic PDF profile and every normalization, substitution, unsupported construct and refusal with a stable code, action, impact and location.
- Refuse missing baseline capabilities, layout overflow or incomplete backend results.
- Preserve source bytes and any existing destination through failure, using private staging, independent validation and atomic commit.

### What the Markdown reader provides today

The existing Markdown reader preserves logical Unicode and direction metadata, but it does not shape or paginate text. It omits image references with a diagnostic while retaining alt text, and there is no local Markdown image resolver to reuse. Adding a writer alone therefore cannot meet the required minimum.

Any future resolver must integrate with the [shared document security boundary](../../security/document-processing.md) and keep backend types out of the [canonical model](../document-formats.md).

## Reopening corpus and checks

An implementation commits representative fixtures and runnable checks with it. The minimum corpus must include:

- Headings and styled runs at page boundaries; multi-page paragraphs and simple tables; explicit page breaks; very long words, combining sequences, oversized rows/images, and empty input.
- Mixed Arabic/Hebrew/Latin with punctuation and numbers, joined Arabic, ligatures, decomposed accents, CJK wrapping, and emoji or explicit unsupported glyph refusal. Start with the existing [Unicode/RTL Markdown fixture](../../../core/tests/fixtures/markdown/unicode-rtl.md).
- Safe links crossing lines and bidi runs, blocked link schemes, local PNG/JPEG, missing/corrupt/huge images, traversal, symlink/reparse, and remote-image cases.
- Unsupported Markdown, malformed UTF-8, boundary/over-budget documents, cancellation at each stage, and simulated output-write failure.

The checks on the output are:

- Rendering: render every successful fixture with a pinned offline test renderer and inspect every page for clipped text, overlap, wrong joining/order, missing glyphs, incorrect page breaks, and image placement. Poppler can be a test-only tool; it is not a runtime writer dependency. Visual baselines describe Iqleb's semantic profile, never pixel fidelity to a browser or office suite.
- Extraction and structure: use independent text extraction and structural checks to verify logical text without loss or duplication, font embedding and Unicode maps, page count, annotation targets/geometry, and images. A rendering screenshot alone cannot prove extraction, and the writer's own parser alone cannot prove interoperability. Iqleb's own PDF reader (PDF-1) covers a bounded subset, described in [PDF conversion](../../reference/formats/documents/pdf-conversion.md), and is not sufficient validation for arbitrary new embedded-font output.
- Resources: record peak resource usage and enforced refusal outcomes, repeatability, and conversion with the network unavailable and host fonts excluded.

Only after those checks and the dependency and MSRV gates pass may an implementation register Markdown to PDF and expose its diagnostics in the command line and the desktop app.

## Implementation and tests

- [`core-formats/src/matrix.rs`](../../../core-formats/src/matrix.rs) lists the targets of each Document-family input.
- [`core/src/rich_content/markdown.rs`](../../../core/src/rich_content/markdown.rs) is the Markdown reader.
- The [format matrix regression](../../../core-formats/src/matrix_tests.rs) checks that no Document-family input has a PDF target. It is the executable guard while this direction is deferred:

```sh
cargo test -p iqleb-formats --lib --locked matrix_tests::
```
