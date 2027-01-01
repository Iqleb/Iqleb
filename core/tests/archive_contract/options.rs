use iqleb_core::archive::{ArchiveLimits, ArchiveOptions};

use super::support::{caps, file, input_in, run_with, TestReader, TestWriter};

fn with_level(
    source: &'static str,
    level: Option<u32>,
    levels: Option<(u32, u32)>,
) -> Result<Vec<u8>, &'static str> {
    let dir = tempfile::tempdir().unwrap();
    let input = input_in(dir.path());
    let output = dir.path().join("out.zip");
    let mut target = caps("zip");
    target.levels = levels;
    run_with(
        &input,
        &output,
        &mut TestReader::new(source, vec![file("a", b"a")]),
        &mut TestWriter::new(target),
        &ArchiveOptions {
            level,
            ..ArchiveOptions::default()
        },
        &ArchiveLimits::default(),
    )
    .map(|_| std::fs::read(&output).unwrap())
    .map_err(|error| error.kind())
}

#[test]
fn the_compression_level_reaches_the_writer() {
    let bytes = with_level("tar", Some(7), Some((0, 9))).unwrap();
    assert!(bytes.starts_with(b"IQAR zip level Some(7)"));
}

#[test]
fn the_same_format_needs_a_compression_level() {
    assert_eq!(
        with_level("zip", None, Some((0, 9))),
        Err("archive-same-format")
    );
    assert!(with_level("zip", Some(9), Some((0, 9))).is_ok());
}

#[test]
fn a_level_must_be_one_the_format_has() {
    assert_eq!(
        with_level("tar", Some(3), None),
        Err("archive-level-unsupported")
    );
    assert_eq!(
        with_level("tar", Some(23), Some((0, 9))),
        Err("archive-level-range")
    );
}
