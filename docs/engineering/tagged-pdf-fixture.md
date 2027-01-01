# Real tagged PDF fixture

This page describes two tagged PDF files that LibreOffice wrote, how to produce equivalent files, and how their conversion to DOCX compares with `pdftotext`. They test the inline `/Tag <</MCID n>> BDC` form of marked content with the output of a real program, not only with a content stream built in code.

## Fixtures

| File | Content |
| --- | --- |
| `core/tests/fixtures/pdf/libreoffice-tagged-plain.pdf` | Title, two headings, three paragraphs |
| `core/tests/fixtures/pdf/libreoffice-tagged.pdf` | The same kind of page with a three-item bullet list |

`core/tests/pdf_to_docx_tagged_fixture.rs` converts both files and asserts that every phrase appears in the DOCX in the order in which `pdftotext` prints it.

## Produce an equivalent file

The files are exports of LibreOffice Writer 24.2.7.2 (PDF producer string `LibreOffice 24.2`) with the tagged PDF option:

```sh
soffice --headless \
  --convert-to 'pdf:writer_pdf_Export:{"UseTaggedPDF":{"type":"boolean","value":"true"}}' \
  --outdir <dir> <document>.odt
```

The source documents are not kept. Any Writer document with headings, paragraphs and a bullet list gives an equivalent file. The export of a new two-paragraph document with this command converts the same way.

## Check that a file is tagged

Both fixtures pass these checks:

- `pdfinfo` prints `Tagged: yes`.
- Each fixture has `/MarkInfo` and two `/StructTreeRoot` mentions.
- The decompressed content streams hold inline `<</MCID n>>` sections introduced by `BDC`, such as `/Title<</MCID 0>>BDC` and `/H1<</MCID 1>>BDC`. The plain file has 6 sections, and the list file has 11.

## DOCX text compared with `pdftotext`

No text is missing, and the order is the same. Each bullet and its text are one list item, as `pdftotext -layout` prints them.

One layout difference remains: the page number becomes the paragraph `1 `, with a trailing space.
