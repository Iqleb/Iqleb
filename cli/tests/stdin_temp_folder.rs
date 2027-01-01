use crate::common::{run_with_stdin_env, stderr_of, stdout_of};
use crate::temp_folder_text::{cause, reported};
use std::path::Path;

const CSV: &str = "a\n1\n";
const ARGS: &[&str] = &["convert", "-", "--from", "csv", "--to", "json", "-o", "-"];

fn refusal(temp: &Path) -> (std::process::Output, String) {
    let temp = temp.to_str().expect("utf-8 path");
    let out = run_with_stdin_env(
        ARGS,
        &[("TMPDIR", temp), ("TMP", temp), ("TEMP", temp)],
        CSV,
    );
    let text = format!("{}{}", stderr_of(&out), stdout_of(&out));
    (out, text)
}

fn assert_names_folder_cause_and_remedy(temp: &Path) {
    let cause = cause(temp);
    let (out, text) = refusal(temp);
    assert_eq!(out.status.code(), Some(1), "{text}");
    assert!(
        text.contains(&format!("temporary directory {}:", reported(temp))),
        "{text}"
    );
    assert!(text.contains("standard input"), "{text}");
    assert!(text.contains(&cause), "{text}");
    assert!(text.contains("TMPDIR"), "{text}");
    assert!(text.contains("as a path"), "{text}");
    assert!(
        !text.contains("could not create a temporary file"),
        "{text}"
    );
}

#[test]
fn a_missing_temp_folder_is_named() {
    let dir = tempfile::tempdir().unwrap();
    assert_names_folder_cause_and_remedy(&dir.path().join("missing"));
}

#[test]
fn a_temp_folder_that_is_a_file_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("plain.txt");
    std::fs::write(&file, "x").unwrap();
    assert_names_folder_cause_and_remedy(&file);
}

#[cfg(unix)]
#[test]
fn a_read_only_temp_folder_is_named() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let locked = dir.path().join("locked");
    std::fs::create_dir(&locked).unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).unwrap();
    if std::fs::write(locked.join("probe"), "x").is_ok() {
        return;
    }
    assert_names_folder_cause_and_remedy(&locked);
}

#[test]
fn a_usable_temp_folder_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    let (out, text) = refusal(dir.path());
    assert!(out.status.success(), "{text}");
    assert!(stdout_of(&out).contains("\"a\""), "{text}");
}
