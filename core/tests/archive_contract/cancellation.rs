use iqleb_core::archive::{repack, ArchiveLimits, ArchiveOptions, ArchiveRequest};
use iqleb_core::ConversionCancellation;

use super::support::{caps, file, input_in, names, TestReader, TestWriter};

fn cancelled_at(threshold: u64) -> (&'static str, Vec<String>) {
    let dir = tempfile::tempdir().unwrap();
    let input = input_in(dir.path());
    let output = dir.path().join("out.tar");
    let cancellation = ConversionCancellation::new();
    let canceller = cancellation.clone();
    let error = repack(
        &ArchiveRequest::new(
            &input,
            &output,
            &ArchiveOptions::default(),
            &ArchiveLimits::default(),
            &cancellation,
        ),
        &mut TestReader::new("zip", vec![file("a", &[1; 4 << 20]), file("b", b"b")]),
        &mut TestWriter::new(caps("tar")),
        |progress| {
            if progress.bytes_done >= threshold {
                canceller.cancel();
            }
        },
    )
    .unwrap_err();
    (error.kind(), names(dir.path()))
}

#[test]
fn cancelling_before_the_first_entry_writes_nothing() {
    assert_eq!(cancelled_at(0), ("cancelled", vec!["in.zip".to_string()]));
}

#[test]
fn cancelling_inside_an_entry_body_publishes_nothing_and_leaves_no_staging_file() {
    assert_eq!(
        cancelled_at(1 << 20),
        ("cancelled", vec!["in.zip".to_string()])
    );
}
