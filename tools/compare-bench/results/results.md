# Iqleb benchmark results

Commit `8fafff82e195`. Intel(R) Xeon(R) Processor @ 2.30GHz, 4 logical CPUs, 16 GiB RAM, Linux-6.18.44-fc-v5796-x86_64-with-glibc2.39.

## How to read this

- Each time is the median wall-clock time of one whole process run, start-up included, with a warm file cache. Comparison cases use 5 timed runs.
- A ratio above 1.00x means the tool took longer than Iqleb.
- Peak memory is the largest single process, not the sum of a tool and its helpers.
- In the comparison cases, one core pins every tool to one CPU. The large tabular rows come from `cargo xtask bench`, which limits each tool's thread settings and does not pin the CPU.
- A tool is timed only after its output passed a check of counts, contents or pixels, not of full fidelity.
- Rows marked LOSSY or RE-ENCODED did different work and are never ranked.
- A speed win in stl_to_obj, ttf_to_woff2, mp3_to_wav is not counted: Iqleb did less or different work there.
- Writers differ in compression and types, so read times together with output size.
- Linux only. Iqleb and Filee target Windows first; the Linux builds of Filee and RustyFiles are a preview and a beta port.

### Summary, all cores

Iqleb was fastest in 37 of 61 compared conversions.

Conversions where another tool was faster:

| Conversion | Fastest tool | Iqleb time relative to it |
|---|---|---|
| jsonl_zst_to_parquet_snappy | duckdb | 1.25x |
| xlsx_to_csv | python_calamine | 1.21x |
| sqlite_all_to_parquet_snappy | duckdb | 1.03x |
| parquet_snappy_to_csv | polars | 1.66x |
| parquet_to_arrow | pandas_pyarrow | 1.62x |
| arrow_to_parquet_snappy | polars | 2.39x |
| csv_to_jsonl | polars | 1.19x |
| xlsx_to_csv_apps | duckdb | 2.36x |
| ods_to_csv | rustyfiles | 11.34x |
| avro_to_parquet | duckdb | 1.94x |
| msgpack_to_json | msgpack | 1.94x |
| tiny_csv_to_json | rustyfiles | 1.82x |
| tiny_png_to_jpg | rustyfiles | 1.04x |
| png_to_jpg | libvips | 1.32x |
| docx_to_md | rustyfiles | 1.53x |
| docx_to_txt | rustyfiles | 1.59x |
| epub_to_md | rustyfiles | 1.03x |
| pdf_prose_to_txt | pdftotext | 2.75x |
| wav_to_flac | flac | 4.32x |
| flac_to_wav | flac | 2.80x |
| wav_to_m4a | ffmpeg | 1.39x |
| zip_to_targz | 7zip+tar+pigz | 1.88x |
| tar_to_tarzst | zstd | 1.01x |
| woff2_to_ttf | woff2_decompress | 1.07x |

Conversions where another tool used less memory:

| Conversion | Tool | Its peak | Iqleb peak |
|---|---|---|---|
| sqlite_all_to_parquet_snappy | duckdb | 131.2 MiB | 145.6 MiB |
| geojson_to_csv | ogr2ogr | 56.8 MiB | 668.6 MiB |
| tiny_csv_to_json | rustyfiles | 13.3 MiB | 18.6 MiB |
| tiny_png_to_jpg | imagemagick | 10.8 MiB | 14.5 MiB |
| png_to_jpg | libvips | 42.4 MiB | 48.7 MiB |
| jpg_to_png | libvips | 47.1 MiB | 69.6 MiB |
| tiff_to_png | libvips | 43.2 MiB | 82.7 MiB |
| bmp_to_png | pillow | 63.9 MiB | 71.3 MiB |
| png_batch_to_jpg | rustyfiles | 131.2 MiB | 152.9 MiB |
| pdf_prose_to_txt | pdftotext | 16.3 MiB | 20.8 MiB |
| wav_to_flac | flac | 3.5 MiB | 14.1 MiB |
| flac_to_wav | flac | 2.9 MiB | 13.8 MiB |
| wav_to_aiff | sox | 3.8 MiB | 13.6 MiB |
| zip_to_targz | 7zip+tar+gzip | 6.4 MiB | 14.6 MiB |
| targz_to_zip | tar+zip | 3.4 MiB | 23.4 MiB |
| zip_to_tar | 7zip+tar | 6.4 MiB | 14.2 MiB |
| ttf_to_woff2 | woff2_compress | 29.3 MiB | 40.6 MiB |
| woff2_to_ttf | woff2_decompress | 6.1 MiB | 15.8 MiB |

Conversions Iqleb refused or failed that another tool completed:

| Conversion | Completed by |
|---|---|
| pdf_to_txt | pdftotext |
| mp4_to_wav | ffmpeg, filee, rustyfiles |

Conversions where another tool wrote a file more than 10% smaller:

| Conversion | Tool | Its output | Iqleb output |
|---|---|---|---|
| csv_to_parquet_snappy | duckdb | 339.2 MiB | 416.8 MiB |
| csv_to_parquet_zstd3 | duckdb | 243.3 MiB | 322.6 MiB |
| csv_gz_to_parquet_snappy | duckdb | 339.2 MiB | 416.8 MiB |
| jsonl_zst_to_parquet_snappy | duckdb | 196.2 MiB | 227.1 MiB |
| json_to_parquet_snappy | duckdb | 9.0 MiB | 10.4 MiB |
| jsonl_to_parquet_snappy | duckdb | 196.2 MiB | 227.1 MiB |
| sqlite_all_to_parquet_snappy | duckdb | 38.1 MiB | 42.7 MiB |
| arrow_to_parquet_snappy | pandas_pyarrow | 73.1 MiB | 89.2 MiB |
| tiny_png_to_jpg | filee | 1 KiB | 1 KiB |
| jpg_to_png | pillow | 13.0 MiB | 16.6 MiB |
| png_to_webp_lossless | pillow | 19.1 MiB | 22.3 MiB |
| tiff_to_png | imagemagick | 19.8 MiB | 22.8 MiB |
| bmp_to_png | imagemagick | 19.8 MiB | 22.8 MiB |
| mp3_to_wav | ffmpeg | 100.9 MiB | 201.9 MiB |
| ttf_to_woff2 | woff2_compress | 253 KiB | 300 KiB |
| stl_to_obj | filee | 15.3 MiB | 39.7 MiB |

### Summary, one core

Iqleb was fastest in 39 of 61 compared conversions.

Conversions where another tool was faster:

| Conversion | Fastest tool | Iqleb time relative to it |
|---|---|---|
| csv_gz_to_parquet_snappy | polars | 1.25x |
| jsonl_zst_to_parquet_snappy | polars | 1.22x |
| xlsx_to_csv | python_calamine | 1.03x |
| sqlite_all_to_parquet_snappy | duckdb | 1.65x |
| parquet_snappy_to_csv | polars | 1.58x |
| arrow_to_parquet_snappy | pandas_pyarrow | 1.48x |
| csv_to_jsonl | polars | 1.29x |
| xlsx_to_csv_apps | rustyfiles | 2.70x |
| ods_to_csv | rustyfiles | 10.65x |
| avro_to_parquet | duckdb | 1.08x |
| msgpack_to_json | msgpack | 2.06x |
| tiny_csv_to_json | rustyfiles | 1.59x |
| png_to_jpg | libvips | 1.01x |
| docx_to_md | rustyfiles | 1.95x |
| docx_to_txt | rustyfiles | 1.81x |
| epub_to_md | rustyfiles | 1.02x |
| odt_to_md | rustyfiles | 1.02x |
| pdf_prose_to_txt | pdftotext | 1.96x |
| wav_to_flac | flac | 4.95x |
| flac_to_wav | flac | 2.64x |
| wav_to_m4a | ffmpeg | 2.72x |
| woff2_to_ttf | woff2_decompress | 1.08x |

Conversions where another tool used less memory:

