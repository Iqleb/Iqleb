# Test dataset manifest

Generated mock data for exercising Iqleb's readers and writers. This file is written by `tools/mockdata` after every run — do not edit it by hand; run `mockdata manifest` to re-render it from `manifest.json`.

**Read this instead of opening the files.** Every row count, column type and null rate below is recorded at generation time, so the shape of a multi-gigabyte file can be established without reading a byte of it. Column definitions live once per schema under [Schemas](#schemas); each file names the schema it was generated from.

45 files · 450 rows · 291.1 KB on disk · rendered 2026-10-13T18:44:37Z

## Files

| File | Path | Format | Schema | Rows | Columns | Size |
|---|---|---|---|---|---|---|
| `customers_sample.csv` | `csv/customers_sample.csv` | csv | [`customers`](#schema-customers) | 10 | 13 | 1.8 KB |
| `customers_sample.xlsx` | `excel/customers_sample.xlsx` | excel | [`customers`](#schema-customers) | 10 | 13 | 6.5 KB |
| `customers_sample.json` | `json/customers_sample.json` | json | [`customers`](#schema-customers) | 10 | 13 | 3.1 KB |
| `customers_sample.jsonl` | `jsonl/customers_sample.jsonl` | jsonl | [`customers`](#schema-customers) | 10 | 13 | 3.1 KB |
| `customers_sample.parquet` | `parquet/customers_sample.parquet` | parquet | [`customers`](#schema-customers) | 10 | 13 | 5.2 KB |
| `customers_sample.tsv` | `tsv/customers_sample.tsv` | tsv | [`customers`](#schema-customers) | 10 | 13 | 1.8 KB |
| `customers_sample.txt` | `txt/customers_sample.txt` | txt | [`customers`](#schema-customers) | 10 | 13 | 1.8 KB |
| `events_sample.csv` | `csv/events_sample.csv` | csv | [`events`](#schema-events) | 10 | 8 | 1.1 KB |
| `events_sample.xlsx` | `excel/events_sample.xlsx` | excel | [`events`](#schema-events) | 10 | 8 | 5.8 KB |
| `events_sample.json` | `json/events_sample.json` | json | [`events`](#schema-events) | 10 | 8 | 2.0 KB |
| `events_sample.jsonl` | `jsonl/events_sample.jsonl` | jsonl | [`events`](#schema-events) | 10 | 8 | 2.0 KB |
| `events_sample.parquet` | `parquet/events_sample.parquet` | parquet | [`events`](#schema-events) | 10 | 8 | 3.2 KB |
| `events_sample.tsv` | `tsv/events_sample.tsv` | tsv | [`events`](#schema-events) | 10 | 8 | 1.1 KB |
| `events_sample.txt` | `txt/events_sample.txt` | txt | [`events`](#schema-events) | 10 | 8 | 1.1 KB |
| `financials_sample.csv` | `csv/financials_sample.csv` | csv | [`financials`](#schema-financials) | 10 | 8 | 0.8 KB |
| `financials_sample.xlsx` | `excel/financials_sample.xlsx` | excel | [`financials`](#schema-financials) | 10 | 8 | 5.7 KB |
| `financials_sample.json` | `json/financials_sample.json` | json | [`financials`](#schema-financials) | 10 | 8 | 1.7 KB |
| `financials_sample.jsonl` | `jsonl/financials_sample.jsonl` | jsonl | [`financials`](#schema-financials) | 10 | 8 | 1.7 KB |
| `financials_sample.parquet` | `parquet/financials_sample.parquet` | parquet | [`financials`](#schema-financials) | 10 | 8 | 2.9 KB |
| `financials_sample.tsv` | `tsv/financials_sample.tsv` | tsv | [`financials`](#schema-financials) | 10 | 8 | 0.8 KB |
| `financials_sample.txt` | `txt/financials_sample.txt` | txt | [`financials`](#schema-financials) | 10 | 8 | 0.8 KB |
| `nested_sample.json` | `json/nested_sample.json` | json | [`nested`](#schema-nested) | 10 | 6 | 2.0 KB |
| `nested_sample.jsonl` | `jsonl/nested_sample.jsonl` | jsonl | [`nested`](#schema-nested) | 10 | 6 | 2.0 KB |
| `nested_sample.parquet` | `parquet/nested_sample.parquet` | parquet | [`nested`](#schema-nested) | 10 | 6 | 3.5 KB |
| `sensors_sample.csv` | `csv/sensors_sample.csv` | csv | [`sensors`](#schema-sensors) | 10 | 13 | 2.4 KB |
| `sensors_sample.xlsx` | `excel/sensors_sample.xlsx` | excel | [`sensors`](#schema-sensors) | 10 | 13 | 6.6 KB |
| `sensors_sample.json` | `json/sensors_sample.json` | json | [`sensors`](#schema-sensors) | 10 | 13 | 3.9 KB |
| `sensors_sample.jsonl` | `jsonl/sensors_sample.jsonl` | jsonl | [`sensors`](#schema-sensors) | 10 | 13 | 3.9 KB |
| `sensors_sample.parquet` | `parquet/sensors_sample.parquet` | parquet | [`sensors`](#schema-sensors) | 10 | 13 | 4.9 KB |
| `sensors_sample.tsv` | `tsv/sensors_sample.tsv` | tsv | [`sensors`](#schema-sensors) | 10 | 13 | 2.4 KB |
| `sensors_sample.txt` | `txt/sensors_sample.txt` | txt | [`sensors`](#schema-sensors) | 10 | 13 | 2.4 KB |
| `text_edge_sample.csv` | `csv/text_edge_sample.csv` | csv | [`text_edge`](#schema-text_edge) | 10 | 6 | 0.8 KB |
| `text_edge_sample.xlsx` | `excel/text_edge_sample.xlsx` | excel | [`text_edge`](#schema-text_edge) | 10 | 6 | 5.5 KB |
| `text_edge_sample.json` | `json/text_edge_sample.json` | json | [`text_edge`](#schema-text_edge) | 10 | 6 | 1.5 KB |
| `text_edge_sample.jsonl` | `jsonl/text_edge_sample.jsonl` | jsonl | [`text_edge`](#schema-text_edge) | 10 | 6 | 1.5 KB |
| `text_edge_sample.parquet` | `parquet/text_edge_sample.parquet` | parquet | [`text_edge`](#schema-text_edge) | 10 | 6 | 2.3 KB |
| `text_edge_sample.tsv` | `tsv/text_edge_sample.tsv` | tsv | [`text_edge`](#schema-text_edge) | 10 | 6 | 0.8 KB |
| `text_edge_sample.txt` | `txt/text_edge_sample.txt` | txt | [`text_edge`](#schema-text_edge) | 10 | 6 | 0.8 KB |
| `wide_sample.csv` | `csv/wide_sample.csv` | csv | [`wide`](#schema-wide) | 10 | 200 | 15.2 KB |
| `wide_sample.xlsx` | `excel/wide_sample.xlsx` | excel | [`wide`](#schema-wide) | 10 | 200 | 17.2 KB |
| `wide_sample.json` | `json/wide_sample.json` | json | [`wide`](#schema-wide) | 10 | 200 | 34.2 KB |
| `wide_sample.jsonl` | `jsonl/wide_sample.jsonl` | jsonl | [`wide`](#schema-wide) | 10 | 200 | 34.2 KB |
| `wide_sample.parquet` | `parquet/wide_sample.parquet` | parquet | [`wide`](#schema-wide) | 10 | 200 | 59.0 KB |
| `wide_sample.tsv` | `tsv/wide_sample.tsv` | tsv | [`wide`](#schema-wide) | 10 | 200 | 15.2 KB |
| `wide_sample.txt` | `txt/wide_sample.txt` | txt | [`wide`](#schema-wide) | 10 | 200 | 15.2 KB |

## File details

### `csv/customers_sample.csv`

One row per customer account. Mixed types with a skewed country distribution and two nullable columns — the default fixture for exercising type inference across every format. 10 rows written as csv: Comma-separated, RFC 4180 quoting, header row.

- **Format**: csv
- **Rows**: 10
- **Columns**: 13
- **Size**: 1.8 KB (1,870 bytes)
- **Schema**: [`customers`](#schema-customers) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **SHA-256**: `63e3a5d2aac5c79538c2838707a61768c226d17e8208f3f018020325256fffed`

### `excel/customers_sample.xlsx`

One row per customer account. Mixed types with a skewed country distribution and two nullable columns — the default fixture for exercising type inference across every format. 10 rows written as excel: Excel .xlsx, one sheet, typed cells, dates formatted as dates.

- **Format**: excel
- **Rows**: 10
- **Columns**: 13
- **Size**: 6.5 KB (6,658 bytes)
- **Schema**: [`customers`](#schema-customers) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **SHA-256**: `3ba5660e67529c283d8cf3ba024ad20bc3eb438658b54139aa598d7aa7f4aaf4`

### `json/customers_sample.json`

One row per customer account. Mixed types with a skewed country distribution and two nullable columns — the default fixture for exercising type inference across every format. 10 rows written as json: A single JSON array of objects, streamed — never materialised in memory.

- **Format**: json
- **Rows**: 10
- **Columns**: 13
- **Size**: 3.1 KB (3,192 bytes)
- **Schema**: [`customers`](#schema-customers) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **SHA-256**: `d04d08e1c38d7d359b73da0ea0d67d68fe9d1d0cb385847d2ce0b6bf6f39e14e`

### `jsonl/customers_sample.jsonl`

One row per customer account. Mixed types with a skewed country distribution and two nullable columns — the default fixture for exercising type inference across every format. 10 rows written as jsonl: One JSON object per line (NDJSON), UTF-8, no trailing comma.

- **Format**: jsonl
- **Rows**: 10
- **Columns**: 13
- **Size**: 3.1 KB (3,179 bytes)
- **Schema**: [`customers`](#schema-customers) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **SHA-256**: `576fc903fde22a8536883470d468f15dfa23016573010453e2604000219da15e`

### `parquet/customers_sample.parquet`

One row per customer account. Mixed types with a skewed country distribution and two nullable columns — the default fixture for exercising type inference across every format. 10 rows written as parquet: Apache Parquet, one row group per --row-group-size rows. Row groups of 131,072 rows.

- **Format**: parquet
- **Rows**: 10
- **Columns**: 13
- **Size**: 5.2 KB (5,337 bytes)
- **Schema**: [`customers`](#schema-customers) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **Note**: codec=snappy
- **SHA-256**: `6ab573bc161f8b6a441dda61518fde1fa61f5c2a3c240ff9728edf35825f5f8f`

### `tsv/customers_sample.tsv`

One row per customer account. Mixed types with a skewed country distribution and two nullable columns — the default fixture for exercising type inference across every format. 10 rows written as tsv: Tab-separated, header row.

- **Format**: tsv
- **Rows**: 10
- **Columns**: 13
- **Size**: 1.8 KB (1,870 bytes)
- **Schema**: [`customers`](#schema-customers) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **SHA-256**: `c60d485b84fda3fc0af4474119f09f5ad4065bcb5368fe3eba235f2caa19111a`

### `txt/customers_sample.txt`

One row per customer account. Mixed types with a skewed country distribution and two nullable columns — the default fixture for exercising type inference across every format. 10 rows written as txt: Pipe-delimited text. Iqleb treats .txt as delimited text with a sniffed or overridden delimiter; a non-comma delimiter is what makes this file worth having next to the CSV.

- **Format**: txt
- **Rows**: 10
- **Columns**: 13
- **Size**: 1.8 KB (1,870 bytes)
- **Schema**: [`customers`](#schema-customers) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **SHA-256**: `feb5098331408d1dd8761b26d77531e9ed81e23ff58a53cb8525237cf70b4c4a`

### `csv/events_sample.csv`

Append-only event log, one row per event, timestamps strictly increasing across the whole file. Narrow by design: the large-scale fixture. 10 rows written as csv: Comma-separated, RFC 4180 quoting, header row.

- **Format**: csv
- **Rows**: 10
- **Columns**: 8
- **Size**: 1.1 KB (1,096 bytes)
- **Schema**: [`events`](#schema-events) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **SHA-256**: `a35527d64b0060cf524a803e9fae140b397fe799dbe781a4d2e50303088ab239`

### `excel/events_sample.xlsx`

Append-only event log, one row per event, timestamps strictly increasing across the whole file. Narrow by design: the large-scale fixture. 10 rows written as excel: Excel .xlsx, one sheet, typed cells, dates formatted as dates.

- **Format**: excel
- **Rows**: 10
- **Columns**: 8
- **Size**: 5.8 KB (5,979 bytes)
- **Schema**: [`events`](#schema-events) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **SHA-256**: `83c74d70f03ee31f6a5b317bce939ac59fb7d63ab0c0576d121aa65e6daf4e5c`

### `json/events_sample.json`

Append-only event log, one row per event, timestamps strictly increasing across the whole file. Narrow by design: the large-scale fixture. 10 rows written as json: A single JSON array of objects, streamed — never materialised in memory.

- **Format**: json
- **Rows**: 10
- **Columns**: 8
- **Size**: 2.0 KB (2,049 bytes)
- **Schema**: [`events`](#schema-events) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **SHA-256**: `7e18f9aa8b90fb6f78caddae0fc470005908f3ed4caad3fe9458f78e39099505`

### `jsonl/events_sample.jsonl`

Append-only event log, one row per event, timestamps strictly increasing across the whole file. Narrow by design: the large-scale fixture. 10 rows written as jsonl: One JSON object per line (NDJSON), UTF-8, no trailing comma.

- **Format**: jsonl
- **Rows**: 10
- **Columns**: 8
- **Size**: 2.0 KB (2,036 bytes)
- **Schema**: [`events`](#schema-events) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **SHA-256**: `8afb78e4e64f81f70d31bece0ea88d9a979b6c6516ed61cd0f5063dcfed81f61`

### `parquet/events_sample.parquet`

Append-only event log, one row per event, timestamps strictly increasing across the whole file. Narrow by design: the large-scale fixture. 10 rows written as parquet: Apache Parquet, one row group per --row-group-size rows. Row groups of 131,072 rows.

- **Format**: parquet
- **Rows**: 10
- **Columns**: 8
- **Size**: 3.2 KB (3,237 bytes)
- **Schema**: [`events`](#schema-events) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **Note**: codec=snappy
- **SHA-256**: `165ada5bca779ded3efed7ba0991782765bfb51e0b4feae29ec4d84b92b47ce8`

### `tsv/events_sample.tsv`

Append-only event log, one row per event, timestamps strictly increasing across the whole file. Narrow by design: the large-scale fixture. 10 rows written as tsv: Tab-separated, header row.

- **Format**: tsv
- **Rows**: 10
- **Columns**: 8
- **Size**: 1.1 KB (1,096 bytes)
- **Schema**: [`events`](#schema-events) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **SHA-256**: `cb7bc099700db68a94714c34495ac021feff3d5ae31f1ae88f9227029538cc62`

### `txt/events_sample.txt`

Append-only event log, one row per event, timestamps strictly increasing across the whole file. Narrow by design: the large-scale fixture. 10 rows written as txt: Pipe-delimited text. Iqleb treats .txt as delimited text with a sniffed or overridden delimiter; a non-comma delimiter is what makes this file worth having next to the CSV.

- **Format**: txt
- **Rows**: 10
- **Columns**: 8
- **Size**: 1.1 KB (1,096 bytes)
- **Schema**: [`events`](#schema-events) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **SHA-256**: `5a5a9cf3aeebd01347b575d6dd6b7c068b23a73052e6a17e8ecde5e9ca893d18`

### `csv/financials_sample.csv`

One row per ledger entry. Four decimal128 columns at three precisions and three scales, which is also three different Parquet physical encodings: precision 5 stores as INT32, 18 as INT64 and 38 as a fixed-length byte array. The fixture for values that survive a format only if it stores them exactly. 10 rows written as csv: Comma-separated, RFC 4180 quoting, header row.

- **Format**: csv
- **Rows**: 10
- **Columns**: 8
- **Size**: 0.8 KB (773 bytes)
- **Schema**: [`financials`](#schema-financials) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **SHA-256**: `9a214e380d22231fcb850e41f17ba0ae6b60d2cec41486be0789bf2c937727bc`

### `excel/financials_sample.xlsx`

One row per ledger entry. Four decimal128 columns at three precisions and three scales, which is also three different Parquet physical encodings: precision 5 stores as INT32, 18 as INT64 and 38 as a fixed-length byte array. The fixture for values that survive a format only if it stores them exactly. 10 rows written as excel: Excel .xlsx, one sheet, typed cells, dates formatted as dates.

- **Format**: excel
- **Rows**: 10
- **Columns**: 8
- **Size**: 5.7 KB (5,843 bytes)
- **Schema**: [`financials`](#schema-financials) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **SHA-256**: `905ced2059eedca20d6bd688428295841f22518be86b12da3ffc006e96d6a0cf`

### `json/financials_sample.json`

One row per ledger entry. Four decimal128 columns at three precisions and three scales, which is also three different Parquet physical encodings: precision 5 stores as INT32, 18 as INT64 and 38 as a fixed-length byte array. The fixture for values that survive a format only if it stores them exactly. 10 rows written as json: A single JSON array of objects, streamed — never materialised in memory.

- **Format**: json
- **Rows**: 10
- **Columns**: 8
- **Size**: 1.7 KB (1,738 bytes)
- **Schema**: [`financials`](#schema-financials) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **SHA-256**: `9e11eccd2cf27db5af4e686c892c2406b0ab902d957a4b8076b2fbd1302baec5`

### `jsonl/financials_sample.jsonl`

One row per ledger entry. Four decimal128 columns at three precisions and three scales, which is also three different Parquet physical encodings: precision 5 stores as INT32, 18 as INT64 and 38 as a fixed-length byte array. The fixture for values that survive a format only if it stores them exactly. 10 rows written as jsonl: One JSON object per line (NDJSON), UTF-8, no trailing comma.

- **Format**: jsonl
- **Rows**: 10
- **Columns**: 8
- **Size**: 1.7 KB (1,725 bytes)
- **Schema**: [`financials`](#schema-financials) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **SHA-256**: `b6e5ba8469600742fe58114b03f2edcaaa243977eb5d3d65b48b8e20791e6599`

### `parquet/financials_sample.parquet`

One row per ledger entry. Four decimal128 columns at three precisions and three scales, which is also three different Parquet physical encodings: precision 5 stores as INT32, 18 as INT64 and 38 as a fixed-length byte array. The fixture for values that survive a format only if it stores them exactly. 10 rows written as parquet: Apache Parquet, one row group per --row-group-size rows. Row groups of 131,072 rows.

- **Format**: parquet
- **Rows**: 10
- **Columns**: 8
- **Size**: 2.9 KB (3,009 bytes)
- **Schema**: [`financials`](#schema-financials) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **Note**: codec=snappy
- **SHA-256**: `3ad23fc7b5f6b7463b5d8477acd6efe35e9d0c631c200e425841ba92449d6a83`

### `tsv/financials_sample.tsv`

One row per ledger entry. Four decimal128 columns at three precisions and three scales, which is also three different Parquet physical encodings: precision 5 stores as INT32, 18 as INT64 and 38 as a fixed-length byte array. The fixture for values that survive a format only if it stores them exactly. 10 rows written as tsv: Tab-separated, header row.

- **Format**: tsv
- **Rows**: 10
- **Columns**: 8
- **Size**: 0.8 KB (773 bytes)
- **Schema**: [`financials`](#schema-financials) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **SHA-256**: `eda281f1d86d51ec25bb11abe9911e4085dc5400d6d9ce16bffcb69940769f08`

### `txt/financials_sample.txt`

One row per ledger entry. Four decimal128 columns at three precisions and three scales, which is also three different Parquet physical encodings: precision 5 stores as INT32, 18 as INT64 and 38 as a fixed-length byte array. The fixture for values that survive a format only if it stores them exactly. 10 rows written as txt: Pipe-delimited text. Iqleb treats .txt as delimited text with a sniffed or overridden delimiter; a non-comma delimiter is what makes this file worth having next to the CSV.

- **Format**: txt
- **Rows**: 10
- **Columns**: 8
- **Size**: 0.8 KB (773 bytes)
- **Schema**: [`financials`](#schema-financials) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **SHA-256**: `04197a8d463f6fd01cc2ff106dbda37c10a5bc8b7ea64fafcdb7eb10739129d6`

### `json/nested_sample.json`

Struct and list columns alongside scalars. Emitted only for JSON, JSONL and Parquet — the flat formats cannot represent it without changing its shape. 10 rows written as json: A single JSON array of objects, streamed — never materialised in memory.

- **Format**: json
- **Rows**: 10
- **Columns**: 6
- **Size**: 2.0 KB (2,018 bytes)
- **Schema**: [`nested`](#schema-nested) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **SHA-256**: `965800793563c6413fc983cc365fee0102445946019e1bf54c6534f32baa5ae4`

### `jsonl/nested_sample.jsonl`

Struct and list columns alongside scalars. Emitted only for JSON, JSONL and Parquet — the flat formats cannot represent it without changing its shape. 10 rows written as jsonl: One JSON object per line (NDJSON), UTF-8, no trailing comma.

- **Format**: jsonl
- **Rows**: 10
- **Columns**: 6
- **Size**: 2.0 KB (2,005 bytes)
- **Schema**: [`nested`](#schema-nested) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **SHA-256**: `62a1cb65941f743938ff38f7c25d4f0efffcffc8fe4b0d7185e3bd55e500ea30`

### `parquet/nested_sample.parquet`

Struct and list columns alongside scalars. Emitted only for JSON, JSONL and Parquet — the flat formats cannot represent it without changing its shape. 10 rows written as parquet: Apache Parquet, one row group per --row-group-size rows. Row groups of 131,072 rows.

- **Format**: parquet
- **Rows**: 10
- **Columns**: 6
- **Size**: 3.5 KB (3,601 bytes)
- **Schema**: [`nested`](#schema-nested) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **Note**: codec=snappy
- **SHA-256**: `a4596694552373a280ec8d283dbc305b7369053a4af90ec1f9f0557fa167be12`

### `csv/sensors_sample.csv`

Ten float channels plus a monotonic clock and a device id. Numeric-heavy on purpose: codec and float-precision fixture. 10 rows written as csv: Comma-separated, RFC 4180 quoting, header row.

- **Format**: csv
- **Rows**: 10
- **Columns**: 13
- **Size**: 2.4 KB (2,412 bytes)
- **Schema**: [`sensors`](#schema-sensors) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **SHA-256**: `3071e72386ea0f36dbadabe7ad7ea878ebcf5fccac39ddb22df1d4c201fd5eac`

### `excel/sensors_sample.xlsx`

Ten float channels plus a monotonic clock and a device id. Numeric-heavy on purpose: codec and float-precision fixture. 10 rows written as excel: Excel .xlsx, one sheet, typed cells, dates formatted as dates.

- **Format**: excel
- **Rows**: 10
- **Columns**: 13
- **Size**: 6.6 KB (6,796 bytes)
- **Schema**: [`sensors`](#schema-sensors) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **SHA-256**: `5021ab26be459689f678be479d1472f327ec92742fc6f4ecbbd56ca0120a5146`

### `json/sensors_sample.json`

Ten float channels plus a monotonic clock and a device id. Numeric-heavy on purpose: codec and float-precision fixture. 10 rows written as json: A single JSON array of objects, streamed — never materialised in memory.

- **Format**: json
- **Rows**: 10
- **Columns**: 13
- **Size**: 3.9 KB (3,959 bytes)
- **Schema**: [`sensors`](#schema-sensors) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **SHA-256**: `25eacab29382ed3b7e73060fc2bc6896474542b103ed1b638ed994b2a302d727`

### `jsonl/sensors_sample.jsonl`

Ten float channels plus a monotonic clock and a device id. Numeric-heavy on purpose: codec and float-precision fixture. 10 rows written as jsonl: One JSON object per line (NDJSON), UTF-8, no trailing comma.

- **Format**: jsonl
- **Rows**: 10
- **Columns**: 13
- **Size**: 3.9 KB (3,946 bytes)
- **Schema**: [`sensors`](#schema-sensors) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **SHA-256**: `00fe46f6922d8147206288ed023cd11d01fb20de58250784278ec75c66f5b1e3`

### `parquet/sensors_sample.parquet`

Ten float channels plus a monotonic clock and a device id. Numeric-heavy on purpose: codec and float-precision fixture. 10 rows written as parquet: Apache Parquet, one row group per --row-group-size rows. Row groups of 131,072 rows.

- **Format**: parquet
- **Rows**: 10
- **Columns**: 13
- **Size**: 4.9 KB (5,013 bytes)
- **Schema**: [`sensors`](#schema-sensors) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **Note**: codec=snappy
- **SHA-256**: `301b05e0626b28b45cdffb115508ccea94916b5665ba0ff7114e1bcc496509e6`

### `tsv/sensors_sample.tsv`

Ten float channels plus a monotonic clock and a device id. Numeric-heavy on purpose: codec and float-precision fixture. 10 rows written as tsv: Tab-separated, header row.

- **Format**: tsv
- **Rows**: 10
- **Columns**: 13
- **Size**: 2.4 KB (2,412 bytes)
- **Schema**: [`sensors`](#schema-sensors) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **SHA-256**: `2d84ed1cb690e04d14484d9d485bc7de66e266facc4302fb3a0a81e4a1be27a6`

### `txt/sensors_sample.txt`

Ten float channels plus a monotonic clock and a device id. Numeric-heavy on purpose: codec and float-precision fixture. 10 rows written as txt: Pipe-delimited text. Iqleb treats .txt as delimited text with a sniffed or overridden delimiter; a non-comma delimiter is what makes this file worth having next to the CSV.

- **Format**: txt
- **Rows**: 10
- **Columns**: 13
- **Size**: 2.4 KB (2,412 bytes)
- **Schema**: [`sensors`](#schema-sensors) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **SHA-256**: `343cbd73c176af0197de0136edef23931a3d813e442751d22200572649e1deb4`

### `csv/text_edge_sample.csv`

Adversarial text. tricky_text draws from a 30-value pool of embedded delimiters, quotes and newlines, RTL and CJK scripts, emoji, and values that look like numbers, booleans or nulls to a type sniffer; a small row count (the 10-row sample) holds only a subset, so check the file before relying on a specific case. Sample and small profiles. 10 rows written as csv: Comma-separated, RFC 4180 quoting, header row.

- **Format**: csv
- **Rows**: 10
- **Columns**: 6
- **Size**: 0.8 KB (790 bytes)
- **Schema**: [`text_edge`](#schema-text_edge) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **SHA-256**: `5dec5f48d186720c5d104e3bc2a0e35a8a079ed846cecd6726c9c79261b96ba8`

### `excel/text_edge_sample.xlsx`

Adversarial text. tricky_text draws from a 30-value pool of embedded delimiters, quotes and newlines, RTL and CJK scripts, emoji, and values that look like numbers, booleans or nulls to a type sniffer; a small row count (the 10-row sample) holds only a subset, so check the file before relying on a specific case. Sample and small profiles. 10 rows written as excel: Excel .xlsx, one sheet, typed cells, dates formatted as dates.

- **Format**: excel
- **Rows**: 10
- **Columns**: 6
- **Size**: 5.5 KB (5,606 bytes)
- **Schema**: [`text_edge`](#schema-text_edge) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **SHA-256**: `b69de17b383bfcb9e8a061e3c57a6c2b0255ee9af66cc65d4eeeeeafd8836aaf`

### `json/text_edge_sample.json`

Adversarial text. tricky_text draws from a 30-value pool of embedded delimiters, quotes and newlines, RTL and CJK scripts, emoji, and values that look like numbers, booleans or nulls to a type sniffer; a small row count (the 10-row sample) holds only a subset, so check the file before relying on a specific case. Sample and small profiles. 10 rows written as json: A single JSON array of objects, streamed — never materialised in memory.

- **Format**: json
- **Rows**: 10
- **Columns**: 6
- **Size**: 1.5 KB (1,556 bytes)
- **Schema**: [`text_edge`](#schema-text_edge) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **SHA-256**: `9a53770cd332fafc2668f7c446be1c331f6b60ddad18d60c4b56061fd8d28d80`

### `jsonl/text_edge_sample.jsonl`

Adversarial text. tricky_text draws from a 30-value pool of embedded delimiters, quotes and newlines, RTL and CJK scripts, emoji, and values that look like numbers, booleans or nulls to a type sniffer; a small row count (the 10-row sample) holds only a subset, so check the file before relying on a specific case. Sample and small profiles. 10 rows written as jsonl: One JSON object per line (NDJSON), UTF-8, no trailing comma.

- **Format**: jsonl
- **Rows**: 10
- **Columns**: 6
- **Size**: 1.5 KB (1,543 bytes)
- **Schema**: [`text_edge`](#schema-text_edge) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **SHA-256**: `33195e1c6caa6e4643df5a426aa0960ee22d4d67418768870f721cad7156d415`

### `parquet/text_edge_sample.parquet`

Adversarial text. tricky_text draws from a 30-value pool of embedded delimiters, quotes and newlines, RTL and CJK scripts, emoji, and values that look like numbers, booleans or nulls to a type sniffer; a small row count (the 10-row sample) holds only a subset, so check the file before relying on a specific case. Sample and small profiles. 10 rows written as parquet: Apache Parquet, one row group per --row-group-size rows. Row groups of 131,072 rows.

- **Format**: parquet
- **Rows**: 10
- **Columns**: 6
- **Size**: 2.3 KB (2,306 bytes)
- **Schema**: [`text_edge`](#schema-text_edge) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **Note**: codec=snappy
- **SHA-256**: `b6b1b8e3569b9a0b9b326b69c2d587b87345af13b67db11b0211be0e79b35c49`

### `tsv/text_edge_sample.tsv`

Adversarial text. tricky_text draws from a 30-value pool of embedded delimiters, quotes and newlines, RTL and CJK scripts, emoji, and values that look like numbers, booleans or nulls to a type sniffer; a small row count (the 10-row sample) holds only a subset, so check the file before relying on a specific case. Sample and small profiles. 10 rows written as tsv: Tab-separated, header row.

- **Format**: tsv
- **Rows**: 10
- **Columns**: 6
- **Size**: 0.8 KB (790 bytes)
- **Schema**: [`text_edge`](#schema-text_edge) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **SHA-256**: `a98edb80b84355f1e1ad7af4e3fe682e2ac0fd7f7d3ce58f5447c84d3019f279`

### `txt/text_edge_sample.txt`

Adversarial text. tricky_text draws from a 30-value pool of embedded delimiters, quotes and newlines, RTL and CJK scripts, emoji, and values that look like numbers, booleans or nulls to a type sniffer; a small row count (the 10-row sample) holds only a subset, so check the file before relying on a specific case. Sample and small profiles. 10 rows written as txt: Pipe-delimited text. Iqleb treats .txt as delimited text with a sniffed or overridden delimiter; a non-comma delimiter is what makes this file worth having next to the CSV.

- **Format**: txt
- **Rows**: 10
- **Columns**: 6
- **Size**: 0.8 KB (790 bytes)
- **Schema**: [`text_edge`](#schema-text_edge) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **SHA-256**: `27ef9e0303e4a87ade24ec8318f67fc485d2324242e37bfac0ab99fcb25b30e4`

### `csv/wide_sample.csv`

200 columns of rotating type — per-column overhead fixture. 10 rows written as csv: Comma-separated, RFC 4180 quoting, header row.

- **Format**: csv
- **Rows**: 10
- **Columns**: 200
- **Size**: 15.2 KB (15,590 bytes)
- **Schema**: [`wide`](#schema-wide) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **SHA-256**: `656528eda3b27635ab3c9347322d540c1caeccb94d86015fe4f1ebcc05d5ceea`

### `excel/wide_sample.xlsx`

200 columns of rotating type — per-column overhead fixture. 10 rows written as excel: Excel .xlsx, one sheet, typed cells, dates formatted as dates.

- **Format**: excel
- **Rows**: 10
- **Columns**: 200
- **Size**: 17.2 KB (17,587 bytes)
- **Schema**: [`wide`](#schema-wide) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **SHA-256**: `d3e3cee99c84113492450e2fcb87b709926c1022be294dc265a2a820d390e27e`

### `json/wide_sample.json`

200 columns of rotating type — per-column overhead fixture. 10 rows written as json: A single JSON array of objects, streamed — never materialised in memory.

- **Format**: json
- **Rows**: 10
- **Columns**: 200
- **Size**: 34.2 KB (35,063 bytes)
- **Schema**: [`wide`](#schema-wide) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **SHA-256**: `b9437f33a96ff79a6f420d07223478dfbf652084360aea7272c77c86c260a772`

### `jsonl/wide_sample.jsonl`

200 columns of rotating type — per-column overhead fixture. 10 rows written as jsonl: One JSON object per line (NDJSON), UTF-8, no trailing comma.

- **Format**: jsonl
- **Rows**: 10
- **Columns**: 200
- **Size**: 34.2 KB (35,050 bytes)
- **Schema**: [`wide`](#schema-wide) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **SHA-256**: `4a7c4ef187d0d018f61a4b46d14aabd7ae865de552f1f2471f16de66830809cd`

### `parquet/wide_sample.parquet`

200 columns of rotating type — per-column overhead fixture. 10 rows written as parquet: Apache Parquet, one row group per --row-group-size rows. Row groups of 131,072 rows.

- **Format**: parquet
- **Rows**: 10
- **Columns**: 200
- **Size**: 59.0 KB (60,428 bytes)
- **Schema**: [`wide`](#schema-wide) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **Note**: codec=snappy
- **SHA-256**: `749964c05aba10f2d4e2f3c82e976d0a2b15947dc11835bd8a1cece65c74058b`

### `tsv/wide_sample.tsv`

200 columns of rotating type — per-column overhead fixture. 10 rows written as tsv: Tab-separated, header row.

- **Format**: tsv
- **Rows**: 10
- **Columns**: 200
- **Size**: 15.2 KB (15,590 bytes)
- **Schema**: [`wide`](#schema-wide) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **SHA-256**: `2449f804907a21bcc25eb036a9b17c8f8c07d114a11df2e1709fd0dd4459da61`

### `txt/wide_sample.txt`

200 columns of rotating type — per-column overhead fixture. 10 rows written as txt: Pipe-delimited text. Iqleb treats .txt as delimited text with a sniffed or overridden delimiter; a non-comma delimiter is what makes this file worth having next to the CSV.

- **Format**: txt
- **Rows**: 10
- **Columns**: 200
- **Size**: 15.2 KB (15,590 bytes)
- **Schema**: [`wide`](#schema-wide) · **Profile**: `sample`
- **Seed**: `20260801` · **Generated**: 2026-10-04T11:02:44Z
- **SHA-256**: `db0a981365111d3f1425e482eda63f985bc579fe1cd08a7d7e3f6a343acf97b1`

## Schemas

Column definitions for every schema referenced above.

### Schema `customers`

One row per customer account. Mixed types with a skewed country distribution and two nullable columns — the default fixture for exercising type inference across every format.

13 columns.

| Column | Type | Arrow type | Null % | Detail |
|---|---|---|---|---|
| `customer_id` | sequential | `int64` | 0% | Dense row counter, 1-based. |
| `account_uuid` | uuid | `string` | 0% | uuid |
| `full_name` | string | `string` | 0% | string (mode=name) |
| `email` | string | `string` | 0% | string (mode=email) |
| `country` | categorical | `string` | 0% | ISO country code, deliberately skewed toward NL/DE. |
| `tier` | categorical | `string` | 0% | categorical (categories=('free', 'pro', 'enterprise'), weights=(70, 25, 5)) |
| `age` | integer | `int64` | 0% | integer (low=18, high=90, distribution=normal, dist_params={'mean': 41, 'std': 13}) |
| `balance` | float | `double` | 0% | Account balance; lognormal, so the tail is long. |
| `visits` | integer | `int64` | 0% | integer (low=1, high=5000, distribution=zipf, dist_params={'a': 1.8}) |
| `active` | boolean | `bool` | 0% | boolean (true_pct=0.82) |
| `signup_date` | date | `date32[day]` | 0% | date |
| `last_seen_at` | timestamp | `timestamp[us]` | 12% | timestamp |
| `notes` | string | `string` | 30% | string (mode=sentence, max_words=10) |

### Schema `events`

Append-only event log, one row per event, timestamps strictly increasing across the whole file. Narrow by design: the large-scale fixture.

8 columns.

| Column | Type | Arrow type | Null % | Detail |
|---|---|---|---|---|
| `event_seq` | sequential | `int64` | 0% | sequential (start=1) |
| `event_id` | uuid | `string` | 0% | uuid |
| `occurred_at` | timestamp | `timestamp[us]` | 0% | Monotonic: start + row_index * 0.25s + jitter. |
| `event_type` | categorical | `dictionary<values=string, indices=int32, ordered=0>` | 0% | Dictionary-encoded, to exercise Parquet dictionary pages. |
| `platform` | categorical | `string` | 0% | categorical (categories=('web', 'ios', 'android', 'cli')) |
| `duration_ms` | float | `double` | 0% | float (distribution=exponential, dist_params={'scale': 250.0}, decimals=3) |
| `status_code` | integer | `int32` | 0% | integer (low=200, high=599, bits=32) |
| `is_error` | boolean | `bool` | 0% | boolean (true_pct=0.04) |

### Schema `financials`

One row per ledger entry. Four decimal128 columns at three precisions and three scales, which is also three different Parquet physical encodings: precision 5 stores as INT32, 18 as INT64 and 38 as a fixed-length byte array. The fixture for values that survive a format only if it stores them exactly.

8 columns.

| Column | Type | Arrow type | Null % | Detail |
|---|---|---|---|---|
| `entry_id` | sequential | `int64` | 0% | Dense row counter, 1-based. |
| `booked_on` | date | `date32[day]` | 0% | date (start=2024-01-01) |
| `currency` | categorical | `string` | 0% | categorical (categories=('EUR', 'USD', 'GBP', 'JPY', 'BRL'), weights=(40, 30, 15, 10, 5)) |
| `amount` | decimal128 | `decimal128(18, 2)` | 0% | Invoice amount in major units, two decimal places. Lognormal, so the tail is long. Parquet stores this as INT64. |
| `unit_price` | decimal128 | `decimal128(38, 6)` | 0% | Six decimal places at a precision no int64 can hold, so Parquet stores it as a 16-byte fixed-length byte array. A float64 holds these magnitudes but not their declared scale: 0.250000 comes back 0.25. |
| `tax_rate` | decimal128 | `decimal128(5, 4)` | 0% | Rate in 0..0.25 at four decimal places; Parquet stores it as INT32. |
| `adjustment` | decimal128 | `decimal128(18, 2)` | 20% | Signed and nullable: negatives and nulls in one exact column. |
| `reference` | string | `string` | 0% | string (mode=pattern, pattern=INV-{index:08d}) |

### Schema `nested`

Struct and list columns alongside scalars. Emitted only for JSON, JSONL and Parquet — the flat formats cannot represent it without changing its shape.

6 columns.

| Column | Type | Arrow type | Null % | Detail |
|---|---|---|---|---|
| `order_id` | sequential | `int64` | 0% | sequential (start=1) |
| `order_uuid` | uuid | `string` | 0% | uuid |
| `shipping` | struct | `struct<city: string, country: string, postal: int32>` | 0% | struct (fields=city/country/postal) |
| `line_items` | list | `list<item: string>` | 0% | list (item=string, max_len=4) |
| `quantities` | list | `list<item: int32>` | 0% | list (item=integer, max_len=4) |
| `total` | float | `double` | 0% | float (distribution=lognormal, dist_params={'mean': 4.0, 'sigma': 0.8}, decimals=2) |

### Schema `sensors`

Ten float channels plus a monotonic clock and a device id. Numeric-heavy on purpose: codec and float-precision fixture.

13 columns.

| Column | Type | Arrow type | Null % | Detail |
|---|---|---|---|---|
| `sampled_at` | timestamp | `timestamp[us]` | 0% | timestamp (start=2026-06-01T00:00:00, monotonic=True, step_seconds=0.1) |
| `device_id` | categorical | `string` | 0% | categorical (categories=64 values) |
| `firmware` | integer | `int8` | 0% | integer (low=1, high=9, bits=8) |
| `reading_00` | float | `double` | 2% | float (distribution=normal, dist_params={'mean': 20.0, 'std': 3.5}) |
| `reading_01` | float | `double` | 0% | float (distribution=normal, dist_params={'mean': 21.0, 'std': 3.5}) |
| `reading_02` | float | `double` | 0% | float (distribution=normal, dist_params={'mean': 22.0, 'std': 3.5}) |
| `reading_03` | float | `double` | 0% | float (distribution=normal, dist_params={'mean': 23.0, 'std': 3.5}) |
| `reading_04` | float | `double` | 2% | float (distribution=normal, dist_params={'mean': 24.0, 'std': 3.5}) |
| `reading_05` | float | `double` | 0% | float (distribution=normal, dist_params={'mean': 25.0, 'std': 3.5}) |
| `reading_06` | float | `double` | 0% | float (distribution=normal, dist_params={'mean': 26.0, 'std': 3.5}) |
| `reading_07` | float | `double` | 0% | float (distribution=normal, dist_params={'mean': 27.0, 'std': 3.5}) |
| `reading_08` | float | `double` | 2% | float (distribution=normal, dist_params={'mean': 28.0, 'std': 3.5}) |
| `reading_09` | float | `double` | 0% | float (distribution=normal, dist_params={'mean': 29.0, 'std': 3.5}) |

### Schema `text_edge`

Adversarial text. tricky_text draws from a 30-value pool of embedded delimiters, quotes and newlines, RTL and CJK scripts, emoji, and values that look like numbers, booleans or nulls to a type sniffer; a small row count (the 10-row sample) holds only a subset, so check the file before relying on a specific case. Sample and small profiles.

6 columns.

| Column | Type | Arrow type | Null % | Detail |
|---|---|---|---|---|
| `case_id` | sequential | `int64` | 0% | sequential (start=1) |
| `tricky_text` | categorical | `string` | 0% | categorical (categories=30 values) |
| `padded_code` | string | `string` | 0% | string (mode=pattern, pattern={index:012d}) |
| `mixed` | string | `string` | 0% | string (mode=pattern, pattern={word}	{index}) |
| `empty_or_null` | categorical | `string` | 25% | Empty string vs. null vs. text — three states, not two. |
| `boundary_float` | float | `double` | 0% | Straddles 2^63 (9223372036854775808): some values fit an i64, some do not, and all of them look integral to a type sniffer. |

### Schema `wide`

200 columns of rotating type — per-column overhead fixture.

200 columns.

| Column | Type | Arrow type | Null % | Detail |
|---|---|---|---|---|
| `row_id` | sequential | `int64` | 0% | sequential |
| `int_000` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_001` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_002` | string | `string` | 0% | string |
| `bool_003` | boolean | `bool` | 5% | boolean |
| `int_004` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_005` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_006` | string | `string` | 0% | string |
| `bool_007` | boolean | `bool` | 5% | boolean |
| `int_008` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_009` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_010` | string | `string` | 0% | string |
| `bool_011` | boolean | `bool` | 5% | boolean |
| `int_012` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_013` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_014` | string | `string` | 0% | string |
| `bool_015` | boolean | `bool` | 5% | boolean |
| `int_016` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_017` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_018` | string | `string` | 0% | string |
| `bool_019` | boolean | `bool` | 5% | boolean |
| `int_020` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_021` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_022` | string | `string` | 0% | string |
| `bool_023` | boolean | `bool` | 5% | boolean |
| `int_024` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_025` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_026` | string | `string` | 0% | string |
| `bool_027` | boolean | `bool` | 5% | boolean |
| `int_028` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_029` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_030` | string | `string` | 0% | string |
| `bool_031` | boolean | `bool` | 5% | boolean |
| `int_032` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_033` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_034` | string | `string` | 0% | string |
| `bool_035` | boolean | `bool` | 5% | boolean |
| `int_036` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_037` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_038` | string | `string` | 0% | string |
| `bool_039` | boolean | `bool` | 5% | boolean |
| `int_040` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_041` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_042` | string | `string` | 0% | string |
| `bool_043` | boolean | `bool` | 5% | boolean |
| `int_044` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_045` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_046` | string | `string` | 0% | string |
| `bool_047` | boolean | `bool` | 5% | boolean |
| `int_048` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_049` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_050` | string | `string` | 0% | string |
| `bool_051` | boolean | `bool` | 5% | boolean |
| `int_052` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_053` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_054` | string | `string` | 0% | string |
| `bool_055` | boolean | `bool` | 5% | boolean |
| `int_056` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_057` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_058` | string | `string` | 0% | string |
| `bool_059` | boolean | `bool` | 5% | boolean |
| `int_060` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_061` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_062` | string | `string` | 0% | string |
| `bool_063` | boolean | `bool` | 5% | boolean |
| `int_064` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_065` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_066` | string | `string` | 0% | string |
| `bool_067` | boolean | `bool` | 5% | boolean |
| `int_068` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_069` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_070` | string | `string` | 0% | string |
| `bool_071` | boolean | `bool` | 5% | boolean |
| `int_072` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_073` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_074` | string | `string` | 0% | string |
| `bool_075` | boolean | `bool` | 5% | boolean |
| `int_076` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_077` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_078` | string | `string` | 0% | string |
| `bool_079` | boolean | `bool` | 5% | boolean |
| `int_080` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_081` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_082` | string | `string` | 0% | string |
| `bool_083` | boolean | `bool` | 5% | boolean |
| `int_084` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_085` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_086` | string | `string` | 0% | string |
| `bool_087` | boolean | `bool` | 5% | boolean |
| `int_088` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_089` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_090` | string | `string` | 0% | string |
| `bool_091` | boolean | `bool` | 5% | boolean |
| `int_092` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_093` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_094` | string | `string` | 0% | string |
| `bool_095` | boolean | `bool` | 5% | boolean |
| `int_096` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_097` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_098` | string | `string` | 0% | string |
| `bool_099` | boolean | `bool` | 5% | boolean |
| `int_100` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_101` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_102` | string | `string` | 0% | string |
| `bool_103` | boolean | `bool` | 5% | boolean |
| `int_104` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_105` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_106` | string | `string` | 0% | string |
| `bool_107` | boolean | `bool` | 5% | boolean |
| `int_108` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_109` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_110` | string | `string` | 0% | string |
| `bool_111` | boolean | `bool` | 5% | boolean |
| `int_112` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_113` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_114` | string | `string` | 0% | string |
| `bool_115` | boolean | `bool` | 5% | boolean |
| `int_116` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_117` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_118` | string | `string` | 0% | string |
| `bool_119` | boolean | `bool` | 5% | boolean |
| `int_120` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_121` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_122` | string | `string` | 0% | string |
| `bool_123` | boolean | `bool` | 5% | boolean |
| `int_124` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_125` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_126` | string | `string` | 0% | string |
| `bool_127` | boolean | `bool` | 5% | boolean |
| `int_128` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_129` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_130` | string | `string` | 0% | string |
| `bool_131` | boolean | `bool` | 5% | boolean |
| `int_132` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_133` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_134` | string | `string` | 0% | string |
| `bool_135` | boolean | `bool` | 5% | boolean |
| `int_136` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_137` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_138` | string | `string` | 0% | string |
| `bool_139` | boolean | `bool` | 5% | boolean |
| `int_140` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_141` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_142` | string | `string` | 0% | string |
| `bool_143` | boolean | `bool` | 5% | boolean |
| `int_144` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_145` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_146` | string | `string` | 0% | string |
| `bool_147` | boolean | `bool` | 5% | boolean |
| `int_148` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_149` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_150` | string | `string` | 0% | string |
| `bool_151` | boolean | `bool` | 5% | boolean |
| `int_152` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_153` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_154` | string | `string` | 0% | string |
| `bool_155` | boolean | `bool` | 5% | boolean |
| `int_156` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_157` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_158` | string | `string` | 0% | string |
| `bool_159` | boolean | `bool` | 5% | boolean |
| `int_160` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_161` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_162` | string | `string` | 0% | string |
| `bool_163` | boolean | `bool` | 5% | boolean |
| `int_164` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_165` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_166` | string | `string` | 0% | string |
| `bool_167` | boolean | `bool` | 5% | boolean |
| `int_168` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_169` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_170` | string | `string` | 0% | string |
| `bool_171` | boolean | `bool` | 5% | boolean |
| `int_172` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_173` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_174` | string | `string` | 0% | string |
| `bool_175` | boolean | `bool` | 5% | boolean |
| `int_176` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_177` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_178` | string | `string` | 0% | string |
| `bool_179` | boolean | `bool` | 5% | boolean |
| `int_180` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_181` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_182` | string | `string` | 0% | string |
| `bool_183` | boolean | `bool` | 5% | boolean |
| `int_184` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_185` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_186` | string | `string` | 0% | string |
| `bool_187` | boolean | `bool` | 5% | boolean |
| `int_188` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_189` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_190` | string | `string` | 0% | string |
| `bool_191` | boolean | `bool` | 5% | boolean |
| `int_192` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_193` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_194` | string | `string` | 0% | string |
| `bool_195` | boolean | `bool` | 5% | boolean |
| `int_196` | integer | `int32` | 0% | integer (low=-10000, high=10000, bits=32) |
| `float_197` | float | `double` | 0% | float (distribution=normal, decimals=4) |
| `str_198` | string | `string` | 0% | string |
