use super::start_lines_of_records;
use crate::format::{CsvOptions, InputFormat};
use flate2::write::GzEncoder;
use flate2::Compression;
use std::io::Write;

fn lines(path: &std::path::Path, records: &[u64]) -> Option<Vec<(u64, u64)>> {
    start_lines_of_records(path, InputFormat::Csv, &CsvOptions::default(), records)
}

fn truncated_gzip(dir: &std::path::Path, head: &str) -> std::path::PathBuf {
    let mut noise = String::new();
    let mut seed = 7u64;
    for _ in 0..200_000 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        noise.push_str(&format!("{seed},\n"));
    }
    let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(head.as_bytes()).unwrap();
    encoder.write_all(noise.as_bytes()).unwrap();
    let bytes = encoder.finish().unwrap();
    let path = dir.join("cut.csv.gz");
    std::fs::write(&path, &bytes[..bytes.len() / 2]).unwrap();
    path
}

#[test]
fn one_scan_answers_every_record_in_ascending_order() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.csv");
    std::fs::write(&path, "a,q\n1,1\n\n\"x\ny\",2\n3,3\n").unwrap();
    let all = lines(&path, &[5, 2, 4, 2, 3]).unwrap();
    assert_eq!(all, [(2, 2), (3, 4), (4, 6)]);
    for record in [2u64, 3, 4] {
        assert_eq!(
            lines(&path, &[record]).unwrap(),
            all.iter()
                .copied()
                .filter(|(r, _)| *r == record)
                .collect::<Vec<_>>()
        );
    }
}

#[test]
fn nothing_wanted_reads_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = truncated_gzip(dir.path(), "a,q\n1,1\n");
    assert_eq!(lines(&path, &[]), Some(Vec::new()));
}

#[test]
fn scan_stops_at_the_largest_wanted_record() {
    let dir = tempfile::tempdir().unwrap();
    let path = truncated_gzip(dir.path(), "a,q\n1,1\n\n2,2\n");
    assert_eq!(lines(&path, &[2, 3]).unwrap(), [(2, 2), (3, 4)]);
    assert_eq!(lines(&path, &[3, 3]).unwrap(), [(3, 4)]);
}
