use std::fs;

use crate::fuzz_smoke::run::select_targets;

fn fuzz_dir(names: &[&str]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let targets = dir.path().join("fuzz_targets");
    fs::create_dir_all(&targets).unwrap();
    for name in names {
        fs::write(targets.join(format!("{name}.rs")), b"").unwrap();
    }
    fs::write(targets.join("notes.txt"), b"").unwrap();
    dir
}

#[test]
fn no_request_runs_every_target_in_name_order() {
    let dir = fuzz_dir(&["zeta", "alpha"]);
    assert_eq!(select_targets(dir.path(), &[]).unwrap(), ["alpha", "zeta"]);
}

#[test]
fn a_request_keeps_its_order() {
    let dir = fuzz_dir(&["zeta", "alpha"]);
    let wanted = ["zeta".to_string(), "alpha".to_string()];
    assert_eq!(select_targets(dir.path(), &wanted).unwrap(), wanted);
}

#[test]
fn an_unknown_target_lists_the_available_ones() {
    let dir = fuzz_dir(&["alpha"]);
    let error = select_targets(dir.path(), &["nope".to_string()]).unwrap_err();
    assert!(
        error.contains("\"nope\"") && error.contains("alpha"),
        "{error}"
    );
}

#[test]
fn a_missing_directory_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    assert!(select_targets(dir.path(), &[]).is_err());
}