| Conversion | Tool | Its peak | Iqleb peak |
|---|---|---|---|
| geojson_to_csv | ogr2ogr | 56.9 MiB | 668.2 MiB |
| tiny_csv_to_json | rustyfiles | 13.3 MiB | 18.5 MiB |
| tiny_png_to_jpg | imagemagick | 10.8 MiB | 14.2 MiB |
| png_to_jpg | libvips | 39.3 MiB | 48.7 MiB |
| jpg_to_png | libvips | 42.9 MiB | 69.2 MiB |
| tiff_to_png | libvips | 39.4 MiB | 82.7 MiB |
| bmp_to_png | pillow | 63.9 MiB | 71.5 MiB |
| pdf_prose_to_txt | pdftotext | 16.2 MiB | 20.9 MiB |
| wav_to_flac | flac | 3.6 MiB | 14.4 MiB |
| flac_to_wav | flac | 2.9 MiB | 14.1 MiB |
| wav_to_aiff | sox | 3.8 MiB | 13.7 MiB |
| zip_to_targz | 7zip+tar+pigz | 6.4 MiB | 14.6 MiB |
| targz_to_zip | tar+zip | 3.5 MiB | 15.2 MiB |
| zip_to_tar | 7zip+tar | 6.5 MiB | 14.2 MiB |
| ttf_to_woff2 | woff2_compress | 29.3 MiB | 40.7 MiB |
| woff2_to_ttf | woff2_decompress | 6.1 MiB | 15.8 MiB |

Conversions Iqleb refused or failed that another tool completed:

| Conversion | Completed by |
|---|---|
| pdf_to_txt | pdftotext |
| mp4_to_wav | ffmpeg, filee, rustyfiles |

Conversions where another tool wrote a file more than 10% smaller:

| Conversion | Tool | Its output | Iqleb output |
|---|---|---|---|
| csv_to_parquet_snappy | duckdb | 339.2 MiB | 416.8 MiB |
| csv_to_parquet_zstd3 | duckdb | 243.3 MiB | 322.6 MiB |
| csv_gz_to_parquet_snappy | duckdb | 339.2 MiB | 416.8 MiB |
| jsonl_zst_to_parquet_snappy | duckdb | 196.2 MiB | 227.1 MiB |
| json_to_parquet_snappy | duckdb | 9.0 MiB | 10.4 MiB |
| jsonl_to_parquet_snappy | duckdb | 196.2 MiB | 227.1 MiB |
| sqlite_all_to_parquet_snappy | duckdb | 38.1 MiB | 42.7 MiB |
| arrow_to_parquet_snappy | pandas_pyarrow | 73.1 MiB | 89.2 MiB |
| tiny_png_to_jpg | filee | 1 KiB | 1 KiB |
| jpg_to_png | pillow | 13.0 MiB | 16.6 MiB |
| png_to_webp_lossless | pillow | 19.1 MiB | 22.3 MiB |
| tiff_to_png | imagemagick | 19.8 MiB | 22.8 MiB |
| bmp_to_png | imagemagick | 19.8 MiB | 22.8 MiB |
| mp3_to_wav | ffmpeg | 100.9 MiB | 201.9 MiB |
| ttf_to_woff2 | fonttools | 252 KiB | 300 KiB |
| stl_to_obj | filee | 15.3 MiB | 39.7 MiB |

## Tool versions

| Tool | Version |
|---|---|
| 7zip | 7-Zip (z) 26.06 (x64) |
| assimp | Assimp 5.3.1 |
| calamine | 0.12.0 |
| duckdb | v2.0.1 (Cyanoptera) 8d78114e90 |
| ffmpeg | ffmpeg version 6.1.1-3ubuntu5 |
| filee | filee 2.8.0 |
| flac | flac 1.5.0 |
| fonttools | 4.69.1 |
| imagemagick | ImageMagick 6.9.12-98 Q16 x86_64 18038 |
| iqleb | iqleb 0.1.0 |
| libreoffice | LibreOffice 26.8.4.1 |
| libreoffice (large tabular) | LibreOffice 24.2.7.2 |
| libvips | vips-8.15.1 |
| miller | mlr 6.25.0 |
| msgpack | 1.2.4 |
| ogr2ogr | GDAL 3.8.4, released 2024/02/08 |
| pandas | 3.1.2 |
| pandas_pyarrow | 3.1.2 27.0.0 |
| pandoc | pandoc 3.9 |
| pdftotext | pdftotext version 24.02.0 |
| pillow | 13.0.0 |
| polars | 2.2.0 |
| pyarrow | 27.0.0 |
| pyreadstat | 1.3.9 |
| pysubs2 | 1.9.1 |
| python_calamine | 0.12.0 27.0.0 |
| python_openpyxl | 3.1.5 27.0.0 |
| qsv | qsv 16.1.0-mimalloc |
| rustyfiles | v1.3.5 (f64254b), built from source for Linux |
| sox | SoX v14.4.2 |
| ssconvert | ssconvert version '1.12.56' |

## Large tabular

### csv to parquet snappy

`csv_to_parquet_snappy`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 1.54 s | 1.00x | 85.8 MiB | 4.83 s | 1.00x | 48.3 MiB | 416.8 MiB | parquet verified: 9500000 rows, 12 columns, codec=SNAPPY |
| duckdb | 2.47 s | 1.60x | 887.6 MiB | 7.39 s | 1.53x | 335.9 MiB | 339.2 MiB | parquet verified: 9500000 rows, 12 columns, codec=SNAPPY |
| pandas_pyarrow | 3.75 s | 2.43x | 3083.6 MiB | 6.60 s | 1.37x | 3029.6 MiB | 347.9 MiB | parquet verified: 9500000 rows, 12 columns, codec=SNAPPY |
| polars | 2.18 s | 1.42x | 2213.8 MiB | 5.78 s | 1.20x | 1914.6 MiB | 457.4 MiB | parquet verified: 9500000 rows, 12 columns, codec=SNAPPY |

### csv to parquet zstd3

`csv_to_parquet_zstd3`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 1.81 s | 1.00x | 93.1 MiB | 5.90 s | 1.00x | 49.7 MiB | 322.6 MiB | parquet verified: 9500000 rows, 12 columns, codec=ZSTD |
| duckdb | 2.75 s | 1.52x | 1048.1 MiB | 8.68 s | 1.47x | 307.8 MiB | 243.3 MiB | parquet verified: 9500000 rows, 12 columns, codec=ZSTD |
| pandas_pyarrow | 4.75 s | 2.62x | 3074.7 MiB | 7.72 s | 1.31x | 3023.6 MiB | 257.3 MiB | parquet verified: 9500000 rows, 12 columns, codec=ZSTD |
| polars | 2.54 s | 1.40x | 2203.2 MiB | 7.63 s | 1.29x | 1844.1 MiB | 283.6 MiB | parquet verified: 9500000 rows, 12 columns, codec=ZSTD |

### csv to parquet zstd bare

`csv_to_parquet_zstd_bare`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 2.13 s | 1.00x | 93.1 MiB | 5.68 s | 1.00x | 49.9 MiB | 322.6 MiB | parquet verified: 9500000 rows, 12 columns, codec=ZSTD |

### csv gz to parquet snappy

`csv_gz_to_parquet_snappy`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 3.39 s | 1.00x | 76.8 MiB | 7.71 s | 1.00x | 49.3 MiB | 416.8 MiB | parquet verified: 9500000 rows, 12 columns, codec=SNAPPY |
| duckdb | 6.03 s | 1.78x | 727.0 MiB | 11.57 s | 1.50x | 244.2 MiB | 339.2 MiB | parquet verified: 9500000 rows, 12 columns, codec=SNAPPY |
| pandas_pyarrow | 6.80 s | 2.01x | 3041.3 MiB | 7.24 s | 0.94x | 3061.3 MiB | 347.9 MiB | parquet verified: 9500000 rows, 12 columns, codec=SNAPPY |
| polars | 3.84 s | 1.13x | 1879.5 MiB | 6.16 s | 0.80x | 1824.1 MiB | 457.8 MiB | parquet verified: 9500000 rows, 12 columns, codec=SNAPPY |

### jsonl zst to parquet snappy

`jsonl_zst_to_parquet_snappy`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 3.13 s | 1.00x | 89.1 MiB | 7.06 s | 1.00x | 55.5 MiB | 227.1 MiB | parquet verified: 4350000 rows, 12 columns, codec=SNAPPY |
| duckdb | 2.51 s | 0.80x | 939.8 MiB | 6.51 s | 0.92x | 188.3 MiB | 196.2 MiB | parquet verified: 4350000 rows, 12 columns, codec=SNAPPY |
| pandas_pyarrow | 3.69 s | 1.18x | 1838.2 MiB | 5.93 s | 0.84x | 1779.9 MiB | 199.5 MiB | parquet verified: 4350000 rows, 12 columns, codec=SNAPPY |
| polars | 2.54 s | 0.81x | 1433.8 MiB | 5.77 s | 0.82x | 1425.2 MiB | 209.6 MiB | parquet verified: 4350000 rows, 12 columns, codec=SNAPPY |

### json to parquet snappy

