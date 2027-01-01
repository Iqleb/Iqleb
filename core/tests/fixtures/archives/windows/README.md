# Windows producer fixtures

Small archives written by tools that ship with Windows, read by
`core/tests/archive_formats/windows_producers.rs`. They were made on 2026-11-21
on Windows 11 Home 26H2, OS build 26300.9974, with the system at UTC+01:00
(UTC+02:00 on the files' date).

## Source tree

Every archive packs one folder, `sample`, from the folder that holds it. Each
file and folder carries the modification time 2020-09-13 12:26:40 UTC
(1600000000).

| Path | Content |
| --- | --- |
| `sample/docs/readme.txt` | `hello from windows\n` 400 times (7,600 bytes) |
| `sample/docs/nested/bytes.bin` | bytes 0 to 255 |
| `sample/name with space.txt` | `a name with a space\n` |
| `sample/café.txt` | `latin name\n`; the name is NFC (U+00E9) |
| `sample/日本.txt` | `unicode name\n`; left out of the two `tar.exe` archives |
| `sample/empty.txt` | empty |
| `sample/empty-dir/` | an empty folder |

## Fixtures

| File | Tool and version | How it was made |
| --- | --- | --- |
| `explorer.zip` | File Explorer, `explorer.exe` 10.0.26100.9949 | Select `sample`, open the command bar's "See more" menu and choose "Compress to ZIP file" (German UI: "In ZIP-Datei komprimieren"), then accept the name. Explorer wrote `sample.zip`; the file was renamed. |
| `compress-archive.zip` | Windows PowerShell 5.1.26100.9818, module `Microsoft.PowerShell.Archive` 1.0.1.0 | `Compress-Archive -Path sample -DestinationPath compress-archive.zip` |
| `bsdtar.tar` | `C:\Windows\System32\tar.exe`, bsdtar 3.8.9 (libarchive 3.8.9), file version 10.0.26100.9711 | `tar.exe -cf ..\bsdtar.tar sample` |
| `bsdtar.tar.gz` | the same `tar.exe` | `tar.exe -czf ..\bsdtar.tar.gz sample` |

## What each producer wrote

| File | Host byte | Separators | Names | Folders | Times | Modes |
| --- | --- | --- | --- | --- | --- | --- |
| `explorer.zip` | 3 (Unix) | `/` | UTF-8, flag bit 11 on the two non-ASCII names | every folder, `sample/` included | DOS local time and a `UT` extra field with 1600000000 | `0777` folders, `0666` files; a `ux` extra field with uid 0 and gid 0 |
| `compress-archive.zip` | 0 (MS-DOS) | `\` | UTF-8, flag bit 11 on the two non-ASCII names | only the empty one, `sample\empty-dir\` | DOS local time only, so 14:26:40 reads as 1600007200; the folder carries the time it was packed | none |
| `bsdtar.tar`, `bsdtar.tar.gz` | n/a | `/` | ustar, with a pax `path` record for `café.txt` | every folder | ustar `mtime` 1600000000 | `0777` folders, `0666` files; uid 0, gid 0, no owner names |

Explorer on this build writes files with data descriptors (flag bit 3) and
Deflate, and stores folders.

## Why the `tar.exe` archives lack `日本.txt`

`tar.exe` (bsdtar 3.8.9) on this build exits with an access violation
(`0xC0000005`) and writes an empty archive when a file name holds a character
outside the ANSI code page. `日本.txt` alone reproduces it; `café.txt` does not.
It happens in every format tried: `ustar`, `pax`, `gnutar`,
`--options hdrcharset=UTF-8`, and `-a -cf out.zip`.

The two `tar.exe` archives are therefore packed from a copy of the tree without
`日本.txt`.

## Coverage and privacy

7-Zip was not installed on the Windows machine, so there is no 7-Zip fixture and
no `7z l` or `7z t` record from Windows. The [Linux fixtures](../linux/README.md)
cover 7-Zip.

The archives hold no user name, machine name or home path: entry names are
relative to `sample`, the owners are 0, and a scan of the raw and decompressed
bytes for those strings in UTF-8 and UTF-16 found none.
