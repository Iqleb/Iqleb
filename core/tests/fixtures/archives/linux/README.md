# Linux producer fixtures

Small archives written by 7-Zip, bsdtar and GNU tar on Linux, read by
`core/tests/archive_formats/linux_producers.rs`. They were made on 2026-12-16
on Ubuntu 24.04.5 LTS (x86-64) with these packages:

| Tool | Package and version |
| --- | --- |
| `7z` | `7zip` 23.01+dfsg-11 (7-Zip 23.01) |
| `bsdtar` | `libarchive-tools` 3.7.2-2ubuntu0.10 (bsdtar 3.7.2, libarchive 3.7.2) |
| `tar` | `tar` 1.35+dfsg-3ubuntu0.4 (GNU tar 1.35) |
| `setfattr` | `attr` |

## Source tree

Every file and folder carries the modification time 2020-09-13 12:26:40 UTC
(1600000000).

| Path | Content |
| --- | --- |
| `sample/` | the tree of the [Windows fixtures](../windows/README.md), with the same names and bodies |
| `attrs/tagged.txt` | `tagged\n` and three extended attributes: `user.comment` (`from bsdtar`), `user.bin` (the bytes `00 ff 0a 3d`) and `user.key=1` (`one`), whose name holds an `=` |
| `gnu/holes.bin` | a 1 MiB sparse file with `start` at offset 0 and `end` at offset 1,048,000 |
| `gnu/volume.txt` | 6,144 `v` bytes |

## Commands

Run in an empty folder on a file system with user extended attributes, with
`out` set to this folder:

```sh
mkdir -p sample/docs/nested sample/empty-dir attrs gnu
yes 'hello from windows' | head -n 400 > sample/docs/readme.txt
printf "$(printf '\\%03o' $(seq 0 255))" > sample/docs/nested/bytes.bin
printf 'a name with a space\n' > 'sample/name with space.txt'
printf 'latin name\n' > sample/café.txt
printf 'unicode name\n' > sample/日本.txt
: > sample/empty.txt
printf 'tagged\n' > attrs/tagged.txt
setfattr -n user.comment -v 'from bsdtar' attrs/tagged.txt
setfattr -n user.bin -v 0x00ff0a3d attrs/tagged.txt
setfattr -n 'user.key=1' -v one attrs/tagged.txt
truncate -s 1M gnu/holes.bin
printf start | dd of=gnu/holes.bin conv=notrunc status=none
printf end | dd of=gnu/holes.bin bs=1 seek=1048000 conv=notrunc status=none
head -c 6144 /dev/zero | tr '\0' v > gnu/volume.txt
find sample attrs gnu -exec touch -h -d @1600000000 {} +
7z a -tzip "$out/7zip.zip" sample
7z a -ttar "$out/7zip.tar" sample
7z a -tgzip "$out/7zip.tar.gz" "$out/7zip.tar"
bsdtar --format pax --uid 0 --gid 0 --uname '' --gname '' -cf "$out/bsdtar-xattr.tar" attrs
bsdtar --format pax --options xattrheader=LIBARCHIVE --uid 0 --gid 0 --uname '' --gname '' -cf "$out/bsdtar-libarchive-xattr.tar" attrs
tar --sparse --format=gnu -b 1 --owner=0 --group=0 --numeric-owner -cf "$out/gnu-sparse.tar" gnu/holes.bin
tar --sparse --format=posix -b 1 --pax-option=delete=atime,delete=ctime --owner=0 --group=0 --numeric-owner -cf "$out/gnu-sparse-pax.tar" gnu/holes.bin
tar --format=gnu -b 1 --owner=0 --group=0 --numeric-owner -c -M -L 4 -f "$out/gnu-multi-volume-1.tar" -f "$out/gnu-multi-volume-2.tar" gnu/volume.txt
```

A second run wrote a byte-identical `7zip.zip`. The bytes of these files differ
between runs:

- the TAR.GZ carries the time of `7zip.tar` in its gzip header
- the bsdtar archives carry the time they were made in pax `ctime` and `atime`
  records
- `gnu-sparse-pax.tar` carries the process ID of `tar` in the entry name
  `gnu/GNUSparseFile.16087/holes.bin`

## Fixtures

| File | Bytes | What it holds | Expected in Iqleb |
| --- | ---: | --- | --- |
| `7zip.zip` | 1,858 | `sample`: host byte 3 (Unix), `/` separators, every folder, modes `0755` and `0644`, time 1600000000 | reads as written; survives every pair among ZIP, TAR and TAR.GZ |
| `7zip.tar` | 15,872 | `sample` as ustar: uid and gid 0, no owner names, every folder | the same |
| `7zip.tar.gz` | 717 | `7zip.tar` compressed by 7-Zip's gzip writer, which stores the name `7zip.tar` | the same |
| `bsdtar-xattr.tar` | 4,608 | `attrs` as pax, each attribute twice: `LIBARCHIVE.xattr.*` (name percent-encoded, value base64 without padding) and then `SCHILY.xattr.*` (raw value, but bsdtar 3.7.2 percent-encodes this name too: `SCHILY.xattr.user.key%3D1`) | each attribute read once, from the `LIBARCHIVE` record |
| `bsdtar-libarchive-xattr.tar` | 4,608 | the same with `LIBARCHIVE.xattr.*` records only | the three attributes |
| `gnu-sparse.tar` | 9,728 | `gnu/holes.bin` as a GNU `S` entry | refused as unsupported, naming the entry |
| `gnu-sparse-pax.tar` | 11,264 | `gnu/holes.bin` as pax sparse 1.0 (`GNU.sparse.*`), under the ustar name `gnu/GNUSparseFile.16087/holes.bin` | refused as unsupported, naming the entry by that ustar name |
| `gnu-multi-volume-1.tar` | 4,096 | the first volume: a regular header for 6,144 bytes, cut after 3,584 | damaged |
| `gnu-multi-volume-2.tar` | 4,096 | the second volume, starting with an `M` continuation header | `archive-multi-volume` |

## 7-Zip on the fixtures

`7z t` with 7-Zip 23.01 reports `Everything is Ok` for every fixture except
two:

- `gnu-multi-volume-1.tar` gives `Data Error`, as expected for a volume cut
  short.
- `bsdtar-xattr.tar` gives `Headers Error` twice before `Everything is Ok`,
  apparently over the raw binary value in `SCHILY.xattr.user.bin`.

## Privacy

The archives hold no user name, machine name or home path: entry names are
relative, owners are 0 with no names, and a scan of the raw and decompressed
bytes for such strings found none.