`json_to_parquet_snappy`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 111 ms | 1.00x | 77.6 MiB | 324 ms | 1.00x | 46.5 MiB | 10.4 MiB | parquet verified: 200000 rows, 12 columns, codec=SNAPPY |
| duckdb | 500 ms | 4.50x | 365.0 MiB | 517 ms | 1.59x | 260.3 MiB | 9.0 MiB | parquet verified: 200000 rows, 12 columns, codec=SNAPPY |
| pandas_pyarrow | 1.16 s | 10.47x | 545.4 MiB | 1.18 s | 3.65x | 545.3 MiB | 9.9 MiB | parquet verified: 200000 rows, 12 columns, codec=SNAPPY |
| polars | 587 ms | 5.28x | 629.0 MiB | 618 ms | 1.90x | 629.1 MiB | 9.6 MiB | parquet verified: 200000 rows, 12 columns, codec=SNAPPY |

### jsonl to parquet snappy

`jsonl_to_parquet_snappy`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 1.47 s | 1.00x | 98.1 MiB | 5.19 s | 1.00x | 52.3 MiB | 227.1 MiB | parquet verified: 4350000 rows, 12 columns, codec=SNAPPY |
| duckdb | 1.81 s | 1.23x | 786.7 MiB | 5.79 s | 1.12x | 135.9 MiB | 196.2 MiB | parquet verified: 4350000 rows, 12 columns, codec=SNAPPY |
| pandas_pyarrow | 2.92 s | 1.99x | 1818.0 MiB | 6.24 s | 1.20x | 1777.8 MiB | 199.5 MiB | parquet verified: 4350000 rows, 12 columns, codec=SNAPPY |
| polars | 1.96 s | 1.34x | 2341.5 MiB | 6.69 s | 1.29x | 2255.6 MiB | 209.6 MiB | parquet verified: 4350000 rows, 12 columns, codec=SNAPPY |

### xlsx to parquet snappy

`xlsx_to_parquet_snappy`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 1.28 s | 1.00x | 50.2 MiB | 1.37 s | 1.00x | 45.5 MiB | 4.4 MiB | parquet verified: 100000 rows, 12 columns, codec=SNAPPY |
| python_calamine | 1.42 s | 1.11x | 235.9 MiB | 1.38 s | 1.01x | 235.2 MiB | 4.4 MiB | parquet verified: 100000 rows, 12 columns, codec=SNAPPY |
| python_openpyxl | 5.02 s | 3.91x | 231.4 MiB | 6.22 s | 4.54x | 231.2 MiB | 4.4 MiB | parquet verified: 100000 rows, 12 columns, codec=SNAPPY |

### xlsx to csv

`xlsx_to_csv`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 1.28 s | 1.00x | 24.5 MiB | 1.43 s | 1.00x | 23.4 MiB | 10.9 MiB | csv verified: 100000 rows, 12 columns |
| libreoffice | 2.47 s | 1.94x | 218.5 MiB | 2.82 s | 1.97x | 220.1 MiB | 10.2 MiB | csv verified: 100000 rows, 12 columns |
| python_calamine | 1.06 s | 0.83x | 124.4 MiB | 1.39 s | 0.97x | 124.5 MiB | 11.5 MiB | csv verified: 100000 rows, 12 columns |
| python_openpyxl | 4.81 s | 3.77x | 97.9 MiB | 5.98 s | 4.17x | 97.9 MiB | 11.8 MiB | csv verified: 100000 rows, 12 columns |

### sqlite all to parquet snappy

`sqlite_all_to_parquet_snappy`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 869 ms | 1.00x | 145.6 MiB | 2.55 s | 1.00x | 67.0 MiB | 42.7 MiB | 5 tables verified: 1000000 rows, codec=SNAPPY |
| duckdb | 840 ms | 0.97x | 131.2 MiB | 1.55 s | 0.61x | 90.9 MiB | 38.1 MiB | 5 tables verified: 1000000 rows, codec=SNAPPY |

### parquet snappy to csv

`parquet_snappy_to_csv`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 4.16 s | 1.00x | 37.2 MiB | 11.60 s | 1.00x | 30.4 MiB | 1497.5 MiB | csv verified: 13500000 rows, 12 columns |
| duckdb | 3.62 s | 0.87x | 3108.9 MiB | 11.66 s | 1.01x | 321.2 MiB | 1496.1 MiB | csv verified: 13500000 rows, 12 columns |
| pandas_pyarrow | 5.33 s | 1.28x | 1847.3 MiB | 7.46 s | 0.64x | 1741.8 MiB | 1591.2 MiB | csv verified: 13500000 rows, 12 columns |
| polars | 2.51 s | 0.60x | 1942.6 MiB | 7.33 s | 0.63x | 1862.9 MiB | 1497.5 MiB | csv verified: 13500000 rows, 12 columns |

### parquet zstd to jsonl

`parquet_zstd_to_jsonl`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 3.10 s | 1.00x | 37.3 MiB | 7.03 s | 1.00x | 30.7 MiB | 3218.9 MiB | jsonl verified: 13500000 rows, 12 columns |
| duckdb | 5.29 s | 1.71x | 4265.5 MiB | 13.44 s | 1.91x | 284.1 MiB | 3217.5 MiB | jsonl verified: 13500000 rows, 12 columns |
| pandas_pyarrow | – | – | – | – | – | – | – | all cores: FAILED: ended by signal 9 after 28 s; one core: FAILED: ended by signal 9 after 36 s |
| polars | 3.99 s | 1.29x | 1918.7 MiB | 10.66 s | 1.52x | 1838.5 MiB | 3218.9 MiB | jsonl verified: 13500000 rows, 12 columns |

### parquet to arrow

`parquet_to_arrow`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 1.99 s | 1.00x | 31.4 MiB | 2.19 s | 1.00x | 28.1 MiB | 1318.0 MiB | arrow verified: 13500000 rows, 12 columns |
| pandas_pyarrow | 1.23 s | 0.62x | 1846.8 MiB | 2.44 s | 1.12x | 1741.4 MiB | 1316.2 MiB | arrow verified: 13500000 rows, 12 columns |
| polars | 1.67 s | 0.84x | 1948.5 MiB | 2.50 s | 1.14x | 1854.1 MiB | 1699.2 MiB | arrow verified: 13500000 rows, 12 columns |

### arrow to parquet snappy

`arrow_to_parquet_snappy`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 876 ms | 1.00x | 143.0 MiB | 980 ms | 1.00x | 60.5 MiB | 89.2 MiB | parquet verified: 2000000 rows, 12 columns, codec=SNAPPY |
| pandas_pyarrow | 647 ms | 0.74x | 345.7 MiB | 664 ms | 0.68x | 345.5 MiB | 73.1 MiB | parquet verified: 2000000 rows, 12 columns, codec=SNAPPY |
| polars | 367 ms | 0.42x | 520.2 MiB | 779 ms | 0.80x | 513.8 MiB | 77.0 MiB | parquet verified: 2000000 rows, 12 columns, codec=SNAPPY |

### csv to jsonl

`csv_to_jsonl`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 3.98 s | 1.00x | 34.5 MiB | 8.82 s | 1.00x | 20.6 MiB | 2262.4 MiB | jsonl verified: 9500000 rows, 12 columns |
| duckdb | 4.50 s | 1.13x | 1865.1 MiB | 10.63 s | 1.21x | 265.6 MiB | 2261.5 MiB | jsonl verified: 9500000 rows, 12 columns |
| miller | 17.44 s | 4.39x | 264.7 MiB | 17.30 s | 1.96x | 264.6 MiB | 2471.0 MiB | jsonl verified: 9500000 rows, 12 columns |
| polars | 3.34 s | 0.84x | 2172.3 MiB | 6.84 s | 0.78x | 1835.8 MiB | 2262.5 MiB | jsonl verified: 9500000 rows, 12 columns |
| qsv | 13.88 s | 3.49x | 1997.0 MiB | 28.37 s | 3.21x | 7757.6 MiB | 2262.5 MiB | jsonl verified: 9500000 rows, 12 columns |

## Tabular

### CSV to Excel (200,000 rows x 10 columns)

