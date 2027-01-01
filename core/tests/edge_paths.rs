use crate::common;

use common::{convert_to, write_file};
use iqleb_core::OutputFormat;
#[cfg(windows)]
use iqleb_core::{convert, ConvertOptions};
#[cfg(windows)]
use rusqlite::Connection;
use std::path::{Path, PathBuf};

fn deep_dir(base: &Path) -> PathBuf {
    let mut dir = base.to_path_buf();
    while dir.as_os_str().len() < 300 {
        dir.push("subdirectory-with-a-deliberately-long-name");
    }
    std::fs::create_dir_all(&dir).expect("create >260-char directory tree");
    dir
}

#[cfg(windows)]
fn write_sqlite(path: &Path) {
    let connection = Connection::open(path).expect("create SQLite fixture");
    connection
        .execute_batch(
            "CREATE TABLE readings (id INTEGER, label TEXT);
             INSERT INTO readings VALUES (1, 'first');",
        )
        .expect("populate SQLite fixture");
    connection.close().expect("close SQLite fixture");
}

#[test]
fn converts_inside_a_path_longer_than_max_path() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = deep_dir(tmp.path());
    let input = write_file(&dir, "data.csv", "a,b\n1,2\n3,4\n");
    assert!(
        input.as_os_str().len() > 260,
        "fixture must exceed MAX_PATH"
    );

    let output = convert_to(&input, OutputFormat::Parquet);
    assert!(output.exists());
    assert!(output.as_os_str().len() > 260);
}

#[cfg(windows)]
#[test]
fn sqlite_reads_a_plain_path_longer_than_max_path() {
    use std::os::windows::ffi::OsStrExt;

    let tmp = tempfile::tempdir().unwrap();
    let fixture = tmp.path().join("fixture.sqlite");
    write_sqlite(&fixture);
    let dir = deep_dir(tmp.path());
    let input = dir.join("app.sqlite");
    std::fs::rename(&fixture, &input).expect("move fixture to a long path");
    assert!(input.as_os_str().encode_wide().count() > 260);
    assert!(!input.to_string_lossy().starts_with(r"\\?\"));

    let info = iqleb_core::inspect(&input, None).expect("inspect long-path database");
    assert_eq!(info.row_count, Some(1));
    assert_eq!(info.sheet_names, vec!["readings"]);
    assert_eq!(iqleb_core::sheet_names(&input).unwrap(), vec!["readings"]);

    let output = tmp.path().join("result.jsonl");
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };
    convert(&input, &output, &options, |_| {}).expect("convert long-path database");
    assert_eq!(
        std::fs::read_to_string(output).unwrap(),
        "{\"id\":1,\"label\":\"first\"}\n"
    );
}

#[cfg(windows)]
#[test]
fn sqlite_refuses_a_file_name_with_an_unpaired_surrogate_actionably() {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;

    let tmp = tempfile::tempdir().unwrap();
    let fixture = tmp.path().join("fixture.sqlite");
    write_sqlite(&fixture);
    let name = OsString::from_wide(
        &"data-"
            .encode_utf16()
            .chain([0xD800])
            .chain(".sqlite".encode_utf16())
            .collect::<Vec<_>>(),
    );
    let input = tmp.path().join(name);
    std::fs::rename(&fixture, &input).expect("rename fixture to a surrogate name");
    assert!(input.file_name().unwrap().to_str().is_none());

    let error = iqleb_core::inspect(&input, None).expect_err("refuse a non-Unicode SQLite path");
    assert_eq!(error.kind(), "read-failed");
    assert!(error.to_string().contains("valid Unicode"), "{error}");
    assert!(
        error.to_string().to_lowercase().contains("rename"),
        "{error}"
    );

    let output = tmp.path().join("preserved.jsonl");
    std::fs::write(&output, b"existing output").unwrap();
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };
    assert!(convert(&input, &output, &options, |_| {}).is_err());
    assert_eq!(std::fs::read(output).unwrap(), b"existing output");
}

