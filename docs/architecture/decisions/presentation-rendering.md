# Presentation family and slide rendering strategy

This record states how Iqleb reads, draws and writes presentations, which routes are supported, and the license, patent and fidelity evidence behind the choice. It adds no code and no dependency. It is not legal advice.

Status: accepted. Dated 2026-10-25. The evidence of that date comes from the crates.io API, the published crate sources, the RustSec advisory-db, `cargo-deny` 0.20.2 with the repository `deny.toml`, and raw GitHub files. Later findings carry their own dates.

The rule numbers in this record are those of [Choosing a dependency](../../engineering/dependency-policy.md#choosing-a-dependency). The product boundary is [`product-boundaries.md`](../product-boundaries.md), as amended by the [decision on new families and routes](product-boundary-families-and-routes.md).

## Decision

Iqleb renders slides with its own in-process renderer for a documented subset. It uses no LibreOffice helper and no hybrid of the two.

- Where the evidence allows two readings, the more conservative one applies.
- The LibreOffice helper (options B and C) is not selected, because a qualifying option exists (rule 5) and no helper boundary was built for this decision.
- `missing-backend` is never a deck outcome.
- All supported routes are beta. They graduate by the checklist in [Graduating a route to Stable](../../reference/beta-routes.md#graduating-a-route-to-stable).

| Route | Engine | Tier |
|---|---|---|
| PPTX read into the Presentation model | owned reader | beta |
| Presentation model to positioned pages (scene) | owned | beta |
| PPTX to PDF | scene, owned PDF content writer, text stack of the [text layout decision](text-layout-shaping-font-policy.md) | beta |
| PPTX to PNG and JPG | scene drawn with `tiny-skia`, encoded by the existing image writer | beta |
| ODP read, ODP to PDF, PNG, JPG and PPTX | owned ODF reader into the same model | beta |
| PPTX write from the Presentation model; PDF to PPTX | owned writer over the semantic PDF reader, page-per-slide placement | beta |
| PPT input | none | unsupported |
| Keynote input | none | unsupported |
| PPTX to ODP, PPTX to PPT | none | out of scope |

PPT input is unsupported because the PPT binary is a large hostile-input parser and the [MS-PPT] terms were unread at the decision. They have been read since; see [Evidence for fonts, formats and patents](#evidence-for-fonts-formats-and-patents). The prepared route, which is not built, is `cfb` 0.15.0 plus an owned reader, or `office_oxide` after a maturity review.

Keynote input is unsupported because there is no primary specification or patent statement (rule 4), `iwork` fails `cargo deny`, and `libetonyek` is native C++.

Beta lasts at least until [recheck R1](#rechecks) records the primary patent sources below. A row whose source contradicts the statement becomes unsupported then.

A route is listed as beta in a release only when the fidelity thresholds of the [measurement plan](#fidelity-measurement-plan) are met on all three systems. So far they have been measured on Linux only.

The decision is consistent with these records:

- [Audio and video](media-engine.md): no helper program.
- [Image codecs](image-codec-backends.md).
- [Text layout, shaping and fonts](text-layout-shaping-font-policy.md).
- [PDF page rendering](pdf-page-rendering.md): unsupported, so no deck route renders a PDF.

## Options

MSRV is the minimum supported Rust version. The repository MSRV is 1.90.0. Sizes of work to build are estimates in lines of code.

| Option | Verdict | Main reason |
|---|---|---|
| A. Owned renderer (PPTX and ODP readers; scene; PDF and `tiny-skia` back ends) | adopt | bounded work on vetted parts, pure Rust, no packaging change |
| B. User-installed LibreOffice helper, explicit opt-in, `missing-backend` otherwise | reject | a qualifying option exists, and the [audio and video decision](media-engine.md) records that no helper is selected |
| C. Both: owned by default, helper for fidelity | reject | carries all of B's cost for an optional gain; reopen only through the [triggers](#what-would-change-the-decision) |
| D. `office_oxide` 0.1.15 (PPTX, PPT reader) | reject now | extraction, not geometry; sits beside the owned package layer; revisit for PPT |
| E. `office2pdf` 0.9.1 | reject | MSRV and layout stack |
| F. `iwork` 0.4.0 (Keynote) | reject | fails on advisories and maturity |
| G. Build the Keynote reader in-house | reject | not a few hundred lines, no specification |
| H. Unsupported | adopt for PPT, Keynote, charts and the rows in the [unsupported-object policy](#unsupported-objects-and-policies) | nothing to build and no security surface |

Rule 2 is respected because the work is layout of a bounded subset on top of vetted parts (XML, ZIP, shaping, bidi, fonts, raster fill) that the repository already chose. Rule 3 is met for every crate named, except for the patent condition, which is the residual described under [Patent exposure](#patent-exposure).

### Option A: owned renderer

| Aspect | Finding |
|---|---|
| License (allowed by `deny.toml`?) | own code; `tiny-skia` 0.12.0 is BSD-3-Clause (yes); `quick-xml` 0.42 (MIT), `zip` 9, `image`, `snap` and `prost` were already in the tree |
| Patents | OOXML and ODF: promises seen only through secondary sources, unverified, at the decision ([evidence](#evidence-for-fonts-formats-and-patents)); PDF as in the [text layout decision](text-layout-shaping-font-policy.md) |
| Size | build about 5,000 lines, against millions in an office suite: PPTX reader and inheritance 2,500, scene and PDF writer 800, `tiny-skia` back end 400, ODP reader 1,500 later, PDF to PPTX writer 1,200 later |
| Security surface | safe Rust except `tiny-skia` (152 `unsafe` tokens, per the [image codec decision](image-codec-backends.md)); no native code; hostile ZIP and XML go through the existing `document_security` package and XML guards; fuzzable |
| Maintenance, MSRV | `tiny-skia` 0.12.0 released 2026-02-02, no MSRV declared, passes `cargo +1.90.0 check` inside the `resvg` graph (image codec decision); no advisory |
| Platforms | pure Rust on Windows, macOS and Linux; no network; no packaging change |

### Options B and C: LibreOffice helper

| Aspect | B. Helper | C. Both |
|---|---|---|
| License | MPL-2.0 core with LGPL and other parts, helper only (rule 5) | as A and B |
| Patents | unchanged by a helper | as A and B |
| Size | needs a helper runner, which was not built at the date of this record, plus discovery, profile and kill-tree work on three systems | A plus all of B |
| Security surface | whole office suite on hostile input; user-supplied binary, version drift | A plus B |
| Maintenance | per user | as B |
| Platforms | Windows, macOS and Linux builds differ; fonts depend on the host; output not deterministic | as B |

### Options D, E and F: crates

| Aspect | D. `office_oxide` 0.1.15 | E. `office2pdf` 0.9.1 | F. `iwork` 0.4.0 |
|---|---|---|---|
| License (allowed by `deny.toml`?) | MIT OR Apache-2.0 (yes) | Apache-2.0 | MIT (yes) |
| Patents | [MS-PPT] and OOXML: unverified | as D | none known, none verifiable |
| Size | buys about 96,000 lines of text-extraction code with Python, WASM and C bindings in the same crate | buys PPTX to PDF | buys a reverse-engineered IWA reader, 49,000 lines |
| Security surface | 102 `unsafe` tokens, mostly bindings; one `memmap2` use; no renderer, so scene and drawing stay owned | forks of `docx-rs` and `umya-spreadsheet`; text layout owned by the crate, not the chosen text stack | resolves `zip` 2.6.1: `cargo deny` reports RUSTSEC-2026-0367, -0368 and -0369 |
| Maintenance, MSRV | first release 2026-04-28, 16 releases; 62-crate probe graph passes `cargo deny` licenses, bans and sources and shows no vulnerability; MSRV 1.88 | first release 2026-02-27; MSRV 1.92, fails 1.90 | first release 2026-09-21, 256 downloads; the crate's own `FORMAT.md` says Apple never documented the format |
| Platforms | pure Rust | n/a | pure Rust |

`libetonyek`, LibreOffice's Keynote importer, is an MPL-2.0 native C++ library and cannot be linked. Its `COPYING` file was not re-read for this record.

### Option G: in-house Keynote reader

IWA is snappy-framed protobuf, and `snap` and `prost` are already in the tree, but the message schemas (hundreds of types) are not published. The patent status is unverifiable, and the parser would be owned code.

### Dependency evidence

- `tiny-skia` is the one new crate. It is part of the `usvg` and `resvg` 0.49.0 graph that the [image codec decision](image-codec-backends.md) approved for static SVG (36 crates, `cargo deny` clean, maximum MSRV 1.85). Using it directly adds no crate beyond that graph.
- Drawing glyph outlines uses the font module of `harfrust`, which the [text layout decision](text-layout-shaping-font-policy.md) approves.
- Scratch crates outside the tree used the repository `deny.toml` and `rust-version = 1.90.0`. `office_oxide =0.1.15`, `cfb =0.15.0` and `tiny-skia 0.12` resolve to 71 packages and fail only on `advisory-not-detected` and `license-not-encountered` (unused allowances). `iwork =0.4.0` fails on the three `zip` advisories above.
- Builds on systems other than Linux and an Iqleb-level compile with Rust 1.90 were not exercised.

Metadata from the crates.io API, 2026-10-25:

| Crate | License | MSRV | Other |
|---|---|---|---|
| `cfb` 0.15.0 | MIT | 1.74 | first release 2017-03-20, 77 million downloads |
| `quick-xml` 0.42.0 | MIT | 1.86 | |
| `zip` 9.1.0 | MIT | 1.88 | |
| `office2pdf` 0.9.1 | Apache-2.0 | 1.92 | |

## Evidence for fonts, formats and patents

| Statement | Result | Source and status |
|---|---|---|
| "Calibri, Arial and others cannot be redistributed" | Not verified from a primary page (Microsoft license terms unreachable); treated as true, so no Microsoft font is bundled | no primary source reached |
| Carlito is metric-compatible with Calibri | true as stated by the project; OFL-1.1, "Reserved Font Name Carlito" | [`README.md`](https://raw.githubusercontent.com/googlefonts/carlito/main/README.md), [`OFL.txt`](https://raw.githubusercontent.com/googlefonts/carlito/main/OFL.txt), read 2026-10-25; metric equality itself not measured (Calibri was not available) |
| Arimo is metrically compatible with Arial | project statement; OFL-1.1 | [Arimo `README.md`](https://raw.githubusercontent.com/googlefonts/Arimo/main/README.md), [`OFL.txt`](https://raw.githubusercontent.com/googlefonts/Arimo/main/OFL.txt), 2026-10-25; not measured |
| Liberation fonts give layout compatibility with Times New Roman, Arial and Courier New | project statement; OFL-1.1, Reserved Font Name "Liberation"; Tinos and Cousine are the same designs from the same family, but their own metric statement was not read (README is a template) | [Liberation `README.md`](https://raw.githubusercontent.com/liberationfonts/liberation-fonts/main/README.md), [`LICENSE`](https://raw.githubusercontent.com/liberationfonts/liberation-fonts/main/LICENSE), 2026-10-25 |
| Caladea (Cambria) is free | not verified: the repository files could not be read | excluded |
| Modern PowerPoint decks use Aptos | stated without a source; no metric-compatible free font is known for Aptos, Cambria or Segoe UI | unverified; falls back, see [Fonts](#fonts) |
| LibreOffice is free software | not needed: option B is rejected under rule 5 and the [audio and video decision](media-engine.md) | none read |
| OOXML, ODF and [MS-PPT] patent promises (Microsoft Open Specification Promise, Ecma, OASIS) | see the next section | Microsoft: primary, 2026-12-22, for [MS-PPT]; Ecma and OASIS: secondary only, R1 |
| Keynote or iWork patents | none found, nothing verifiable | unverified |

### Patent exposure

At the decision, search extracts described an irrevocable promise by Microsoft for conforming implementations, conditioned on not suing Microsoft over them, and OASIS royalty-free terms. learn.microsoft.com, ecma-international.org and oasis-open.org did not resolve from the environment in which the evidence was collected, so the promises were unverified and therefore not free under rule 4.

On 2026-12-22 Microsoft's [Open Specification Promise](https://learn.microsoft.com/en-us/openspecs/dev_center/ms-devcentlp/1c24c7c8-28b0-4ce1-a47d-95fe1ff504bc) was read, and it names [MS-PPT]. OOXML, the format of PPTX, stays in the scope of [R1](#rechecks). The Ecma and OASIS terms are still unread, so they stay unverified.

The OOXML exposure already exists in the shipped DOCX reader and writer, and the PDF exposure in the image to PDF writer; both were accepted for shipped routes. The same reasoning as in the text layout decision applies: no claim is known, the exposure is equal across options, so it does not separate them, and the routes ship as beta until R1.

## Fonts

Substitution is a fixed table. It uses no host fonts and makes no locale-dependent choice, so the output is deterministic ([text layout contract](../text-layout-contract.md)).

| PPTX face (theme or run) | Substitute | License | Bytes (Regular, Bold, Italic, Bold Italic) |
|---|---|---|---|
| Calibri, Calibri Light | Carlito | OFL-1.1 | 628,032; 682,468; 615,236; 808,508 (2,734,244) |
| Arial, Helvetica | Arimo | OFL-1.1 | 478,712; 485,872; 502,332; 508,508 (1,975,424) |
| Times New Roman, Courier New | the Noto Sans fallback chain until a measured need; then Liberation Serif and Mono (Tinos 521,588; 597,880; 565,016; 578,976 bytes, Cousine Regular 296,856) | OFL-1.1 | Liberation, Tinos and Cousine are not bundled |
| anything else, including Aptos, Cambria, Segoe UI and unknown names | the Noto Sans fallback chain of the text layout decision | OFL-1.1 | 883,324 for the alphabetic set |

Sizes are file sizes from the `main` branch of each repository, 2026-10-25.

- The bundle holds Carlito, Arimo and the Noto set (about 5.6 MB). Liberation and Tinos join only on a measured need, after their metric statements are read. The files and their notices are listed in the [layout contract](../text-layout-contract.md#bundled-font-files).
- There is no synthetic bold or italic. The Bold or Italic face is used where it is bundled; otherwise the missing style is reported.
- Each substitution is reported ("Calibri drawn as Carlito"; any other face as a fallback), so the user is told that line breaks can differ.
- Embedded fonts in a deck (`embedded_fonts` in the PPTX package) are never used: they are often obfuscated, and their license travels with the deck, not Iqleb.
- Arabic and Hebrew use the shaping stack of the text layout decision (`harfrust`, `unicode-bidi`, Noto Sans Arabic and Hebrew).
- CJK is not bundled. Such glyphs take the missing-glyph path of the text layout contract: placeholder glyph, U+FFFD in `ToUnicode`, and a count with the first characters in the report.

## Unsupported objects and policies

| Object | Rendering | Report |
|---|---|---|
| Chart, SmartArt (diagram), OLE object, embedded media, ink, 3D model, EMF and WMF picture | a rectangle at the object's frame, light gray fill, diagonal hatch, label naming the kind in the fallback font; a chart or media poster image is not used | slide numbers per kind; summary count in the result |
| Animations, transitions | not drawn | slide numbers |
| Slide timing | not drawn | PPTX: reported as the animation or transition that holds it; ODP: none for the time of an automatic advance |
| Comments | not read, not drawn | slide numbers |
| Shape or background fill the model cannot carry | drawn as no fill (see [slide rendering](../slide-rendering.md#the-report)) | slide numbers per feature |
| Table cell fill other than solid or, in PPTX, gradient | drawn as no fill | slide numbers; none for a fill of a PPTX table style |
| Effect (shadow, glow, blur), 3D text | not read, not drawn | none |
| Hidden slide | rendered by default: every slide is output as authored; there is no command-line flag for it | slide numbers |
| Notes pages | notes are read into the model and not rendered | count of slides with notes |
| Handout master | not read, not rendered | none |
| Slide size and orientation | PDF page size is the authored slide size in points (EMU divided by 12,700) and follows orientation; PNG and JPG pixel size is that size at the chosen DPI (default 96); no scaling to a paper size | none |
| Pixel and size limits | 16,384 px per side, 100 Mpx, DPI 36 to 600; slides per deck are bounded by the renderer and bytes per package by the existing `document_security` limits; exceeding one refuses before drawing | refusal |

A deck that loses content returns a report line, except for the losses that the table marks with "none" and for justified text, which is drawn start-aligned.

Encrypted, password-protected and macro-enabled (`.pptm`) inputs refuse by name.

## Model fit

- There is one bounded Presentation model: slides in order, size, per-slide shape tree with frames, text bodies with runs and paragraph properties, pictures as bytes, tables, resolved theme colors and fonts, and diagnostics. No backend object crosses it, the same rule as for the document model.
- Layout and master inheritance are resolved when reading, so the scene holds absolute geometry and resolved styles.
- The readers are PPTX, ODP, and the output of the semantic PDF reader mapped page-per-slide.
- The only writer is PPTX. PDF to PPTX and ODP to PPTX use it, and it is deterministic like the DOCX writer. There is no ODP, PPT or Keynote writer.
- The renderers (PDF and raster) consume the scene only and are the same code for every reader.
- PDF to PPTX places each page's positioned text as text boxes and each image as a picture at the PDF coordinates, on a slide the size of the page, with no restyling. Vector graphics are not reproduced and are reported. Of the annotations, the text of free-text annotations and of visible text and choice form fields (not password fields) is placed as text; the others are not reproduced and have no report line.

## Fidelity measurement plan

The corpus, the references, the metrics and the thresholds now enforced are in [slide rendering](../slide-rendering.md#fidelity-measurement). The provisional thresholds of this record were measured on 2026-10-27 and fixed there. The check runs offline and no reference tool ships. Each corpus deck's license is recorded; a deck whose license cannot be read is not committed.

Two further rules apply:

- Regression gate: once Iqleb's own output is stored as goldens, a change may move a golden by at most 0.5 mean difference on the 0 to 255 channel scale, the rule of the [PDF page rendering decision](pdf-page-rendering.md) for same-engine goldens. Goldens produced on Windows, macOS and Linux must stay within that threshold of each other. No slide goldens are stored yet, so this gate is not built.
- Determinism: the PDF is byte-identical across fresh-process runs ([text layout contract](../text-layout-contract.md)).

## What would change the decision

| Trigger | Effect |
|---|---|
| R1 finds a primary source that contradicts the OOXML, ODF or [MS-PPT] statement | that format becomes unsupported; the owned renderer stays only for the rest |
| The measured corpus fails the thresholds on the supported subset, and the maintainers value fidelity over the helper's cost | reopen B or C through a new helper decision, which must also cover the helper runner |
| A user-installed LibreOffice helper decision is taken for another family | C becomes cheap; re-run this comparison |
| A permissive, maintained, pure-Rust PPT parser with a patent statement, or `cfb` plus an owned [MS-PPT] reader (estimate 3,000 to 5,000 lines) with the promise recorded | reconsider PPT |
| A published Keynote format specification or a maintained crate that passes `cargo xtask deny` | reopen Keynote |
| MSRV raised to 1.92 | `office2pdf` and `krilla` become candidates, still bound by the text stack |

## Rechecks

| Recheck | Due | Scope | Result |
|---|---|---|---|
| R1 | before v0.1.0 (first due 2026-11-15) | Microsoft Open Specification Promise (OOXML, [MS-PPT]), Ecma-376 patent statement, OASIS ODF IPR, metric compatibility of Carlito, Arimo and the Liberation family against the real fonts, Caladea and Cousine licenses | open; of its sources, only the Open Specification Promise has been read (2026-12-22), and it names [MS-PPT] |
| Crates and formats | 2027-01-25 | crate table (`tiny-skia`, `cfb`, `office_oxide`, `iwork`), advisories, MSRV, Keynote and PPT status | none recorded |
