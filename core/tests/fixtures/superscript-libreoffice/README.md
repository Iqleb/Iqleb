# Superscript text saved by LibreOffice

One column with `Area (m²)` as its header and `10³`, `1st`, `H₂O` and `10⁻³ m`
below, each typed as plain characters with a raised or lowered part.
`core/tests/spreadsheet_superscripts.rs` converts both saved files.

The header converts as `Area (m²)` and the cells as `10³`, `1st`, `H2O` and
`10⁻³ m`. The rule is in
[Superscript text](../../../../docs/reference/formats/tabular/spreadsheets.md#superscript-text).

| File | Producer | sha256 |
| --- | --- | --- |
| `runs.fods` | hand-written source | `6f940d9db10f86d977338248f1fd6deb99ff9179b30d85652e0b09aa4d329c7e` |
| `runs.ods` | LibreOffice 24.2.7.2 420(Build:2), Linux x86-64 | `74dfcf29dd6f938a7f77c36d15c3ebc381a1039ae97b2475b53591b3e506d5eb` |
| `runs.xlsx` | LibreOffice 24.2.7.2 420(Build:2), Linux x86-64 | `0bc37eb480f3c2ed87ca89d539deffb84fc6ea551ddb4ec9cf92f45bf98ab788` |

Run from this folder, once with `ods` and once with `xlsx`:

```sh
soffice --headless -env:UserInstallation=file:///<empty dir>/lo-profile --convert-to ods --outdir . runs.fods < /dev/null
```
