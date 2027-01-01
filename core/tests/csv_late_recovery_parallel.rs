use iqleb_core::{convert, convert_to_writer, ColumnType, ConvertOptions, OutputFormat};
use std::fmt::Write as _;
use std::path::Path;

const SAMPLE: usize = 10_000;

fn text() -> String {
    let mut text = String::from("a,b,c,d,e\n");
    for row in 0..SAMPLE + 6_000 {
        let fails = |column: usize| row == SAMPLE + 100 + column * 1_700;
        let a = if fails(0) {
            "x".to_string()
        } else {
            row.to_string()
        };
        let b = if fails(1) {
            "NA".to_string()
        } else {
            format!("{row}.5")
        };
        let c = if fails(2) {
            "no".to_string()
        } else {
            row.to_string()
        };
        let d = if fails(3) {
            "2024-13-40".to_string()
        } else {
            "2024-05-06".to_string()
        };
        let e = if row % 700 == 0 {
            "\"multi\nline\"".to_string()
        } else {
            "t".to_string()
        };
        writeln!(text, "{a},{b},{c},{d},{e}").unwrap();
    }
    text
}

fn declared_types() -> Vec<(String, ColumnType)> {
    [
        ("a", ColumnType::Int64),
        ("b", ColumnType::Float64),
        ("c", ColumnType::Int64),
        ("d", ColumnType::Date32),
    ]
    .map(|(name, column_type)| (name.to_string(), column_type))
    .into()
}

fn file_run(input: &Path, min_bytes: &str, declared: bool) -> (Vec<u8>, Vec<String>) {
    std::env::set_var("IQLEB_TEXT_PARALLEL_MIN_BYTES", min_bytes);
    std::env::set_var("IQLEB_TEXT_PARALLEL_CHUNK_BYTES", "30000");
    std::env::set_var("IQLEB_TEXT_PARALLEL_JOBS", "4");
    let output = input.with_extension(format!("{min_bytes}.{declared}.jsonl"));
    let mut options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };
    if declared {
        options.csv.column_types = declared_types();
    }
    let report = convert(input, &output, &options, |_| {}).unwrap();
    (std::fs::read(output).unwrap(), report.notes)
}

fn stream_run(input: &Path, min_bytes: &str) -> (Vec<u8>, Vec<String>) {
    std::env::set_var("IQLEB_TEXT_PARALLEL_MIN_BYTES", min_bytes);
    let mut options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };
    options.csv.column_types = declared_types();
    let mut out = Vec::new();
    let report = convert_to_writer(input, &options, &mut out, |_| {}).unwrap();
    (out, report.notes)
}

#[test]
fn late_columns_widen_the_same_way_whether_the_file_is_read_in_parallel_or_not() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("late.csv");
    std::fs::write(&input, text()).unwrap();
    for declared in [false, true] {
        let parallel = file_run(&input, "1", declared);
        let sequential = file_run(&input, "999999999999", declared);
        assert_eq!(parallel.1, sequential.1);
        assert!(parallel.0 == sequential.0);
        assert!(!parallel.1.is_empty());
    }
    let parallel = stream_run(&input, "1");
    let sequential = stream_run(&input, "999999999999");
    assert_eq!(parallel.1, sequential.1);
    assert!(parallel.0 == sequential.0);
    assert_eq!(parallel.1.len(), 4);
}
