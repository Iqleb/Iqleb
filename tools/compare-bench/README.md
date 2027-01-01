# compare-bench

Compares `iqleb convert` with other converters on the format families that
`cargo xtask bench` does not cover, and on a few desktop-style tabular
conversions. It is a development tool: nothing here ships in the product.

## Run

Linux only. Build Iqleb (`cargo build --release --locked -p iqleb-cli`), install
the [other tools](#other-tools), then run with nothing else busy on the machine:

```bash
/opt/bench-venv/bin/python3 tools/compare-bench/harness.py --output target/compare-bench/results.json
```

`--families`, `--cases`, `--modes`, `--iterations` (default 5) and `--timeout`
narrow a run.

Join the results with a `cargo xtask bench run` JSON file from the same product
code and machine. `--companion` takes several result files:

```bash
cargo xtask bench run --tier standard
/opt/bench-venv/bin/python3 tools/compare-bench/report.py --companion target/compare-bench/results.json --repo target/bench-results/run-standard.v1.json --output target/compare-bench/results.md
```

Add `--website website.json` to write the data file the iqleb.com benchmarks page
reads.

The published run is in [`results/`](results/results.md), with its raw
result files beside it. The commits named in the results are from before the
first public commit, so they cannot be checked out.

The tests need `gcc` and a Python 3 without extra packages:

```bash
python3 -m unittest discover -s tools/compare-bench/tests
```

## Other tools

Tool paths are constants in `families/common.py` and the family modules;
`COMPARE_IQLEB`, `COMPARE_FILEE`, `COMPARE_RUSTYFILES`, `COMPARE_BENCH_PYTHON`
and `COMPARE_FFMPEG` override the common ones. The harness does not install
anything. Each results file records the versions of most tools.

`gcc` builds the program that measures each run. Two Python virtual environments
hold the Python packages:

| Environment | Packages |
|---|---|
| `/opt/bench-venv` | `polars`, `pandas`, `pyarrow`, `python-calamine`, `msgpack`, `pyreadstat`, `fastavro`, `xlsxwriter`, `lxml`, `xlsx2csv`, `csvkit`, `pillow`, `fonttools`, `brotli` |
| `/opt/bench/img-venv` | `pillow`, `fonttools`, `brotli`, `pysubs2` |

The first one also runs the harness, which creates and checks files with its
packages.

The other tools are command-line programs: DuckDB, Miller, `ogr2ogr`, `ssconvert`
(Gnumeric), LibreOffice, Pandoc, `pdftotext`, ImageMagick, libvips, FFmpeg, FLAC, SoX,
7-Zip, `tar`, `gzip`, `pigz`, `zip`, `zstd`, `woff2_compress`, `woff2_decompress`,
Assimp, and two converters built from source. The harness also runs `pdfinfo`,
`pdfimages` and `ffprobe` to check outputs, and `taskset` for the one-core runs.
The two converters built from source are:

- Filee: its `filee-cli`, built from the release tag, behind a wrapper that
  gives it its own `HOME`. Its Linux build is a preview.
- RustyFiles: `rustyfiles convert`, built from the release tag. Its Linux build
  is a beta port. It writes output next to the input.

## What a number means

- Time is wall-clock time of one whole process run, start-up included, with a
  warm file cache. Each case reports the median; tools take turns, and the
  order rotates between rounds.
- "One core" pins every compare-bench tool, Iqleb included, with `taskset -c 0`.
  The `cargo xtask bench` rows limit thread settings instead and are not pinned.
- Peak memory is `ru_maxrss`: the largest single process, not the sum. A tool
  that starts helpers such as FFmpeg can use more in total.
- A tool is timed only after one run whose output passed the case's check.
  A failure, a timeout or wrong output is shown as such.
- A result marked `LOSSY` or `RE-ENCODED` did different work and is never
  ranked against Iqleb.
- The checks confirm counts, contents or pixels, not full fidelity. Writers
  differ in compression and types, so read times together with output size.
