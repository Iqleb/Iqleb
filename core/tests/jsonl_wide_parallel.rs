use std::io::Write;

use iqleb_core::{convert, ConvertOptions, OutputFormat};

const COLUMNS: usize = 4_090;
const ROWS: usize = 4_000;

fn write_wide_jsonl(path: &std::path::Path) {
    let mut out = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    for i in 0..ROWS {
        let keys: Vec<usize> = if i * 20 < COLUMNS {
            (i * 20..(i * 20 + 20).min(COLUMNS)).collect()
        } else {
            (0..20).map(|k| (i * 37 + k * 101) % COLUMNS).collect()
        };
        let cells: Vec<String> = keys.iter().map(|j| format!("\"f{j}\":{}", i + j)).collect();
        writeln!(out, "{{\"id\":{i},{}}}", cells.join(",")).unwrap();
    }
    out.flush().unwrap();
}

fn convert_csv(input: &std::path::Path, output: &std::path::Path) -> u64 {
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    convert(input, output, &options, |_| {}).unwrap().rows
}

#[test]
fn a_wide_jsonl_file_over_the_parallel_threshold_matches_the_sequential_reader() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("wide.jsonl");
    write_wide_jsonl(&input);
    assert!(std::fs::metadata(&input).unwrap().len() > 1 << 20);

    std::env::set_var("IQLEB_TEXT_PARALLEL_MIN_BYTES", "999999999999");
    let sequential = dir.path().join("sequential.csv");
    assert_eq!(convert_csv(&input, &sequential), ROWS as u64);

    std::env::set_var("IQLEB_TEXT_PARALLEL_MIN_BYTES", "1048576");
    std::env::set_var("IQLEB_TEXT_PARALLEL_JOBS", "4");
    let parallel = dir.path().join("parallel.csv");
    assert_eq!(convert_csv(&input, &parallel), ROWS as u64);

    let header = std::fs::read_to_string(&parallel).unwrap();
    assert_eq!(
        header.lines().next().unwrap().split(',').count(),
        COLUMNS + 1
    );
    assert!(std::fs::read(&sequential).unwrap() == std::fs::read(&parallel).unwrap());
}
