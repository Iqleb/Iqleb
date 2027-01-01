use crate::archive_routes::json;
use crate::common::core_fixture;

fn fixture(name: &str) -> std::path::PathBuf {
    core_fixture("archives/sevenz").join(name)
}

#[test]
fn a_seven_zip_repacks_to_zip_and_back_with_a_level() {
    let dir = tempfile::tempdir().unwrap();
    let zip = dir.path().join("out.zip");
    let (ok, value) = json(
        &["convert", "--to", "zip", "-o", zip.to_str().unwrap()],
        &fixture("solid.7z"),
    );
    assert!(ok, "{value}");
    let seven = dir.path().join("again.7z");
    let (ok, value) = json(
        &[
            "convert",
            "--to",
            "7z",
            "--archive-level",
            "3",
            "-o",
            seven.to_str().unwrap(),
        ],
        &zip,
    );
    assert!(ok, "{value}");
    let (ok, value) = json(&["inspect"], &seven);
    assert!(ok, "{value}");
    assert_eq!(value["format"], "sevenz");
    assert_eq!(value["archive"]["format"], "7z");
    assert_eq!(value["archive"]["methods"][0], "lzma2");
}

fn assert_refused(name: &str, to: &str, refusal: &str) {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join(format!("o.{to}"));
    let (ok, value) = json(
        &["convert", "--to", to, "-o", output.to_str().unwrap()],
        &fixture(name),
    );
    assert!(!ok);
    assert_eq!(value["results"][0]["errorFields"]["refusal"], refusal);
}

#[test]
fn an_encrypted_seven_zip_is_refused_by_kind() {
    assert_refused("encrypted-headers.7z", "zip", "archive-encrypted-headers");
}

#[test]
fn a_seven_zip_to_seven_zip_needs_a_level() {
    assert_refused("solid.7z", "7z", "archive-same-format");
}
