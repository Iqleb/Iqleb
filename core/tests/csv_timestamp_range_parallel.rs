use iqleb_core::{convert, convert_to_writer, ConvertOptions, OutputFormat};
use std::fmt::Write as _;
use std::path::Path;

fn text() -> String {
    let mut text = String::from("id,at\n");
    for i in 0..3000 {
        let year = [1, 1600, 1677, 2024, 2262, 2300, 9999][i % 7];
        writeln!(text, "{i},{year:04}-01-01T00:00:{:02}.{:06}", i % 60, i).unwrap();
    }
    text
}

fn run(input: &Path, to: OutputFormat, min_bytes: &str) -> (Vec<u8>, Vec<String>) {
    std::env::set_var("IQLEB_TEXT_PARALLEL_MIN_BYTES", min_bytes);
    std::env::set_var("IQLEB_TEXT_PARALLEL_CHUNK_BYTES", "4096");
    std::env::set_var("IQLEB_TEXT_PARALLEL_JOBS", "4");
    let output = input.with_extension(format!("{min_bytes}.{}", to.extension()));
    let options = ConvertOptions {
        to,
        ..Default::default()
    };
    let report = convert(input, &output, &options, |_| {}).unwrap();
    (std::fs::read(output).unwrap(), report.notes)
}

#[test]
fn the_parallel_and_sequential_readers_agree_on_wide_range_timestamps() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("wide.csv");
    std::fs::write(&input, text()).unwrap();
    let info = iqleb_core::inspect(&input, None).unwrap();
    assert_eq!(info.columns[1].ui_type.to_string(), "timestamp");
    for to in [OutputFormat::Jsonl, OutputFormat::Parquet] {
        let parallel = run(&input, to, "1");
        let sequential = run(&input, to, "999999999999");
        assert_eq!(parallel.1, sequential.1);
        assert!(parallel.1.is_empty(), "{:?}", parallel.1);
        assert!(parallel.0 == sequential.0, "{}", to.extension());
    }
    let jsonl = String::from_utf8(run(&input, OutputFormat::Jsonl, "1").0).unwrap();
    assert!(jsonl.contains("0001-01-01T00:00:00"));
    assert!(jsonl.contains("9999-01-01T00:00:"));

    let input = dir.path().join("late.csv");
    let mut late = text();
    late.push_str("9000,9999-12-31T23:59:59.999999\n");
    std::fs::write(&input, late).unwrap();
    for min_bytes in ["1", "999999999999"] {
        std::env::set_var("IQLEB_TEXT_PARALLEL_MIN_BYTES", min_bytes);
        let mut out = Vec::new();
        let options = ConvertOptions {
            to: OutputFormat::Jsonl,
            ..Default::default()
        };
        convert_to_writer(&input, &options, &mut out, |_| {}).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(
            text.trim_end()
                .ends_with("\"at\":\"9999-12-31T23:59:59.999999\"}"),
            "{min_bytes}"
        );
    }
}
