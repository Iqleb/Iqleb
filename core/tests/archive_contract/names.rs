use iqleb_core::archive::{check_name, is_windows_reserved, ArchiveNote, Entry, EntryKind};

use super::support::{directory, file, refusal_kind, run};

#[test]
fn every_unsafe_name_refuses_the_whole_archive_with_its_own_kind() {
    let long = "a".repeat(4097);
    for (name, kind) in [
        ("", "archive-name-empty"),
        (long.as_str(), "archive-name-length"),
        ("a\0b", "archive-name-nul"),
        ("/etc/passwd", "archive-name-absolute"),
        ("\\server\\share", "archive-name-absolute"),
        ("C:/Windows", "archive-name-drive"),
        ("c:file", "archive-name-drive"),
        ("a/../../b", "archive-name-parent"),
        ("..", "archive-name-parent"),
        ("a\\..\\b", "archive-name-parent"),
        ("a/.. /b", "archive-name-parent"),
    ] {
        assert_eq!(
            refusal_kind(vec![file("ok.txt", b"x"), file(name, b"y")]),
            kind,
            "{name:?}"
        );
    }
}

#[test]
fn a_name_refusal_names_the_archive_and_the_entry() {
    let error = run(vec![file("../escape.txt", b"x")]).unwrap_err();
    let message = error.to_string();
    assert!(message.contains("in.zip"), "{message}");
    assert!(message.contains("'../escape.txt'"), "{message}");
    assert!(message.contains("'..' component"), "{message}");
}

#[test]
fn duplicate_names_refuse_including_a_directory_and_a_file_of_one_name() {
    assert_eq!(
        refusal_kind(vec![file("a.txt", b"1"), file("a.txt", b"2")]),
        "archive-name-duplicate"
    );
    assert_eq!(
        refusal_kind(vec![directory("docs/"), file("docs", b"2")]),
        "archive-name-duplicate"
    );
    for spelling in ["./a/b", "a//b", "a/./b"] {
        assert_eq!(
            refusal_kind(vec![file("a/b", b"1"), file(spelling, b"2")]),
            "archive-name-duplicate",
            "{spelling}"
        );
    }
}

#[test]
fn windows_backslashes_become_separators_and_others_stay_name_bytes() {
    let mut windows = file("dir\\note.txt", b"w");
    windows.0.backslash_separators = true;
    let (_, bytes) = run(vec![windows, file("plain\\name.txt", b"p")]).unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("\"dir/note.txt\""), "{text}");
    assert!(text.contains("\"plain\\name.txt\""), "{text}");
}

#[test]
fn a_windows_parent_component_is_refused_after_backslash_handling() {
    let mut entry = file("dir\\..\\..\\x", b"w");
    entry.0.backslash_separators = true;
    assert_eq!(refusal_kind(vec![entry]), "archive-name-parent");
}

#[test]
fn names_are_carried_byte_for_byte_without_normalisation() {
    let nfd = "Cafe\u{301}.txt".as_bytes().to_vec();
    let nfc = "Caf\u{e9}.txt".as_bytes().to_vec();
    let latin1 = vec![b'r', 0xe9, b's', b'u', b'm', b'e'];
    let entries = [nfd.clone(), nfc.clone(), latin1.clone()]
        .into_iter()
        .map(|name| (Entry::new(name, EntryKind::File, 1), b"x".to_vec()))
        .collect();
    let (report, bytes) = run(entries).unwrap();
    assert_eq!(report.entries_out, 3);
    for name in [nfd, nfc, latin1] {
        assert!(bytes.windows(name.len()).any(|window| window == name));
    }
}

#[test]
fn windows_reserved_names_and_case_collisions_are_reported_not_refused() {
    let (report, _) = run(vec![
        file("CON.txt", b"1"),
        file("dir/aux", b"2"),
        file("trailing.", b"3"),
        file("what?.txt", b"4"),
        file("Readme.md", b"5"),
        file("README.md", b"6"),
    ])
    .unwrap();
    assert_eq!(report.entries_out, 6);
    assert!(report
        .notes
        .contains(&ArchiveNote::WindowsNames { count: 4 }));
    assert!(report
        .notes
        .contains(&ArchiveNote::CaseCollisions { count: 1 }));
    assert!(report.notes.iter().all(|note| !note.is_loss()));
}

#[test]
fn the_name_checks_hold_as_a_plain_function() {
    assert!(check_name(b"a/b/c.txt", 4096).is_ok());
    assert!(check_name(b"./a", 4096).is_ok());
    assert!(check_name(b"a..b", 4096).is_ok());
    assert!(check_name(b"dir/", 4096).is_ok());
    assert_eq!(
        check_name(b"abcd", 3).unwrap_err().kind(),
        "archive-name-length"
    );
    assert!(is_windows_reserved(b"LPT9"));
    assert!(is_windows_reserved(b"x/com1.log"));
    assert!(!is_windows_reserved(b"COM0"));
    assert!(is_windows_reserved(b"CONIN$"));
    assert!(is_windows_reserved(b"conout$.log"));
    assert!(is_windows_reserved(b"CON .txt"));
    assert!(is_windows_reserved("COM\u{b9}".as_bytes()));
    assert!(is_windows_reserved("lpt\u{b3}.txt".as_bytes()));
    assert!(!is_windows_reserved("COM\u{b4}".as_bytes()));
    assert!(!is_windows_reserved(b"console.txt"));
    assert!(!is_windows_reserved(b"./a"));
}
