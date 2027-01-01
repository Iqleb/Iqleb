use iqleb_core::archive::{
    ArchiveLimits, ArchiveOptions, ArchiveRequest, Entry, EntryKind, MAX_ENTRY_BYTES,
};
use iqleb_core::ConversionCancellation;

use super::support::{caps, file, input_in, names, refusal_kind, run, TestReader, TestWriter};

fn limited(
    entries: Vec<(Entry, Vec<u8>)>,
    limits: ArchiveLimits,
) -> Result<(), iqleb_core::archive::ArchiveError> {
    let dir = tempfile::tempdir().unwrap();
    let input = input_in(dir.path());
    let output = dir.path().join("out.tar");
    super::support::run_with(
        &input,
        &output,
        &mut TestReader::new("zip", entries),
        &mut TestWriter::new(caps("tar")),
        &ArchiveOptions::default(),
        &limits,
    )
    .map(|_| ())
}

#[test]
fn the_entry_count_limit_refuses_while_streaming() {
    let entries = (0..4).map(|i| file(&format!("{i}.txt"), b"x")).collect();
    let limits = ArchiveLimits {
        max_entries: 3,
        ..ArchiveLimits::default()
    };
    let error = limited(entries, limits).unwrap_err();
    assert_eq!(error.kind(), "archive-entry-limit");
    assert!(error.to_string().contains("more than 3 entries"));
}

#[test]
fn the_total_declared_size_limit_refuses_while_streaming() {
    let limits = ArchiveLimits {
        max_total_bytes: 10,
        ..ArchiveLimits::default()
    };
    let entries = vec![file("a", &[1; 6]), file("b", &[2; 6])];
    assert_eq!(
        limited(entries, limits).unwrap_err().kind(),
        "archive-total-limit"
    );
}

#[test]
fn an_entry_above_its_compression_ratio_ceiling_refuses_before_its_body() {
    let mut entry = Entry::new("bomb.bin", EntryKind::File, 100 << 20);
    entry.compressed_size = Some(1);
    assert_eq!(
        refusal_kind(vec![(entry, Vec::new())]),
        "archive-entry-ratio"
    );
    let mut entry = Entry::new("huge.bin", EntryKind::File, MAX_ENTRY_BYTES + 1);
    entry.compressed_size = None;
    assert_eq!(
        refusal_kind(vec![(entry, Vec::new())]),
        "archive-entry-ratio"
    );
}

#[test]
fn an_honest_ratio_within_the_floor_is_accepted() {
    let mut entry = file("zeros.bin", &[0; 100_000]);
    entry.0.compressed_size = Some(10);
    assert!(run(vec![entry]).is_ok());
}

#[test]
fn actual_bytes_that_differ_from_the_declared_size_refuse() {
    let (mut short, body) = file("short.txt", b"abc");
    short.size = 10;
    let error = run(vec![(short, body)]).unwrap_err();
    assert_eq!(error.kind(), "archive-size-mismatch");
    assert!(error.to_string().contains("declares 10 bytes but holds 3"));

    let dir = tempfile::tempdir().unwrap();
    let input = input_in(dir.path());
    let output = dir.path().join("out.tar");
    let mut reader = TestReader::new("zip", vec![file("long.txt", b"abc")]);
    reader.extra_body = 20_000;
    let cancellation = ConversionCancellation::new();
    let error = iqleb_core::archive::repack(
        &ArchiveRequest::new(
            &input,
            &output,
            &ArchiveOptions::default(),
            &ArchiveLimits::default(),
            &cancellation,
        ),
        &mut reader,
        &mut TestWriter::new(caps("tar")),
        |_| {},
    )
    .unwrap_err();
    assert_eq!(error.kind(), "archive-size-mismatch");
    assert!(error.to_string().contains("holds more than 3"));
    assert_eq!(names(dir.path()), ["in.zip"]);
}

#[test]
fn a_hardlink_above_the_copy_ceiling_refuses() {
    let link = Entry::new(
        "copy",
        EntryKind::Hardlink {
            target: b"big".to_vec(),
        },
        0,
    );
    let limits = ArchiveLimits {
        max_hardlink_bytes: 4,
        ..ArchiveLimits::default()
    };
    let error = limited(vec![file("big", b"12345"), (link, Vec::new())], limits).unwrap_err();
    assert_eq!(error.kind(), "archive-hardlink-limit");
}

#[test]
fn the_name_length_limit_is_configurable() {
    let limits = ArchiveLimits {
        max_name_bytes: 8,
        ..ArchiveLimits::default()
    };
    assert!(limited(vec![file("12345678", b"x")], limits).is_ok());
    let error = limited(vec![file("123456789", b"x")], limits).unwrap_err();
    assert_eq!(error.kind(), "archive-name-length");
}

#[test]
fn too_little_disk_space_refuses_before_writing() {
    let dir = tempfile::tempdir().unwrap();
    let input = input_in(dir.path());
    let output = dir.path().join("out.tar");
    let cancellation = ConversionCancellation::new();
    let options = ArchiveOptions::default();
    let limits = ArchiveLimits::default();
    let mut request = ArchiveRequest::new(&input, &output, &options, &limits, &cancellation);
    request.free_space = |_| Some(4);
    let mut stored = caps("tar");
    stored.stores = true;
    let mut reader = TestReader::new("zip", vec![file("a", &[7; 100])]);
    reader.info.declared_bytes = Some(100);
    let error =
        iqleb_core::archive::repack(&request, &mut reader, &mut TestWriter::new(stored), |_| {})
            .unwrap_err();
    assert_eq!(error.kind(), "archive-disk-space");
    assert!(error.to_string().contains("drive has 4 B free"), "{error}");
    assert_eq!(names(dir.path()), ["in.zip"]);
}

#[test]
fn the_free_space_query_answers_for_a_real_folder() {
    let dir = tempfile::tempdir().unwrap();
    assert!(iqleb_core::archive::available_space(dir.path()).is_some_and(|free| free > 0));
}
