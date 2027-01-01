# Text layout, shaping and font policy for generated PDFs

This record states which libraries, in-house code and fonts Iqleb uses to lay out text in the PDF files it writes, and the license, patent and maintenance evidence behind them.

Status: accepted. Evidence date: 2026-10-25, from crates.io metadata, published crate sources, a clone of the RustSec advisory-db at its 2026-10-24 head and the repository's `deny.toml` of that date. Later findings carry their own dates. Recheck every row before adopting a newer release (see [Rechecks](#rechecks)).

The evidence is what the [dependency selection gate](../document-formats/6-dependency-selection-gate.md) requires. Rule numbers in this record are those of [Choosing a dependency](../../engineering/dependency-policy.md#choosing-a-dependency). The layout rules, limits, fallback chain, missing-glyph path and corpus are in the [text layout contract](../text-layout-contract.md).

## Decision

Iqleb composes a pure-Rust stack with in-house layout and in-house PDF font objects. It bundles Noto Sans under OFL-1.1 and reads no host fonts. Where the evidence allows two readings, the more conservative one applies. This record registers no format.

| Concern | Choice |
|---|---|
| Shaping | `harfrust` 0.16.2 (MIT) |
| Bidirectional text | `unicode-bidi` 0.3.18 (MIT OR Apache-2.0), UAX #9 over logical text |
| Line breaking | `icu_segmenter` 2.4.0 (Unicode-3.0), UAX #14 only; `unicode-linebreak` 0.1.5 is the fallback |
| Font metrics, cmap, outlines and script lookup | `harfrust` |
| Font subsetting | `subsetter` 0.2.6 (MIT OR Apache-2.0), without its `variable-fonts` feature |
| PDF writer | in-house, extending `core/src/image_pdf/`; `pdf-writer` 0.15.0 only if the in-house PDF font objects pass about 600 lines |
| Layout, tables, pagination, limits | in-house; `cosmic-text` is the fallback if in-house layout passes about 1,500 lines |
| Fonts | Noto Sans, Noto Sans Arabic and Noto Sans Hebrew, OFL-1.1, embedded with `include_bytes`; no CJK face ([why](#cjk-is-not-bundled)) |

- The evidence of 2026-10-25 also covers `skrifa` (MIT OR Apache-2.0) for font metrics and the cmap, and `icu_properties` for script itemization. The code uses neither, because `harfrust` provides both functions.
- Only variation coordinates and CFF2 fonts need the `variable-fonts` feature of `subsetter`. Without it, `skrifa`, `write-fonts` and a second `read-fonts` are not in the dependency graph.

### Beta status

The routes that depend on this stack, tabular to PDF and the deck routes, ship as beta until [R1](#rechecks), the recheck that reads the unverified patent and license statements, records each primary source. A row whose source contradicts the statement then becomes unsupported, and the dependent routes are re-planned.

The statements that could not be read from a primary source are listed under [Unverified](#unverified-counts-as-not-free): Adobe's revocable ISO 32000-1 grant, and the OpenType, Unicode algorithm and OFL FAQ statements. They do not change the choice, for these reasons:

- No claim is known for any of them.
- The PDF exposure already exists in the shipped image-to-PDF writer.
- The same exposure applies to every option, so it does not separate them.

## Alternatives

"Buy" is the code a library brings and "build" is the code written in-house. MSRV is the minimum supported Rust version; the repository's is 1.90. Maintenance dates are the latest release as of 2026-10-25.

| Option | Licenses (SPDX) | Size (buy / build) | Security surface | Maintenance | MSRV | Verdict |
|---|---|---|---|---|---|---|
| A. Compose | MIT; MIT OR Apache-2.0; Unicode-3.0 (all allowed by `deny.toml`) | about 175k lines / about 2,000 lines | see [the chosen stack](#the-chosen-stack) | see [the chosen stack](#the-chosen-stack) | highest in the graph 1.88 (probe) | Chosen |
| B. `cosmic-text` 0.19.0 | MIT OR Apache-2.0 | Buys most layout (about 1.5k fewer in-house lines) | pins `harfrust ^0.5` and `skrifa ^0.40`, so a second shaper and parser generation; `fontdb` host-font discovery; text-editor oriented; no per-call work, glyph or page budget | 2026-04-22 | 1.89 | Not chosen: host-font discovery, no per-call budgets, stale pins. Fallback as stated in the decision |
| C. Parley 0.12.0 + `krilla` | Apache-2.0 OR MIT; MIT OR Apache-2.0 | Buys layout and writer | `fontique` enumerates system fonts; no work budget; `krilla` 0.8.2 needs Rust 1.92; 0.7.0 (1.89) pins `pdf-writer ^0.14`, `skrifa ^0.37` and has optional `rustybuzz` | parley 2026-10-09; krilla 2026-06-04 | 1.88 / 1.92 | Not chosen: current `krilla` fails the MSRV, and older `krilla` pins a stale graph |
| D. Typst 0.15.1 + `typst-pdf` | Apache-2.0 | Buys everything | large graph (13 direct dependencies for `typst` alone); no allocation, page or work budget ([Markdown-to-PDF decision](markdown-pdf-decision.md)) | 2026-07-17 | 1.92 | Not chosen: fails the MSRV, no work budget |
| E. `printpdf` 0.12.8 | MIT | Buys writer and experimental HTML layout | random trailer IDs, host font scan, discarded I/O result, layout errors as warnings ([Markdown-to-PDF decision](markdown-pdf-decision.md)) | rechecked 2026-09-05 | 1.88 | Not chosen: random IDs, host font scan |
| F. `rustybuzz` 0.20.1 + `ttf-parser` 0.25.1 | MIT; MIT OR Apache-2.0 | n/a | both archived | rustybuzz 2024-11-12, ttf-parser 2024-11-29 | n/a | Not chosen: `unmaintained` advisories RUSTSEC-2026-0206 and RUSTSEC-2026-0192, which fail `cargo deny` (rule 3 requires maintained) |
| G. `swash` 0.2.10 | Apache-2.0 OR MIT | Buys a shaper | conformance with HarfBuzz tests not shown by any primary source | 2026-07-17 | none declared | Not chosen: conformance unverified; `skrifa <=0.44` pin |
| H. Shaping in-house | n/a | Builds OpenType GSUB/GPOS plus Arabic and Indic engines, tens of thousands of lines | none | n/a | n/a | Not chosen: rule 2 (hard) |
| I. Unsupported | n/a | 0 | none | n/a | n/a | Taken only if R1 contradicts an unverified row |

### The chosen stack

Size, as measured for option A:

- Bought: about 170k lines of parsing and shaping (`harfrust` 42k, `read-fonts` 86k, `skrifa` 41k) and 5k lines for bidirectional text.
- Built: about 2,000 lines, of which itemization and reordering 700, PDF font objects 500, table and pagination 600, and limits 200.

Security surface:

- `harfrust`, `read-fonts`, `skrifa` and `pdf-writer` use `#![forbid(unsafe_code)]`.
- `harfrust` has work and allocation budgets for font preprocessing (`budget.rs`).
- `unicode-bidi` has one `unsafe` block, in its `level` module. `icu_segmenter` has two, in its LSTM matrix code, which is not on the line-break path.
- Font parsing reads only the bundled fonts, which Iqleb controls, never a font from the input.
- There are no build scripts, no native code and no OS calls, so the stack is pure Rust on Windows, macOS and Linux.

Latest releases as of 2026-10-25: `harfrust` 0.15.0 on 2026-10-22, `subsetter` 0.2.6 on 2026-06-04, `icu_segmenter` 2.4.0 on 2026-10-22, and `unicode-bidi` 0.3.18 on 2024-12-16 (slow, no advisory).

### Dependency footprint

The footprint of option A was measured on 2026-10-25 in a scratch crate outside the repository with `rust-version = "1.90.0"`. It includes `skrifa` and the default features of `subsetter`, so it is larger than the graph Iqleb uses.

- The graph has 63 packages. 22 crate names were new to `Cargo.lock`: `harfrust`, `read-fonts`, `skrifa`, `font-types`, `write-fonts`, `kurbo`, `euclid`, `subsetter`, `unicode-bidi`, `icu_segmenter` with its two data crates and `icu_locale_fallback*`, `core_maths`, `polycool`, `arrayvec`, `bytemuck_derive`, `unicode-script`, and `pdf-writer` in the probe only.
- Dropping `unicode-script` and `pdf-writer` removes two.
- `subsetter` pins `skrifa 0.42`, so `skrifa` and `read-fonts` appear twice in the probe, which is a `multiple-versions` warning and not a failure. Building `subsetter` without `variable-fonts` removes both duplicates.
- The `icu_*` crates move from 2.3.0 to 2.4.0 together.
- `cargo deny check licenses advisories bans sources` on that graph with the repository's `deny.toml` prints `advisories ok, bans ok, licenses ok, sources ok`. The result that counts is the one against the real lockfile.

## Evidence

### Licenses and restrictions

- `harfrust`: MIT, "Copyright (c) HarfBuzz developers / 2020 Yevhenii Reizner" (`LICENSE` in the published 0.15.0 crate). No usage restriction, no network use, no telemetry.
- Noto fonts: OFL-1.1; its conditions are under [Fonts](#fonts).
  - Subsetting for embedding changes the font only inside the generated PDF, which the OFL FAQ treats as embedding in a document. On 2026-10-25 the primary FAQ pages were not reachable (HTTP 403), so that sentence comes from search excerpts of the FAQ and counts as unverified for rule 4.
  - Bundled files are unmodified, so the Reserved Font Name condition is not triggered by them.
- No option has a paid tier, a non-commercial clause or runtime network use.

### Patents (as of 2026-10-25)

PDF (ISO 32000-1):

- The search tool's excerpt of [Adobe's Public Patent License](https://www.adobe.com/pdf/pdfs/ISO32000-1PublicPatentLicense.pdf) describes a royalty-free grant for compliant implementations of ISO 32000-1:2008, revocable if the licensee sues over a Compliant Implementation, and not covering later editions.
- The page itself was unreachable (HTTP 403 through the proxy), so this is unverified and, as read, not irrevocable.
- Iqleb already writes `%PDF-1.7` for image to PDF (`core/src/image_pdf/writer.rs`), so this decision adds no new field of exposure. The project already accepts that exposure for the shipped route.

Unicode algorithms (UAX #9, #14), OpenType shaping and TrueType subsetting:

- No patent claim was found, and no primary statement of non-assertion was reachable ([unicode.org](https://www.unicode.org/policies/licensing_policy.html) returned 403). Status: unverified.
- The same exposure applies to every option above, to the `icu_*` and `unicode-*` crates that were already in the lockfile and to the in-house alternative, so it cannot separate the options. Treat it as a residual risk for maintainers to weigh.

Without primary sources, the conservative reading of rule 4 would reject all options, including the shipped `icu_*` crates. This record lists them instead of hiding them. A recheck from a network that reaches adobe.com, unicode.org and openfontlicense.org closes them.

### Maintenance and advisories

RustSec advisory-db, head of 2026-10-24:

| Crate | Advisory |
|---|---|
| `rustybuzz` | RUSTSEC-2026-0206: unmaintained, 2026-07-11, successor `harfrust` |
| `ttf-parser` | RUSTSEC-2026-0192: unmaintained, 2026-06-28, successor `skrifa` |
| `lopdf` | RUSTSEC-2026-0187 |
| `harfrust`, `swash`, `cosmic-text`, `krilla`, `pdf-writer`, `subsetter`, `unicode-bidi`, `unicode-linebreak`, `skrifa`, `read-fonts`, `fontdb`, `icu_segmenter`, `parley`, `fontique` | no entry |

The selection and the probes used `harfrust` 0.15.0. Later versions were checked as follows:

| Version | Date | Findings |
|---|---|---|
| `harfrust` 0.16.0 with `read-fonts` 0.47.0 | 2026-11-26 | licenses unchanged (MIT; MIT OR Apache-2.0), `rust-version` 1.85, no RustSec entry, and `cargo xtask deny` passes on the real graph |
| `harfrust` 0.16.2 | 2026-12-13 | declared license still MIT, `rust-version` 1.85, no RustSec entry, same `read-fonts` 0.47 requirement |

`harfrust` 0.16.2 adds `LICENSE-UNICODE`, and its README says that the Unicode data its tables are generated from is under the Unicode License v3. The same UCD and emoji tables were in 0.16.0. `Unicode-3.0` is on the `deny.toml` allow-list.

### Unicode versions

- The tables of `unicode-bidi` 0.3.18 are Unicode 16.0.0 (its generated `UNICODE_VERSION` constant).
- `icu_segmenter` 2.4.0 documents UAX #14 15.1.0 compatibility. Check the tables when adopting a version, since the newest scripts of the bundled fonts drive the requirement.

### Probe results

The probe ran `harfrust` 0.15.0 with the unmodified fonts below, in a scratch crate and not in product code:

- `office fi` (9 code points) shapes to 6 glyphs, including a three-letter `ffi` ligature glyph and the `fi` glyph.
- `e` plus U+0301 shapes to 1 glyph.
- Arabic input shapes to glyph IDs that differ from the nominal ones.
- The two-code-point `لا` stayed at 2 glyphs.

This shows that the shaping path runs and applies GSUB features. It does not prove Arabic joining, mark placement or lam-alef ligature correctness, because no viewer comparison was made. That comparison belongs to the [checks of the contract](../text-layout-contract.md#checks).

## Fonts

The files are hinted TTF builds from `notofonts.github.io` at `main`, measured 2026-10-25. Only the Regular face of each Noto font is bundled. There is no synthetic bold or italic, since faking a weight would restyle content; a Bold face can be added later.

| Face | Bytes | gzip -9 | Coverage measured by cmap | License | Bundled |
|---|---|---|---|---|---|
| Noto Sans Regular | 621,572 | 314,331 | Latin-1 191/224, Cyrillic 256/256, Greek 121/144, combining marks U+0300-036F 112/112, `fi` U+FB01 | OFL-1.1 | yes |
| Noto Sans Arabic Regular | 234,892 | 98,275 | Arabic U+0600-06FF 256/256, presentation forms-B 141/144 | OFL-1.1 | yes |
| Noto Sans Hebrew Regular | 26,860 (hinted) | not measured | Hebrew U+0590-05FF 88/112 | OFL-1.1 | yes |
| Noto Sans SC Regular (`SubsetOTF`, `noto-cjk`) | 8,331,336 | 7,202,970 | Han 20,976/20,992, Hiragana 93/96, Katakana 96/96, CJK punctuation 64/64, Hangul 0/11,172 | OFL-1.1 | no |

The set this record bundles is 883,324 bytes. The slide renderer also bundles Carlito and Arimo. The full list with SHA-256 values is in the [text layout contract](../text-layout-contract.md#bundled-font-files). SHA-256 of the files measured here: Noto Sans `478c558e…3823`, Arabic `bdff3e56…8aef48`, Noto Sans SC `faa6c9df…5ea9`. The notice inventory must pin the values of the bundled files.

### Fallback chain

The order is fixed: Noto Sans, Noto Sans Arabic, Noto Sans Hebrew. In a slide, the Carlito or Arimo face that stands in for the font of the deck comes before them. The first face whose cmap covers a character draws it. A character with no strong direction, such as a digit, a space or a punctuation mark, stays with the face of the text before it in the same run when that face covers it. There is no host-font discovery, no download and no locale lookup.

### License conditions

The source is the OFL text in the [`noto-cjk` `Sans/LICENSE`](https://raw.githubusercontent.com/notofonts/noto-cjk/main/Sans/LICENSE), read 2026-10-25; `name` table IDs 13 and 14 of each font name OFL-1.1.

- The font may not be sold by itself.
- Each bundled copy carries the copyright notice and license text.
- Modified Versions may not use a Reserved Font Name.
- The OFL does not apply to a document made with the font.

The OFL is a font license, not a Cargo license, so `deny.toml` does not check it. The third-party notices must therefore carry each face's OFL text and its own copyright line from `name` ID 0 (Hebrew reads "Copyright 2024 The Noto Project Authors"), the source commit and the SHA-256 values.

Whether embedding subsets in generated PDFs needs a further notice, and whether any file declares a Reserved Font Name, rest on the OFL FAQ and each header. The FAQ host was unreachable (HTTP 403) on 2026-10-25, so that part is unverified. A later reading of the FAQ, on 2026-12-23 and for Carlito, is in the [contract](../text-layout-contract.md#carlito-reserved-font-name).

## Unverified (counts as not free)

These statements were not readable from a primary source on 2026-10-25, when adobe.com, unicode.org, openfontlicense.org, scripts.sil.org and the OpenType specification host returned HTTP 403:

- PDF patents ([evidence](#patents-as-of-2026-10-25)): the grant read is not irrevocable in the sense of the dependency rule. The existing writer emits `%PDF-1.7`; the text writer stays at PDF 1.7 features.
- OpenType and TrueType patents: no primary grant or expiry statement was read. The stack applies no hinting bytecode.
- Patent and license terms of Unicode UAX #9 and #14: crate licenses are verified, algorithm terms are not.
- OFL FAQ and Reserved Font Names: see [License conditions](#license-conditions).

These engineering claims were not verified by the probe, which shows that the shaping path runs and nothing more: `subsetter` byte stability, Arabic joining and mark placement in two viewers, and builds of the new graph on systems other than Linux.

## Rechecks

| Recheck | Scope | Recorded result |
|---|---|---|
| R1, first due 2026-11-15, due before v0.1.0 | Read each unverified row above from its primary source, over a network that reaches those hosts, and record the evidence. Then either lift beta for the dependent routes or mark the failing row unsupported. Also run `cargo xtask deny` on the real graph. | Open |
| R2, 2027-01-25 | Crate versions, advisories and maintenance of `harfrust`, `subsetter`, `unicode-bidi` and `icu_segmenter` | None yet |

## What would change this decision

| Trigger | Effect |
|---|---|
| R1 contradicts a patent or license row | The outcome becomes unsupported, and the tabular and deck PDF routes are re-planned. |
| In-house layout passes about 1,500 lines or cannot meet cancellation | Switch to `cosmic-text` after a test of its bounds. |
| In-house PDF font objects pass about 600 lines | Adopt `pdf-writer` 0.15.0. |
| The viewer comparison shows `harfrust` Arabic or mark placement wrong, or `subsetter` output is not byte-stable | Reopen with whole-font embedding for the alphabetic faces or another subsetter. |
| The repository MSRV moves to 1.92 | `krilla` becomes a writer candidate, but it still needs layout. |
| `unicode-bidi` fails on a right-to-left line that starts or ends with Latin text, or on a bracket pair that contains another pair, or gains an advisory | Replace it with an alternative chosen in a recorded decision. |
| A CJK, Korean or Bold requirement lands | Add a face and recheck the size budget in a recorded decision. |

## CJK is not bundled

Iqleb bundles no Chinese, Japanese or Korean (CJK) face. A character that the bundled faces lack takes the [missing-glyph path](../text-layout-contract.md#missing-glyphs): the font's box, U+FFFD in the text layer and a `missingGlyphs` note, which `--fail-on-loss` refuses. When every missing character of a table PDF is Chinese, Japanese or Korean, the note says that those are not included in the bundled fonts. Host fonts and runtime download are not used.

The reasons are:

- Size. The only measured candidate, Noto Sans SC `SubsetOTF` (OFL-1.1), is 8,331,336 bytes, 9.4 times the bundled set of 883,324 bytes. gzip saves only 14% (7,202,970 bytes). Fonts are linked with `include_bytes`, so every binary would carry it, and 8 MB or more in every binary is hard to reverse. A search extract gives about 16 MiB for the CJK Regular face; the measured `SubsetOTF` file is the figure to use.
- Coverage. The candidate holds Simplified Han forms plus kana. Hangul is 0 of 11,172, and Japanese and Traditional Chinese would print in Simplified glyph forms. Full coverage (Japanese, Traditional Chinese, Korean) would roughly triple the size (estimate) and pass the contract's 16 MiB font limit.
- Repository guard. Any CJK font file is over the 1 MiB `MAX_BYTES` of `scripts/ci/staged-guard.mjs`, and its large-file allowlist (`.agents/policy/large-file-allowlist.txt`) holds no font file.
- No fetching and no host fonts. Iqleb's own code contains no networking, and the layout contract requires no host fonts and byte-reproducible output.

The license is not the obstacle. The [product boundary](../product-boundaries.md), the text layout contract and the preference for the more conservative option decide it. A CJK face joins only through a later recorded decision on its size cost: when maintainers require CJK or Korean output, or when a size budget fits a face. Until then the corpus file `cjk-and-hangul.csv` tests the missing-glyph path and not CJK text.
