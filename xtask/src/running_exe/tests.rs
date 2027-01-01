use super::*;

fn relinks(line: &str) -> bool {
    let args: Vec<String> = line.split_whitespace().map(String::from).collect();
    relinks_itself(&args)
}

#[test]
fn merge_check_moves_the_running_executable_aside_because_its_generator_steps_relink_xtask() {
    assert!(relinks("merge-check origin/main"));
    assert!(relinks("preflight --profile fast"));
    assert!(!relinks("deny"));
    assert!(!relinks(""));
}

#[test]
fn a_help_request_leaves_the_running_executable_in_place() {
    assert!(!relinks("preflight --help"));
    assert!(!relinks("preflight --profile fast -h"));
}

#[test]
fn test_moves_the_running_executable_aside_because_workspace_tests_relink_xtask() {
    assert!(relinks("test"));
    assert!(relinks("test-map run"));
}

#[test]
fn only_an_executable_inside_the_checkout_or_its_target_directory_can_be_relinked() {
    let tmp = tempfile::tempdir().unwrap();
    let checkout = tmp.path().join("checkout");
    let target = tmp.path().join("target");
    let elsewhere = tmp.path().join("elsewhere");
    for dir in [&checkout.join("target/debug"), &target, &elsewhere] {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("xtask.exe"), b"").unwrap();
    }
    let inside = checkout.join("target/debug/xtask.exe");
    let custom = target.join("xtask.exe");
    let outside = elsewhere.join("xtask.exe");

    assert!(can_be_relinked(&inside, Some(&checkout), None));
    assert!(can_be_relinked(&custom, Some(&checkout), Some(&target)));
    assert!(!can_be_relinked(&custom, Some(&checkout), None));
    assert!(!can_be_relinked(&outside, Some(&checkout), Some(&target)));
    assert!(can_be_relinked(&outside, None, None));
    assert!(can_be_relinked(
        &outside,
        Some(&tmp.path().join("missing")),
        None
    ));
    assert!(can_be_relinked(
        &tmp.path().join("missing.exe"),
        Some(&checkout),
        None
    ));
}

#[test]
fn a_target_directory_that_does_not_exist_yet_cannot_be_relinked() {
    let tmp = tempfile::tempdir().unwrap();
    let checkout = tmp.path().join("checkout");
    let outside = tmp.path().join("xtask.exe");
    std::fs::create_dir(&checkout).unwrap();
    std::fs::write(&outside, b"").unwrap();

    assert!(!can_be_relinked(
        &outside,
        Some(&checkout),
        Some(&checkout.join("target"))
    ));
}

#[test]
fn a_target_directory_set_only_in_a_cargo_configuration_outside_the_checkout_counts() {
    let tmp = tempfile::tempdir().unwrap();
    let checkout = tmp.path().join("checkout");
    let outside = tmp.path().join("outside-target");
    std::fs::create_dir_all(checkout.join("src")).unwrap();
    std::fs::create_dir_all(checkout.join(".cargo")).unwrap();
    std::fs::create_dir_all(outside.join("debug")).unwrap();
    std::fs::write(
        checkout.join("Cargo.toml"),
        "[package]\nname = \"probe\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[workspace]\n",
    )
    .unwrap();
    std::fs::write(checkout.join("src/lib.rs"), "").unwrap();
    let setting = outside.to_string_lossy().replace('\\', "/");
    std::fs::write(
        checkout.join(".cargo/config.toml"),
        format!("[build]\ntarget-dir = \"{setting}\"\n"),
    )
    .unwrap();
    let exe = outside.join("debug/xtask.exe");
    std::fs::write(&exe, b"").unwrap();
    let mut metadata = metadata_command(&checkout);
    metadata.env_remove("CARGO_TARGET_DIR");

    let target = target_directory(metadata);

    assert_eq!(
        target.as_deref().map(|dir| dir.canonicalize().unwrap()),
        Some(outside.canonicalize().unwrap())
    );
    assert!(can_be_relinked(&exe, Some(&checkout), target.as_deref()));
}

#[cfg(windows)]
#[test]
fn a_running_executable_is_moved_aside_and_leaves_a_deletable_copy() {
    let tmp = tempfile::tempdir().unwrap();
    let shell = std::env::var_os("ComSpec").unwrap();
    let exe = tmp.path().join("cmd.exe");
    std::fs::copy(shell, &exe).unwrap();
    let mut child = std::process::Command::new(&exe)
        .args(["/c", "ping -n 30 127.0.0.1 >nul"])
        .spawn()
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(500));

    std::fs::remove_file(&exe).expect_err("a running executable cannot be deleted");
    let aside = rename_aside(&exe).unwrap();
    std::fs::remove_file(&exe).expect("the copy left at the path is not running");
    std::fs::write(&exe, b"rebuilt").unwrap();

    assert!(aside.is_file());
    assert_eq!(std::fs::read(&exe).unwrap(), b"rebuilt");
    child.kill().unwrap();
    child.wait().unwrap();
    remove_stale(&exe);
    assert!(!aside.exists());
}
