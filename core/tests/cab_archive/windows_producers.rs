use iqleb_core::archive::{ArchiveFormat, EntryKind, ReadError, Timestamp};

use super::support::{detected, fixture, list_output, read_all, repack_to};

const MAKECAB: [(&str, &str); 2] = [
    ("windows/makecab-stored.cab", "stored"),
    ("windows/makecab-mszip.cab", "mszip"),
];

fn files() -> [(&'static [u8], Vec<u8>); 6] {
    [
        (
            b"a.txt",
            (0..2000)
                .flat_map(|i| format!("line {i} of the windows fixture text\n").into_bytes())
                .collect(),
        ),
        (b"caf\xe9.txt", b"latin name\n".to_vec()),
        (b"docs\\readme.txt", b"Iqleb windows fixture\n".to_vec()),
        (
            b"docs\\sub\\deep.bin",
            (0..5000_u64)
                .map(|i| (((i * i * 7 + i * 13) >> 3) & 255) as u8)
                .collect(),
        ),
        (b"empty.txt", Vec::new()),
        (b"name with space.txt", b"a name with a space\n".to_vec()),
    ]
}

#[test]
fn makecab_stored_and_mszip_cabinets_read_as_makecab_wrote_them() {
    for (name, method) in MAKECAB {
        assert_eq!(detected(&fixture(name)), Some(ArchiveFormat::Cab), "{name}");
        let listed = read_all(&fixture(name)).unwrap();
        let found: Vec<(&[u8], &[u8])> = listed
            .iter()
            .map(|item| (item.entry.name.as_slice(), item.body.as_slice()))
            .collect();
        let files = files();
        let expected: Vec<(&[u8], &[u8])> = files
            .iter()
            .map(|(path, body)| (*path, body.as_slice()))
            .collect();
        assert_eq!(found, expected, "{name}");
        for item in &listed {
            assert_eq!(item.entry.kind, EntryKind::File, "{name}");
            assert_eq!(item.entry.method, method, "{name}");
            assert_eq!(item.entry.size, item.body.len() as u64, "{name}");
            assert_eq!(
                item.entry.modified,
                Some(Timestamp {
                    seconds: 1_600_003_600,
                    nanos: 0
                }),
                "{name}"
            );
            assert_eq!(item.entry.mode, Some(0o644), "{name}");
            assert!(item.entry.backslash_separators, "{name}");
        }
    }
}

#[test]
fn a_makecab_lzx_cabinet_is_refused_by_name() {
    let path = fixture("windows/makecab-lzx.cab");
    assert_eq!(detected(&path), Some(ArchiveFormat::Cab));
    match read_all(&path) {
        Err(ReadError::Unsupported(message)) => assert!(message.contains("LZX"), "{message}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn makecab_cabinets_repack_with_their_names_and_bodies() {
    let dir = tempfile::tempdir().unwrap();
    for (name, _) in MAKECAB {
        for to in [ArchiveFormat::Zip, ArchiveFormat::Tar, ArchiveFormat::TarGz] {
            let output = dir.path().join("out.bin");
            let report = repack_to(&fixture(name), &output, to).unwrap();
            assert_eq!(report.entries_in, 6, "{name}");
            let listed = list_output(&output);
            let found: Vec<(Vec<u8>, &[u8])> = listed
                .iter()
                .map(|item| (item.entry.name.clone(), item.body.as_slice()))
                .collect();
            let files = files();
            let expected: Vec<(Vec<u8>, &[u8])> = files
                .iter()
                .map(|(path, body)| {
                    (
                        path.iter()
                            .map(|byte| if *byte == b'\\' { b'/' } else { *byte })
                            .collect(),
                        body.as_slice(),
                    )
                })
                .collect();
            assert_eq!(found, expected, "{name} to {to:?}");
        }
    }
}
