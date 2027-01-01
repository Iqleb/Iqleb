# Gzip fixtures

Small files written by real tools and read by `core/tests/gzip_archive`.

## Source files

`data.csv` and `blob.bin` carry the modification time 1600000000.

| File | Content |
| --- | --- |
| `data.csv` | the header `id,name,amount` and 3,000 seeded rows (53,784 bytes) |
| `blob.bin` | bytes 0 to 255 repeated 64 times (16,384 bytes) |
| `part2.csv` | two rows without a header, `9001,tail,1.00\n9002,tail,2.00\n` (30 bytes) |

This Python script writes `data.csv`:

```python
import random

random.seed(7)
with open("data.csv", "w", newline="") as out:
    out.write("id,name,amount\n")
    for i in range(1, 3001):
        out.write(f"{i},item{i % 17},{random.randint(0, 100000) / 100:.2f}\n")
```

## Archives

gzip 1.12, pigz 2.8 and Python 3.13 with zlib 1.3 write these exact bytes.

| File | Writer | Header |
| --- | --- | --- |
| `gzip-named.csv.gz` | `gzip -9 -k data.csv` | name `data.csv`, mtime 1600000000 |
| `pigz-named.csv.gz` | `pigz -k -p 2 -b 32 data.csv`, two blocks | name `data.csv`, mtime 1600000000 |
| `gzip-anonymous.gz` | `gzip -n -c < data.csv` | no name, no mtime |
| `zlib-wrapper.gz` | Python `zlib.compressobj(6, zlib.DEFLATED, 31)` | no name, no mtime |
| `gzip-blob.bin.gz` | `gzip -k blob.bin` | name `blob.bin`, mtime 1600000000 |
| `gzip-two-members.gz` | `cat` of `gzip -n -c data.csv` and `gzip -n -c part2.csv` | no name, no mtime |
