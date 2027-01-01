use iqleb_core::archive::{ArchiveFormat, EntryKind};

use super::support::{
    detected, fixture, list_output, read_all, repack_to, sample_binary, sample_text, CabBuilder,
    CabFile,
};

const EXPECTED: [(&str, bool); 4] = [
    ("a.txt", true),
    ("docs\\readme.txt", true),
    ("docs\\sub\\deep.bin", true),
    ("empty.txt", true),
];

fn bodies() -> [Vec<u8>; 4] {
    [
        sample_text(),
        b"Iqleb cabinet fixture\n".to_vec(),
        sample_binary(),
        Vec::new(),
    ]
}

#[test]
fn stored_and_mszip_cabinets_list_the_same_files() {
    for (name, method) in [("stored.cab", "stored"), ("mszip.cab", "mszip")] {
        let listed = read_all(&fixture(name)).unwrap();
        assert_eq!(listed.len(), EXPECTED.len(), "{name}");
        for ((item, (expected, _)), body) in listed.iter().zip(EXPECTED).zip(bodies()) {
            assert_eq!(item.entry.name, expected.as_bytes(), "{name}");
            assert_eq!(item.entry.kind, EntryKind::File);
            assert_eq!(item.entry.method, method);
            assert_eq!(item.entry.size, body.len() as u64);
            assert_eq!(item.body, body, "{name} {expected}");
            assert_eq!(item.entry.modified.map(|t| t.seconds), Some(1_600_000_000));
            assert!(item.entry.backslash_separators);
        }
    }
}

#[test]
fn a_cabinet_is_detected_by_its_signature() {
    assert_eq!(detected(&fixture("mszip.cab")), Some(ArchiveFormat::Cab));
}

#[test]
fn repacking_keeps_names_and_bodies() {
    let dir = tempfile::tempdir().unwrap();
    for to in [ArchiveFormat::Zip, ArchiveFormat::Tar, ArchiveFormat::TarGz] {
        let output = dir.path().join("out.bin");
        let report = repack_to(&fixture("mszip.cab"), &output, to).unwrap();
        assert_eq!(report.entries_in, 4);
        let listed = list_output(&output);
        let names: Vec<_> = listed
            .iter()
            .map(|item| String::from_utf8_lossy(&item.entry.name).into_owned())
            .collect();
        assert_eq!(
            names,
            ["a.txt", "docs/readme.txt", "docs/sub/deep.bin", "empty.txt"]
        );
        for (item, body) in listed.iter().zip(bodies()) {
            assert_eq!(item.body, body);
        }
    }
}

#[test]
fn a_separator_after_an_accented_letter_still_separates() {
    let file = CabFile {
        name: "Qualit@\\a.txt",
        folder: 0,
        offset: 0,
        size: 1,
    };
    let mut bytes = CabBuilder::stored(vec![file], b"x").build();
    let letter = bytes.iter().position(|byte| *byte == b'@').unwrap();
    bytes[letter] = 0xe9;
    let dir = tempfile::tempdir().unwrap();
    let (cabinet, output) = (dir.path().join("in.cab"), dir.path().join("out.tar"));
    std::fs::write(&cabinet, bytes).unwrap();
    repack_to(&cabinet, &output, ArchiveFormat::Tar).unwrap();
    assert_eq!(list_output(&output)[0].entry.name, b"Qualit\xe9/a.txt");
}

#[test]
fn a_zip_made_from_a_cabinet_states_no_time_zone_for_its_times() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("out.zip");
    repack_to(&fixture("mszip.cab"), &output, ArchiveFormat::Zip).unwrap();
    for item in list_output(&output) {
        assert_eq!(item.entry.modified.map(|t| t.seconds), Some(1_600_000_000));
        assert!(item.entry.zoneless_time);
    }
}
