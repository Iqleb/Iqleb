use iqleb_core::archive::{repack, ArchiveLimits, ArchiveOptions, ArchiveRequest};
use iqleb_core::ConversionCancellation;

use super::support::{caps, file, input_in, TestReader, TestWriter};

#[test]
fn progress_counts_copied_bytes_from_zero_to_the_declared_total() {
    let dir = tempfile::tempdir().unwrap();
    let input = input_in(dir.path());
    let output = dir.path().join("out.tar");
    let mut reader = TestReader::new(
        "zip",
        vec![file("a", &[1; 3 << 20]), file("b", &[2; 1 << 20])],
    );
    reader.info.declared_bytes = Some(4 << 20);
    let cancellation = ConversionCancellation::new();
    let mut seen = Vec::new();
    repack(
        &ArchiveRequest::new(
            &input,
            &output,
            &ArchiveOptions::default(),
            &ArchiveLimits::default(),
            &cancellation,
        ),
        &mut reader,
        &mut TestWriter::new(caps("tar")),
        |progress| seen.push(progress),
    )
    .unwrap();
    assert_eq!(seen.first().unwrap().bytes_done, 0);
    let last = seen.last().unwrap();
    assert_eq!(
        (last.bytes_done, last.bytes_total, last.entries_done),
        (4 << 20, Some(4 << 20), 2)
    );
    assert!(seen
        .windows(2)
        .all(|pair| pair[0].bytes_done <= pair[1].bytes_done));
    assert!(seen.len() >= 5, "{}", seen.len());
}
