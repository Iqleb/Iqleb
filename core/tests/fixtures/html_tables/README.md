# HTML table fixtures

HTML pages with tables, read by `core/tests/html_tables/`. `arabic.html`,
`spreadsheet_export.html`, `two_tables.html` and `wikipedia.html` are written by
hand. `libreoffice_calc.html` is an HTML export of LibreOffice Calc.

## The LibreOffice Calc export

The workbook has two sheets, and `core/tests/html_tables/values.rs` converts both
tables of the export. They hold:

- a cell merged over two columns
- codes with leading zeros
- a number with a thousands separator, and percentages
- Arabic text and markup characters
- an empty cell
- a boolean, which Calc writes as `1`

| File | Producer | sha256 |
| --- | --- | --- |
| `libreoffice_calc.fods` | hand-written source | `a0fd2a79734c7c7c6be31c0e8144accf0b215ed8a78bd6762262fb285f3c0c1c` |
| `libreoffice_calc.html` | LibreOffice 24.2.7.2 420(Build:2), Linux x86-64 | `f2a9edf6775711504d710c0a7a0fd0b5a57271b07c482da5c0582404e3410751` |

Run from this folder:

```sh
soffice --headless -env:UserInstallation=file:///<empty dir>/lo-profile --convert-to 'html:HTML (StarCalc)' --outdir . libreoffice_calc.fods < /dev/null
```

Two runs with two fresh profiles wrote byte-identical files.
