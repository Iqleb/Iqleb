use iqleb_core::archive::{ArchiveLimits, ArchiveOptions};

use super::support::{caps, file, input_in, names, run, run_with, TestReader, TestWriter};

fn refused_with(edit: impl FnOnce(&mut TestReader)) -> (&'static str, String, Vec<String>) {
    let dir = tempfile::tempdir().unwrap();
    let input = input_in(dir.path());
    let output = dir.path().join("out.tar");
    let mut reader = TestReader::new("zip", vec![file("a.txt", b"a")]);
    edit(&mut reader);
    let error = run_with(
        &input,
        &output,
        &mut reader,
        &mut TestWriter::new(caps("tar")),
        &ArchiveOptions::default(),
        &ArchiveLimits::default(),
    )
    .unwrap_err();
    (error.kind(), error.to_string(), names(dir.path()))
}

#[test]
fn an_encrypted_entry_refuses_without_asking_for_a_password() {
    let mut entry = file("secret.txt", b"x");
    entry.0.encrypted = true;
    let error = run(vec![file("a.txt", b"a"), entry]).unwrap_err();
    assert_eq!(error.kind(), "archive-encrypted");
    assert!(error.to_string().contains("does not handle passwords"));
}

#[test]
fn unusual_containers_refuse_before_anything_is_written() {
    for (kind, edit) in [
        (
            "archive-encrypted-headers",
            Box::new(|r: &mut TestReader| r.info.encrypted_headers = true)
                as Box<dyn Fn(&mut TestReader)>,
        ),
        (
            "archive-multi-volume",
            Box::new(|r: &mut TestReader| r.info.multi_volume = true),
        ),
        (
            "archive-self-extracting",
            Box::new(|r: &mut TestReader| r.info.self_extracting = true),
        ),
    ] {
        let (refused, message, left) = refused_with(|reader| edit(reader));
        assert_eq!(refused, kind, "{message}");
        assert_eq!(left, ["in.zip"], "{kind}");
    }
}

#[test]
fn declared_counts_and_sizes_refuse_in_the_pre_flight() {
    let (kind, _, left) = refused_with(|reader| reader.info.declared_entries = Some(1_000_001));
    assert_eq!(kind, "archive-entry-limit");
    assert_eq!(left, ["in.zip"]);
    let (kind, message, left) = refused_with(|reader| reader.info.declared_bytes = Some(65 << 30));
    assert_eq!(kind, "archive-total-limit");
    assert!(message.contains("unpacks to at least"), "{message}");
    assert_eq!(left, ["in.zip"]);
}
