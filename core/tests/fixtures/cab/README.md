# CAB fixtures

Two cabinets written by `gcab` 1.6 over the same four files. The cabinets from
the Windows `makecab` tool are in [`windows/`](windows/README.md).

| File | Command |
| --- | --- |
| `stored.cab` | `gcab -c stored.cab a.txt docs/readme.txt docs/sub/deep.bin empty.txt` |
| `mszip.cab` | `gcab -c -z mszip.cab a.txt docs/readme.txt docs/sub/deep.bin empty.txt` |

Run from the folder that holds the source files, the commands write
byte-identical cabinets.

`cabextract -t` accepts both.

## Source files

All four carry the modification time 2020-09-13 12:26:40 UTC
(1600000000).

| Path | Content |
| --- | --- |
| `a.txt` | 6000 lines, `line 0 of the cabinet fixture text\n` to `line 5999 of the cabinet fixture text\n` |
| `docs/readme.txt` | `Iqleb cabinet fixture\n` |
| `docs/sub/deep.bin` | 40,000 bytes of `((i*i*7 + i*13) >> 3) & 255` for `i` from 0 |
| `empty.txt` | empty |
