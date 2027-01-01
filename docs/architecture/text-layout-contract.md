# Text layout and limits contract

This page states the layout rules, font fallback, limits and test corpus that apply to every route that writes text into a PDF: tabular to PDF and deck to PDF. The reasons and the dependency evidence are in the [text layout decision](decisions/text-layout-shaping-font-policy.md).

This contract registers no format. Routes that depend on it ship as beta until [recheck R1](decisions/text-layout-shaping-font-policy.md#rechecks) in that decision.

Rules for users of each route are in [Printing a table to PDF](../reference/formats/tabular/pdf-print.md#printing-a-table-to-pdf-beta) and [Slide rendering](slide-rendering.md).

## Layout

Fonts:

- The bundled set from the decision (Noto Sans, Arabic, Hebrew) is used in a fixed fallback order, with no host fonts, no locale-dependent choice and no synthetic styles. Slides also use [Carlito and Arimo](#bundled-font-files).
- CJK is not bundled; see the [decision](decisions/text-layout-shaping-font-policy.md#cjk-is-not-bundled).

Direction and lines:

- Paragraph direction is automatic (first strong letter) unless the route states one. Tabular cells are always automatic.
- Runs are shaped per script and direction, and lines are reordered visually.
- Line breaks follow UAX #14. A segment wider than the line breaks at grapheme boundaries.
- Combining marks never separate from their base.

Pages:

- Page size, orientation and margin are layout, not content edits.
- When the columns of a printed table are wider than the page, they are split, in order, into bands: groups of neighboring columns that each fit the width inside the margins. Every page of the first band is printed, then every page of the next. See [Columns and bands](../reference/formats/tabular/pdf-print.md#columns-and-bands).
- A row of a printed table never splits across pages. A row taller than a page is refused.

### Column order

The columns of a printed table keep their order from left to right, and a right-to-left cell is reordered inside its cell only.

The exception is a source sheet that is marked right-to-left. Column 1 is then at the right edge, bands are taken from column 1 and placed against the right margin, and every line is right-aligned in its cell. These marks count:

| Source | Mark |
|---|---|
| `.xlsx` | `sheetView rightToLeft` |
| `.ods` | table `writing-mode` `rl-tb` |
| `.xls` | WINDOW2 `fArabic` |
| `.xlsb` | BrtBeginWsView |

Delimited text carries no such mark, so CSV and TSV always lay out left to right, whatever the first strong direction of the header row. A header's direction is cell content, never a sheet property.

### Text extraction

The output keeps logical text extractable without `ActualText`, because Poppler and MuPDF did not apply `ActualText` to these pages:

- Shaping runs at the monotone-characters cluster level, so a glyph covers the fewest characters.
- Each distinct pair of glyph and text gets its own CID, and a `CIDToGIDMap` stream points it at the glyph. `ToUnicode` is therefore exact even when one glyph shows different text.
- A right-to-left run is written in visual order inside `/ReversedChars BMC`, as Chromium does.
- The widest glyph of a cluster carries its text. Any other glyph of the cluster, such as the dots Noto Sans Arabic draws separately, carries no text and is drawn as an outline path.

### PDF profile and reproducible bytes

The profile is PDF 1.7. The output is byte-reproducible: there are no random values, the trailer holds no `/ID` entry and the file holds no dates, and the subset tags and the object order are deterministic. If a trailer ID is ever added, it must be fixed or derived from a content hash, never random.

## Pipeline

1. Refuse over-limit input, then split into paragraphs.
2. `unicode-bidi` resolves levels per paragraph.
3. Split level runs into font runs by cmap coverage along the fixed fallback chain (Noto Sans, Noto Sans Arabic, Noto Sans Hebrew). A character with no strong direction stays with the face of the text before it in the same run when that face covers it. Script itemization uses `harfrust::unicode::script`.
4. `harfrust` shapes each run with script and direction set by the run.
5. `icu_segmenter` gives line-break opportunities.
6. Reorder lines visually, place glyph runs, fill pages.
7. Subset each used font with `subsetter`, then write the Type 0 fonts and their `ToUnicode` maps.

In a slide, the Carlito or Arimo face that stands in for the font of the deck comes first in the chain of step 3. The code is in `core/src/table_pdf/` for tables and in `core/src/slide_render/` for decks.

A table PDF keeps the shaping plan of each face, script and direction until the process ends, because building one costs more than shaping a cell. The number of plans is limited by the number of scripts, not by the text.

A PDF number is its value rounded to four decimal places. `real` rounds the product of the value and 10,000 to a whole number, because `{:.4}` is much slower. The product is rounded to the nearest `f64`, so it can reach a half but never cross it. Therefore only a product that is exactly a half, or 1e12 and more, goes through `{:.4}`.

## Missing glyphs

A character no bundled face covers (CJK, Hangul, emoji, private use) prints the notdef box of the face in use, and maps to U+FFFD in `ToUnicode`. One `missingGlyphs` note gives the count and the first 20 code points, each with its page or slide. Nothing is dropped silently.

## Limits

The input text limits are checked before the text they cover is shaped. Shaped glyphs and pages are counted during layout, before the PDF is written, and output bytes are counted as the file is written. Exceeding one refuses the conversion with a stable code and preserves the source and any existing destination. The values are initial starting points.

| Limit | Initial value |
|---|---|
| Input text per document | Tables: 16 MiB of exported CSV text in UTF-8, checked before shaping. Decks: 16,777,216 characters (16 x 1,024 x 1,024) |
| Code points per paragraph or cell | 1,000,000 |
| Shaped glyphs per document | 8,000,000, counted after shaping |
| Pages or slides | 5,000; a ceiling that refuses, never truncates |
| Table row height | one page; a taller row is refused |
| Bidi embedding depth | the UAX #9 limit of 125; deeper embeddings follow the algorithm's overflow rule (ignored, bounded work) and are not refused |
| Output bytes | 9,999,999,999 (`MAX_PDF_BYTES`), counted as the file is written |
| Unbreakable string | broken at grapheme boundaries at the line or cell width; in a table, one too long to fit a page is refused as a row taller than a page |

Cancellation is checked before every page and every font subset. While the text is laid out, it is also checked for every table row and, in decks, for every slide, object and paragraph.

Only bundled fonts are embedded. A change to the bundled set must keep the font files within 16 MiB in total; no code checks this. Layout work has no counter of its own: the text, glyph and page limits bound it.

## Corpus

The corpus is a set of CSV files under `core/tests/fixtures/text-layout/`, exercised by `core/tests/table_pdf/`:

| File | Content |
|---|---|
| `mixed-rtl-ltr` | Arabic, Hebrew and Latin with digits and punctuation, a paragraph that ends in Latin, a parenthesized Latin term inside Hebrew, nested and Latin-adjacent bracket pairs |
| `arabic-joining` | all joining classes, lam-alef and other ligatures, tashkeel, tatweel |
| `combining-marks` | decomposed accents, Hebrew points, Arabic marks |
| `ligatures` | `fi`, `ffi`; extraction returns the letters |
| `cjk-and-hangul` | Han, kana and Hangul, which take the missing-glyph path with the note (CJK is not bundled) |
| `wide-table` | columns wider than the page, right-to-left cells |
| `unbreakable` | a 2,000-character token, a long URL and a long Arabic word |
| `missing-glyphs` | emoji and private-use code points, with placeholder and report |
| `header-only` | the empty table |

Two cases are generated by the tests: a 100,000-character token that cannot fit one page, which is the row-height refusal, and a table over the page ceiling. `pinned.csv` and `rtl-sheet.xlsx` have the expected PDF beside them, and the tests compare the output byte for byte.

### Checks

The full check of this text stack runs offline:

1. Render every file in two independent viewers and inspect every page. The viewers, for example Poppler and MuPDF or PDFium, are test-only tools and are never linked.
2. Extract the logical text with an independent tool and compare it with the source.
3. Run three fresh-process conversions with host fonts hidden and the network blocked, and compare the SHA-256 values.
4. Run `cargo xtask deny` on the real graph.

The automated tests cover parts of it:

- Extraction: the text of the corpus PDFs is read back with a reader in the test code, not with an independent tool, and compared with the source.
- Repeated output: a table converted twice in one process gives identical bytes, and four decks give identical bytes in three fresh processes (`core/tests/slide_render/determinism.rs`). Two table PDFs are compared with their expected files.

No test compares a table PDF with a viewer. Arabic joining and mark placement stay unverified, as the [decision](decisions/text-layout-shaping-font-policy.md#unverified-counts-as-not-free) states.

## Bundled font files

The fonts are committed under `core/fonts/` with their license texts. The distributed third-party notices list each face's OFL-1.1 text with its copyright line.

The Noto files are unmodified hinted TTF builds from `notofonts.github.io` at `main`, fetched 2026-10-26. The Carlito and Arimo files are unmodified, from `googlefonts/carlito` and `googlefonts/Arimo` at `main`, fetched 2026-10-27.

| File | Bytes | SHA-256 | License text |
|---|---|---|---|
| `NotoSans-Regular.ttf` | 621,572 | `478c558ea716033cd60c03438f628dfa75694dcf6b5f6d505a2f05fd2b4f3823` | `NotoSans-OFL.txt`, Copyright 2022 The Noto Project Authors |
| `NotoSansArabic-Regular.ttf` | 234,892 | `bdff3e5659d67e67def05b33f749683b9376ae819d65d3dd62ac4640b3aaef48` | `NotoSansArabic-OFL.txt`, Copyright 2022 The Noto Project Authors |
| `NotoSansHebrew-Regular.ttf` | 26,860 | `cdefaf8efd47045f6820928eba84db5bed7557539328952b5f828315485e02ee` | `NotoSansHebrew-OFL.txt`, Copyright 2024 The Noto Project Authors (the license file says 2022) |
| `Carlito-Regular.ttf` | 628,032 | `f6418f708baede9789daef5d458c0f53d2a888af9820e8062934e504fedc6595` | `Carlito-OFL.txt`, Copyright 2013 The Carlito Project Authors, Reserved Font Name "Carlito" |
| `Carlito-Bold.ttf` | 682,468 | `bb5d20f79b82599ec72983597437373a80f2d2085fa91fc144fd74e876a594db` | `Carlito-OFL.txt` |
| `Carlito-Italic.ttf` | 615,236 | `0b019225e58d702bfedcbd35c21696769f8ee115cb6343f84c2f240312450d1c` | `Carlito-OFL.txt` |
| `Carlito-BoldItalic.ttf` | 808,508 | `b32928186c119599e03ca6a1ffc680fdcb7fac95772f4b95d989cf6cd3861517` | `Carlito-OFL.txt` |
| `Arimo-Regular.ttf` | 478,712 | `41b22bc8f0b51f932825d37bc55b5eb6ba67dfe599a626e4aff2b43b624f9f8c` | `Arimo-OFL.txt`, Copyright 2026 The Arimo Project Authors (the file as fetched) |
| `Arimo-Bold.ttf` | 485,872 | `d7a8b187cf8444d4cfee102e8eae9e3043682fd5106d5d33ed677fe268a0e2ba` | `Arimo-OFL.txt` |
| `Arimo-Italic.ttf` | 502,332 | `ffdf690e4357a392e4edcc3df0b3adb0302920f75e54f2e6eec355afbe7edcba` | `Arimo-OFL.txt` |
| `Arimo-BoldItalic.ttf` | 508,508 | `77c967d49d4ef4a63c39fbcd1e27892102e503e35a20983cb058430c4f268b34` | `Arimo-OFL.txt` |

The Carlito and Arimo faces (about 4.7 MB) are used only by the slide renderer, which substitutes them for Calibri and Arial ([slide rendering](slide-rendering.md#fonts)). They are the files listed in the [presentation rendering decision](decisions/presentation-rendering.md#fonts), and their byte sizes match that decision's table.

### Carlito Reserved Font Name

A subset of Carlito embedded in a generated PDF keeps the name "Carlito". Iqleb must not write a subsetted Carlito to a font file of its own under that name. The reasons are the license text, the use Iqleb makes of the font and the OFL FAQ. The FAQ is the license authors' own reading, not legal advice.

`core/fonts/Carlito-OFL.txt` names "Carlito" as a Reserved Font Name (first line). Its condition 3 reads: "No Modified Version of the Font Software may use the Reserved Font Name(s) unless explicit written permission is granted by the corresponding Copyright Holder. This restriction only applies to the primary font name as presented to the users." Its definition of "Modified Version" is "any derivative made by adding to, deleting, or substituting -- in part or in whole -- any of the components of the Original Version, by changing formats or by porting the Font Software to a new environment" (same file).

Iqleb does the following with the font:

- The four committed `Carlito-*.ttf` files are unmodified.
- The slide renderer embeds a subset in each generated PDF that uses the font. `core/src/slide_render/pdf.rs` calls `subsetter::subset` and writes the font under `/BaseFont` and `/FontName` `<subset tag>+<source.name>`, where `source.name` is `Carlito-Regular`, `-Bold`, `-Italic` or `-BoldItalic` (`core/src/slide_render/fonts.rs`). So the primary name in the PDF is still "Carlito".

The [OFL FAQ](https://openfontlicense.org/ofl-faq/) (version 1.1-update8, November 2026, read on 2026-12-23) says:

- Entry 1.12, "So can I embed OFL fonts in my document?": "Yes, either in full or a subset. The restrictions regarding font modification and redistribution do not apply, as the font is not intended for use outside the document."
- Entries 2.6 and 2.10 treat a subsetted webfont as a modification that may not normally keep a Reserved Font Name, and say that webfonts differ from "embedded fonts in a PDF".
