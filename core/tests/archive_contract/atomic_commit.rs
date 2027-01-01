use iqleb_core::archive::{repack, ArchiveLimits, ArchiveOptions, ArchiveRequest};
use iqleb_core::{ConversionCancellation, OnExisting};

use super::support::{caps, file, input_in, names, run_with, TestReader, TestWriter};

#[test]
fn the_output_appears_only_at_the_commit_from_a_staged_file() {
    let dir = tempfile::tempdir().unwrap();
    let input = input_in(dir.path());
    let output = dir.path().join("out.tar");
    let cancellation = ConversionCancellation::new();
    let mut staged_seen = false;
    repack(
        &ArchiveRequest::new(
            &input,
            &output,
            &ArchiveOptions::default(),
            &ArchiveLimits::default(),
            &cancellation,
        ),
        &mut TestReader::new("zip", vec![file("a", &[1; 3 << 20])]),
        &mut TestWriter::new(caps("tar")),
        |progress| {
            if progress.bytes_done > 0 && progress.entries_done == 0 {
                assert!(!output.exists());
                staged_seen |= names(dir.path())
                    .iter()
                    .any(|name| name.ends_with(".iqleb-tmp"));
            }
        },
    )
    .unwrap();
    assert!(staged_seen);
    assert_eq!(names(dir.path()), ["in.zip", "out.tar"]);
}

#[test]
fn a_writer_failure_keeps_the_existing_output_and_leaves_no_staging_file() {
    let dir = tempfile::tempdir().unwrap();
    let input = input_in(dir.path());
    let output = dir.path().join("out.tar");
    std::fs::write(&output, b"keep me").unwrap();
    let mut writer = TestWriter::new(caps("tar"));
    writer.fail_after_bodies = Some(2);
    let error = run_with(
        &input,
        &output,
        &mut TestReader::new("zip", vec![file("a", &[1; 100_000])]),
        &mut writer,
        &ArchiveOptions::default(),
        &ArchiveLimits::default(),
    )
    .unwrap_err();
    assert_eq!(error.kind(), "write-failed");
    assert_eq!(std::fs::read(&output).unwrap(), b"keep me");
    assert_eq!(names(dir.path()), ["in.zip", "out.tar"]);
}

#[test]
fn preserve_refuses_to_replace_an_existing_output() {
    let dir = tempfile::tempdir().unwrap();
    let input = input_in(dir.path());
    let output = dir.path().join("out.tar");
    std::fs::write(&output, b"keep me").unwrap();
    let cancellation = ConversionCancellation::new();
    let options = ArchiveOptions::default();
    let limits = ArchiveLimits::default();
    let mut request = ArchiveRequest::new(&input, &output, &options, &limits, &cancellation);
    request.on_existing = OnExisting::Preserve;
    let error = repack(
        &request,
        &mut TestReader::new("zip", vec![file("a", b"a")]),
        &mut TestWriter::new(caps("tar")),
        |_| {},
    )
    .unwrap_err();
    assert_eq!(std::fs::read(&output).unwrap(), b"keep me", "{error}");
    assert_eq!(names(dir.path()), ["in.zip", "out.tar"]);
}

#[test]
fn the_input_is_never_its_own_output() {
    let dir = tempfile::tempdir().unwrap();
    let input = input_in(dir.path());
    let error = run_with(
        &input,
        &input,
        &mut TestReader::new("zip", vec![file("a", b"a")]),
        &mut TestWriter::new(caps("tar")),
        &ArchiveOptions::default(),
        &ArchiveLimits::default(),
    )
    .unwrap_err();
    assert_eq!(error.kind(), "output-is-input");
}
