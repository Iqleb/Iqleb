# Windows `makecab` fixtures

Cabinets written by the `makecab` tool that ships with Windows, read by
`core/tests/cab_archive/windows_producers.rs`. They were made on 2026-11-22 on
Windows 11 Home 26H2, OS build 26300.9974, with the system at UTC+01:00 and the
ANSI code page 1252.

## Source tree

Every file was written for these fixtures; none comes from Microsoft or a
third party. Each carries the modification time 2020-09-13 12:26:40 UTC
(1600000000).

| Path | Content |
| --- | --- |
| `sample\a.txt` | `line N of the windows fixture text\n` for N from 0 to 1999 (74,890 bytes) |
| `sample\café.txt` | `latin name\n`; the name is NFC (U+00E9) |
| `sample\docs\readme.txt` | `Iqleb windows fixture\n` |
| `sample\docs\sub\deep.bin` | 5,000 bytes of `((i*i*7 + i*13) >> 3) & 255` |
| `sample\empty.txt` | empty |
| `sample\name with space.txt` | `a name with a space\n` |

## Fixtures

The tool is `C:\Windows\System32\makecab.exe`, file version 5.00
(WinBuild.160101.0800), with `cabinet.dll` of the same version. Each cabinet
was made in the folder that holds `sample` with `makecab /F NAME.ddf`. The
directive files were saved in code page 1252 and share these lines, with
`NAME` replaced:

```text
.Set CabinetNameTemplate=NAME.cab
.Set DiskDirectoryTemplate=.
.Set Cabinet=ON
.Set MaxDiskSize=0
.Set UniqueFiles=OFF
.Set RptFileName=NUL
.Set InfFileName=NUL
"sample\a.txt" "a.txt"
"sample\café.txt" "café.txt"
"sample\docs\readme.txt" "docs\readme.txt"
"sample\docs\sub\deep.bin" "docs\sub\deep.bin"
"sample\empty.txt" "empty.txt"
"sample\name with space.txt" "name with space.txt"
```

| File | Lines added after `InfFileName` | Result |
| --- | --- | --- |
| `makecab-stored.cab` | `.Set Compress=OFF` | one stored folder (type `0x0000`), three data blocks |
| `makecab-mszip.cab` | `.Set Compress=ON`, `.Set CompressionType=MSZIP`, and `.New Folder` before the `deep.bin` line | two MSZIP folders (type `0x0001`), of three data blocks and one |
| `makecab-lzx.cab` | `.Set Compress=ON`, `.Set CompressionType=LZX`, `.Set CompressionMemory=15` | one LZX folder (type `0x0F03`, a 32 KiB window); a refusal fixture only |

## What `makecab` wrote

- Cabinet version 1.3, no reserve fields, no previous or next cabinet, set
  identifier 7221.
- Names use `\` and are stored in the ANSI code page without the
  `_A_NAME_IS_UTF` attribute, so `café.txt` is the bytes `63 61 66 E9 2E 74 78
  74`. Every file carries only the archive attribute (`0x20`).
- The DOS time is 2020-09-13 13:26:40: `makecab` adds the offset in force when
  it runs (UTC+01:00) to the file's UTC time, not the offset of the file's own
  date (UTC+02:00). Iqleb reads a DOS time as it is stored, so the entries
  read as 1600003600.
- The cabinets hold no user name, machine name or home path: a scan of the
  bytes for those strings in UTF-8 and UTF-16 found none.
