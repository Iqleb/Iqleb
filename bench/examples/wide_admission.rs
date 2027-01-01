use iqleb_bench as corpus;
use iqleb_bench::measured::{counters, reset_counters, MeasuredAllocator};
use iqleb_core::{convert, ConvertOptions};

#[global_allocator]
static ALLOCATOR: MeasuredAllocator = MeasuredAllocator;

fn main() {
    let allow_refusal = std::env::args().any(|arg| arg == "--allow-refusal");
    let mut fixtures = vec![corpus::json_wide(), corpus::sqlite_wide()];
    fixtures.extend(
        corpus::SQLITE_SWEEP_COLUMN_COUNTS
            .iter()
            .map(|&cols| corpus::sqlite_sweep(cols)),
    );
    for input in fixtures {
        let output = corpus::scratch_dir().join("wide-admission.parquet");
        let _ = std::fs::remove_file(&output);
        reset_counters();
        let result = convert(&input, &output, &ConvertOptions::default(), |_| {});
        let peak = counters().peak;
        println!(
            "fixture={} peak_rust_bytes={peak} result={result:?}",
            input.file_name().unwrap().to_string_lossy()
        );
        match result {
            Ok(report) => {
                let expected_rows = if input.extension().unwrap() == "json" {
                    corpus::WIDE_JSON_ROWS
                } else {
                    corpus::SQLITE_WIDE_ROWS
                };
                assert_eq!(report.rows, expected_rows as u64);
                let reader =
                    parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder::try_new(
                        std::fs::File::open(&output).unwrap(),
                    )
                    .unwrap()
                    .build()
                    .unwrap();
                let rows = reader.map(|batch| batch.unwrap().num_rows()).sum::<usize>();
                assert_eq!(rows, expected_rows);
            }
            Err(error) => assert!(allow_refusal, "{error}"),
        }
        let _ = std::fs::remove_file(output);
    }
}
