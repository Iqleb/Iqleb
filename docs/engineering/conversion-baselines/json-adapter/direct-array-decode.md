# Direct array decode

This record compares two ways to decode the elements of a JSON array: parsing each element into a `serde_json::Map` first (the map build), and decoding it straight into the Arrow builders (the direct decode).

In the measured build the direct decode applies unless a column writes nested values as JSON text, for example because it mixes nested values with scalars (`JsonColumns::needs_value_stringify`). For such a table each element is still parsed into a record first (the record parse). [How the direct decode keeps its diagnostics](../../json-adapter-paths.md#how-the-direct-decode-keeps-its-diagnostics) explains how the kind, message and position of every error stay the same.

The fixtures and the command are those of [JSON adapter paths](adapter-paths.md#fixtures), whose [results](adapter-paths.md#results) also define discovery, convert and peak Rust bytes. In the measured build all six fixtures take the direct path, so nothing here times the mixed case.

## Results

The host is the one in the [validation record](../4-validation-record.md#validation-record), with three runs per build, alternating prebuilt binaries.

The machine did not hold one speed: the controls span 0.97x–1.11x. The speedups below therefore divide each array row by its own `.jsonl` control within the same run, where drift cancels. Those are the figures this record claims. Each cell with an arrow goes from the map build to the direct decode:

| Fixture | Convert, array ÷ lines | Speedup | Convert allocations | Convert peak Rust bytes | Process peak working set |
|---|---:|---:|---:|---:|---:|
| narrow | 2.47x → 1.39x | 1.78x | 652,790 → 1,787 | +0.4% | −14.5% |
| wide | 3.13x → 1.19x | 2.64x | 1,357,339 → 14,820 | −86.8% | −79.1% |
| sparse | 2.58x → 1.26x | 2.05x | 1,427,358 → 5,610 | −14.2% | −43.2% |
| long_strings | 1.71x → 1.25x | 1.37x | 160,629 → 719 | −12.2% | −1.3% |
| nested | 2.53x → 2.52x | 1.00x | 2,009,913 → 1,979,935 | −2.7% | −2.3% |
| skewed | 2.07x → 1.79x | 1.15x | 585,821 → 385,960 | −11.8% | −11.9% |

- Discovery is the same in both builds: `inspect` builds its preview from records it has already parsed.
- `nested` and `skewed` gain little because most of each record is a nested value, which is still parsed into an owned tree.
- The peak of `narrow` is 55,312 bytes higher with the direct decode, probably from builders that grow by doubling. That mechanism was not isolated.

### Error fidelity and output parity

The command-line program built each way wrote byte-identical Parquet and CSV for all six array fixtures.

Three tests in `core/src/read/json/tests.rs` pin the errors and values, each against a file that takes the direct path and one that keeps the record parse:

- `records_refused_after_discovery_keep_their_error`
- `records_past_the_first_batch_are_numbered_from_the_start_of_the_file`
- `decoded_values_match_the_record_map_build_in_both_modes`

### Rejected alternatives

- Handing array elements to `arrow::json::Decoder`. Its errors differ in kind, message and position from those of `serde_json`, which must stay fixed. The visitor keeps `serde_json` as the parser, so an element it stops on is parsed again by the strict record parse and fails with the error of that parse.
- A direct path for the mixed nested and scalar case. That case keeps the record parse, appends each record as it is parsed, and is not measured.
- Sizing the streaming builders for a full batch up front. The row count of a batch is not known until it ends, so this would reserve 8,192 rows in every column of a small file too. Not measured.

### Scope of the claim

These are warm-filesystem-cache measurements of six synthetic corpora on one host, read single-threaded by construction.

The figures are for the measured builds. The current reader decodes [flat tables](../../json-adapter-paths.md#flat-tables) on another path, which neither build has. No aggregate or product-level speedup figure is claimed.
