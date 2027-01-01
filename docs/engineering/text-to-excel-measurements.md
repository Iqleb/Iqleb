# Text to Excel: large-file measurements

This page records the time, peak memory and disk of splitting a large CSV into
the sheets of one `.xlsx` workbook, for the
[user guide](../reference/text-to-excel.md).

The results are command-line runs on one Linux virtual machine; older
[runs on a Windows 11 laptop](#runs-on-a-windows-11-laptop) stand apart. They do not
stand for the desktop app, for Windows or for a small computer: see
[Not measured](#not-measured).

## Results

Release build of the command line, measured on 2026-12-30. Time is the median of
three runs, with the fastest and slowest.
Memory and disk are the highest of the three.

| Input | Split | Sheets | Time | Peak memory | Temporary folder | Output folder | Workbook |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1 GB | `--split-rows` | 10 | 112 s (108 to 124) | 36 MiB | 4,754 MiB | 1,530 MiB | 765 MiB |
| 1 GB | `--split-by region` | 16 | 117 s (102 to 125) | 37 MiB | 4,745 MiB | 1,531 MiB | 765 MiB |
| 10 million rows | `--split-rows` | 10 | 27 s (23 to 28) | 27 MiB | 1,406 MiB | 352 MiB | 176 MiB |
| 10 million rows | `--split-by branch` | 150 | 25 s (21 to 26) | 30 MiB | 1,364 MiB | 305 MiB | 152 MiB |

A sheet holds at most 1,048,575 rows below the header, so both inputs need 10
sheets with `--split-rows`. The 9.5 million rows of the 1 GB file have only 8
values in `region`. Each value has more rows than one sheet holds and takes two
sheets, 16 in all.

The 1 GB file was also run once per split with `--verify=values`. Both passed:
every sheet held exactly its source rows.

| Input | Split | Time | Peak memory | Temporary folder | Output folder |
| --- | --- | --- | --- | --- | --- |
| 1 GB | `--split-rows --verify=values` | 194 s | 37 MiB | 4,754 MiB | 1,530 MiB |
| 1 GB | `--split-by region --verify=values` | 188 s | 36 MiB | 4,745 MiB | 1,531 MiB |

`--verify` on 10 million rows was not part of these runs. A separate check
covered a file of 10,000,000 rows and 3 columns on Linux, with a debug build,
and recorded peak memory only:

| Split | `--verify=counts` | `--verify=values` |
| --- | --- | --- |
| `--split-rows`, 10 sheets | 64 MiB | 64 MiB |
| `--split-by`, 150 sheets | 69 MiB | 75 MiB |

### Reading the numbers

- No run passed 75 MiB of memory. The documented budget is
  [a quarter of the available memory](../reference/cli.md#parquet-options),
  about 3.8 GiB on this machine.
- A large file needs disk more than memory. The 1 GB input took 4.6 GiB in the
  temporary folder and 1.5 GiB beside the workbook, about six times its own
  size in all. The temporary folder holds the uncompressed sheets, and the
  output folder holds the workbook twice for a moment.
- Disk follows the columns as well as the rows. The 10 million rows have 3
  columns and need far less than the 9.5 million rows of 12 columns.
- Times vary by about a fifth between runs on this virtual machine.

### Runs on a Windows 11 laptop

Runs on a Windows 11 laptop were recorded on 2026-12-22, with a release build
whose split code differs from that of the build measured above. Their 1 GB file
has other columns, so compare neither its time nor its disk with the table above.

- Machine: AMD Ryzen 9 8940HX, 32 GB of memory, NVMe SSD, Windows 11 Home
  10.0.26300, on mains power; rustc 1.100.1.
- 1 GB input: 1,003,591,676 bytes, 4,850,000 rows, columns
  `id,branch,amount,note`. The note is the same 180 characters in every row. It
  compresses far better than real text, so the output sizes are not typical.
- 10 million rows input: 260,442,244 bytes, columns `id,branch,amount`.
- Both inputs have 150 branches.

Time is the median of three runs. Memory (peak working set) and disk are the
highest of the three. Disk is what appeared in the output and temporary folders
together, sampled every 50 ms.

| Input | Split | Time | Peak memory | Extra disk | Workbook |
| --- | --- | --- | --- | --- | --- |
| 1 GB | `--split-rows` | 19.4 s | 22 MiB | 1,942 MiB | 108 MiB |
| 1 GB | `--split-by branch` | 17.0 s | 22 MiB | 1,870 MiB | 90 MiB |
| 1 GB | `--split-rows --verify=values` | 28.3 s | 20 MiB | 1,931 MiB | 108 MiB |
| 1 GB | `--split-by branch --verify=values` | 26.1 s | 27 MiB | 1,877 MiB | 90 MiB |
| 10 million rows | `--split-rows` | 16.0 s | 17 MiB | 1,724 MiB | 168 MiB |
| 10 million rows | `--split-by branch` | 16.6 s | 20 MiB | 1,620 MiB | 147 MiB |
| 10 million rows | `--split-rows --verify=values` | 28.7 s | 18 MiB | 1,725 MiB | 168 MiB |
| 10 million rows | `--split-by branch --verify=values` | 29.8 s | 25 MiB | 1,640 MiB | 147 MiB |

## Machine

| Part | Value |
| --- | --- |
| Kind | Cloud virtual machine (KVM guest) |
| Processor | 4 virtual CPUs, Intel Xeon at 2.10 GHz, one thread per core |
| Memory | 15.7 GiB, no swap |
| Disk | Virtual disk; the temporary and output folders are separate ext4 loop volumes on it |
| System | Ubuntu 24.04.5 LTS, Linux 6.18.44 |
| Toolchain | rustc 1.100.1; GNU time 1.9 |

## Reproduce

The commands run on Linux, from the root of a clone. The volumes need `root`.
The corpus generator writes about 4 GB besides the file used here.

### Build and inputs

```sh
cargo build --release --locked -p iqleb-cli
export PATH="$PWD/target/release:$PATH"
cargo xtask bench generate --tier standard

mkdir -p data
cp target/bench-corpus/real-scale-v1/standard/tabular/mixed.csv data/big.csv
awk 'BEGIN{print "id,branch,amount"; for(i=1;i<=10000000;i++) printf "%d,branch-%03d,%d.%02d\n", i, (i*7919)%150+1, (i*31)%100000, i%100}' > data/rows10m.csv
```

| File | Bytes | Data rows | Columns | SHA-256 |
| --- | --- | --- | --- | --- |
| `big.csv` | 1,104,231,384 | 9,500,000 | 12, of numbers, dates, booleans and short text | `3374dce72f0df540cbe55957a5553cf7e9e8f37c3bf1c5aba80e9d6786f8cb06` |
| `rows10m.csv` | 277,777,914 | 10,000,000 | `id`, `branch` with 150 values, `amount` | `486437e161beab3d576b15dc2c9fa34a1049bcc867ac3b82fa73592935dd7f07` |

`big.csv` is the `csv_mixed` file of the
[benchmark corpus](benchmark-methodology/corpus-and-workloads.md) that
`cargo xtask bench generate` writes. Its `region` column has 8 values.

### Volumes

```sh
for v in tmp out; do
  truncate -s 12G "$v.img"
  mkfs.ext4 -q -F -m 0 "$v.img"
  mkdir -p "/mnt/$v"
  mount -o loop "$v.img" "/mnt/$v"
done
```

### Script

Save as `measure.sh`, then run `cd data && bash ../measure.sh`. Time and peak
memory (maximum resident set size) come from GNU `time`. Disk is the largest
drop in free blocks of each volume, sampled every 50 ms, so it includes files
that have no name.

```bash
free_blocks() { stat -f -c %f "$1"; }
peak_mib() { awk -v start="$1" -v col="$2" 'NR==1||$col<min{min=$col} END{printf "%.0f", (start-min)*4096/1048576}' samples.txt; }

measure() {
  label=$1; shift
  rm -f /mnt/out/*.xlsx; sync
  tmp0=$(free_blocks /mnt/tmp); out0=$(free_blocks /mnt/out)
  while :; do echo "$(free_blocks /mnt/tmp) $(free_blocks /mnt/out)"; sleep 0.05; done > samples.txt &
  sampler=$!
  TMPDIR=/mnt/tmp /usr/bin/time -o time.txt -f '%e %M' iqleb convert "$@" > run.log || { cat run.log; kill $sampler; return 1; }
  kill $sampler; wait $sampler 2>/dev/null
  read -r seconds rss < time.txt
  echo "$label | $seconds s | $((rss / 1024)) MiB | $(peak_mib $tmp0 1) MiB | $(peak_mib $out0 2) MiB | $(($(stat -c %s /mnt/out/*.xlsx) / 1048576)) MiB"
}

for run in 1 2 3; do
  measure "run$run 1GB rows" big.csv -o /mnt/out/big.xlsx --split-rows
  measure "run$run 1GB column" big.csv -o /mnt/out/big.xlsx --split-by region
  measure "run$run 10M rows" rows10m.csv -o /mnt/out/rows10m.xlsx --split-rows
  measure "run$run 10M column" rows10m.csv -o /mnt/out/rows10m.xlsx --split-by branch
done
measure "1GB rows verify" big.csv -o /mnt/out/big.xlsx --split-rows --verify=values
measure "1GB column verify" big.csv -o /mnt/out/big.xlsx --split-by region --verify=values
```

### Recorded runs

| Case | Run 1 | Run 2 | Run 3 |
| --- | --- | --- | --- |
| 1 GB, rows | 112.47 s | 108.33 s | 124.26 s |
| 1 GB, column | 102.02 s | 116.60 s | 124.79 s |
| 10 million, rows | 23.44 s | 26.87 s | 28.29 s |
| 10 million, column | 20.72 s | 25.05 s | 25.85 s |

## Not measured

- A machine with 8 GB of memory.
- The measured build on systems other than Linux, including the laptop above.
- The desktop app. The measured build does not have the split in the desktop
  app.
- Opening the workbooks in Excel or LibreOffice.
