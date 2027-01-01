# Image codec backends: HEIC, AVIF, JPEG XL, JPEG 2000 and static SVG

This record states which engines Iqleb uses, or declines to use, for HEIC, AVIF, JPEG XL, JPEG 2000 and static SVG. It also records that WebP stays registered and that its patent risk is accepted. It is accepted, and its evidence was gathered on 2026-10-25 unless a row gives another date. It is not legal advice.

The rule numbers below are those of the [dependency policy](../../engineering/dependency-policy.md#choosing-a-dependency). The audio and video decision is the [media engine record](media-engine.md).

## Decision

The engines that Iqleb contains for these formats are pure Rust: no helper process, no native library and no operating-system codec.

- Static SVG is beta.
- AVIF, HEIC, JPEG XL and JPEG 2000 are unsupported. Each fails the patent condition of rule 3, or rule 4 ("Unverifiable means no").

For AVIF, JPEG XL and JPEG 2000 a prepared route is recorded below, so that a recheck can change the verdict without a new analysis. A prepared route is not built: no code and no dependency for it exist in Iqleb. The AV1 and HEVC verdicts match the [media engine record](media-engine.md).

## Routes

| Format | Direction | Engine | Tier |
|---|---|---|---|
| SVG (static) | decode to raster | `usvg` 0.51.0, `tiny-skia` and `filtra`, drawn by the walk in `iqleb-image` | beta; stable after its fixtures and a recorded result for [recheck R1](#recheck-and-what-would-change-this) |
| SVG (static) | vector PDF | the same `usvg` tree and pictures of the same walk, with the in-house PDF writer of `core/src/image_pdf/`; no new package | beta, with the `--svg-pdf image` route kept |
| AVIF (still, alpha, grid, 8, 10, 12 bit, HDR, sequences) | decode | none; prepared: in-house container reader plus `rav1d` 1.1.0 | unsupported: AV1 pool claims (Sisvel, Access Advance) |
| AVIF | encode | none; prepared: `ravif` 0.13.0 over `rav1e` 0.8.1 | unsupported: AV1 pool claims; `rav1e` also fails `cargo xtask deny` |
| HEIC and HEIF (HEVC) | decode | none | unsupported: HEVC pool claims; every engine is copyleft, native, OS-proprietary or unvetted |
| HEIC | encode | none | unsupported: x265 is GPL, OS encoders fail rule 6, HEVC pool claims |
| JPEG XL | decode | none; prepared: `jxl` 0.8.0 | unsupported: a Microsoft ANS patent claim is disputed and no covenant or ISO declaration was found |
| JPEG XL | encode | none; prepared: `zune-jpegxl` 0.5.2, lossless only, no ICC | unsupported, same reason |
| JPEG XL | lossy encode, JPEG recompression | none (GPL or AGPL only) | unsupported |
| JPEG 2000 | decode | none; prepared: `hayro-jpeg2000` `=0.3.5` (8-bit `data_u8`, components for deeper samples); alternative `dicom-toolkit-jpeg2000` 0.5.0 | unsupported: patent status rests on secondary sources |
| JPEG 2000 | encode | none | unsupported |

## Evidence

### Licenses of the candidate libraries

Each statement in this table was checked against the source in its last column.

| Statement | Result | Source |
|---|---|---|
| libheif is LGPL | true: LGPL-3.0 text | `COPYING` in `libheif-sys` 5.3.1, 2026-10-25 |
| libheif uses libde265 for HEIC decode and x265 (GPL) for encode; kvazaar (BSD) is the alternative | true | libheif `README.md`, same crate |
| libjxl is BSD C, some Rust wrappers carry other licenses | true: `jpegxl-rs` and `jpegxl-sys` 0.13.0 are GPL-3.0-or-later (`cargo deny` rejects `jpegxl-sys`); `jxl-encoder`, `zenjxl`, `rav1d-safe`, `zenavif`, `heic` are AGPL-3.0-only OR a commercial license | crates.io API and `cargo deny`, 2026-10-25 |
| OpenJPEG is BSD C | true, 2-clause BSD; its header states that no patent rights are granted | `vendor/LICENSE` in `openjpeg-sys` 1.0.12 |
| resvg is MPL-2.0 | false for 0.50.0: `Apache-2.0 OR MIT` for `resvg` and `usvg`, `BSD-3-Clause` for `tiny-skia` | crate `Cargo.toml` and `LICENSE-*` files |
| rav1e through ravif | `rav1e` 0.8.1 BSD-2-Clause, `ravif` 0.13.0 BSD-3-Clause, but see the `NCSA` finding under [AV1 and AVIF](#av1-and-avif) | crates.io API |
| dav1d or rav1d | `rav1d` 1.1.0 is BSD-2-Clause; the `dav1d` crate is an MIT binding with `build = false` that needs a system libdav1d | crates.io API and crate sources |

Release dates come from the crates.io API. Other repositories were not browsed.

### Patents

The network used for the analysis allowed only the package registries and `raw.githubusercontent.com`. `aomedia.org`, `sisvel.com`, `accessadvance.com`, `jpeg.org`, `w3.org`, `iso.org`, `itu.int`, `openjpeg.org` and `rustsec.org` returned 403 or no DNS. A statement seen only through search is unverified, and therefore not free (rule 4).

| Codec | Finding | Source and status |
|---|---|---|
| AV1 license | AOMedia Patent License 1.0: perpetual, worldwide, no-charge, royalty-free, irrevocable except defensive termination, no field-of-use limit, for the Necessary Claims of each AOMedia licensor only | primary: `PATENTS` in `rav1e` 0.8.1 |
| AV1 pools | Sisvel runs an AV1 pool (21 licensors and 1,941 listed patents on 2025-07-31, per a search snippet). Access Advance lists AV1 in its Video Distribution pool and announced an AV1 and AV2 device and software pool exploration in 2026-08. The European Commission closed its preliminary investigation of the AOMedia license on 2023-05-23 without a finding. | secondary, via search. Known third-party claims, so the "no known patent claims" condition of rule 3 fails; same verdict as the media engine record |
| HEVC | Access Advance licenses HEVC decoders and encoders in software; the rate-lock window for new licensees closed 2026-06-30; the Via LA HEVC and VVC pools moved to Access Advance in December 2025 | secondary, via search. Not free; same verdict as the media engine record |
| JPEG XL | Google grants a perpetual, worldwide, royalty-free, irrevocable (except defensive termination) license to its own claims for the works it distributes; it does not cover `jxl-oxide` or `zune-jpegxl`. Microsoft was granted a patent on an rANS variant (The Register, 2022-02-17); the JPEG XL editor believes it does not affect JPEG XL and that Microsoft did not declare it to ISO. | primary for the Google grant (`PATENTS` of the JPEG XL project, read 2026-10-25 from `raw.githubusercontent.com`); secondary for the Microsoft claim. No covenant or ISO declaration found: unverified |
| JPEG 2000 | the committee intent is a royalty-free Part 1 with no guarantee; essential patents are offered under ITU-T policy 2.1 and the standard's Annex L lists 17 holders; OpenJPEG grants no patent rights | secondary for the committee and ITU position (Annex L is in the paid standard); primary for the OpenJPEG header. Unverified |
| SVG | no pool or assertion found; the W3C royalty-free commitment was not read | unverified; SVG still ships as beta because no claim is known |

### Dependency graphs

Each graph was checked in a probe crate with the repository's `deny.toml`, on Linux, with `cargo-deny` 0.20.2, the advisory database of 2026-10-24 and `rust-version` 1.90.0. The SVG rows measure 0.49.0; Iqleb ships `usvg` 0.51.0 without `text`.

| Graph | Crates | Max MSRV | `cargo +1.90.0 check` | Advisories |
|---|---|---|---|---|
| `usvg` + `resvg` 0.49.0, no default features | 36 | 1.85 | passes | none |
| the same with `text` | 55 | 1.85 | passes | none |
| `jxl` 0.8.0 (prepared) | 16 | 1.89 | passes | none |
| `zune-jpegxl` 0.5.2 (prepared) | 2 | 1.80 | passes | none |
| `hayro-jpeg2000` `=0.3.5`, default features (prepared) | 9 | 1.88 | passes | none |
| `avif-parse` 2.1.0 + `rav1d` 1.1.0, no asm (prepared) | 41 | 1.90 | passes | none |
| `rav1e` 0.8.1 + `ravif` 0.13.0 (prepared) | 82 locked | 1.87 | `cargo deny` fails | none |

A separate count of the SVG graphs, with a different feature set, gave 38 and 60 crates. Builds for systems other than Linux are pure Rust but were not exercised.

## Reasons and alternatives by format

### AV1 and AVIF

AVIF fails on the AV1 pool claims. The candidate crates have these further costs:

- `avif-parse` 2.1.0 (MPL-2.0) rejects grid images and animation by name and exposes no `colr` (ICC, nclx), `irot`, `imir` or `clap`, so it cannot carry the color and orientation inputs of the image policy. The prepared route needs an in-house ISOBMFF item reader of 700 to 900 lines beside `rav1d`.
- `rav1d` 1.1.0 exports only `pub unsafe extern "C"` functions, 49.6k lines with 481 `unsafe` tokens. `iqleb-image` is `#![forbid(unsafe_code)]`, so the prepared route needs one small unsafe leaf crate. Build without the `asm` feature first: it needs `nasm` on x86 build machines.
- `rav1e` 0.8.1 has `libfuzzer-sys` (license `(MIT OR Apache-2.0) AND NCSA`) as a `cfg(fuzzing)` dependency. `cargo deny` walks all targets and rejects `NCSA`, so `ravif` fails `cargo xtask deny` until an `NCSA` exception for that one crate is added to `deny.toml`. Its last release is 2025-06-16. `ravif` offers no lossless mode.
- `rav1d-safe`, `zenavif`, `jxl-encoder`, `zenjxl` and `heic` are AGPL-3.0-only OR a commercial license.
- `avif-decode` 3.0.0 needs rustc 1.98 and `gamut-avif` 2.0.0 needs 1.92, both above the repository MSRV 1.90.0.

### HEIC

HEIC fails on patents before the engine is chosen. Linux, macOS and Windows get the same answer. The engines were not chosen for these reasons:

- libheif and libde265 are LGPL (rule 5). Running them in a helper does not remove HEVC claims, as the [media engine record](media-engine.md) explains.
- x265 is GPL.
- Operating-system codecs fail rule 6.
- The pure-Rust decoders (`heic-rs` 0.1.4, `heif-oxide` 0.1.0 over `rust_h265` 0.1.0, `zune-heic` 0.5.0, `heic-decoder` 0.1.1, `heifer` 0.2.0) clear license and MSRV but not the patent condition, and were one to seven months old when they were examined.

Without an add-on, a `.heic` input is refused because "HEIC isn't confirmed free of patent claims". The [add-on system](add-on-system.md) is designed for a codec that the user installs. Iqleb contains no such add-on and offers none.

### JPEG XL

The prepared decoder is `jxl` 0.8.0 (2026-10-19, BSD-3-Clause, MSRV 1.89), a pure-Rust decoder from the JPEG XL project, 54.2k lines, `deny(unsafe_code)` with 86 `unsafe` tokens in SIMD code.

The prepared encoder is `zune-jpegxl` 0.5.2, a `forbid(unsafe_code)` lossless encoder of 2.5k lines: 8 and 16 bit, gray and RGB with or without alpha, no ICC.

### JPEG 2000

- `hayro-jpeg2000` 0.3.5, the prepared decoder, declares no MSRV and passes the check at 1.90.0. Version 0.4.1 needs rustc 1.92 and fails it (`cargo +1.90.0 check`: "requires rustc 1.92"). The crate has 9.0k lines and `forbid(unsafe_code)`. `data_u8` returns 8 bit, so 16-bit samples would come from the component data, and must be proven on a 16-bit fixture before they are claimed.
- `dicom-toolkit-jpeg2000` 0.5.0 (MIT OR Apache-2.0, MSRV 1.80, one organization, 2026-03-20) is a fork with native 8, 12 and 16-bit decode and a pure-Rust encoder. Check its maintenance record before preferring it.
- OpenJPEG through `jpeg2k` and `openjpeg-sys` passes `cargo deny` but is native C on hostile input with no patent grant.

### SVG

`usvg` and `resvg` have `forbid(unsafe_code)`; `tiny-skia` has 152 `unsafe` tokens. `usvg` makes no network request, but its default image resolver reads local files and `Tree::from_str` parses with `allow_dtd: true`, so Iqleb uses neither. Element nesting is capped at 1,024.

Iqleb draws the tree itself, in a port of the `resvg` walk that counts before it paints. The walk bounds filter regions by a multiple of the picture.

The vector PDF route draws the parsed `usvg` tree as PDF paths with the writer already used for image pages. It adds no dependency and does not depend on the text stack.

- Paths, fills, strokes, opacity, solid and `pad` gradients, groups, blend modes with a PDF name and clip paths of one shape map to content streams.
- Filters, masks, patterns and other shapes without an exact PDF equivalent are drawn by the same walk as the PNG route into pictures of the element, placed in the same spot and counted in an `svgRasterisedInPlace` note.
- A file past the content, object or picture ceilings falls back to the picture page of the raster route. So does a file with a blend mode that PDF has no name for, or with a blend mode on an element that is itself placed as a picture.
- The raster route stays selectable, and the report never calls it vector.

An embedded picture that `usvg` produces as a picture node is placed as a picture in place. Text is refused on both routes.

#### Rules for SVG input

The full behavior, messages and limits are in [Static SVG](../../reference/formats/images/decoders-and-beta-formats.md#static-svg-beta). These rules follow from this decision:

- Size: `width` and `height` in CSS pixels at 96 dpi, else the `viewBox` size. A file with neither is refused, not defaulted to 100 by 100.
- Parsing: a DTD is refused. The file is parsed with `roxmltree` and `allow_dtd: false`, and the document is passed to `Tree::from_xmltree`.
- External resources: nothing outside the file is read. An `<image>` is drawn only from a strict `data:image/png|jpeg|gif|webp;base64,` URI. Iqleb decodes it through the `iqleb-image` guards and hands the walk an 8-bit PNG that it re-encoded itself. Every other `<image>` `href` is refused, and so are `@import` and an external `<use>`.
- Fonts: no font database and no `system-fonts` feature. Text is refused; the reasons and the recheck date are in [Static SVG](../../reference/formats/images/decoders-and-beta-formats.md#static-svg-beta).
- Ignored with a note: scripts, animation, `foreignObject`.
- Limits: input bytes, pixels from the tree size before the pixmap is allocated, a memory charge that includes filter copies, and a render thread that can be abandoned on cancellation.

## Fixtures

Fixture files from other projects must be pinned like those in [`scripts/corpus/manifest.json`](../../../scripts/corpus/manifest.json).

AVIF is unsupported, so the libavif files below would test the refusal and serve a recheck. They are not in the repository. The files were not downloaded again and their hashes were not checked a second time, so verify them before vendoring.

```json
{
 "id": "libavif-tests",
 "repo": "AOMediaCodec/libavif",
 "commit": "a1d0332553c6326a62a72ca4bcb51d85e299e43e",
 "license": "BSD-2-Clause",
 "files": [
  {"path":"tests/data/abc_color_irot_alpha_irot.avif","size":10597,"sha256":"b371cc88244a873131e4d10ff9363d71ce4f41cf333bd4a491b38d970d9abd3b","use":"alpha with irot on colour and alpha"},
  {"path":"tests/data/paris_icc_exif_xmp.avif","size":21132,"sha256":"961bc38b61e60b7651fa20efa24269ae2f35e4958822a81c908c9bbf9b3f66e1","use":"ICC profile, Exif and XMP"},
  {"path":"tests/data/seine_hdr_rec2020.avif","size":87071,"sha256":"fd002bd4d51152b1cac533046ebfbc710aca7aaa519c0e7dc59d668aa12313ac","use":"PQ transfer, Rec. 2020"},
  {"path":"tests/data/sofa_grid1x5_420.avif","size":25409,"sha256":"c9e04ff9d90d7093454750fa33b7543ee5479e0cfb151e2c3d2ce6a16c1651c1","use":"grid image, 1 by 5 tiles"},
  {"path":"tests/data/colors-animated-8bpc.avif","size":1235,"sha256":"2f8683d21725261f37f86e115f0c212cc52d0fefd3a2ddfcc4fa648c1859906d","use":"animated sequence"},
  {"path":"tests/data/poc_b_506387278.avif","size":21915,"sha256":"74cf059d8c910a1b2f510e95d14e3030e3538fba17f3030deaf476f6ed5da1d7","use":"malformed input"}
 ]
}
```

This table lists the other fixtures that the decision calls for and where each one comes from. Only the SVG routes are built, so the fixtures for a recheck are not in the repository.

The SVG fixtures exist, except `simple-case.svg`. The gradient file is `scripts/fixtures/svg/gradients.svg`. The hostile cases are written inside the tests `iqleb-image/tests/svg_hostile.rs` and `svg_render.rs`. SVG text is refused, and `svg_hostile.rs` tests that refusal with text of its own.

| Fixture | Source | Use |
|---|---|---|
| 10-bit HDR AVIF with alpha | generate with a development-only encoder from a project-owned image | recheck |
| Phone HEIC with Display P3 and orientation | no public sample with a clear license found; a synthetic `ftyp heic` header written in the test is enough for the refusal | refusal test |
| JPEG XL with alpha, 16-bit with ICC, truncated | encode from a project-owned image with a development-only encoder; truncate in the test | recheck |
| JPEG 2000 with 16-bit samples, raw J2K codestream, very large tile | none of the OpenJPEG conformance files examined has 16-bit samples; generate with a development-only encoder | recheck |
| SVG with text and gradients | `simple-case.svg` from resvg's test suite (Apache-2.0 OR MIT, 430 bytes; not checked a second time) for text; a project-owned gradient file | SVG routes |
| Hostile SVG: DTD entity expansion, `<image href>` to a local path and a URL, `<use href="other.svg#a">`, `@import`, `<script>`, `<foreignObject>`, deep nesting, a `width` of 1,000,000, a filter region of the same size | project-owned, written for the tests | SVG routes |

## WebP: kept both ways, residual patent risk accepted

WebP stays registered as an input and as an output. Nothing is planned, pending or recommended for removal. The project accepted the residual patent risk on 2026-11-18. This is an accepted risk, not a legal clearance. The alternative, removing WebP, had been recommended and was not chosen.

- Grant: Google's royalty-free patent grant covers Google's own implementation (`libwebp`). It does not cover `image-webp`, the independent crate behind `image` that Iqleb uses to read and write WebP.
- Disclosed patents: the patent audit behind the decision counted five live Google patents disclosed against the WebP RFC, the latest expiring about 2031. The IETF Datatracker lists five Google disclosures for the WebP draft, `draft-zern-webp` (read on 2027-01-01): US 8,615,138 ([5840](https://datatracker.ietf.org/ipr/5840/)), US 8,160,372 ([5841](https://datatracker.ietf.org/ipr/5841/)), US 8,175,403 ([5842](https://datatracker.ietf.org/ipr/5842/)), US 8,897,591 ([5843](https://datatracker.ietf.org/ipr/5843/)) and US 9,924,161 ([5844](https://datatracker.ietf.org/ipr/5844/)). Each one selects "Royalty-Free, Reasonable and Non-Discriminatory License to All Implementers". The note in each one words the grant for "the copyrightable works that implement the WebM codecs distributed by Google as part of the WebM Project". This record does not decide how the two fit together. Only the expiry of US 9,924,161 was checked.
- Read on 2026-12-22: Google Patents shows [US 9,924,161](https://patents.google.com/patent/US9924161B2/en) as active until 2032-07-09, later than the audit's 2031. Google is not the only holder that disclosed: [Nokia's VP8 disclosure](https://datatracker.ietf.org/ipr/2035/) declines to commit to a license. The risk was accepted without either fact.

Revisit the decision when Google clarifies that its grant reaches other implementations, when the maintainers reverse the decision, or when the latest listed patent expires (2032-07-09 or later).

## Recheck and what would change this

- R1 is open. It was first due on 2026-11-15 and is due before v0.1.0. From an unrestricted network, read the primary sources: the Sisvel and Access Advance lists, AOMedia, the JPEG committee and ITU declarations, the Microsoft patent and any covenant, and the W3C commitment. SVG graduates to stable if they are clean. Any other row changes only on the evidence below.
- AVIF, 2027-01-25: a primary list or ruling showing that the pools do not read on AVIF still images, or the project owner's decision that the AOMedia grant is sufficient. The prepared route then needs the in-house reader, `rav1d` behind an unsafe leaf crate and, for encode, the `NCSA` exception.
- Full recheck, 2027-04-25: every row, the `hayro-jpeg2000` MSRV (move to 0.4 when the repository MSRV reaches 1.92), and a safe pure-Rust AV1 decoder.
- JPEG XL: a Microsoft covenant, an ISO declaration or a claim analysis from a primary source; then `jxl` and `zune-jpegxl` as beta.
- JPEG 2000: a primary patent statement or the Annex L list; then the prepared decoder as beta.
- HEIC: HEVC claims lapse, or the maintainers accept pool exposure. Even then, no built-in route is planned: a user-installed codec would come through the [add-on system](add-on-system.md).

## Consequences

- Iqleb claims no conversion of phone HEIC or AVIF files, and registers no JPEG XL or JPEG 2000 route.
- The SVG graph passes `cargo xtask deny` with one `allow-git` line, for [the `usvg` fork](../../engineering/dependency-policy.md#usvg-comes-from-a-fork). No other route adds a crate.
- The software bill of materials and the third-party notices cover `usvg`, `tiny-skia` and their graph. The ported `resvg` walk has its own entry in [`bundled-notices.md`](../../legal/bundled-notices.md). SVG adds no font, because SVG text is refused.
- The installer gains no helper, sidecar, native library or operating-system adapter.

## Implementation

- `iqleb-image/src/svg/render.rs` holds the ported walk. `iqleb-image` depends directly on `tiny-skia` and `filtra`, which were already in the graph through `resvg`. `resvg` is a test-only oracle.
- A renderer upgrade is a new port: the parity tests of `iqleb-image/src/svg/render/tests.rs` fail on a drift in the pixels they cover.
- The `raster-images` feature of the test-only `resvg` is on. It adds the `gif`, `image-webp` and `zune-jpeg` edges to `resvg` in `Cargo.lock` and no package.
- `core-formats/src/matrix.rs` lists WebP as an input and as an output.