`csv_to_xlsx`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 1.49 s | 1.00x | 35.1 MiB | 1.65 s | 1.00x | 22.0 MiB | 11.7 MiB | 200000 rows, id sum matches |
| duckdb | 2.05 s | 1.37x | 67.4 MiB | 2.05 s | 1.24x | 67.2 MiB | 11.7 MiB | 200000 rows, id sum matches |
| filee | 5.45 s | 3.65x | 1325.3 MiB | 8.08 s | 4.90x | 1271.7 MiB | 12.3 MiB | 200000 rows, id sum matches |
| gnumeric | 26.10 s | 17.46x | 367.3 MiB | 26.59 s | 16.11x | 367.2 MiB | 12.6 MiB | 200000 rows, id sum matches |
| libreoffice | 8.14 s | 5.44x | 672.0 MiB | 9.88 s | 5.98x | 672.2 MiB | 11.8 MiB | 200000 rows, id sum matches |
| pandas | 15.93 s | 10.66x | 402.7 MiB | 15.75 s | 9.55x | 394.1 MiB | 11.5 MiB | 200000 rows, id sum matches |
| polars | 11.92 s | 7.98x | 633.0 MiB | 12.52 s | 7.59x | 631.2 MiB | 11.9 MiB | 200000 rows, id sum matches |
| rustyfiles | 2.62 s | 1.76x | 424.5 MiB | 2.44 s | 1.48x | 424.6 MiB | 12.0 MiB | 200000 rows, id sum matches |

### Parquet to Excel (200,000 rows x 10 columns)

`parquet_to_xlsx`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 1.37 s | 1.00x | 30.0 MiB | 1.52 s | 1.00x | 27.7 MiB | 11.7 MiB | 200000 rows, id sum matches |
| duckdb | 1.84 s | 1.34x | 58.9 MiB | 1.97 s | 1.30x | 58.5 MiB | 11.7 MiB | 200000 rows, id sum matches |
| pandas | 15.71 s | 11.45x | 480.9 MiB | 17.00 s | 11.21x | 450.9 MiB | 11.5 MiB | 200000 rows, id sum matches |
| polars | 10.54 s | 7.68x | 631.4 MiB | 10.85 s | 7.16x | 629.2 MiB | 12.0 MiB | 200000 rows, id sum matches |

### Excel to CSV (200,000 rows x 10 columns)

`xlsx_to_csv_apps`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 2.37 s | 1.00x | 25.9 MiB | 2.38 s | 1.00x | 25.3 MiB | 17.6 MiB | 200000 rows, id sum matches |
| duckdb | 1.00 s | 0.42x | 64.3 MiB | 1.01 s | 0.42x | 63.8 MiB | 18.7 MiB | 200000 rows, id sum matches |
| filee | 6.26 s | 2.64x | 1353.1 MiB | 7.46 s | 3.14x | 1355.8 MiB | 17.8 MiB | 200000 rows, id sum matches |
| gnumeric | 4.58 s | 1.94x | 312.5 MiB | 4.39 s | 1.85x | 312.6 MiB | 18.0 MiB | 200000 rows, id sum matches |
| libreoffice | 4.13 s | 1.75x | 333.1 MiB | 4.40 s | 1.85x | 333.2 MiB | 17.6 MiB | 200000 rows, id sum matches |
| rustyfiles | 1.08 s | 0.46x | 240.4 MiB | 881 ms | 0.37x | 240.3 MiB | 18.2 MiB | 200000 rows, id sum matches |
| xlsx2csv | 5.69 s | 2.41x | 34.7 MiB | 6.06 s | 2.55x | 34.7 MiB | 17.6 MiB | 200000 rows, id sum matches |

### CSV to JSON (200,000 rows x 10 columns)

`csv_to_json_apps`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 92 ms | 1.00x | 29.6 MiB | 150 ms | 1.00x | 21.0 MiB | 37.2 MiB | 200000 rows, id sum matches |
| duckdb | 219 ms | 2.38x | 180.5 MiB | 298 ms | 1.99x | 183.4 MiB | 37.1 MiB | 200000 rows, id sum matches |
| filee | 2.32 s | 25.16x | 996.6 MiB | 2.79 s | 18.61x | 1065.9 MiB | 49.3 MiB | 200000 rows, id sum matches |
| miller | 372 ms | 4.04x | 195.4 MiB | 620 ms | 4.13x | 182.1 MiB | 45.1 MiB | 200000 rows, id sum matches |
| pandas | 615 ms | 6.67x | 250.5 MiB | 597 ms | 3.98x | 230.9 MiB | 36.7 MiB | 200000 rows, id sum matches |
| polars | 240 ms | 2.60x | 120.2 MiB | 251 ms | 1.67x | 118.4 MiB | 36.7 MiB | 200000 rows, id sum matches |
| rustyfiles | 572 ms | 6.21x | 234.3 MiB | 421 ms | 2.80x | 234.4 MiB | 49.3 MiB | 200000 rows, id sum matches |

### OpenDocument sheet to CSV (200,000 rows x 10 columns)

`ods_to_csv`

Filee stops here at its own safety limit: content.xml is over 256 MB unpacked.

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 14.89 s | 1.00x | 253.4 MiB | 17.08 s | 1.00x | 253.5 MiB | 17.6 MiB | 200000 rows, id sum matches |
| filee | – | – | – | – | – | – | – | FAILED: exit 1: |
| gnumeric | 13.88 s | 0.93x | 306.9 MiB | 17.38 s | 1.02x | 307.1 MiB | 18.0 MiB | 200000 rows, id sum matches |
| libreoffice | 5.09 s | 0.34x | 256.7 MiB | 9.54 s | 0.56x | 256.9 MiB | 17.6 MiB | 200000 rows, id sum matches |
| pandas | 2.88 s | 0.19x | 524.6 MiB | 4.29 s | 0.25x | 524.8 MiB | 17.6 MiB | 200000 rows, id sum matches |
| rustyfiles | 1.31 s | 0.09x | 314.6 MiB | 1.60 s | 0.09x | 314.7 MiB | 17.8 MiB | 200000 rows, id sum matches |

### Avro to Parquet (200,000 rows x 10 columns)

`avro_to_parquet`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 491 ms | 1.00x | 61.2 MiB | 470 ms | 1.00x | 51.2 MiB | 6.0 MiB | 200000 rows, id sum matches |
| duckdb | 253 ms | 0.52x | 151.1 MiB | 433 ms | 0.92x | 153.8 MiB | 5.6 MiB | 200000 rows, id sum matches |
| polars | 395 ms | 0.80x | 145.6 MiB | 444 ms | 0.95x | 132.7 MiB | 5.7 MiB | 200000 rows, id sum matches |

### ORC to Parquet (200,000 rows x 10 columns)

`orc_to_parquet`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 80 ms | 1.00x | 90.4 MiB | 99 ms | 1.00x | 78.4 MiB | 6.0 MiB | 200000 rows, id sum matches |
| pyarrow | 280 ms | 3.51x | 155.9 MiB | 259 ms | 2.63x | 154.8 MiB | 6.0 MiB | 200000 rows, id sum matches |

### MessagePack to JSON (200,000 rows x 10 columns)

`msgpack_to_json`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 1.13 s | 1.00x | 28.6 MiB | 1.19 s | 1.00x | 28.2 MiB | 37.2 MiB | 200000 rows, id sum matches |
| msgpack | 581 ms | 0.52x | 204.8 MiB | 579 ms | 0.49x | 204.8 MiB | 40.5 MiB | 200000 rows, id sum matches |

### GeoJSON points to CSV (200,000 features)

`geojson_to_csv`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 1.45 s | 1.00x | 668.6 MiB | 1.54 s | 1.00x | 668.2 MiB | 20.5 MiB | 200000 rows, id sum matches |
| duckdb | 3.96 s | 2.73x | 84.9 MiB | 3.94 s | 2.57x | 85.5 MiB | 20.5 MiB | 200000 rows, id sum matches |
| filee | 3.71 s | 2.56x | 1001.6 MiB | 6.10 s | 3.98x | 1002.5 MiB | 19.2 MiB | 200000 rows, id sum matches |
| ogr2ogr | 3.97 s | 2.74x | 56.8 MiB | 3.71 s | 2.41x | 56.9 MiB | 20.2 MiB | 200000 rows, id sum matches |

### XML records to CSV (200,000 rows x 10 columns)

`xml_to_csv`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 2.74 s | 1.00x | 19.7 MiB | 2.65 s | 1.00x | 18.1 MiB | 17.6 MiB | 200000 rows, id sum matches |
| filee | 5.26 s | 1.92x | 892.8 MiB | 5.13 s | 1.93x | 846.6 MiB | 17.8 MiB | 200000 rows, id sum matches |
| pandas | 8.08 s | 2.94x | 1002.4 MiB | 7.79 s | 2.94x | 1002.6 MiB | 17.6 MiB | 200000 rows, id sum matches |

### dBase (DBF) to CSV (200,000 rows x 10 columns)

`dbf_to_csv`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 118 ms | 1.00x | 19.9 MiB | 178 ms | 1.00x | 17.6 MiB | 17.0 MiB | 200000 rows, id sum matches |
| csvkit | 4.68 s | 39.59x | 289.0 MiB | 5.94 s | 33.42x | 289.0 MiB | 17.6 MiB | 200000 rows, id sum matches |
| ogr2ogr | 865 ms | 7.32x | 41.9 MiB | 1.20 s | 6.78x | 41.7 MiB | 17.0 MiB | 200000 rows, id sum matches |

