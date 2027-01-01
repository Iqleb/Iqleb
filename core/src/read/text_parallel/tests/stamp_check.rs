use super::support::*;
use super::*;

fn stamped_file() -> (tempfile::TempDir, PathBuf, FileStamp) {
    let (dir, path) = write_temp(b"id,pad\n1,xxxxxxxxxxxxxxxxxxxx\n");
    let stamp = FileStamp::of(&path).unwrap();
    (dir, path, stamp)
}

fn set_modified(path: &Path, time: std::time::SystemTime) {
    std::fs::OpenOptions::new()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(time)
        .unwrap();
}

fn assert_refused(path: &Path, stamp: &FileStamp) {
    let message = ensure_unchanged(path, stamp).unwrap_err().to_string();
    assert!(message.contains("input.csv"), "{message}");
    assert!(
        message.contains("changed while it was being read"),
        "{message}"
    );
}

#[test]
fn an_untouched_file_passes_the_stamp_check() {
    let (_dir, path, stamp) = stamped_file();
    assert!(ensure_unchanged(&path, &stamp).is_ok());
}

#[test]
fn a_changed_length_alone_is_refused() {
    let (_dir, path, stamp) = stamped_file();
    let modified = std::fs::metadata(&path).unwrap().modified().unwrap();
    std::fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .unwrap()
        .write_all(b"1,appended\n")
        .unwrap();
    set_modified(&path, modified);
    assert_refused(&path, &stamp);
}

#[test]
fn a_changed_modification_time_alone_is_refused() {
    let (_dir, path, stamp) = stamped_file();
    let modified = std::fs::metadata(&path).unwrap().modified().unwrap();
    set_modified(&path, modified + std::time::Duration::from_secs(60));
    assert_refused(&path, &stamp);
}

#[test]
fn a_replacement_with_the_same_length_and_time_is_refused_by_its_identity() {
    let (dir, path, stamp) = stamped_file();
    let modified = std::fs::metadata(&path).unwrap().modified().unwrap();
    let replacement = dir.path().join("replacement.csv");
    std::fs::copy(&path, &replacement).unwrap();
    set_modified(&replacement, modified);
    std::fs::rename(&replacement, &path).unwrap();
    let now = FileStamp::of(&path).unwrap();
    assert!(now.len == stamp.len && now.modified == stamp.modified);
    assert_refused(&path, &stamp);
}
