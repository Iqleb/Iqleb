use iqleb_core::OutputFormat;

use super::support::{column, convert_file, old_file, refusal, write, OldFile};

fn two_columns(release: u8, rows: Vec<Vec<u8>>) -> OldFile<'static> {
    OldFile {
        release,
        ..old_file(
            vec![
                column(253, "id", "%12.0g", ""),
                column(5, "name", "%9s", ""),
            ],
            rows,
        )
    }
}

fn cells(id: i32, name: &[u8]) -> Vec<u8> {
    let mut row = id.to_le_bytes().to_vec();
    row.extend(name);
    row.resize(9, 0);
    row
}

#[test]
fn releases_113_and_115_read_like_114() {
    let dir = tempfile::tempdir().unwrap();
    for release in [113, 114, 115] {
        let file = two_columns(release, vec![cells(7, b"ab"), cells(-3, b"hello")]);
        let input = write(dir.path(), &format!("r{release}.dta"), &file.bytes());
        let (output, _) = convert_file(&input, OutputFormat::Csv).unwrap();
        assert_eq!(
            std::fs::read_to_string(output).unwrap(),
            "id,name\n7,ab\n-3,hello\n",
            "release {release}"
        );
    }
}

#[test]
fn text_before_release_118_is_windows_1252() {
    let dir = tempfile::tempdir().unwrap();
    let file = two_columns(114, vec![cells(1, b"caf\xe9"), cells(2, b"\x80 5")]);
    let input = write(dir.path(), "latin.dta", &file.bytes());
    let (output, _) = convert_file(&input, OutputFormat::Csv).unwrap();
    assert_eq!(
        std::fs::read_to_string(output).unwrap(),
        "id,name\n1,café\n2,€ 5\n"
    );
}

#[test]
fn a_byte_windows_1252_leaves_undefined_is_refused_with_its_row() {
    let dir = tempfile::tempdir().unwrap();
    let file = two_columns(114, vec![cells(1, b"ok"), cells(2, b"a\x81")]);
    let input = write(dir.path(), "undefined.dta", &file.bytes());
    let message = refusal(&input);
    assert!(
        message.contains("column 'name' holds text that is not valid Windows-1252 at row 2"),
        "{message}"
    );
}

#[test]
fn releases_before_113_are_refused_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = two_columns(114, vec![cells(1, b"a")]).bytes();
    bytes[0] = 111;
    let input = write(dir.path(), "old.dta", &bytes);
    let message = refusal(&input);
    assert!(
        message.contains("Stata release 111 files are not supported"),
        "{message}"
    );
}
