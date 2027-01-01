# Document interoperability

This page records how the document routes were checked against programs that share no code with Iqleb. It holds two checks: a script that converts documents of pandoc and LibreOffice in both directions, and a set of files exported by LibreOffice and Chromium.

The routes are described in [Word, Markdown and markup](../reference/formats/documents/word-markdown-and-markup.md), [PDF conversion](../reference/formats/documents/pdf-conversion.md) and [HTML, ebooks and mail](../reference/formats/documents/html-ebooks-and-mail.md). Both checks ran on Linux. An earlier Windows run used other, synthetic fixtures. The checks do not cover Microsoft Word, the packaged desktop app or other systems.

## pandoc and LibreOffice, both directions

### Conditions of the script run

| Item | Value |
| --- | --- |
| Date | 2026-12-30 |
| System | Linux |
| Iqleb | release build |
| Programs | pandoc 3.1.3, LibreOffice 24.2.7.2, Python 3.13.18 |
| Files | written by the two programs during the run from the script's own text; nothing is downloaded or committed, so no outside license applies |
| Result | 15 checks, no difference from the expected outlines |

### Run the check

```sh
cargo build --release -p iqleb-cli --locked
python3 -I scripts/corpus/check-documents.py target/release/iqleb < /dev/null
```

The script exits 1 on any difference.

### What is compared

The script writes one invented Markdown document with two headings, a paragraph with bold, italic and a link, an Arabic paragraph, a nested bullet list and a table.

| Direction | Steps |
| --- | --- |
| Read | pandoc turns the document into DOCX, ODT, RTF, EPUB, HTML, FB2, reStructuredText, AsciiDoc and a Jupyter notebook. LibreOffice turns it into two PDF files, one with the list and one with the table. Iqleb converts each file to Markdown |
| Write | Iqleb converts the Markdown to DOCX, ODT, HTML and EPUB |

pandoc reads every output. The script compares headings, paragraphs, lists and their nesting, tables and their header and body cells, bold, italic and link targets with the whole expected outline. A missing, added, changed or split part therefore fails the check.

RTF, FB2, reStructuredText, AsciiDoc and notebooks are input formats only, and Iqleb writes no PDF from a document. The script therefore checks them in the read direction only.

### Accepted differences

The expected outlines allow these differences:

- pandoc writes the bullets of RTF and FB2 as text, so those lists read back as paragraphs that begin with the bullet.
- The header row reads as bold from ODT, whose header style is bold. It also reads as bold from HTML and FB2, because Iqleb reads a header cell of those formats as bold.
- pandoc starts AsciiDoc sections one level down, because the first level is the document title.
- In the PDF, bold and italic are not carried.
- In the PDF, the link takes the full stop after its last word, because Iqleb [links whole words](../reference/formats/documents/pdf-conversion.md).
- In the PDF, the nested item becomes a third item of the outer list, because LibreOffice tags it as a list of its own, not as part of the second item.
- Iqleb's ODT output writes the header row of the Markdown table as an ordinary row, so pandoc reads it as a body row under an empty header row, as [documented](../reference/formats/documents/html-ebooks-and-mail.md). HTML and EPUB output mark the header row.

### Not checked by the script

- Footnotes, code blocks, images, task lists, definition lists and ordered lists.
- Superscript and other run formatting, document metadata, text direction and link titles.
- Plain-text output and the notes that Iqleb prints.
- A PDF page that holds both a bullet list and a table without borders. The script writes the two in separate PDF files.
- Microsoft Word.

The AsciiDoc reader has a known defect outside these checks, and it prints no note for it. The text of a footnote stays in the sentence in square brackets. The marks for subscript, superscript, strikeout and highlight stay in the text.

## Files exported by LibreOffice and Chromium

