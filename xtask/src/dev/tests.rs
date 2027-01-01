use super::*;

const DESKTOP_RUN: [&str; 7] = [
    "run",
    "-p",
    "iqleb",
    "--bin",
    "iqleb-app",
    "--features",
    "iqleb/custom-protocol",
];

#[test]
fn usage_defines_subcommands() {
    assert!(USAGE.contains("run <cli|desktop|explorer|all>"));
    assert!(USAGE.contains("build-all"));
    assert!(USAGE.contains("clean"));
}

#[test]
fn run_rejects_unknown_subcommand() {
    let err = run(&["invalid".to_string()]).unwrap_err();
    assert!(err.contains("unknown run subcommand 'invalid'"));
}

#[test]
fn run_help_succeeds() {
    assert!(run(&["--help".to_string()]).is_ok());
    assert!(run(&["-h".to_string()]).is_ok());
    assert!(run(&["help".to_string()]).is_ok());
    assert!(run(&[]).is_ok());
}

#[test]
fn safe_remove_dir_removes_readonly_nested_files() {
    let tmp = tempfile::tempdir().unwrap();
    let target = tmp.path().join("test_clean_dir");
    let nested = target.join("nested");
    std::fs::create_dir_all(&nested).unwrap();

    let file_path = nested.join("locked.txt");
    std::fs::write(&file_path, b"test").unwrap();
    let mut perms = std::fs::metadata(&file_path).unwrap().permissions();
    perms.set_readonly(true);
    std::fs::set_permissions(&file_path, perms).unwrap();

    assert!(file_path.exists());
    assert!(safe_remove_dir(&target).is_ok());
    assert!(!target.exists());
}

#[test]
fn desktop_run_loads_the_built_frontend_not_the_dev_server() {
    assert_eq!(desktop_cargo_args(false, &[]), DESKTOP_RUN);
    assert_eq!(
        desktop_cargo_args(true, &["a.csv"]),
        [&DESKTOP_RUN[..], &["--release", "--", "a.csv"]].concat(),
    );
}

#[test]
fn all_products_build_the_desktop_app_with_the_built_frontend() {
    for release in [false, true] {
        let args = all_cargo_args(release);
        assert!(args
            .windows(2)
            .any(|pair| pair == ["--features", "iqleb/custom-protocol"]));
        assert_eq!(args.contains(&"--release"), release);
    }
}
