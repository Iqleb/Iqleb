# Zero-padded numbers saved by LibreOffice

One column, `code`, with `123`, `90210`, `-7`, `0` and `12.5` in the number format
`00000`. `core/tests/spreadsheet_zero_padding.rs` converts both saved files.

The whole numbers convert with their zeros: `00123`, `90210`, `-00007` and `00000`.
LibreOffice shows `12.5` as `00013`, which is not the cell's value, so it converts as `12.5`.

| File | Producer | sha256 |
| --- | --- | --- |
| `codes.fods` | hand-written source | `41a3af1282760967a869d4d1f8d304e8eed20d805950571cdb26bc2003702373` |
| `codes.ods` | LibreOffice 24.2.7.2 420(Build:2), Linux x86-64 | `750bf54859e91aeaf644431f173f20c5cc4ba86f2f822b719fe0bbc9425ce5bb` |
| `codes.xlsx` | LibreOffice 24.2.7.2 420(Build:2), Linux x86-64 | `60a48e97de113aa9c89bb79e3ea59ad77cc846d574bb0c749cf27730cee56cd7` |

Run from this folder, once with `ods` and once with `xlsx`:

```sh
soffice --headless -env:UserInstallation=file:///<empty dir>/lo-profile --convert-to ods --outdir . codes.fods < /dev/null
```
