# Reproduction protocol

Run the `baselines` benchmark with this command:

```sh
cargo bench -p iqleb-bench --locked --bench baselines
```

Criterion runs a one-second warmup and five seconds of measurement over ten samples per fixture (`sample_size(10)`). `convert.rs` and `resource_pools.rs` use the same configuration.

The benchmark prints two kinds of diagnostic lines to standard error. Each is printed once, before the Criterion timing of its benchmark:

- one line per fixture: `baseline fixture=... discover_ms=... convert_ms=... peak_rust_bytes=...`
- one line for the concurrent batch: `baseline concurrent_files files=... jobs=...`

Corpus files are generated once into `target/bench-corpus/<version>/` and reused. The version is `CORPUS_VERSION` in `bench/src/lib.rs`, currently `v2`. To regenerate the files, delete that directory.

The [validation record](4-validation-record.md) used `v1`. `v2` adds the `sweep-*.sqlite` files of the [SQLite discovery record](sqlite-discovery.md), and generates the fixtures of this benchmark from the same data as `v1`. Iqleb itself writes the compressed and XLSX fixtures, so their bytes can differ between builds. Before you compare a run with the validation record, compare `input_bytes`.

These are warm filesystem-cache measurements, like the rest of the suite.