This check covers the five routes `docx -> markdown`, `docx -> plain-text`, `markdown -> docx`, `markdown -> plain-text` and `pdf -> docx`. It classifies common exporter PDFs as supported, warned or refused against the reader contract in [PDF to Word](../reference/formats/documents/pdf-conversion.md#pdf-to-word-reflow-pdf-rightarrow-docx).

### Conditions of the export run

| Item | Value |
|---|---|
| Date | 2026-11-24 |
| System | Ubuntu 24.04.5 LTS, Linux 6.18.44 |
| Iqleb | `cargo build -p iqleb-cli --locked` (dev profile), `iqleb 0.1.0`, rustc 1.97.0 |
| Exporters | LibreOffice 24.2.7.2 420(Build:2) Writer and Draw; Chromium 158.0.8127.36 (Skia/PDF m158) through Playwright `page.pdf` |
| LibreOffice as reader | 24.2.7.2, `soffice --headless --convert-to txt:Text` and `html` |
| pandoc as reader | 3.1.3, `-f gfm -t json` and `-f docx -t json` |
| Python as reader | 3.13, `zipfile` and `xml.etree` for the OOXML |
| poppler as reader | 24.02.0, `pdffonts`, `pdfimages` and `pdftotext` |

### Fixtures

The sample page is one HTML page that the repository owns, [`interop-libreoffice-writer.html`](../../core/tests/fixtures/docx/interop-libreoffice-writer.html). It holds:

- a heading, a paragraph with Markdown punctuation and a subheading
- a bullet list and a numbered list
- a two-row table and a link
- an Arabic right-to-left paragraph, and Latin and Greek text

The fonts embedded in the PDFs are subsets of Liberation Serif, FreeSans, FreeSerif, OpenSymbol and DejaVu Sans, all free fonts that permit embedding.

| File | SHA-256 | Producer and command |
|---|---|---|
| `core/tests/fixtures/docx/interop-libreoffice-writer.docx` | `9adb8c1f19ecdf2a36310cad84c9cf49d4f13ba13527b89a181ec0cd8419d433` | `soffice --headless --infilter="HTML (StarWriter)" --convert-to 'docx:MS Word 2007 XML' interop-libreoffice-writer.html` |
| `core/tests/fixtures/pdf/interop-libreoffice-writer.pdf` | `5bf30f1455f33eb6582e3902296b0a1e399d38de9b3d42ed8e58e7875edf40f2` | the same with `--convert-to pdf:writer_pdf_Export` (tagged PDF 1.7, TrueType WinAnsi fonts) |
| `core/tests/fixtures/pdf/interop-libreoffice-encrypted.pdf` | `f29facb1780accf97d63d5fb307ed0b59134b7a8f7cae19060bfb08a54813314` | `writer_pdf_Export` with `{"EncryptFile":{"type":"boolean","value":"true"},"DocumentOpenPassword":{"type":"string","value":"secret"}}` (RC4) |
| `core/tests/fixtures/pdf/interop-libreoffice-scanned-jpeg.pdf` | `79018732512de054b762592151760d54c7ddb58b9cfe4defbd349583785c8963` | `pdftoppm -r 100 -jpeg -singlefile` of the Writer PDF, then `soffice --headless --convert-to pdf scan.jpg` (one full-page DCT image) |
| `core/tests/fixtures/pdf/interop-libreoffice-scanned-flate.pdf` | `08c18b1b7126216105f97762f02d83b183791b98518a36a7e0097aab32fc89cf` | `pdftoppm -r 100 -png -singlefile`, then `soffice --headless --convert-to 'pdf:draw_pdf_Export:{"UseLosslessCompression":{"type":"boolean","value":"true"}}' scan.png` (one Flate image) |
| `core/tests/fixtures/pdf/interop-libreoffice-table-beside-text.pdf` | `8c14931c64b852d4f458650e58ac7c9bd7d14241267544730de98247fcc25d62` | Writer PDF of `Intro.`, a bordered header-plus-two-row table and `After.` |
| `core/tests/fixtures/pdf/interop-chromium-kerned-table.pdf` | `e6c3f3401be87b5394fa5ac1f2b26fb46ac854ff5e68050cf66f6bb3dcdd3140` | Chromium print (`page.pdf({format: 'A4'})`) of a bordered four-row table Name/Value, Alpha/42, Beta/7, Gamma/19 (CID TrueType, Identity-H) |
| `core/tests/fixtures/markdown/interop-sample.md` | `617bcdcc517f76aed5f878ecf38238612aca25845c2b70dcd7e1767b8860fb3f` | hand-written: headings, emphasis, code, an escaped `*`, a link, lists, a pipe table, Arabic, Greek, a block quote and a footnote |

These exports were run as well and are not committed:

- the PDF/A-1b, PDF/A-2b, PDF/UA and untagged Writer exports (`SelectPdfVersion` 1 and 2, `PDFUACompliance`, `UseTaggedPDF` false)
- a Chromium print of the whole sample page

LibreOffice writes a creation date into each PDF, so a rerun of an exporter gives other bytes.

### Results

Every conversion ran as `iqleb convert --json --to <target> -o <fresh path> <fixture> < /dev/null`. PASS means that the independent readers found every expected phrase in order and the structure listed.

| Check | Result | Command | Evidence |
|---|---|---|---|
| D1 docx -> markdown | PASS | `--to markdown` on the Writer DOCX | pandoc reads headings h1 `Quarterly Report`, h2 `Details`, four list items, the table `Name, Value / Alpha, 42`, one link `https://example.com/docs`; no CRLF. Notes: `metadata`, `paragraph named style` |
| D2 docx -> plain-text | PASS | `--to plain-text` on the Writer DOCX | all phrases in order, LF only, table as `Name \| Value` and `Alpha \| 42` |
| D3 markdown -> docx | PASS | `--to docx` on `interop-sample.md` | OOXML: heading styles `IqlebHeading1` and `IqlebHeading2`, one 2x2 table, one hyperlink, `w:bidi` on the Arabic paragraph only. LibreOffice reopens it (`txt:Text`: all phrases in order; `html`: one `h1`, one `h2`, one table, four `li`, the link, one `dir="rtl"`). pandoc reads h1 and h2. Notes: `block quote`, `footnote reference`, `footnote definition` |
| D4 markdown -> plain-text | PASS | `--to plain-text` on `interop-sample.md` | all phrases in order, LF only; the footnote body and the quoted text are kept as text with the same notes as D3 plus `document formatting` |
| D5 pdf -> docx, Writer PDF | PASS, supported | `--to docx` on the Writer PDF | 12 paragraphs in source order, the link and the Arabic text kept; LibreOffice reopens the DOCX with every phrase. The two-row table reads as the lines `Name Value` and `Alpha 42`, as documented for a table of fewer than three rows beside text. Only note: `PDF fixed-page geometry` |
| D5 pdf -> docx, PDF/A-1b, PDF/A-2b, PDF/UA, untagged | PASS, supported | the same on each export | same 12 paragraphs, link and only note as the Writer PDF |
| D6 JPEG scan | PASS, warned | `--to docx` on the JPEG scan | exit 0, one picture, no text, notes `image-only page` (non-editable fallback) and `PDF fixed-page geometry` |
| D6 Flate scan | PASS, refused | `--to docx` on the Flate scan | exit 1, `unsupported-content at pdf-contents`: page 1 has no text and only images that are not JPEG; no DOCX written. The scan is not offered as editable text and no OCR is run |
| D6 encrypted | PASS, refused | `--to docx` on the encrypted PDF | exit 1, `encrypted at pdf-budget`, with the advice to print an unprotected copy; no DOCX written |
| D6 LibreOffice table beside text | PASS | `--to docx` on the table-beside-text PDF | exit 0, `Intro.`, one `w:tbl` with the header and two rows, then `After.`; the cells of a row, drawn a few points apart, are cut at the column rules |
| D6 Chromium print | FAIL, refused | `--to docx` on the Chromium PDF | exit 1, `text sits side by side`. Chromium draws `Value` as `V`, a `Td`, then `alue`, and that split inside a cell defeats table detection; a header word with no kerning pair converts. Current builds convert this file; see [the kerned table](#the-kerned-table). Chromium prints of headings, lists, links, Arabic and Greek paragraphs without a table convert |
| D7 refusal keeps the existing output | PASS | `--overwrite --to docx` of the encrypted PDF onto an existing file | exit 1, the existing file's SHA-256 unchanged |
| D8 sources unchanged | PASS | SHA-256 of every fixture before and after the run | unchanged |

The refused rows publish no DOCX, and their messages name the limit, so no refusal promises editable text. The FAIL row is a refusal of a file that the contract says converts, not wrong output.

A Windows run on 2026-10-08 with synthetic fixtures gave 9 PASS and 1 FAIL. The FAIL was a PDF page that held only a Flate image and converted to an empty DOCX. Such a page is now refused, as the D6 Flate scan row shows.

### The kerned table

The Chromium print of the kerned table, refused in the run of 2026-11-24, converts to a Word table in current builds. The test `chromium_kerned_table_header_converts_to_a_table` checks it.

### Not checked with the exports

- Microsoft Word, the packaged Windows app, and these files on systems other than Linux. They need a desktop host and a selected release candidate.
- Visual right-to-left rendering. Only the `w:bidi` marker and LibreOffice's `dir="rtl"` were checked, not how the page looks.
- Pagination, fonts and layout. The contract does not promise them.

### Tests

[`core/tests/pdf_exporter_outcomes.rs`](../../core/tests/pdf_exporter_outcomes.rs) and [`core/tests/docx_libreoffice_interop.rs`](../../core/tests/docx_libreoffice_interop.rs) pin the D1, D2, D5 and D6 outcomes of the committed fixtures, with the kerned table as converted.

The read-back by LibreOffice and pandoc is not part of `cargo test`. Rerun it with the commands above.
