use iqleb_core::archive::{detect, ArchiveFormat, EntryKind, Timestamp};

use super::support::{fixture, list_output, note_text, read_all, repack_to, sample_binary, Listed};

const JOLIET: &str = "windows/imapi-joliet.iso";

const FOLDERS: [&str; 4] = [
    "sample",
    "sample/docs",
    "sample/docs/sub",
    "sample/empty-dir",
];

fn text() -> Vec<u8> {
    (0..2000)
        .flat_map(|i| format!("line {i} of the windows fixture text\n").into_bytes())
        .collect()
}

fn long_name_files() -> Vec<(String, Vec<u8>)> {
    let mut files = vec![
        ("sample/a.txt".to_string(), text()),
        ("sample/caf\u{e9}.txt".to_string(), b"latin name\n".to_vec()),
        (
            "sample/docs/readme.txt".to_string(),
            b"Iqleb windows fixture\n".to_vec(),
        ),
        ("sample/docs/sub/deep.bin".to_string(), sample_binary()),
        ("sample/empty.txt".to_string(), Vec::new()),
        (
            "sample/name with space.txt".to_string(),
            b"a name with a space\n".to_vec(),
        ),
        (
            "sample/\u{65e5}\u{672c}.txt".to_string(),
            b"unicode name\n".to_vec(),
        ),
    ];
    files.sort();
    files
}

fn short_name_files() -> Vec<(String, Vec<u8>)> {
    let mut files = vec![
        ("SAMPLE/A.TXT".to_string(), text()),
        ("SAMPLE/CAF_~1.TXT".to_string(), b"latin name\n".to_vec()),
        (
            "SAMPLE/DOCS/README.TXT".to_string(),
            b"Iqleb windows fixture\n".to_vec(),
        ),
        ("SAMPLE/DOCS/SUB/DEEP.BIN".to_string(), sample_binary()),
        ("SAMPLE/EMPTY.TXT".to_string(), Vec::new()),
        (
            "SAMPLE/NAMEWI~1.TXT".to_string(),
            b"a name with a space\n".to_vec(),
        ),
        ("SAMPLE/__~1.TXT".to_string(), b"unicode name\n".to_vec()),
    ];
    files.sort();
    files
}

fn files_of(listed: &[Listed]) -> Vec<(String, Vec<u8>)> {
    let mut files: Vec<(String, Vec<u8>)> = listed
        .iter()
        .filter(|item| item.entry.kind == EntryKind::File)
        .map(|item| (item.name(), item.body.clone()))
        .collect();
    files.sort();
    files
}

fn folders_of(listed: &[Listed]) -> Vec<String> {
    let mut folders: Vec<String> = listed
        .iter()
        .filter(|item| item.entry.kind == EntryKind::Directory)
        .map(|item| item.name().trim_end_matches('/').to_string())
        .collect();
    folders.sort();
    folders
}

fn check_entries(listed: &[Listed], name: &str) {
    for item in listed {
        assert_eq!(item.entry.size, item.body.len() as u64, "{name}");
        assert_eq!(item.entry.mode, None, "{name}");
        if item.entry.kind == EntryKind::File {
            assert_eq!(
                item.entry.modified,
                Some(Timestamp {
                    seconds: 1_600_000_000,
                    nanos: 0
                }),
                "{name}: {}",
                item.name()
            );
        }
    }
}

#[test]
fn an_imapi_joliet_image_reads_through_its_joliet_names() {
    assert_eq!(detect(&fixture(JOLIET)).unwrap(), Some(ArchiveFormat::Iso));
    let listed = read_all(&fixture(JOLIET)).unwrap();
    assert_eq!(files_of(&listed), long_name_files());
    assert_eq!(folders_of(&listed), FOLDERS);
    assert_eq!(listed.len(), 11);
    check_entries(&listed, JOLIET);
    assert!(note_text(JOLIET).contains("Joliet"));
}

#[test]
fn an_imapi_iso9660_only_image_reads_through_its_short_names() {
    let name = "windows/imapi-iso9660.iso";
    assert_eq!(detect(&fixture(name)).unwrap(), Some(ArchiveFormat::Iso));
    let listed = read_all(&fixture(name)).unwrap();
    assert_eq!(files_of(&listed), short_name_files());
    assert_eq!(
        folders_of(&listed),
        [
            "SAMPLE",
            "SAMPLE/DOCS",
            "SAMPLE/DOCS/SUB",
            "SAMPLE/EMPTYD~1"
        ]
    );
    assert_eq!(listed.len(), 11);
    check_entries(&listed, name);
    assert!(note_text(name).contains("ISO 9660"));
}

#[test]
fn an_imapi_udf_bridge_image_reads_through_its_joliet_names() {
    let name = "windows/imapi-udf-bridge.iso";
    let bytes = std::fs::read(fixture(name)).unwrap();
    assert_eq!(bytes.len(), 576 * 2048);
    assert_eq!(&bytes[19 * 2048 + 1..19 * 2048 + 6], b"BEA01");
    assert_eq!(&bytes[20 * 2048 + 1..20 * 2048 + 6], b"NSR02");
    assert_eq!(detect(&fixture(name)).unwrap(), Some(ArchiveFormat::Iso));
    let listed = read_all(&fixture(name)).unwrap();
    let bridge_text: Vec<u8> = (0..100)
        .flat_map(|i| format!("line {i} of the windows fixture text\n").into_bytes())
        .collect();
    assert_eq!(
        files_of(&listed),
        [
            ("sample/a.txt".to_string(), bridge_text),
            (
                "sample/docs/readme.txt".to_string(),
                b"Iqleb windows fixture\n".to_vec()
            ),
            (
                "sample/\u{65e5}\u{672c}.txt".to_string(),
                b"unicode name\n".to_vec()
            ),
        ]
    );
    assert_eq!(folders_of(&listed), ["sample", "sample/docs"]);
    assert_eq!(listed.len(), 5);
    check_entries(&listed, name);
    assert!(note_text(name).contains("Joliet"));
}

#[test]
fn an_imapi_joliet_image_repacks_with_its_names_and_bodies() {
    let dir = tempfile::tempdir().unwrap();
    for to in [ArchiveFormat::Zip, ArchiveFormat::Tar, ArchiveFormat::TarGz] {
        let output = dir.path().join("out.bin");
        let report = repack_to(&fixture(JOLIET), &output, to).unwrap();
        assert_eq!(report.entries_in, 11, "{to:?}");
        let listed = list_output(&output);
        assert_eq!(files_of(&listed), long_name_files(), "{to:?}");
        assert_eq!(folders_of(&listed), FOLDERS, "{to:?}");
    }
}