#[cfg(windows)]
#[test]
fn converts_a_verbatim_prefixed_input_path() {
    let tmp = tempfile::tempdir().unwrap();
    let plain = write_file(tmp.path(), "data.csv", "a,b\n1,2\n");
    let verbatim = plain.canonicalize().unwrap();
    assert!(
        verbatim.to_string_lossy().starts_with(r"\\?\"),
        "expected a verbatim path, got {}",
        verbatim.display()
    );

    let output = convert_to(&verbatim, OutputFormat::Parquet);
    assert!(output.exists());
}

#[cfg(windows)]
#[test]
fn converts_a_file_name_with_an_unpaired_surrogate() {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;

    let tmp = tempfile::tempdir().unwrap();
    let wide: Vec<u16> = "data-"
        .encode_utf16()
        .chain([0xD800])
        .chain(".csv".encode_utf16())
        .collect();
    let name = OsString::from_wide(&wide);
    assert!(name.to_str().is_none(), "fixture must be non-Unicode");

    let input = tmp.path().join(&name);
    std::fs::write(&input, "a,b\n1,2\n").expect("NTFS accepts surrogate names");

    let output = convert_to(&input, OutputFormat::Parquet);
    assert!(output.exists());
    assert!(output.file_name().unwrap().to_str().is_none());
}

#[cfg(target_os = "linux")]
#[test]
fn converts_a_file_name_with_non_utf8_bytes() {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;

    let tmp = tempfile::tempdir().unwrap();
    let name = OsString::from_vec(b"data-\xFF.csv".to_vec());
    assert!(name.to_str().is_none(), "fixture must be non-Unicode");

    let input = tmp.path().join(&name);
    std::fs::write(&input, "a,b\n1,2\n").expect("ext4 accepts non-UTF-8 names");

    let output = convert_to(&input, OutputFormat::Parquet);
    assert!(output.exists());
}

#[cfg(windows)]
fn write_value_sqlite(path: &Path, value: i64) {
    let connection = Connection::open(path).expect("create SQLite fixture");
    connection
        .execute_batch(&format!(
            "CREATE TABLE t (n INTEGER); INSERT INTO t VALUES ({value});"
        ))
        .expect("populate SQLite fixture");
    connection.close().expect("close SQLite fixture");
}

#[cfg(windows)]
#[test]
fn sqlite_refuses_a_trailing_dot_directory_that_aliases_a_sibling() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let sibling = root.join("special");
    std::fs::create_dir(&sibling).unwrap();
    write_value_sqlite(&sibling.join("app.db"), 999);
    let dotted = std::path::PathBuf::from(format!(r"{}\special.", root.display()));
    std::fs::create_dir(&dotted).unwrap();
    let source = dotted.join("app.db");
    let staged = root.join("staged.db");
    write_value_sqlite(&staged, 111);
    std::fs::copy(&staged, &source).unwrap();
    let source_bytes = std::fs::read(&source).unwrap();
    let sibling_bytes = std::fs::read(sibling.join("app.db")).unwrap();
    assert_ne!(source_bytes, sibling_bytes);

    for error in [
        iqleb_core::inspect(&source, None).expect_err("inspect must not read the sibling"),
        iqleb_core::sheet_names(&source).expect_err("discovery must not read the sibling"),
    ] {
        assert_eq!(error.kind(), "read-failed");
    }

    let output = root.join("preserved.jsonl");
    std::fs::write(&output, b"existing output").unwrap();
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };
    let error = convert(&source, &output, &options, |_| {})
        .expect_err("conversion must not read the sibling");
    assert_eq!(error.kind(), "read-failed");
    assert_eq!(std::fs::read(&output).unwrap(), b"existing output");
    assert_eq!(std::fs::read(&source).unwrap(), source_bytes);
    assert_eq!(
        std::fs::read(sibling.join("app.db")).unwrap(),
        sibling_bytes
    );
}
