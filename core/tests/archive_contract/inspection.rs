use iqleb_core::archive::{
    inspect_archive, ArchiveInspection, ArchiveLimits, Entry, EntryKind, SpecialKind,
    TopLevelEntry, MAX_TOP_LEVEL_NAMES,
};
use iqleb_core::ConversionCancellation;

use super::support::{directory, file, input_in, TestReader};

fn inspected(reader: &mut TestReader) -> Result<ArchiveInspection, &'static str> {
    let dir = tempfile::tempdir().unwrap();
    let input = input_in(dir.path());
    inspect_archive(
        &input,
        reader,
        &ArchiveLimits::default(),
        &ConversionCancellation::new(),
    )
    .map_err(|error| error.kind())
}

#[test]
fn inspection_reports_format_counts_sizes_methods_and_layout() {
    let mut deflated = file("project/src/main.rs", &[1; 500]);
    deflated.0.method = "deflate";
    deflated.0.compressed_size = Some(40);
    let mut stored = file("project/README", b"hello");
    stored.0.compressed_size = Some(5);
    let mut root = directory("project/");
    root.0.compressed_size = Some(0);
    let mut link = (
        Entry::new(
            "project/link",
            EntryKind::Symlink {
                target: b"README".to_vec(),
            },
            0,
        ),
        Vec::new(),
    );
    link.0.compressed_size = Some(6);
    let mut reader = TestReader::new("zip", vec![root, deflated, stored, link]);
    let inspection = inspected(&mut reader).unwrap();
    assert_eq!(
        inspection,
        ArchiveInspection {
            format: "zip",
            entries: 4,
            files: 2,
            directories: 1,
            symlinks: 1,
            hardlinks: 0,
            special: 0,
            declared_bytes: 505,
            compressed_bytes: Some(51),
            methods: vec!["deflate", "stored"],
            encrypted: false,
            top_level: vec!["project".to_string()],
            top_level_truncated: false,
            single_root: true,
            top_level_entries: vec![TopLevelEntry {
                name: "project".to_string(),
                directory: true,
                files: 2,
                bytes: 505,
            }],
        }
    );
    let json = serde_json::to_value(&inspection).unwrap();
    assert_eq!(json["topLevel"][0], "project");
    assert_eq!(json["declaredBytes"], 505);
}

#[test]
fn inspection_flags_encryption_and_an_unknown_compressed_size() {
    let mut secret = file("secret", b"x");
    secret.0.encrypted = true;
    let special = (
        Entry::new("fifo", EntryKind::Special(SpecialKind::Fifo), 0),
        Vec::new(),
    );
    let mut reader = TestReader::new("tar", vec![file("a", b"a"), secret, special]);
    let inspection = inspected(&mut reader).unwrap();
    assert!(inspection.encrypted);
    assert_eq!(inspection.special, 1);
    assert_eq!(inspection.compressed_bytes, None);
    assert_eq!(inspection.top_level, ["a", "secret", "fifo"]);
    assert!(!inspection.single_root);
}

#[test]
fn encrypted_headers_report_encryption_without_listing_entries() {
    let mut reader = TestReader::new("7z", vec![file("a", b"a")]);
    reader.info.encrypted_headers = true;
    let inspection = inspected(&mut reader).unwrap();
    assert!(inspection.encrypted);
    assert_eq!(inspection.entries, 0);
}

#[test]
fn inspection_refuses_a_split_archive_even_with_encrypted_headers() {
    let mut reader = TestReader::new("zip", vec![file("a", b"a")]);
    reader.info.multi_volume = true;
    assert_eq!(inspected(&mut reader), Err("archive-multi-volume"));
    reader.info.encrypted_headers = true;
    assert_eq!(inspected(&mut reader), Err("archive-multi-volume"));
}

#[test]
fn a_single_root_is_found_by_entry_kind_and_past_a_dot_prefix() {
    let entries = vec![
        directory("./"),
        (Entry::new("./project", EntryKind::Directory, 0), Vec::new()),
        file("./project/a.txt", b"a"),
    ];
    let inspection = inspected(&mut TestReader::new("tar", entries)).unwrap();
    assert_eq!(inspection.top_level, ["project"]);
    assert!(inspection.single_root);
}

#[test]
fn the_top_level_listing_is_bounded() {
    let entries = (0..MAX_TOP_LEVEL_NAMES + 5)
        .map(|i| file(&format!("{i}"), b"x"))
        .collect();
    let inspection = inspected(&mut TestReader::new("zip", entries)).unwrap();
    assert_eq!(inspection.top_level.len(), MAX_TOP_LEVEL_NAMES);
    assert!(inspection.top_level_truncated);
    assert_eq!(inspection.entries, MAX_TOP_LEVEL_NAMES as u64 + 5);
    assert_eq!(inspection.top_level_entries.len(), MAX_TOP_LEVEL_NAMES);
    let named: Vec<&str> = inspection
        .top_level_entries
        .iter()
        .map(|row| row.name.as_str())
        .collect();
    assert_eq!(named, inspection.top_level);
    let counted: u64 = inspection
        .top_level_entries
        .iter()
        .map(|row| row.files)
        .sum();
    assert_eq!(counted, MAX_TOP_LEVEL_NAMES as u64);
    assert_eq!(inspection.files, MAX_TOP_LEVEL_NAMES as u64 + 5);
}

#[test]
fn each_top_level_row_counts_the_files_and_bytes_below_its_name() {
    let link = (
        Entry::new(
            "src/link",
            EntryKind::Symlink {
                target: b"main.rs".to_vec(),
            },
            0,
        ),
        Vec::new(),
    );
    let entries = vec![
        file("README", b"hello"),
        directory("src/"),
        file("src/main.rs", &[1; 300]),
        file("src/deep/lib.rs", &[1; 40]),
        link,
        directory("empty/"),
        file("docs\\guide.txt", &[1; 7]),
    ];
    let inspection = inspected(&mut TestReader::new("tar", entries)).unwrap();
    let rows: Vec<(&str, bool, u64, u64)> = inspection
        .top_level_entries
        .iter()
        .map(|row| (row.name.as_str(), row.directory, row.files, row.bytes))
        .collect();
    assert_eq!(
        &rows[..3],
        [
            ("README", false, 1, 5),
            ("src", true, 2, 340),
            ("empty", true, 0, 0),
        ]
    );
    assert_eq!(rows.iter().map(|row| row.2).sum::<u64>(), inspection.files);
    assert_eq!(
        rows.iter().map(|row| row.3).sum::<u64>(),
        inspection.declared_bytes
    );
    let json = serde_json::to_value(&inspection).unwrap();
    assert_eq!(
        json["topLevelEntries"][1],
        serde_json::json!({ "name": "src", "directory": true, "files": 2, "bytes": 340 })
    );
}

#[test]
fn an_archive_with_no_listed_names_has_no_rows_field() {
    let mut reader = TestReader::new("7z", vec![file("a", b"a")]);
    reader.info.encrypted_headers = true;
    let json = serde_json::to_value(inspected(&mut reader).unwrap()).unwrap();
    assert!(json.get("topLevelEntries").is_none());
}
