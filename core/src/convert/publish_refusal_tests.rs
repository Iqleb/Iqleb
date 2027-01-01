use super::*;
use std::io::Error;
#[cfg(not(unix))]
use std::io::ErrorKind;

fn permission_denied() -> Error {
    #[cfg(unix)]
    {
        Error::from_raw_os_error(1)
    }
    #[cfg(not(unix))]
    {
        Error::from(ErrorKind::PermissionDenied)
    }
}

fn existing_file() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("out.json");
    std::fs::write(&path, "old").unwrap();
    (dir, path)
}

#[test]
fn a_refused_replace_of_an_existing_file_names_cause_and_remedy() {
    let (_dir, path) = existing_file();
    let error = publish_failure(&path, OnExisting::Replace, permission_denied());
    let text = error.to_string();
    assert_eq!(error.kind(), "write-failed", "{text}");
    assert!(
        text.contains("The existing file can't be replaced"),
        "{text}"
    );
    assert!(
        text.contains("Choose another output name or folder (-o or --output-dir on the command line), or remove the file"),
        "{text}"
    );
    assert!(!text.contains("Choose another output directory"), "{text}");
}

#[test]
fn a_refusal_for_anything_else_keeps_the_bare_reason() {
    let (dir, path) = existing_file();
    let missing = dir.path().join("missing.json");
    let folder = dir.path().join("folder.json");
    std::fs::create_dir(&folder).unwrap();
    let cases = [
        (path.clone(), OnExisting::Preserve, permission_denied()),
        (missing, OnExisting::Replace, permission_denied()),
        (folder, OnExisting::Replace, permission_denied()),
        (path, OnExisting::Replace, Error::from_raw_os_error(28)),
    ];
    for (output, on_existing, cause) in cases {
        let error = publish_failure(&output, on_existing, cause);
        let text = error.to_string();
        assert_eq!(error.kind(), "write-failed", "{text}");
        assert!(!text.contains("can't be replaced"), "{text}");
    }
}