### Stata to CSV (200,000 rows x 10 columns)

`stata_to_csv`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 90 ms | 1.00x | 21.2 MiB | 148 ms | 1.00x | 18.9 MiB | 16.9 MiB | 200000 rows, id sum matches |
| pandas | 1.10 s | 12.19x | 236.5 MiB | 1.07 s | 7.24x | 236.3 MiB | 16.9 MiB | 200000 rows, id sum matches |
| pyreadstat | 1.14 s | 12.65x | 221.3 MiB | 1.14 s | 7.68x | 221.2 MiB | 16.9 MiB | 200000 rows, id sum matches |

## Startup

### Start-up cost: 10-row CSV to JSON

`tiny_csv_to_json`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 8 ms | 1.00x | 18.6 MiB | 8 ms | 1.00x | 18.5 MiB | 0 KiB | 10 records |
| duckdb | 39 ms | 5.02x | 43.7 MiB | 39 ms | 4.70x | 43.9 MiB | 0 KiB | 10 records |
| filee | 533 ms | 68.71x | 109.7 MiB | 562 ms | 67.60x | 110.0 MiB | 1 KiB | 10 records |
| miller | 20 ms | 2.58x | 30.8 MiB | 20 ms | 2.44x | 30.4 MiB | 1 KiB | 10 records |
| pandas | 325 ms | 41.89x | 102.8 MiB | 318 ms | 38.19x | 102.6 MiB | 0 KiB | 10 records |
| polars | 166 ms | 21.39x | 61.4 MiB | 156 ms | 18.73x | 59.6 MiB | 0 KiB | 10 records |
| rustyfiles | 4 ms | 0.55x | 13.3 MiB | 5 ms | 0.63x | 13.3 MiB | 1 KiB | 10 records |

### Start-up cost: 64x64 PNG to JPEG

`tiny_png_to_jpg`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 5 ms | 1.00x | 14.5 MiB | 6 ms | 1.00x | 14.2 MiB | 1 KiB | PSNR 51.5 dB |
| filee | 567 ms | 124.16x | 111.8 MiB | 622 ms | 112.47x | 112.2 MiB | 1 KiB | PSNR 51.1 dB |
| imagemagick | 6 ms | 1.24x | 10.8 MiB | 7 ms | 1.25x | 10.8 MiB | 1 KiB | PSNR 51.1 dB |
| libvips | 30 ms | 6.55x | 31.6 MiB | 31 ms | 5.62x | 31.7 MiB | 1 KiB | PSNR 51.7 dB |
| pillow | 44 ms | 9.57x | 19.0 MiB | 45 ms | 8.09x | 19.0 MiB | 1 KiB | PSNR 51.7 dB |
| rustyfiles | 4 ms | 0.96x | 14.6 MiB | 6 ms | 1.15x | 14.5 MiB | 1 KiB | PSNR 51.5 dB |

## Images

### PNG to JPEG, quality 90 (4000x3000)

`png_to_jpg`

All writers use quality 90 without chroma subsampling.

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 481 ms | 1.00x | 48.7 MiB | 393 ms | 1.00x | 48.7 MiB | 2.7 MiB | PSNR 35.6 dB |
| filee | 973 ms | 2.02x | 215.8 MiB | 1.01 s | 2.58x | 214.7 MiB | 2.8 MiB | PSNR 35.5 dB |
| imagemagick | 463 ms | 0.96x | 171.0 MiB | 462 ms | 1.18x | 171.1 MiB | 2.8 MiB | PSNR 35.5 dB |
| libvips | 364 ms | 0.76x | 42.4 MiB | 390 ms | 0.99x | 39.3 MiB | 2.9 MiB | PSNR 35.6 dB |
| pillow | 387 ms | 0.80x | 110.4 MiB | 404 ms | 1.03x | 110.4 MiB | 2.9 MiB | PSNR 35.6 dB |
| rustyfiles | 417 ms | 0.87x | 131.1 MiB | 435 ms | 1.11x | 131.0 MiB | 2.7 MiB | PSNR 35.6 dB |

### JPEG to PNG (4000x3000)

`jpg_to_png`

PNG writers spend different effort by default, so read time together with output size.

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 146 ms | 1.00x | 69.6 MiB | 143 ms | 1.00x | 69.2 MiB | 16.6 MiB | PSNR 56.6 dB |
| filee | 6.77 s | 46.32x | 182.5 MiB | 6.66 s | 46.46x | 182.5 MiB | 13.0 MiB | pixel-exact |
| imagemagick | 4.62 s | 31.62x | 103.8 MiB | 4.82 s | 33.61x | 103.8 MiB | 13.0 MiB | pixel-exact |
| libvips | 982 ms | 6.72x | 47.1 MiB | 1.02 s | 7.15x | 42.9 MiB | 20.7 MiB | pixel-exact |
| pillow | 3.49 s | 23.89x | 65.1 MiB | 3.29 s | 22.95x | 64.9 MiB | 13.0 MiB | pixel-exact |
| rustyfiles | 1.16 s | 7.91x | 155.4 MiB | 1.15 s | 8.05x | 155.2 MiB | 13.2 MiB | PSNR 56.6 dB |

### PNG to WebP (4000x3000)

`png_to_webp_lossless`

Iqleb writes lossless WebP. ImageMagick, libvips and Pillow are set to lossless. A tool whose command line has no lossless switch is marked LOSSY and not ranked. Writers spend different effort by default, so read time together with output size.

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 282 ms | 1.00x | 162.5 MiB | 305 ms | 1.00x | 162.5 MiB | 22.3 MiB | pixel-exact |
| filee | 2.20 s | – | 251.2 MiB | 2.40 s | – | 253.3 MiB | 2.0 MiB | LOSSY, PSNR 35.2 dB, not the same work as a lossless output |
| imagemagick | 4.79 s | 17.00x | 492.4 MiB | 5.48 s | 17.99x | 492.5 MiB | 19.1 MiB | pixel-exact |
| libvips | 4.77 s | 16.93x | 456.8 MiB | 5.44 s | 17.85x | 456.6 MiB | 19.1 MiB | pixel-exact |
| pillow | 4.45 s | 15.81x | 499.8 MiB | 5.09 s | 16.69x | 499.7 MiB | 19.1 MiB | pixel-exact |
| rustyfiles | 5.34 s | – | 251.5 MiB | 5.64 s | – | 251.3 MiB | 2.2 MiB | LOSSY, PSNR 35.3 dB, not the same work as a lossless output |

### TIFF to PNG (4000x3000)

`tiff_to_png`

PNG writers spend different effort by default, so read time together with output size.

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 248 ms | 1.00x | 82.7 MiB | 263 ms | 1.00x | 82.7 MiB | 22.8 MiB | pixel-exact |
| filee | 3.38 s | 13.64x | 182.5 MiB | 4.17 s | 15.84x | 182.3 MiB | 19.8 MiB | pixel-exact |
| imagemagick | 2.33 s | 9.41x | 136.2 MiB | 2.48 s | 9.43x | 135.7 MiB | 19.8 MiB | pixel-exact |
| libvips | 1.03 s | 4.14x | 43.2 MiB | 1.30 s | 4.92x | 39.4 MiB | 32.8 MiB | pixel-exact |
| pillow | 2.65 s | 10.69x | 96.9 MiB | 2.71 s | 10.29x | 96.9 MiB | 20.7 MiB | pixel-exact |
| rustyfiles | 1.03 s | 4.15x | 170.3 MiB | 982 ms | 3.73x | 170.2 MiB | 20.6 MiB | pixel-exact |

### PNG to BMP (4000x3000)

`png_to_bmp`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 194 ms | 1.00x | 48.5 MiB | 195 ms | 1.00x | 48.6 MiB | 34.3 MiB | pixel-exact |
| filee | 1.14 s | 5.85x | 181.2 MiB | 1.14 s | 5.86x | 180.1 MiB | 34.3 MiB | pixel-exact |
| imagemagick | 406 ms | 2.09x | 135.9 MiB | 415 ms | 2.13x | 135.9 MiB | 34.3 MiB | pixel-exact |
| libvips | 507 ms | 2.61x | 161.4 MiB | 533 ms | 2.73x | 161.4 MiB | 34.3 MiB | pixel-exact |
| pillow | 416 ms | 2.14x | 63.5 MiB | 393 ms | 2.02x | 63.5 MiB | 34.3 MiB | pixel-exact |
| rustyfiles | 243 ms | 1.25x | 162.6 MiB | 230 ms | 1.18x | 162.5 MiB | 34.3 MiB | pixel-exact |

