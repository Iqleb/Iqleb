# Windows IMAPI2 fixtures

Disc images written by the Image Mastering API (IMAPI2) that ships with
Windows, read by `core/tests/iso_archive/windows_producers.rs`. They were made on
2026-11-22 on Windows 11 Home 26H2, OS build 26300.9974, with the system at
UTC+01:00 and with nothing installed or downloaded. None is Windows installation
media, and none has a boot record or a second session.

## Source tree

`imapi-iso9660.iso` and `imapi-joliet.iso` hold the tree of the
[`makecab` fixtures](../../cab/windows/README.md) with two additions:
`sample\日本.txt` (`unicode name\n`) and an empty folder `sample\empty-dir`. That
makes eleven entries. `imapi-udf-bridge.iso` holds a
[smaller tree](#the-udf-bridge-image).

Every file was written for these fixtures; none comes from Microsoft or a third
party. Each file and folder carries the modification time 2020-09-13 12:26:40 UTC (1600000000).

## Fixtures

The tool is the COM class `IMAPI2FS.MsftFileSystemImage` in
`C:\Windows\System32\imapi2fs.dll`, file version 10.0.26100.9949, driven from
Windows PowerShell 5.1.26100.9818. `$tree` is the full path of `sample`, and
`NAME` and `SYSTEMS` come from the table:

```powershell
Add-Type -TypeDefinition @'
using System;
using System.IO;
using System.Runtime.InteropServices;
using System.Runtime.InteropServices.ComTypes;
public static class IsoStream {
    public static void Save(object stream, string path, int blocks) {
        IStream source = (IStream)stream;
        byte[] block = new byte[2048];
        IntPtr read = Marshal.AllocHGlobal(4);
        try {
            using (FileStream output = File.Create(path)) {
                for (int i = 0; i < blocks; i++) {
                    source.Read(block, 2048, read);
                    output.Write(block, 0, Marshal.ReadInt32(read));
                }
            }
        } finally { Marshal.FreeHGlobal(read); }
    }
}
'@
$image = New-Object -ComObject IMAPI2FS.MsftFileSystemImage
$image.FileSystemsToCreate = SYSTEMS
$image.VolumeName = 'IQLEB'
$image.Root.AddTree($tree, $true)
$result = $image.CreateResultImage()
[IsoStream]::Save($result.ImageStream, 'NAME.iso', $result.TotalBlocks)
```

| File | `SYSTEMS` | Blocks of 2,048 bytes | Volume descriptors |
| --- | --- | --- | --- |
| `imapi-iso9660.iso` | 1 (ISO 9660) | 70 | primary |
| `imapi-joliet.iso` | 3 (ISO 9660 and Joliet) | 78 | primary, and a supplementary one with the escape `%/E` (UCS-2 level 3) |
| `imapi-udf-bridge.iso` | 7 (ISO 9660, Joliet and UDF) | 576 | primary and supplementary as above, then the UDF recognition sequence `BEA01`, `NSR02`, `TEA01` in sectors 19 to 21 |

## What IMAPI2 wrote

- The data preparer field names the tool: `IMAPI2 (1.0) ISO9660 FORMATTER
  COPYRIGHT (C) 2004-2007 MICROSOFT`. The volume and volume set are `IQLEB`,
  and the volume creation time is the time the image was made.
- Recorded times are UTC with a zero offset: 2020-09-13 12:26:40 on every file
  and folder.
- No Rock Ridge and no other system use bytes, so no entry has a mode, an
  owner or a symbolic link.
- The ISO 9660 names are 8.3 short names with a version: `A.TXT;1`,
  `CAF_~1.TXT;1`, `NAMEWI~1.TXT;1`, `__~1.TXT;1` and the folder `EMPTYD~1`.
  The `~` is outside the ISO 9660 d-characters; Iqleb copies it.
- The Joliet names are the names on disk, `café.txt` and `日本.txt` included.
- The images hold no user name, machine name or home path: a scan of the
  bytes for those strings in UTF-8 and UTF-16 (both byte orders for the
  bridge image) found none.

## The UDF bridge image

`imapi-udf-bridge.iso` is a UDF bridge disc: one image with an ISO 9660 tree,
a Joliet tree and a UDF 1.02 file system over the same file bodies. It is the
only fixture with that layout. It was made on the same day, machine and
Windows build as the other two images, with the same `imapi2fs.dll`. The script
is the same too, with `SYSTEMS` 7 and one more line after
`$image.FileSystemsToCreate`:

```powershell
$image.UDFRevision = 0x102
```

Its source tree is smaller than that of the other two images. It was also
written for this fixture, with the modification time 2020-09-13 12:26:40 UTC on
every file and folder:

| Path | Content |
| --- | --- |
| `sample\a.txt` | `line N of the windows fixture text\n` for N from 0 to 99 (3,590 bytes) |
| `sample\docs\readme.txt` | `Iqleb windows fixture\n` |
| `sample\日本.txt` | `unicode name\n` |

Iqleb reads it through the Joliet tree, as five entries: the folders `sample`
and `sample/docs` and the three files. It does not read the UDF file system.

The UDF part names its writer `Microsoft IMAPI2 1.0` and stores names as OSTA
compressed Unicode. The ISO 9660 volume space is 313 blocks; the anchor volume
descriptor pointer is in sector 256, and every sector from 319 to 575 holds
one too.

### Size

The image is 1,179,648 bytes (576 blocks), over the 1 MiB (1,048,576 bytes)
limit of the pre-commit gate, so its path is on
[`.agents/policy/large-file-allowlist.txt`](../../../../../.agents/policy/large-file-allowlist.txt).
The image is the bytes IMAPI2 wrote, not truncated or edited.

No IMAPI2 setting tried wrote a UDF image under the limit; 576 blocks is what it
writes for a disc with no files at all. These sizes were measured with the
script under [Fixtures](#fixtures):

| Tree | Settings | Blocks | Bytes |
| --- | --- | --- | --- |
| the eleven-entry tree of the other two images | `SYSTEMS` 7 or 5, `UDFRevision` default, `0x102`, `0x150`, `0x200` or `0x201` | 640 | 1,310,720 |
| the same | `UDFRevision` `0x250` | 768 | 1,572,864 |
| `sample\a.txt` of 22 bytes | `SYSTEMS` 7 or 5 with `UDFRevision` `0x102` to `0x201`, or `SYSTEMS` 4 (UDF alone) with `0x102` | 576 | 1,179,648 |
| the same | `UDFRevision` `0x250` | 736 | 1,507,328 |
| the same | `SYSTEMS` 7 and `0x102` after `ChooseImageDefaultsForMediaType` 2, 3, 5, 6, 7, 9, 10, 12, 18 or 19 | 576 | 1,179,648 |
| the same | `StrictFileSystemCompliance`, `UseRestrictedCharacterSet`, `ISO9660InterchangeLevel` 1 or `StageFiles` off | 576 | 1,179,648 |
| the same | `FreeMediaBlocks` 0, 575, 576 or 600 | 576 | 1,179,648 |
| the same | `FreeMediaBlocks` 100, 300, 511 or 512 | refused: too small for the image | |
| no files | `SYSTEMS` 7, 5 or 4 | 576 | 1,179,648 |
| seven files and four folders with a 710-byte `a.txt` and a 256-byte `deep.bin` | `SYSTEMS` 7, `0x102` | 608 | 1,245,184 |
| three files in `sample` and one empty folder, 710-byte `a.txt` | the same | 576 | 1,179,648 |
| the same with a fourth file | the same | 608 | 1,245,184 |
| the tree of `imapi-udf-bridge.iso` with `a.txt` of 600 lines | the same | 608 | 1,245,184 |
| the tree of `imapi-udf-bridge.iso` | the same | 576 | 1,179,648 |

`UDFRevision` `0x260`, `SYSTEMS` 6 and the media types 1, 4 and 17 are refused as
invalid values. `UDFRevisionsSupported` lists `0x102`, `0x150`, `0x200`, `0x201`
and `0x250`; `0x102` is the default.
