use super::FlaggedFile;
use parquet::file::reader::ChunkReader;
use std::io::{Read, Write};
use std::time::{Duration, Instant};

fn flagged(bytes: &[u8], flags: Vec<u64>) -> FlaggedFile {
    let mut file = tempfile::tempfile().unwrap();
    file.write_all(bytes).unwrap();
    FlaggedFile::new(file, flags)
}

#[test]
fn a_read_marks_only_the_flags_inside_its_range() {
    let source = flagged(&[0x12; 64], vec![50, 3, 20, 21, 63]);
    let mut reader = source.get_read(20).unwrap();
    let mut buffer = [0u8; 4];
    reader.read_exact(&mut buffer).unwrap();
    assert_eq!(buffer, [0x11, 0x11, 0x12, 0x12]);
    let mut rest = [0u8; 40];
    reader.read_exact(&mut rest).unwrap();
    assert_eq!(rest[26], 0x11);
    assert_eq!(rest[39], 0x11);
    assert_eq!(rest.iter().filter(|byte| **byte == 0x11).count(), 2);
}

#[test]
fn bytes_before_the_first_flag_and_after_the_last_are_untouched() {
    let source = flagged(&[0x12; 16], vec![5]);
    let bytes = source.get_bytes(6, 10).unwrap();
    assert!(bytes.iter().all(|byte| *byte == 0x12));
    let bytes = source.get_bytes(0, 6).unwrap();
    assert_eq!(bytes[5], 0x11);
}

#[test]
fn many_flags_and_many_small_reads_stay_near_linear() {
    let count = 200_000u64;
    let source = flagged(
        &vec![0x12; count as usize * 2],
        (0..count).map(|i| i * 2).collect(),
    );
    let mut reader = source.get_read(0).unwrap();
    let mut buffer = [0u8; 2];
    let started = Instant::now();
    for _ in 0..count {
        reader.read_exact(&mut buffer).unwrap();
        assert_eq!(buffer, [0x11, 0x12]);
    }
    assert!(started.elapsed() < Duration::from_secs(10));
}
