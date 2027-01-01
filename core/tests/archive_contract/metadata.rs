use iqleb_core::archive::{ArchiveNote, Entry, Owner, TimeResolution, Timestamp};

use super::support::{caps, file, run, run_into};

fn stamped(name: &str, seconds: i64, nanos: u32) -> (Entry, Vec<u8>) {
    let mut entry = file(name, b"x");
    entry.0.modified = Some(Timestamp { seconds, nanos });
    entry
}

fn rich(name: &str) -> (Entry, Vec<u8>) {
    let mut entry = stamped(name, 1_700_000_001, 500);
    entry.0.mode = Some(0o755);
    entry.0.owner = Some(Owner {
        uid: 1000,
        gid: 100,
    });
    entry.0.xattrs = vec![(b"user.tag".to_vec(), b"v".to_vec())];
    entry
}

#[test]
fn a_target_that_holds_everything_keeps_every_field_and_reports_nothing() {
    let (report, bytes) = run(vec![rich("a")]).unwrap();
    assert!(report.notes.is_empty());
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("seconds: 1700000001, nanos: 500"), "{text}");
    assert!(text.contains("Some(493)"), "{text}");
    assert!(text.contains("uid: 1000, gid: 100"), "{text}");
    assert!(text.contains("117, 115, 101, 114"), "{text}");
}

#[test]
fn pax_nanoseconds_round_down_to_tar_seconds_and_are_counted() {
    let mut tar = caps("tar");
    tar.time = TimeResolution::Seconds;
    let (report, bytes) = run_into(vec![stamped("a", 10, 999), stamped("b", 11, 0)], tar).unwrap();
    assert_eq!(
        report.notes,
        [ArchiveNote::TimesRounded {
            count: 1,
            resolution: TimeResolution::Seconds,
            format: "tar"
        }]
    );
    assert!(String::from_utf8_lossy(&bytes).contains("seconds: 10, nanos: 0"));
}

#[test]
fn zip_dos_times_round_down_to_two_seconds_and_clamp_into_their_range() {
    let mut zip = caps("zip");
    zip.time = TimeResolution::TwoSeconds;
    zip.time_range = (315_532_800, 4_354_819_198);
    let (report, bytes) = run_into(
        vec![
            stamped("odd", 315_532_801, 0),
            stamped("even", 315_532_802, 0),
            stamped("old", 0, 0),
        ],
        zip,
    )
    .unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert_eq!(
        text.matches("seconds: 315532800, nanos: 0").count(),
        2,
        "{text}"
    );
    assert!(report.notes.contains(&ArchiveNote::TimesRounded {
        count: 1,
        resolution: TimeResolution::TwoSeconds,
        format: "zip"
    }));
    assert!(report.notes.contains(&ArchiveNote::TimesClamped {
        count: 1,
        format: "zip"
    }));
}

#[test]
fn modes_owners_and_extended_attributes_a_target_lacks_are_counted_as_lost() {
    let mut bare = caps("zip");
    bare.modes = false;
    bare.owners = false;
    bare.xattrs = false;
    let (report, bytes) = run_into(vec![rich("a"), rich("b"), file("c", b"plain")], bare).unwrap();
    for note in [
        ArchiveNote::ModesDropped {
            count: 2,
            format: "zip",
        },
        ArchiveNote::OwnersDropped {
            count: 2,
            format: "zip",
        },
        ArchiveNote::XattrsDropped {
            count: 2,
            format: "zip",
        },
    ] {
        assert!(report.notes.contains(&note), "{note:?}");
        assert!(note.is_loss());
    }
    let text = String::from_utf8_lossy(&bytes);
    assert!(!text.contains("uid"), "{text}");
}

#[test]
fn every_note_has_a_stable_code_and_a_sentence() {
    let notes = [
        ArchiveNote::SpecialDropped { count: 1 },
        ArchiveNote::HardlinksCopied { count: 2 },
        ArchiveNote::TimesRounded {
            count: 1,
            resolution: TimeResolution::TwoSeconds,
            format: "zip",
        },
        ArchiveNote::TimesClamped {
            count: 3,
            format: "zip",
        },
        ArchiveNote::ModesDropped {
            count: 1,
            format: "zip",
        },
        ArchiveNote::OwnersDropped {
            count: 1,
            format: "zip",
        },
        ArchiveNote::XattrsDropped {
            count: 1,
            format: "zip",
        },
        ArchiveNote::WindowsNames { count: 1 },
        ArchiveNote::CaseCollisions { count: 2 },
    ];
    let texts: Vec<_> = notes
        .iter()
        .map(|note| (note.code(), note.text()))
        .collect();
    assert_eq!(
        texts,
        [
            ("archive-special-dropped", "Left out 1 special file: devices, FIFOs and sockets are not copied.".to_string()),
            ("archive-hardlinks-copied", "Stored 2 hard links as separate copies of the files they pointed to.".to_string()),
            ("archive-times-rounded", "Rounded 1 modification time down to two-second steps, the precision zip holds.".to_string()),
            ("archive-times-clamped", "Moved 3 modification times into the date range zip holds.".to_string()),
            ("archive-modes-dropped", "Left out the permissions of 1 entry: zip does not hold them.".to_string()),
            ("archive-owners-dropped", "Left out the owner and group of 1 entry: zip does not hold them.".to_string()),
            ("archive-xattrs-dropped", "Left out the extended attributes of 1 entry: zip does not hold them.".to_string()),
            ("archive-windows-names", "1 entry name cannot be created on Windows as named; they were copied unchanged.".to_string()),
            ("archive-case-collisions", "2 entry names differ from another only in letter case and clash on Windows and macOS; they were copied unchanged.".to_string()),
        ]
    );
}

#[test]
fn the_same_source_repacks_to_identical_bytes() {
    let entries = || vec![rich("a"), file("b", &[3; 200_000]), file("no-time", b"t")];
    let (_, first) = run(entries()).unwrap();
    let (_, second) = run(entries()).unwrap();
    assert_eq!(first, second);
    assert!(String::from_utf8_lossy(&first).contains("\"no-time\" File 1 None"));
}
