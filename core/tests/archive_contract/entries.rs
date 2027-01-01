use iqleb_core::archive::{ArchiveNote, ArchiveOptions, Entry, EntryKind, SpecialKind};

use super::support::{caps, directory, file, refusal_kind, run, run_into};

#[test]
fn files_and_directories_copy_in_source_order() {
    let (report, bytes) = run(vec![
        directory("b/"),
        file("b/2.txt", b"two"),
        file("a.txt", b"one"),
    ])
    .unwrap();
    let text = String::from_utf8_lossy(&bytes);
    let b = text.find("\"b/\"").unwrap();
    let two = text.find("\"b/2.txt\"").unwrap();
    let a = text.find("\"a.txt\"").unwrap();
    assert!(b < two && two < a, "{text}");
    assert_eq!((report.entries_in, report.entries_out), (3, 3));
    assert_eq!(report.bytes_copied, 6);
    assert!(report.notes.is_empty());
}

#[test]
fn a_symlink_stays_a_link_entry_and_is_never_followed() {
    let link = Entry::new(
        "link",
        EntryKind::Symlink {
            target: b"/etc/passwd".to_vec(),
        },
        0,
    );
    let (report, bytes) = run(vec![(link, Vec::new())]).unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("Symlink"), "{text}");
    assert_eq!(report.bytes_copied, 0);
}

#[test]
fn a_symlink_refuses_a_target_that_cannot_hold_links() {
    let link = Entry::new(
        "link",
        EntryKind::Symlink {
            target: b"a".to_vec(),
        },
        0,
    );
    let mut caps = caps("zip");
    caps.symlinks = false;
    let error = run_into(vec![(link, Vec::new())], caps).unwrap_err();
    assert_eq!(error.kind(), "archive-symlink-unsupported");
    assert!(error.to_string().contains("never follows links"));
}

#[test]
fn a_hardlink_becomes_a_copy_of_its_earlier_target() {
    let link = Entry::new(
        "copy.txt",
        EntryKind::Hardlink {
            target: b"data.txt".to_vec(),
        },
        0,
    );
    let (report, bytes) = run(vec![file("data.txt", b"payload"), (link, Vec::new())]).unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert_eq!(text.matches("payload").count(), 2, "{text}");
    assert!(!text.contains("Hardlink"));
    assert!(report
        .notes
        .contains(&ArchiveNote::HardlinksCopied { count: 1 }));
}

#[test]
fn a_hardlink_without_an_earlier_file_refuses() {
    let link = Entry::new(
        "copy.txt",
        EntryKind::Hardlink {
            target: b"missing.txt".to_vec(),
        },
        0,
    );
    assert_eq!(
        refusal_kind(vec![(link, Vec::new())]),
        "archive-hardlink-target"
    );
}

#[test]
fn devices_fifos_and_sockets_are_dropped_and_counted() {
    let special = [
        SpecialKind::CharDevice,
        SpecialKind::BlockDevice,
        SpecialKind::Fifo,
        SpecialKind::Socket,
    ]
    .into_iter()
    .enumerate()
    .map(|(i, kind)| {
        (
            Entry::new(format!("dev{i}"), EntryKind::Special(kind), 0),
            Vec::new(),
        )
    });
    let mut entries = vec![file("kept.txt", b"k")];
    entries.extend(special);
    let (report, bytes) = run(entries).unwrap();
    assert_eq!((report.entries_in, report.entries_out), (5, 1));
    assert!(report
        .notes
        .contains(&ArchiveNote::SpecialDropped { count: 4 }));
    assert!(!String::from_utf8_lossy(&bytes).contains("dev0"));
}

#[test]
fn a_nested_archive_is_opaque_payload_copied_byte_for_byte() {
    let nested = b"PK\x03\x04 inner archive bytes".to_vec();
    let (report, bytes) = run(vec![file("inner.zip", &nested)]).unwrap();
    assert_eq!(report.entries_out, 1);
    assert!(bytes.windows(nested.len()).any(|window| window == nested));
}

#[test]
fn the_report_lists_losses_as_failing_with_fail_on_loss() {
    let special = (
        Entry::new("fifo", EntryKind::Special(SpecialKind::Fifo), 0),
        Vec::new(),
    );
    let dir = tempfile::tempdir().unwrap();
    let input = super::support::input_in(dir.path());
    let output = dir.path().join("out.tar");
    let error = super::support::run_with(
        &input,
        &output,
        &mut super::support::TestReader::new("zip", vec![special]),
        &mut super::support::TestWriter::new(caps("tar")),
        &ArchiveOptions {
            fail_on_loss: true,
            ..ArchiveOptions::default()
        },
        &Default::default(),
    )
    .unwrap_err();
    assert_eq!(error.kind(), "archive-fidelity-loss");
    assert!(error.to_string().contains("archive-special-dropped"));
    assert!(!output.exists());
}
