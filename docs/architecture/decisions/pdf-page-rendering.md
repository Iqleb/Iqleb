# PDF page rendering backend decision

This record states why Iqleb does not render PDF pages to images, which renderer is prepared for that route, and what must be true before the route is built. It is not legal advice.

Status: accepted. Dated 2026-10-25. The evidence comes from two independent analyses. Where they differ on adopting a renderer now, the more conservative reading applies.

The record adds no dependency and no code. The rules it applies are in [Choosing a dependency](../../engineering/dependency-policy.md#choosing-a-dependency), whose rule numbers are used below, and in [`deny.toml`](../../../deny.toml). It is consistent with these records:

- [Audio and video engines](media-engine.md): Iqleb ships no helper program for audio or video.
- [Image codec backends](image-codec-backends.md): JPEG 2000 is unsupported, and the minimum supported Rust version (MSRV) of 1.90.0 is enforced.
- [Product boundaries](../product-boundaries.md): PDF to image is approved as beta, for whole pages only.

## Decision

PDF page rendering is unsupported for now. The prepared route is `hayro` in process. It is adopted as beta when its current release builds on the repository MSRV and the [triggers](#triggers) are met. There is no PDFium sidecar, no helper and no copyleft engine.

PDF to image stays an approved beta route with no implementation until then.

### Why an older `hayro` is not pinned

`hayro` 0.5.0 builds on Rust 1.90.0, but it is not adopted:

- It is three releases old, and the README of the crate calls the project experimental. A pin takes no upstream fixes for a parser that reads hostile PDFs, which fails the "maintained" condition of rule 3 in substance. Version 0.6.0 and later need rustc 1.92: `vello_cpu` 0.0.7 needs it, and all six `hayro` crates declare 1.92 from 0.7.
- It forces the JPEG 2000, JBIG2 and CCITT decoders into the graph. Refusing those streams would be a pre-scan, not an absence of the decoders.
- It exposes no API for limits, cancellation or per-page isolation, and it aborts uncatchably on a very large page allocation.
- The unverified PDF, JPEG 2000 and JBIG2 patent statements add the same exposure as every other PDF route.

None of these is fatal alone. Together they make beta on a stale pin the less conservative option.

### Triggers

The route can become beta when these conditions are met. They are rechecked on 2027-01-25 and on each event.

1. The repository MSRV is raised to 1.92, or `hayro` builds on 1.90. The MSRV is a separate decision, because raising it also unlocks `krilla` and `hayro-jpeg2000`. It stays 1.90.0 until a dependency that meets every other condition needs 1.92.
2. A bounded wrapper and a fuzz target exist, and the pinned corpus meets the [thresholds](#visual-regression-plan) on all three systems. The wrapper provides:
   - pixel limits before `render`: 16,384 px a side, 100 Mpx, DPI 36 to 600
   - each page in `catch_unwind`
   - cancellation between pages
3. Primary-source patent evidence for PDF, JPEG 2000 and JBIG2 is recorded, or upstream makes `images` optional.
4. Annotations, forms and non-Latin text work or are refused by name. The [font policy](text-layout-shaping-font-policy.md) bundles Noto Sans, Arabic and Hebrew for generated PDFs, with no CJK and no host fonts. This route may use those fonts as a fallback only through a recorded decision made with the beta implementation. Non-embedded CJK stays refused.

## Options

"Same" refers to the row above. "n/a" means that the point does not apply or was not assessed.

| Option | License (allowed by `deny.toml`?) | Patents | Size (buy vs build) | Security surface | Maintenance, MSRV (repo 1.90.0) | Platforms, offline, packaging | Verdict |
|---|---|---|---|---|---|---|---|
| A `hayro` 0.8.0 (prepared) | `Apache-2.0 OR MIT`, all crates: yes; bundled Foxit fonts BSD-3-Clause (PDFium Authors), CGATS ICC CC0, notices needed | PDF: Adobe grant (secondary). Always compiles JPEG 2000, JBIG2, CCITT decoders | replaces about 63,000 lines (`hayro` 1.8k, interpret 26.9k, syntax 15.4k, jpeg2000 9.7k, jbig2 8.9k, others small) | `forbid(unsafe_code)` in `hayro`, `hayro-interpret`; `hayro-syntax` 0.8.0 has 13 `unsafe` tokens, and `hayro-interpret` forces its `unsafe` feature on; no native code; hostile input parsed in Rust, fuzzable | released 2026-10-04, no RustSec advisory; needs rustc 1.92: `cargo +1.90.0` refuses it | pure Rust, no network, no sidecar; Linux built only | prepared; blocked by triggers 1 to 4 |
| B `hayro` 0.5.0 | same | same | same | same | builds on 1.90.0 (71 crates), but stale, no upstream fixes | same | reject: not "maintained" in substance |
| B2 `hayro` 0.6.0 to 0.7.1 | same | same | same | same | `vello_cpu` 0.0.7 needs 1.92 | same | reject |
| C pinned PDFium sidecar | PDFium BSD-3-Clause and Apache-2.0 text plus FreeType FTL, AGG 2.3 custom, OpenJPEG BSD (header: no patent rights granted), ICU, lcms, libjpeg-turbo, abseil; none are crates, so `deny.toml` does not apply | OpenJPEG and JBIG2 inside carry the verdict of the [image codec record](image-codec-backends.md) | needs a runner for bundled helper programs, which is not planned, plus per-OS binaries, SBOM, notices | native C++ on hostile input; 2026 use-after-free and heap-overflow CVEs (secondary) | `pdfium-binaries` weekly builds | three packaging paths | reject: helper not selected, patent condition |
| D `pdfium-render` 0.9.4 in process | `MIT OR Apache-2.0` wrapper over the same C++ | as C | small wrapper | C++ linked in process; open `Send`/`Sync` report ([feasibility study](document-format-feasibility/2-selection-criteria-and-evidence.md)) | wrapper MSRV 1.61 | needs a dynamic library | reject |
| E `mupdf` 0.8.0 (AGPL-3.0), Poppler (GPL), Ghostscript (AGPL) | no | n/a | n/a | native C | n/a | n/a | reject (rule 5) |
| F `pdf_render` 1.2.0 (PDFluent) | crate says `Apache-2.0 OR MIT`; project README says AGPL-3.0-only OR Commercial | n/a | n/a | immature (3,106 downloads) | 2026-10-22 | not probed | reject: contradictory license is unverifiable (rule 4) |
| G OS or webview viewers, `pdfium-auto` | proprietary or runtime download | n/a | n/a | n/a | n/a | no CLI path, network | reject (rule 6, offline boundary) |
| H build in-house | own | as A | at least 60,000 lines | owned parser | n/a | n/a | reject (rules 1, 2) |
| I unsupported | n/a | n/a | 0 | none | n/a | none | adopt now |

## Evidence

All evidence is dated 2026-10-25 unless a line says otherwise.

- The probes ran in scratch crates outside the tree on Linux x86_64, with `cargo-deny` 0.20.2, the repository `deny.toml` and `rust-version = 1.90.0`. Only Linux was exercised.
- The environments of the analyses reached crates.io, raw GitHub files and package registries. They did not reach `adobe.com`, `pdfa.org`, `pdfium.googlesource.com` and `rustsec.org`, so content from those sites is secondary.

### Crates (crates.io API)

| Crate | License | MSRV | Released |
|---|---|---|---|
| `hayro` 0.8.0, 0.7.1, 0.6.0, 0.5.0 | Apache-2.0 OR MIT | 1.92, 1.92, none declared, none declared | 2026-10-04, 2026-06-05, 2026-04-12, 2026-01-08 |
| `vello_cpu` 0.0.5 (hayro 0.5.0), 0.0.7 (0.6.0 and later) | Apache-2.0 OR MIT | 1.88, 1.92 | 2026-01-08, 2026-03-24 |
| `pdfium-render` 0.9.4 | MIT OR Apache-2.0 | 1.61 | 2026-09-06 |
| `pdf_render` 1.2.0, `pdf` 0.10.0 | Apache-2.0 OR MIT, MIT | none | 2026-10-22, 2026-03-02 |
| `mupdf` 0.8.0 | AGPL-3.0 | none | 2026-06-22 |

The `hayro` [README](https://raw.githubusercontent.com/LaurenzV/hayro/main/README.md) calls the project experimental and states MSRV 1.92. The RustSec database, cloned 2026-10-24, has no advisory for `hayro*`, `vello*`, `pdfium*` or `pdf_render`. For a young crate, the absence of an advisory is weak evidence.

### Dependency graph

| Version | Locked crates | `cargo +1.90.0 check` |
|---|---|---|
| `hayro =0.8.0` | 78 in one probe, 75 in the other | refused: `hayro`, `hayro-interpret`, `hayro-syntax`, `hayro-jpeg2000`, `hayro-jbig2` and `hayro-ccitt` all need 1.92 |
| `hayro =0.6.0` | not recorded | fails: `vello_cpu` is pinned `=0.0.7` |
| `hayro =0.5.0` with `embed-fonts` | 71 | passes |

- `cargo deny check` on 0.8.0 and 0.5.0 reports no license, advisory, ban or source failure. It reports only `license-not-encountered`, `advisory-not-detected` and the missing license of the probe crate. The licenses present are MIT, Apache-2.0, Zlib, BSD-3-Clause, Unicode-3.0, Unlicense and 0BSD, all allowed, so `deny.toml` needs no change.
- `hayro-interpret` 0.8.0 depends on `hayro-syntax` with `std`, `images` and `unsafe` forced on. The JPEG 2000, JBIG2, CCITT and DCT decoders and the SIMD paths therefore cannot be turned off from outside.
- `cargo deny` does not cover the bundled assets: 14 Foxit `.pfb` fonts under a BSD-3-Clause notice from the PDFium Authors (Latin and symbols only, no CJK, Arabic or Hebrew), and `CGATS001Compat-v2-micro.icc` under CC0-1.0.
- The `hayro` project states no support for encryption, blending and isolation, overprint, knockout groups, color-key masks or non-embedded CID fonts.
- Annotation coverage is unresolved (trigger 4). One analysis found no annotation or form-field drawing in the 0.8.0 source, while the other saw widget and highlight annotations drawn in its probe.

### License findings

| Statement | Result | Source |
|---|---|---|
| PDFium license | BSD-3-Clause notice plus Apache-2.0 text, with bundled FreeType (FTL), AGG 2.3 (custom permissive), OpenJPEG (2-clause BSD, no patent rights granted), ICU, lcms, libjpeg-turbo, abseil, zlib, libpng, simdutf | `BUILD_LICENSES` in the `pypdfium2` 5.14.0 wheel (PDFium 156.0.8076.0), read by one analysis; the PDFium repository page was unreachable (403) for the other |
| AGPL or GPL PDF engines | true: `mupdf` crate is AGPL-3.0; Poppler and Ghostscript licenses were not read, rejected on rules 4 and 5 regardless | crates.io API |
| `pdfium-render` is `MIT OR Apache-2.0` over a separate library | true for the wrapper | crates.io API, [README](https://raw.githubusercontent.com/ajrcarey/pdfium-render/master/README.md) |
| An in-process Rust renderer exists | `hayro` only qualifies for further work | probes below |

### Patents (all secondary; unverified means not free)

| Item | Finding | Source |
|---|---|---|
| PDF format | Adobe's ISO 32000-1 Public Patent License: royalty-free right under Adobe's Essential Claims for compliant implementations, revocable if the licensee sues; no third-party PDF pool found | [Adobe PDF](https://www.adobe.com/pdf/pdfs/ISO32000-1PublicPatentLicense.pdf) and [PDF Association](https://pdfa.org/adobe-resolves-patent-questions-on-iso-32000/), both unreachable, seen through search only |
| JPEG 2000 in a PDF | unverified, as in the image codec record | [`image-codec-backends.md`](image-codec-backends.md) |
| JBIG2 | all known US patents reported expired by 2017; unknown ones possible | [OCRmyPDF docs](https://github.com/jbarlow83/OCRmyPDF/blob/v15.3.1/docs/jbig2.rst), search excerpt |
| DCT, Flate, CCITT, LZW | long-expired technique patents, no primary source read | unverified, no known claim |

### PDFium security history

PDFium had use-after-free and heap-overflow CVEs in 2026, for example CVE-2026-6305 ([Tenable](https://www.tenable.com/cve/CVE-2026-6305)), CVE-2026-6306, CVE-2026-11305 and CVE-2026-11307 ([SentinelOne](https://www.sentinelone.com/vulnerability-database/cve-2026-11307/)). The evidence is search excerpts, so it is secondary.

### Fidelity probe

One analysis rendered page 1 of 31 public pdf.js `test/pdfs` files (hashes in the [appendix](#appendix-corpus-hashes-pdfjs-testpdfs-2026-10-25)) at 150 DPI on a white background.

- The references are PDFium 156.0.8076.0 through `pypdfium2` 5.14.0 and Poppler `pdftoppm` 24.02.0. They are for development only and never shipped.
- The metric has two numbers, taken after cropping to the common size: the mean over pixels of the maximum channel difference (0 to 255), and the percentage of pixels that differ by more than 64.

| Result | hayro 0.8.0 vs PDFium | hayro 0.5.0 vs PDFium | Poppler vs PDFium |
|---|---|---|---|
| median mean-difference | 0.25 | 0.27 | 0.79 |
| worst file (mean, % over 64) | 3.63, 2.37 (`issue6108`) | 3.63, 2.37 | 19.69, 8.41 (`issue2840`) |

On this sample `hayro` is as close to PDFium as Poppler is. The sample covers embedded TrueType and CID fonts, Type 3, Type 1 multiple master, shadings and extend, DeviceN, blend modes, transparency groups, rotated pages, and widget and highlight annotations.

The result has these limits:

- The sample overlaps the 1,400-file suite of `hayro` itself, so the margin on unseen files is unknown.
- The probe environment had no system fonts, so the two non-embedded CJK files of the sample prove nothing.
- Overprint, knockout groups, color-key masks and non-embedded CID fonts are listed as unsupported by the `hayro` project and were not exercised.
- Output sizes differ by one pixel, because `hayro` floors and PDFium rounds up. The [contract](#contract-for-the-implementation) therefore fixes the rule.

### Resource and failure probes (`hayro` 0.8.0, 300 DPI)

| Input | Result |
|---|---|
| 612 x 792 pt page | 2550 x 3299 px in 59 ms |
| truncated copy of that file | rendered, no panic |
| 14,400 x 14,400 pt page | `memory allocation of 14,399,520,004 bytes failed`: allocation abort, not catchable |
| 200,000 x 200,000 pt page | panic in `vello_common`, catchable |

Pixmap sizes are `u16`. The crate has no pixel, work or time limit and no cancellation. Three renders on one AVX-512 host were byte-identical, but determinism across CPU features, architectures and operating systems is not proven.

## Contract for the implementation

The PDF to image route is not built. This contract applies when it is.

1. Limits: parse limits and the pixel limit are checked before `render`. The allocation abort above makes this check mandatory.
   - A page is refused when `ceil(width_pt * dpi / 72)` or the height exceeds 16,384 px, or the product exceeds 100 million pixels.
   - DPI is 36 to 600, default 300.
   - Page size is the effective box after rotation.
2. Size and background: both axes use `ceil`. PNG has a white background by default, and JPEG is always white. Both are explicit and tested.
3. Per-page isolation: each page renders inside `catch_unwind`, and a panic fails that page only. Deadline and cancellation are honored between pages. A single pathological page cannot be canceled mid-render. A per-page hard kill needs a process boundary, which is out of scope because this route uses no helper program.
4. Typed refusals: scripts, actions and links are never executed. The renderer refuses the following by type, per page where possible:
   - an encrypted file
   - a `JPXDecode` or `JBIG2Decode` stream on the page, found by a pre-scan of stream filters because the decoders are compiled in
   - a font that is not embedded and not one of the standard 14, reported as a missing font and never drawn as blanks
   - a page over the pixel limit
   - any other feature that the `hayro` project lists as unsupported (see [Dependency graph](#dependency-graph) for the list as of 2026-10-25)
5. Rotation and page box: `/Rotate` is honored, and CropBox is intersected with MediaBox. The fixtures of the implementation prove both against PDFium.
6. Unicode, right-to-left text and missing fonts: text is drawn from embedded fonts. The only exception is a non-embedded standard 14 font, which is drawn with the Foxit fonts that `hayro` bundles. A non-embedded font outside the standard 14 is refused, never replaced silently. The fonts Iqleb bundles for generated PDFs (Noto Sans, Arabic, Hebrew; no CJK; no host-font lookup) could narrow the refusal for Latin, Cyrillic, Greek, Arabic and Hebrew text, only if the implementation records the substitution. CJK stays refused.
7. Use as a check on deck and tabular PDF output: the renderer is usable as an independent reader within the same refusal list, not as proof of layout. Deck rendering stays with the [presentation rendering record](presentation-rendering.md).

## Visual-regression plan

This plan belongs to the same implementation and is not built.

- Corpus: pdf.js `test/pdfs` and PDFBox public test files, pinned by SHA-256 in a manifest that names the pdf.js commit. Large files stay out of the repository. The harness fetches them in development and skips offline with a message. A small set of PDFs made by Iqleb (image-to-PDF output) is committed.
- References: PDFium and Poppler images are development-only, generated once, stored as hashes and PNGs in the manifest, never shipped and never run in CI. The run is offline.
- Metric: the two numbers of the [fidelity probe](#fidelity-probe).
  - A file fails when the mean difference against the stored same-engine golden exceeds 0.5 or the over-64 share exceeds 0.25 percent.
  - A file whose difference from PDFium exceeds 5 (mean) or 3 percent (share) is reported without failing.
- Cross-platform: goldens come from Linux x86_64. Windows and macOS runs stay inside the same threshold. There is no byte-identical claim.
- Hostile set: the huge-page, giant-page and truncated files above plus fuzz seeds. A fuzz crate for the adapter's pre-scan is part of the implementation.

## Consequences

- `cargo xtask deny` is unaffected now. The `hayro` graph passed the license, advisory and ban checks in both probes.
- The SBOM and the third-party notices are unaffected now. Adopting `hayro` 0.8.0 adds 75 to 78 crates (0.5.0 would add 71), the Foxit font and CGATS notices and the license texts of the graph.
- The installer contains no helper, sidecar or native library for this route, now or later.

## Recheck

The recheck is due 2027-01-25. It covers `hayro` releases, advisories and MSRV, and the Adobe, JPEG 2000 and JBIG2 primary sources. The same recheck applies on each trigger event and when the MSRV is raised.

## Verification limits

The probes ran on Linux only. These were not exercised: builds on other systems, an MSRV 1.90 compile of Iqleb with the crate added, cross-architecture determinism, large real documents and non-Latin non-embedded fonts.

## Appendix: corpus hashes (pdf.js `test/pdfs`, 2026-10-25)

- `ShowText-ShadingPattern.pdf` 13ac785e8445fbf01d5a8200e0e899daa204cdbe723b02f38f8af61ac48707bb
- `TAMReview.pdf` a6db6d2f5e4f97e1e28a5919a875a40b89e38d0229b33cc023ca4d353f3ab3ec
- `TrueType_without_cmap.pdf` 3e111eef52ce9c0d0b1da043290df4b49a5670c89891fcb3db6962edb12e35aa
- `alphatrans.pdf` 234c0ab8e9458f4d17133b08d2b66170eeb92be2a80e1508aa5117a2bf568f63
- `annotation-button-widget.pdf` f7b1c9c7b2ecb909f6b168cc1b137230076533f977a205472b212b7f0d3a78d7
- `annotation-highlight.pdf` 72b6387356ccfdfb95a0a5eff5e1ceb9b7667019807d7b04abaf64dad7ea143a
- `annotation-text-widget.pdf` 9f091ceb368ad0406094efaa6c50d5033735ee52f383e0973dc53a7467089d7c
- `arial_unicode_ab_cidfont.pdf` 049a4330710d8470896061acf7ee486735e94cef2769f6cc13fec3cb13bb65aa
- `arial_unicode_en_cidfont.pdf` 1c4a08108d8074f543c04e9b2ea2b93a842e2b29eb05ee9d99766f430fd365ab
- `blendmode.pdf` 39ce34c2d32738c7c94970fd76559ecb9efd671f5ab99e515a853674e7a824ce
- `complex_ttf_font.pdf` 4b205d3fd11e7ad2b9b86cc446561909d48dd9e0b38327cfd69d0fdeb6c28e14
- `devicen.pdf` 1fbaf094e1c714513aea19258e74269b6b5365ea769e288a8e142773f6cf2b94
- `glyph_accent.pdf` 556da20f31754bcfabd6821b39e4d97ea569fd91363a19ef9b16cdec0f95a68e
- `gradientfill.pdf` 47df49b25adf1cc4048c3ec2051f1b304535b5d99090bbfb6eaf2f7a45e0bb14
- `helloworld-bad.pdf` c3e22ea5d7e6f5b7218d76abce4284728889df516a93c1b74a82c4fd69aa1639
- `issue1055r.pdf` 72b7e38e23c71d59baaee17be567ee6b9b06eebdc280301b547e15b543c8906e
- `issue2840.pdf` 5eacce1a54086198b7eb7513bfbfd0254dc651ce4be94bcfe75369001a8395b3
- `issue3214.pdf` 9d39b20224377279563a019808163105147486b63f09f7d37ee33f62d4fb11b5
- `issue6108.pdf` f9846b2beec7d75bec4c9dd0f1a9ff8f81915f87c1d122c551e7fe4f066d94bc
- `mmtype1.pdf` 6e08f0e3f64ed302f00572e2c4e391614df98cc9fa9d5e40538d495aa1a2063c
- `noembed-eucjp.pdf` cadd5b9a27e2de9a11a0cf29b20724cb0f63643387be5e690de35ca35922e45c
- `noembed-identity-2.pdf` 457ee3ddbb36b2c42ac3f7bad8d595694d606a31cf0e925cff53c22969eb731f
- `noembed-identity.pdf` b9bdcc78758415331a3f94c0d05a45fd605c462f907da38ec1e79be1fe37517b
- `noembed-sjis.pdf` 13fd4811beaf0390d313847e23839db237d1fb65efc839f6d9f534ea52311c95
- `rotated.pdf` 08c31db1ebd2345d1dcdcd3ee2baffe47845db76e9911a823ad9ed8638b5a294
- `rotation.pdf` 5087c2afe763d145537d652bb3bc6c321ace3a267b2679ae2c178add3ba7f1d9
- `shading_extend.pdf` f71e22d120201b289e5fad9609060bb06611db387921e946878aef35db079774
- `simpletype3font.pdf` a5697cbc51c19816944658b91e3a41f86e98ae63fbd1007798994b073385aef1
- `standard_fonts.pdf` 4d48fc12e619a823bf70b3a4d8e9d916a85683ecb176d138af66a57351bd21f9
- `transparent.pdf` 5cc2708008e30acdf87f1a7fcebc1edf6b8497beeb29d94c56bc63c9b2742bba
- `zerowidthline.pdf` cc3ee77c644b2824af036500a2c69955d27869ea03773eeebe75ab4dc142ac3d
