use super::*;

pub(super) fn write_files(root: &Path, names: &[&str]) {
    for name in names {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        std::fs::write(path, b"").expect("write");
    }
}

fn assert_expands_to(root: &Path, pattern: &str, expected: &[&str]) {
    let found: Vec<PathBuf> = expand_inputs(vec![root.join(pattern)])
        .unwrap_or_else(|error| panic!("{pattern}: {error}"))
        .into_iter()
        .map(|path| path.strip_prefix(root).expect("inside").to_path_buf())
        .collect();
    let expected: Vec<PathBuf> = expected.iter().map(PathBuf::from).collect();
    assert_eq!(found, expected, "{pattern}");
}

#[test]
fn expand_inputs_preserves_order_and_dedups_literal_paths() {
    let result = expand_inputs(vec!["a.csv".into(), "b.csv".into(), "a.csv".into()])
        .expect("literal paths need no filesystem access");
    assert_eq!(result, vec![PathBuf::from("a.csv"), PathBuf::from("b.csv")]);
}

#[test]
fn expand_inputs_expands_glob_patterns() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_files(dir.path(), &["x1.csv", "x2.csv", "y.json"]);
    assert_expands_to(dir.path(), "*.csv", &["x1.csv", "x2.csv"]);
}

fn dot_name_fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    write_files(
        dir.path(),
        &[
            "data.csv",
            "._data.csv",
            ".hidden.csv",
            "sub/.git/x.csv",
            "sub/x/y.csv",
        ],
    );
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::ffi::OsStrExt;
        let name = std::ffi::OsStr::from_bytes(b"bad\xff.csv");
        std::fs::write(dir.path().join(name), b"").expect("write");
    }
    dir
}

#[test]
fn expand_inputs_wildcards_skip_names_that_start_with_a_dot() {
    let dir = dot_name_fixture();
    for (pattern, expected) in [
        ("*.csv", &["data.csv"][..]),
        ("./*.csv", &["data.csv"][..]),
        (".*.csv", &["._data.csv", ".hidden.csv"]),
        ("sub/**/*.csv", &["sub/x/y.csv"]),
        ("sub/.git/*.csv", &["sub/.git/x.csv"]),
    ] {
        assert_expands_to(dir.path(), pattern, expected);
    }
}

#[test]
fn expand_inputs_wildcards_never_match_the_parent_folder() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_files(
        dir.path(),
        &["parent.csv", "child/data.csv", "child/.cache/c.csv"],
    );
    for (pattern, expected) in [
        ("child/.*/*.csv", ["child/.cache/c.csv"]),
        ("child/.?????/*.csv", ["child/.cache/c.csv"]),
        ("child/../*.csv", ["child/../parent.csv"]),
        ("child/.cache/../*.csv", ["child/.cache/../data.csv"]),
    ] {
        assert_expands_to(dir.path(), pattern, &expected);
    }
}

#[test]
fn expand_inputs_match_letter_case_as_the_platform_shell_does() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_files(dir.path(), &["a.csv", "B.CSV", "c.Csv", "up/DATA.CSV"]);
    let every_case = vec!["B.CSV", "a.csv", "c.Csv"];
    for (pattern, windows, elsewhere) in [
        ("*.csv", every_case.clone(), vec!["a.csv"]),
        ("*.CSV", every_case, vec!["B.CSV"]),
        ("up/*.csv", vec!["up/DATA.CSV"], vec![]),
    ] {
        let mut found: Vec<String> = expand_inputs(vec![dir.path().join(pattern)])
            .unwrap_or_default()
            .iter()
            .map(|path| named_components(path.strip_prefix(dir.path()).expect("inside")))
            .collect();
        found.sort();
        let expected = if cfg!(windows) { windows } else { elsewhere };
        assert_eq!(found, expected, "{pattern}");
    }
}

#[test]
fn expand_inputs_errors_when_nothing_matches() {
    let dir = tempfile::tempdir().expect("tempdir");
    let pattern = dir.path().join("*.doesnotexist");
    let error = expand_inputs(vec![pattern]).expect_err("no files match");
    assert!(error.contains("No files match"));
}

#[cfg(unix)]
#[test]
fn expand_inputs_keeps_a_symlink_and_its_target_in_either_order() {
    let dir = tempfile::tempdir().expect("tempdir");
    let real = dir.path().join("real.csv");
    std::fs::write(&real, b"").expect("write");
    let link = dir.path().join("link.csv");
    std::os::unix::fs::symlink(&real, &link).expect("symlink");

    let forward = expand_inputs(vec![real.clone(), link.clone()]).expect("expands");
    assert_eq!(forward, vec![real.clone(), link.clone()]);
    let reverse = expand_inputs(vec![link.clone(), real.clone()]).expect("expands");
    assert_eq!(reverse, vec![link.clone(), real]);
    let repeated = expand_inputs(vec![link.clone(), link.clone()]).expect("expands");
    assert_eq!(repeated, vec![link]);
}