### BMP to PNG (4000x3000)

`bmp_to_png`

PNG writers spend different effort by default, so read time together with output size.

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 253 ms | 1.00x | 71.3 MiB | 277 ms | 1.00x | 71.5 MiB | 22.8 MiB | pixel-exact |
| filee | 3.64 s | 14.41x | 212.5 MiB | 3.88 s | 14.02x | 212.5 MiB | 19.8 MiB | pixel-exact |
| imagemagick | 2.05 s | 8.12x | 169.7 MiB | 2.29 s | 8.28x | 169.7 MiB | 19.8 MiB | pixel-exact |
| libvips | 1.21 s | 4.81x | 198.1 MiB | 1.40 s | 5.04x | 198.1 MiB | 32.8 MiB | pixel-exact |
| pillow | 2.66 s | 10.54x | 63.9 MiB | 2.60 s | 9.38x | 63.9 MiB | 20.7 MiB | pixel-exact |
| rustyfiles | 1.10 s | 4.35x | 169.7 MiB | 1.07 s | 3.87x | 169.7 MiB | 20.6 MiB | pixel-exact |

### PNG to PDF (4000x3000)

`png_to_pdf`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 1.17 s | 1.00x | 48.8 MiB | 1.15 s | 1.00x | 48.6 MiB | 33.2 MiB | 1 page, lossless image |
| filee | 5.64 s | 4.83x | 548.9 MiB | 5.63 s | 4.91x | 548.0 MiB | 33.2 MiB | 1 page, lossless image |
| imagemagick | 2.08 s | 1.78x | 168.9 MiB | 1.89 s | 1.65x | 168.9 MiB | 32.7 MiB | 1 page, lossless image |
| pillow | 462 ms | – | 66.5 MiB | 437 ms | – | 66.6 MiB | 850 KiB | LOSSY, 1 page with a JPEG image, not the same work as a lossless embed |
| rustyfiles | 1.26 s | 1.08x | 172.0 MiB | 1.26 s | 1.10x | 171.9 MiB | 33.2 MiB | 1 page, lossless image |

### 12 PNG files to JPEG (4000x3000 each)

`png_batch_to_jpg`

Each tool gets all files in one command.

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 1.82 s | 1.00x | 152.9 MiB | 6.25 s | 1.00x | 49.2 MiB | 32.8 MiB | 12 files, first PSNR 35.6 dB |
| filee | 2.81 s | 1.54x | 793.0 MiB | 7.40 s | 1.18x | 698.7 MiB | 33.0 MiB | 12 files, first PSNR 35.5 dB |
| imagemagick | 6.66 s | 3.66x | 171.3 MiB | 6.87 s | 1.10x | 171.4 MiB | 33.0 MiB | 12 files, first PSNR 35.5 dB |
| rustyfiles | 6.76 s | 3.71x | 131.2 MiB | 6.39 s | 1.02x | 131.2 MiB | 32.8 MiB | 12 files, first PSNR 35.6 dB |

## Documents

### Markdown to Word (300 sections)

`md_to_docx`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 53 ms | 1.00x | 27.4 MiB | 57 ms | 1.00x | 27.8 MiB | 19 KiB | all 300 section markers present |
| filee | 829 ms | 15.55x | 159.1 MiB | 923 ms | 16.08x | 164.8 MiB | 39 KiB | all 300 section markers present |
| pandoc | 1.03 s | 19.26x | 174.2 MiB | 1.12 s | 19.45x | 174.4 MiB | 36 KiB | all 300 section markers present |
| rustyfiles | 96 ms | 1.80x | 34.4 MiB | 135 ms | 2.36x | 34.5 MiB | 22 KiB | all 300 section markers present |

### Markdown to HTML (300 sections)

`md_to_html`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 17 ms | 1.00x | 19.0 MiB | 16 ms | 1.00x | 18.7 MiB | 304 KiB | all 300 section markers present |
| filee | 792 ms | 46.06x | 117.5 MiB | 719 ms | 43.92x | 117.5 MiB | 279 KiB | all 300 section markers present |
| pandoc | 1.22 s | 71.09x | 166.8 MiB | 1.04 s | 63.32x | 166.8 MiB | 285 KiB | all 300 section markers present |
| rustyfiles | 101 ms | 5.85x | 33.4 MiB | 95 ms | 5.82x | 33.6 MiB | 288 KiB | all 300 section markers present |

### Word to Markdown (300 sections)

`docx_to_md`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 44 ms | 1.00x | 22.1 MiB | 56 ms | 1.00x | 22.1 MiB | 212 KiB | all 300 section markers present |
| filee | 3.37 s | 77.09x | 190.0 MiB | 3.20 s | 56.95x | 190.1 MiB | 215 KiB | all 300 section markers present |
| pandoc | 2.20 s | 50.31x | 208.2 MiB | 1.85 s | 32.94x | 208.2 MiB | 215 KiB | all 300 section markers present |
| rustyfiles | 29 ms | 0.65x | 22.4 MiB | 29 ms | 0.51x | 22.3 MiB | 213 KiB | all 300 section markers present |

### Word to plain text (300 sections)

`docx_to_txt`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 40 ms | 1.00x | 22.2 MiB | 44 ms | 1.00x | 22.0 MiB | 197 KiB | all 300 section markers present |
| filee | 3.37 s | 84.70x | 190.0 MiB | 3.06 s | 69.53x | 190.1 MiB | 186 KiB | all 300 section markers present |
| libreoffice | 1.60 s | 40.29x | 222.8 MiB | 1.52 s | 34.63x | 223.4 MiB | 198 KiB | all 300 section markers present |
| pandoc | 1.88 s | 47.30x | 208.1 MiB | 1.80 s | 41.00x | 208.1 MiB | 273 KiB | all 300 section markers present |
| rustyfiles | 25 ms | 0.63x | 22.3 MiB | 24 ms | 0.55x | 22.4 MiB | 199 KiB | all 300 section markers present |

### HTML to Markdown (300 sections)

`html_to_md`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 30 ms | 1.00x | 22.0 MiB | 24 ms | 1.00x | 22.1 MiB | 215 KiB | all 300 section markers present |
| filee | 2.80 s | 93.70x | 189.3 MiB | 2.33 s | 99.21x | 189.4 MiB | 215 KiB | all 300 section markers present |
| pandoc | 1.06 s | 35.54x | 213.6 MiB | 1.03 s | 43.68x | 218.7 MiB | 215 KiB | all 300 section markers present |

### EPUB to Markdown (300 sections)

`epub_to_md`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 21 ms | 1.00x | 20.0 MiB | 21 ms | 1.00x | 20.3 MiB | 213 KiB | all 300 section markers present |
| filee | 913 ms | 43.63x | 154.5 MiB | 913 ms | 43.06x | 157.2 MiB | 214 KiB | all 300 section markers present |
| pandoc | 1.21 s | 57.82x | 186.7 MiB | 1.20 s | 56.75x | 186.6 MiB | 235 KiB | all 300 section markers present |
| rustyfiles | 20 ms | 0.97x | 20.5 MiB | 21 ms | 0.98x | 20.6 MiB | 213 KiB | all 300 section markers present |

### OpenDocument text to Markdown (300 sections)

`odt_to_md`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 65 ms | 1.00x | 23.5 MiB | 76 ms | 1.00x | 23.6 MiB | 215 KiB | all 300 section markers present |
| filee | 2.62 s | 40.17x | 183.6 MiB | 2.65 s | 35.04x | 183.6 MiB | 230 KiB | all 300 section markers present |
| pandoc | 1.44 s | 22.04x | 210.1 MiB | 1.40 s | 18.45x | 210.1 MiB | 221 KiB | all 300 section markers present |
| rustyfiles | 73 ms | 1.11x | 34.9 MiB | 74 ms | 0.98x | 34.9 MiB | 211 KiB | all 300 section markers present |

### PDF with tables and lists to plain text (300 sections)

`pdf_to_txt`

