use std::path::Path;

use crate::commands::image_thumbnail;
use crate::commands::inspect::inspect_recorded;
use crate::error::AppError;
use crate::known_inputs::KnownInputs;

use super::ensure_single_input;

fn folder(parent: &Path, name: &str) -> std::path::PathBuf {
    let path = parent.join(name);
    std::fs::create_dir(&path).expect("create folder");
    path
}

pub(crate) fn assert_folder_refusal(error: &AppError, path: &Path) {
    assert_eq!(error.kind, "input-is-folder");
    assert_eq!(error.fields["path"], path.display().to_string());
    assert!(error.message.contains("folder"), "{}", error.message);
    assert!(!error.message.contains("os error"), "{}", error.message);
}

#[test]
fn a_folder_named_like_a_file_is_refused_as_a_folder() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = folder(dir.path(), "x.parquet");

    assert_folder_refusal(&ensure_single_input(&path).expect_err("folder"), &path);
}

#[test]
fn inspecting_a_folder_named_like_a_file_is_refused_as_a_folder() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = folder(dir.path(), "x.parquet");
    let error = inspect_recorded(&KnownInputs::default(), &path, None, &Default::default())
        .map(drop)
        .expect_err("folder");

    assert_folder_refusal(&error, &path);
}

#[test]
fn a_thumbnail_of_a_folder_named_like_an_image_is_refused_as_a_folder() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = folder(dir.path(), "x.png");
    let error = tauri::async_runtime::block_on(image_thumbnail(path.display().to_string(), None))
        .map(drop)
        .expect_err("folder");

    assert_folder_refusal(&error, &path);
}

#[cfg(unix)]
#[test]
fn a_link_to_a_folder_is_refused_like_the_folder() {
    let dir = tempfile::tempdir().expect("temp dir");
    let target = folder(dir.path(), "x.parquet");
    let link = dir.path().join("link.parquet");
    std::os::unix::fs::symlink(&target, &link).expect("symlink");

    assert_folder_refusal(&ensure_single_input(&link).expect_err("link"), &link);
}

#[test]
fn files_and_links_to_files_are_still_accepted() {
    let dir = tempfile::tempdir().expect("temp dir");
    let file = dir.path().join("ok.csv");
    std::fs::write(&file, "a\n1\n").expect("write input");

    ensure_single_input(&file).expect("file");
    #[cfg(unix)]
    {
        let link = dir.path().join("link.csv");
        std::os::unix::fs::symlink(&file, &link).expect("symlink");
        ensure_single_input(&link).expect("link");
    }
}

#[test]
fn a_missing_path_is_left_to_the_engine() {
    let dir = tempfile::tempdir().expect("temp dir");

    ensure_single_input(&dir.path().join("missing.csv")).expect("missing");
}
