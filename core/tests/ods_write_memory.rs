#![cfg(target_os = "linux")]

#[path = "common/peak_resident.rs"]
mod peak_resident;

use std::io::{BufWriter, Write};
use std::path::Path;

use iqleb_core::{convert, ConvertOptions, OutputFormat};
use peak_resident::peak_resident_bytes;

const MIB: u64 = 1024 * 1024;

fn write_sheet(dir: &Path, rows: usize) {
    let input = dir.join(format!("{rows}.jsonl"));
    let line = format!("{{\"s\":\"{}\"}}\n", "x".repeat(200));
    let mut file = BufWriter::new(std::fs::File::create(&input).unwrap());
    for _ in 0..rows {
        file.write_all(line.as_bytes()).unwrap();
    }
    file.flush().unwrap();
    let options = ConvertOptions {
        to: OutputFormat::Ods,
        ..Default::default()
    };

    convert(&input, &input.with_extension("ods"), &options, |_| {}).unwrap();
}

#[test]
fn writing_a_large_sheet_does_not_hold_its_content_in_memory() {
    let dir = tempfile::tempdir().unwrap();
    write_sheet(dir.path(), 150_000);
    let before = peak_resident_bytes();

    write_sheet(dir.path(), 600_000);

    let grown = peak_resident_bytes() - before;
    assert!(
        grown < 16 * MIB,
        "peak resident memory grew by {grown} bytes"
    );
}
