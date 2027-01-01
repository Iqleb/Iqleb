use std::ffi::OsString;

use super::*;

fn args(values: &[&str]) -> Vec<OsString> {
    values.iter().map(OsString::from).collect()
}

fn text(path: &Path) -> String {
    path.to_str().unwrap().to_owned()
}

fn csv_in(dir: &tempfile::TempDir) -> String {
    let file = dir.path().join("data.csv");
    std::fs::write(&file, "a\n1\n").unwrap();
    text(&file)
}

#[test]
fn existing_files_and_folders_are_kept_in_order() {
    let dir = tempfile::tempdir().unwrap();
    let file = csv_in(&dir);
    let folder = dir.path().join("batch");
    std::fs::create_dir(&folder).unwrap();
    let folder = text(&folder);

    assert_eq!(
        launch_paths(args(&[&folder, &file])),
        [folder.clone(), file.clone()]
    );
}

#[test]
fn missing_paths_and_flags_are_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let file = csv_in(&dir);
    let missing = text(&dir.path().join("gone.csv"));

    assert_eq!(
        launch_paths(args(&["--flag", &missing, "-x", &file])),
        std::slice::from_ref(&file)
    );
    assert!(launch_paths(args(&[])).is_empty());
}

#[test]
fn an_existing_path_that_starts_with_a_dash_is_dropped() {
    let file = tempfile::Builder::new()
        .prefix("-iqleb-launch")
        .tempfile_in(".")
        .unwrap();
    let name = file.path().file_name().unwrap().to_str().unwrap();
    assert!(name.starts_with('-') && Path::new(name).exists());

    assert!(launch_paths(args(&[name])).is_empty());
}

#[test]
fn a_shell_verb_launch_has_no_paths() {
    let dir = tempfile::tempdir().unwrap();
    let file = csv_in(&dir);

    for verb in [
        "register-context-menu",
        "unregister-context-menu",
        "add-to-path",
        "remove-from-path",
        CONVERT_SILENT_VERB,
        OPEN_IN_EXCEL_VERB,
    ] {
        assert!(launch_paths(args(&[verb, &file])).is_empty(), "{verb}");
    }
    assert_eq!(
        launch_paths(args(&[&file, "register-context-menu"])),
        std::slice::from_ref(&file)
    );
}

#[test]
fn a_relative_path_is_made_absolute() {
    let relative = "Cargo.toml";
    assert!(Path::new(relative).exists());
    let paths = launch_paths(args(&[relative]));
    assert_eq!(paths.len(), 1);
    assert!(Path::new(&paths[0]).is_absolute());
    assert!(paths[0].ends_with(relative));
}

#[cfg(unix)]
#[test]
fn a_non_unicode_argument_is_dropped() {
    use std::os::unix::ffi::OsStringExt;
    assert!(launch_paths([OsString::from_vec(vec![0x66, 0xff])]).is_empty());
}

#[test]
fn opened_file_urls_become_paths_and_the_rest_are_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("r\u{e9}sum\u{e9} 2025 #1.csv");
    std::fs::write(&file, "a\n1\n").unwrap();
    let urls = [
        tauri::Url::from_file_path(&file).unwrap(),
        tauri::Url::from_file_path(dir.path().join("gone.csv")).unwrap(),
        tauri::Url::parse("mailto:nobody").unwrap(),
    ];

    assert_eq!(opened_paths(&urls), [text(&file)]);
}

#[test]
fn an_opened_package_folder_has_no_trailing_separator() {
    let dir = tempfile::tempdir().unwrap();
    let package = dir.path().join("notes.rtfd");
    std::fs::create_dir(&package).unwrap();
    let url = tauri::Url::from_directory_path(&package).unwrap();

    assert_eq!(opened_paths(&[url]), [text(&package)]);
}

#[test]
fn files_opened_while_running_are_handed_out_once() {
    let paths = LaunchPaths::default();
    paths.add(vec!["a.csv".to_owned()]);
    paths.add(vec!["b.csv".to_owned()]);

    assert_eq!(paths.take(), ["a.csv", "b.csv"]);
    assert!(paths.take().is_empty());
}

#[test]
fn the_paths_are_handed_out_once() {
    let dir = tempfile::tempdir().unwrap();
    let file = csv_in(&dir);

    let paths = LaunchPaths::from_args(args(&[&file]));
    assert_eq!(paths.take(), std::slice::from_ref(&file));
    assert!(paths.take().is_empty());
}