Iqleb refuses a page with no single-column reading order, such as this one.

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | – | – | – | – | – | – | – | all cores: FAILED: exit 1: are-bench/runs/pdf_to_txt/default/iqleb/in/report.pdf' was refused during document processing (unsupported-feature at pdf-pa; one core: FAILED: exit 1: pare-bench/runs/pdf_to_txt/single/iqleb/in/report.pdf' was refused during document processing (unsupported-feature at pdf-pa |
| filee | – | – | – | – | – | – | – | WRONG OUTPUT: ValueError: 285 of 300 section markers present |
| pdftotext | 206 ms | – | 16.9 MiB | 190 ms | – | 16.8 MiB | 227 KiB | all 300 section markers present |

### Single-column PDF to plain text (300 sections)

`pdf_prose_to_txt`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 305 ms | 1.00x | 20.8 MiB | 306 ms | 1.00x | 20.9 MiB | 257 KiB | all 300 section markers present |
| filee | 3.51 s | 11.53x | 387.1 MiB | 3.65 s | 11.92x | 382.4 MiB | 255 KiB | all 300 section markers present |
| pdftotext | 111 ms | 0.36x | 16.3 MiB | 156 ms | 0.51x | 16.2 MiB | 253 KiB | all 300 section markers present |

## Media

### WAV to FLAC, level 5 (10 min stereo 16-bit)

`wav_to_flac`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 3.50 s | 1.00x | 14.1 MiB | 3.60 s | 1.00x | 14.4 MiB | 48.5 MiB | flac, samples identical |
| ffmpeg | 2.50 s | 0.71x | 56.4 MiB | 1.17 s | 0.33x | 56.5 MiB | 47.4 MiB | flac, samples identical |
| filee | 3.54 s | 1.01x | 111.9 MiB | 2.22 s | 0.62x | 113.0 MiB | 47.4 MiB | flac, samples identical |
| flac | 811 ms | 0.23x | 3.5 MiB | 727 ms | 0.20x | 3.6 MiB | 47.9 MiB | flac, samples identical |
| rustyfiles | 2.70 s | 0.77x | 56.0 MiB | 1.47 s | 0.41x | 56.2 MiB | 47.4 MiB | flac, samples identical |
| sox | 1.17 s | 0.33x | 8.2 MiB | 1.27 s | 0.35x | 8.2 MiB | 47.9 MiB | flac, samples identical |

### FLAC to WAV (10 min stereo 16-bit)

`flac_to_wav`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 1.49 s | 1.00x | 13.8 MiB | 1.57 s | 1.00x | 14.1 MiB | 100.9 MiB | pcm_s16le, samples identical |
| ffmpeg | 572 ms | 0.38x | 51.5 MiB | 870 ms | 0.56x | 51.4 MiB | 100.9 MiB | pcm_s16le, samples identical |
| filee | 1.33 s | 0.89x | 111.5 MiB | 1.79 s | 1.14x | 110.0 MiB | 100.9 MiB | pcm_s16le, samples identical |
| flac | 533 ms | 0.36x | 2.9 MiB | 594 ms | 0.38x | 2.9 MiB | 100.9 MiB | pcm_s16le, samples identical |
| rustyfiles | 883 ms | 0.59x | 143.4 MiB | 1.19 s | 0.76x | 143.5 MiB | 100.9 MiB | pcm_s16le, samples identical |
| sox | 609 ms | 0.41x | 7.6 MiB | 726 ms | 0.46x | 7.6 MiB | 100.9 MiB | pcm_s16le, samples identical |

### WAV to AIFF (10 min stereo 16-bit)

`wav_to_aiff`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 87 ms | 1.00x | 13.6 MiB | 80 ms | 1.00x | 13.7 MiB | 100.9 MiB | pcm_s16be, samples identical |
| ffmpeg | 1.82 s | 20.95x | 50.9 MiB | 451 ms | 5.68x | 51.4 MiB | 100.9 MiB | pcm_s16be, samples identical |
| filee | 2.55 s | 29.41x | 111.7 MiB | 1.43 s | 18.04x | 112.6 MiB | 100.9 MiB | pcm_s16be, samples identical |
| sox | 169 ms | 1.95x | 3.8 MiB | 147 ms | 1.85x | 3.8 MiB | 100.9 MiB | pcm_s16be, samples identical |

### WAV to M4A (10 min stereo 16-bit)

`wav_to_m4a`

Iqleb writes lossless ALAC and ffmpeg is set to ALAC. Rows marked LOSSY encode AAC, which is different work.

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 6.53 s | 1.00x | 15.2 MiB | 6.66 s | 1.00x | 14.9 MiB | 50.5 MiB | alac, samples identical |
| ffmpeg | 4.70 s | 0.72x | 52.2 MiB | 2.44 s | 0.37x | 52.3 MiB | 51.0 MiB | alac, samples identical |
| filee | 17.85 s | – | 113.8 MiB | 13.90 s | – | 113.3 MiB | 13.9 MiB | LOSSY aac, not the same work as a lossless output |
| rustyfiles | 17.53 s | – | 52.8 MiB | 13.46 s | – | 52.9 MiB | 13.9 MiB | LOSSY aac, not the same work as a lossless output |

### MP3 to WAV (10 min stereo 16-bit)

`mp3_to_wav`

MP3 decoders differ in the last bits and in padding, so only duration is checked. Iqleb writes 32-bit float WAV here, twice the size of 16-bit.

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 653 ms | 1.00x | 15.1 MiB | 724 ms | 1.00x | 15.1 MiB | 201.9 MiB | pcm_f32le, full duration |
| ffmpeg | 2.10 s | 3.21x | 51.8 MiB | 975 ms | 1.35x | 52.0 MiB | 100.9 MiB | pcm_s16le, full duration |
| filee | 2.92 s | 4.48x | 112.1 MiB | 1.95 s | 2.69x | 110.2 MiB | 100.9 MiB | pcm_s16le, full duration |
| rustyfiles | 2.26 s | 3.46x | 51.8 MiB | 1.01 s | 1.39x | 51.6 MiB | 100.9 MiB | pcm_s16le, full duration |

### MP4 to MKV (60 s 720p H.264 + AAC)

`mp4_to_mkv`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 20 ms | 1.00x | 14.9 MiB | 21 ms | 1.00x | 15.0 MiB | 19.6 MiB | video stream copied (h264+aac) |
| ffmpeg | 183 ms | 9.15x | 54.7 MiB | 112 ms | 5.29x | 54.9 MiB | 19.6 MiB | video stream copied (h264+aac) |
| filee | 992 ms | 49.48x | 110.3 MiB | 936 ms | 44.10x | 112.8 MiB | 19.6 MiB | video stream copied (h264+aac) |

### MKV to MP4 (60 s 720p H.264 + AAC)

`mkv_to_mp4`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 31 ms | 1.00x | 16.0 MiB | 33 ms | 1.00x | 16.1 MiB | 19.6 MiB | video stream copied (h264+aac) |
| ffmpeg | 149 ms | 4.81x | 54.4 MiB | 110 ms | 3.33x | 54.5 MiB | 19.6 MiB | video stream copied (h264+aac) |
| filee | 970 ms | 31.32x | 110.3 MiB | 957 ms | 28.91x | 112.8 MiB | 19.6 MiB | video stream copied (h264+aac) |
| rustyfiles | 9.65 s | – | 210.6 MiB | 25.62 s | – | 138.2 MiB | 17.1 MiB | RE-ENCODED to h264+aac, not the same work as a stream copy (60.033333s, frames differ) |

### Audio from MP4 to WAV (60 s 720p H.264 + AAC)

`mp4_to_wav`

Iqleb does not decode AAC, so it refuses this conversion by design.

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | – | – | – | – | – | – | – | all cores: FAILED: exit 1: y but is still maturing; its limits are in docs/reference/beta-routes.md#mp4-to-wav Cannot write '/home/user/Iqleb/target/co; one core: FAILED: exit 1: ly but is still maturing; its limits are in docs/reference/beta-routes.md#mp4-to-wav Cannot write '/home/user/Iqleb/target/c |
| ffmpeg | 240 ms | – | 54.8 MiB | 125 ms | – | 54.6 MiB | 5.5 MiB | pcm_s16le, full duration |
| filee | 1.03 s | – | 110.2 MiB | 985 ms | – | 112.8 MiB | 5.5 MiB | pcm_s16le, full duration |
| rustyfiles | 316 ms | – | 54.3 MiB | 189 ms | – | 54.6 MiB | 5.5 MiB | pcm_s16le, full duration |

## Captions

### SRT to WebVTT (20,000 cues)

`srt_to_vtt`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 33 ms | 1.00x | 19.7 MiB | 31 ms | 1.00x | 19.7 MiB | 1.2 MiB | all 20000 cues and timings |
| ffmpeg | 1.29 s | 39.55x | 58.3 MiB | 342 ms | 11.05x | 58.3 MiB | 1.2 MiB | all 20000 cues and timings |
| filee | 758 ms | 23.22x | 221.0 MiB | 715 ms | 23.08x | 221.5 MiB | 1.2 MiB | all 20000 cues and timings |
| pysubs2 | 332 ms | 10.18x | 37.5 MiB | 313 ms | 10.13x | 37.4 MiB | 1.4 MiB | all 20000 cues and timings |

### WebVTT to SRT (20,000 cues)

`vtt_to_srt`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 33 ms | 1.00x | 18.5 MiB | 34 ms | 1.00x | 18.6 MiB | 1.4 MiB | all 20000 cues and timings |
| ffmpeg | 1.21 s | 36.48x | 58.3 MiB | 370 ms | 10.75x | 58.3 MiB | 1.4 MiB | all 20000 cues and timings |
| filee | 656 ms | 19.78x | 206.7 MiB | 683 ms | 19.82x | 209.2 MiB | 1.4 MiB | all 20000 cues and timings |
| pysubs2 | 326 ms | 9.81x | 36.0 MiB | 323 ms | 9.37x | 36.0 MiB | 1.4 MiB | all 20000 cues and timings |

### ASS to SRT (20,000 cues)

`ass_to_srt`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 33 ms | 1.00x | 21.2 MiB | 35 ms | 1.00x | 21.1 MiB | 1.4 MiB | all 20000 cues and timings |
| ffmpeg | 1.10 s | 33.69x | 58.7 MiB | 337 ms | 9.76x | 58.8 MiB | 1.8 MiB | all 20000 cues and timings |
| filee | 660 ms | 20.20x | 248.9 MiB | 698 ms | 20.21x | 248.7 MiB | 1.4 MiB | all 20000 cues and timings |
| pysubs2 | 267 ms | 8.19x | 34.9 MiB | 267 ms | 7.73x | 35.0 MiB | 1.4 MiB | all 20000 cues and timings |

## Archives

### ZIP to TAR.GZ, level 6 (40 files, 80 MiB)

`zip_to_targz`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 1.72 s | 1.00x | 14.6 MiB | 1.80 s | 1.00x | 14.6 MiB | 32.7 MiB | all 40 entries identical |
| 7zip+tar+gzip | 2.79 s | 1.62x | 6.4 MiB | 2.71 s | 1.50x | 6.4 MiB | 32.6 MiB | all 40 entries identical |
| 7zip+tar+pigz | 919 ms | 0.53x | 6.5 MiB | 2.42 s | 1.35x | 6.4 MiB | 32.6 MiB | all 40 entries identical |
| filee | 2.47 s | 1.43x | 117.8 MiB | 2.52 s | 1.40x | 115.1 MiB | 32.7 MiB | all 40 entries identical |

### TAR.GZ to ZIP, level 6 (40 files, 80 MiB)

`targz_to_zip`

7-Zip's Deflate levels are not zlib's; -mx=3 is its closest effort to level 6. Compare output size.

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 723 ms | 1.00x | 23.4 MiB | 1.85 s | 1.00x | 15.2 MiB | 32.7 MiB | all 40 entries identical |
| filee | 2.63 s | 3.63x | 121.8 MiB | 3.06 s | 1.66x | 115.5 MiB | 32.7 MiB | all 40 entries identical |
| tar+7zip | 922 ms | 1.28x | 38.1 MiB | 1.91 s | 1.04x | 38.3 MiB | 33.8 MiB | all 40 entries identical |
| tar+zip | 2.97 s | 4.10x | 3.4 MiB | 3.03 s | 1.64x | 3.5 MiB | 32.6 MiB | all 40 entries identical |

### ZIP to 7z (40 files, 80 MiB)

`zip_to_7z`

Compression settings differ between 7z writers; compare time together with output size.

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 14.18 s | 1.00x | 211.2 MiB | 47.03 s | 1.00x | 58.7 MiB | 30.2 MiB | all 40 entries identical |
| 7zip | 48.50 s | 3.42x | 381.2 MiB | 57.36 s | 1.22x | 381.3 MiB | 30.2 MiB | all 40 entries identical |
| filee | 50.37 s | 3.55x | 381.1 MiB | 54.95 s | 1.17x | 381.2 MiB | 30.2 MiB | all 40 entries identical |

### TAR to TAR.ZST, level 3 (40 files, 80 MiB)

`tar_to_tarzst`

zstd compresses the TAR stream as it is; Iqleb reads the entries and writes a new TAR.

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 283 ms | 1.00x | 17.4 MiB | 284 ms | 1.00x | 17.4 MiB | 34.2 MiB | all 40 entries identical |
| zstd | 280 ms | 0.99x | 43.8 MiB | 335 ms | 1.18x | 44.4 MiB | 34.1 MiB | all 40 entries identical |

### ZIP to TAR (40 files, 80 MiB)

`zip_to_tar`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 99 ms | 1.00x | 14.2 MiB | 98 ms | 1.00x | 14.2 MiB | 80.0 MiB | all 40 entries identical |
| 7zip+tar | 289 ms | 2.93x | 6.4 MiB | 288 ms | 2.93x | 6.5 MiB | 80.0 MiB | all 40 entries identical |
| filee | 799 ms | 8.10x | 113.3 MiB | 819 ms | 8.34x | 115.0 MiB | 80.1 MiB | all 40 entries identical |

## Assets

### TTF to WOFF2 (DejaVu Sans, 6253 glyphs)

`ttf_to_woff2`

Iqleb spends less effort and writes a larger WOFF2 than the other encoders.

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 1.21 s | 1.00x | 40.6 MiB | 1.37 s | 1.00x | 40.7 MiB | 300 KiB | 6253 glyphs |
| filee | 2.11 s | 1.75x | 141.1 MiB | 2.76 s | 2.02x | 143.7 MiB | 253 KiB | 6253 glyphs |
| fonttools | 1.97 s | 1.63x | 57.3 MiB | 2.31 s | 1.69x | 57.1 MiB | 252 KiB | 6253 glyphs |
| woff2_compress | 1.55 s | 1.28x | 29.3 MiB | 1.71 s | 1.25x | 29.3 MiB | 253 KiB | 6253 glyphs |

### WOFF2 to TTF (6253 glyphs)

`woff2_to_ttf`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 19 ms | 1.00x | 15.8 MiB | 16 ms | 1.00x | 15.8 MiB | 742 KiB | 6253 glyphs |
| filee | 649 ms | 34.39x | 115.0 MiB | 597 ms | 37.07x | 115.2 MiB | 742 KiB | 6253 glyphs |
| fonttools | 543 ms | 28.78x | 34.9 MiB | 473 ms | 29.37x | 34.8 MiB | 735 KiB | 6253 glyphs |
| woff2_decompress | 18 ms | 0.93x | 6.1 MiB | 15 ms | 0.93x | 6.1 MiB | 742 KiB | 6253 glyphs |

### TTF to WOFF (6253 glyphs)

`ttf_to_woff`

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 35 ms | 1.00x | 14.4 MiB | 37 ms | 1.00x | 14.3 MiB | 372 KiB | 6253 glyphs |
| filee | 688 ms | 19.61x | 111.0 MiB | 713 ms | 19.49x | 114.6 MiB | 372 KiB | 6253 glyphs |
| fonttools | 165 ms | 4.70x | 25.2 MiB | 155 ms | 4.25x | 25.2 MiB | 371 KiB | 6253 glyphs |

### STL to OBJ (500,000 triangles)

`stl_to_obj`

Iqleb writes unwelded vertices, which is less work and a larger file; assimp and Filee merge them.

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 409 ms | 1.00x | 96.9 MiB | 397 ms | 1.00x | 96.9 MiB | 39.7 MiB | 500000 triangles |
| assimp | 734 ms | 1.80x | 237.7 MiB | 754 ms | 1.90x | 237.7 MiB | 20.2 MiB | 500000 triangles |
| filee | 1.02 s | 2.51x | 129.6 MiB | 1.05 s | 2.64x | 132.1 MiB | 15.3 MiB | 500000 triangles |

### OBJ to STL (500,000 triangles)

`obj_to_stl`

Writers may differ: binary or ASCII STL. Compare output size.

| Tool | Time (all cores) | vs Iqleb (all cores) | Peak memory (all cores) | Time (one core) | vs Iqleb (one core) | Peak memory (one core) | Output | Result |
|---|---|---|---|---|---|---|---|---|
| **iqleb** | 349 ms | 1.00x | 66.3 MiB | 371 ms | 1.00x | 66.1 MiB | 23.8 MiB | 500000 triangles |
| assimp | 562 ms | 1.61x | 199.8 MiB | 608 ms | 1.64x | 199.9 MiB | 23.8 MiB | 500000 triangles |
| filee | 1.17 s | 3.37x | 202.5 MiB | 1.55 s | 4.18x | 199.2 MiB | 23.8 MiB | 500000 triangles |
