use super::super::pe_imports_step::{files, host_skip, run_with, BUILD_ARGS, STEP};
use super::*;
use std::path::Path;

#[test]
fn the_step_is_in_the_full_profile() {
    assert!(Profile::Full.steps().contains(&STEP));
}

#[test]
fn the_step_runs_on_a_windows_host_and_skips_elsewhere_with_its_reason() {
    assert_eq!(host_skip(true), None);
    assert!(host_skip(false).unwrap().starts_with("Windows host only"));
}

#[test]
fn the_step_builds_and_checks_the_cli_and_the_shell_extension() {
    assert_eq!(
        BUILD_ARGS,
        [
            "build",
            "--locked",
            "-p",
            "iqleb-cli",
            "-p",
            "iqleb-shell-ext"
        ]
    );
    let target = Path::new("t");
    assert_eq!(
        files(target),
        [
            target.join("debug").join("iqleb.exe").display().to_string(),
            target
                .join("debug")
                .join("iqleb_shell_ext.dll")
                .display()
                .to_string(),
        ]
    );
}

#[test]
fn the_step_builds_before_it_reads_the_import_tables() {
    let empty = tempfile::tempdir().unwrap();
    let mut output = String::new();
    let error = run_with(empty.path(), None, |root, args| {
        run_captured(&mut output, root, "cargo", args)
    })
    .unwrap_err();
    assert!(
        error.starts_with("`cargo build --locked -p iqleb-cli -p iqleb-shell-ext`"),
        "{error}"
    );
    assert!(output.contains("could not find `Cargo.toml`"), "{output}");
}
