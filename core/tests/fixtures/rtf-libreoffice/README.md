# LibreOffice RTF fixture source

`libreoffice.fodt` is the hand-written flat ODT source of
`core/fuzz/corpus/rtf_import/libreoffice-24.2.rtf`, an RTF file written by
LibreOffice Writer. `core/tests/rtf_reader.rs` reads the RTF file, and
[RTF fidelity](../../../../docs/reference/formats/documents/word-markdown-and-markup.md#fidelity)
lists what the reader keeps of it.

The source holds:

- a Heading 1 and five Heading 2 paragraphs
- a two-item bullet list and a two-item numbered list
- a two-by-two table
- a 2 by 2 pixel PNG and a 2 by 2 pixel JPEG anchored as characters
- the same PNG anchored to a character, Writer's default for an inserted image
- an `https` and a `mailto` link
- an Arabic and a Hebrew right-to-left paragraph

| File | Producer | Command | sha256 |
| --- | --- | --- | --- |
| `libreoffice.fodt` | hand-written | none | `26c8f4f6381249079c3737917299263ee4757c73b40cccc658754b6ef4bdc515` |
| `libreoffice-24.2.rtf` | LibreOffice 24.2.7.2 420(Build:2), Linux x86-64 | `soffice --headless -env:UserInstallation=file:///<empty dir>/lo-profile --convert-to rtf --outdir <out> libreoffice.fodt < /dev/null`, then the output renamed | `30af435c13c28efda60e0276202b12427960b6f8a832447fdb3331f690e66a60` |

Two runs with two fresh profiles wrote byte-identical files. `soffice --version`
printed `LibreOffice 24.2.7.2 420(Build:2)`.
