#![cfg(target_os = "linux")]

use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Output};

use serde_json::Value;

use crate::addon_conversion::{copying, Home};
use crate::common::stderr_of;
use crate::offline_socket_guard::strace_is_missing;

const NOBODY: u32 = 65_534;

fn without_landlock(home: &Home, args: &[&str]) -> Output {
    let iqleb = home.command(args);
    let mut traced = Command::new("strace");
    traced
        .args(["-f", "-qq", "-o", "/dev/null"])
        .args(["-e", "trace=landlock_create_ruleset"])
        .args(["-e", "inject=landlock_create_ruleset:error=ENOSYS"])
        .arg(iqleb.get_program())
        .args(iqleb.get_args())
        .current_dir(iqleb.get_current_dir().unwrap());
    for (key, value) in iqleb.get_envs() {
        match value {
            Some(value) => traced.env(key, value),
            None => traced.env_remove(key),
        };
    }
    traced.output().unwrap()
}

fn allow(path: &Path, mode: u32) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn a_dry_run_and_a_run_refuse_when_the_system_has_no_sandbox() {
    let home = Home::new(&copying());
    if strace_is_missing(&home.at("."), "add-ons without a sandbox") {
        return;
    }
    for more in [&["--json"][..], &["--json", "--dry-run"]] {
        let args = [&["convert", "photo.heic"], more].concat();
        let output = without_landlock(&home, &args);
        assert_eq!(output.status.code(), Some(1), "{}", stderr_of(&output));
        let summary: Value = serde_json::from_slice(&output.stdout).unwrap();
        let said = summary.to_string();
        assert!(said.contains("add-ons need Linux 6.2 or later"), "{said}");
        assert!(!home.at("photo.png").exists());
    }
}

#[test]
fn a_data_folder_that_cannot_be_reached_counts_as_off() {
    let home = Home::new(&copying());
    let program = home.at("iqleb-copy");
    let copied = Command::new("cp")
        .arg(home.command(&[]).get_program())
        .arg(&program)
        .status()
        .unwrap();
    assert!(copied.success());
    allow(&home.at("."), 0o777);
    allow(&program, 0o755);
    allow(&home.at("data"), 0o000);
    let run = |input: &str| {
        let mut command = Command::new(&program);
        command
            .current_dir(home.at("."))
            .env("XDG_DATA_HOME", home.at("data"))
            .args(["convert", input, "--to", "png", "--output-dir", "."]);
        if std::fs::metadata(&program).unwrap().uid() == 0 {
            command.uid(NOBODY).gid(NOBODY);
        }
        command.output().unwrap()
    };
    std::fs::remove_file(home.at("good.png")).unwrap();
    let built_in = run("good.ppm");
    let needs_addon = run("photo.heic");
    allow(&home.at("data"), 0o700);
    assert!(built_in.status.success(), "{}", stderr_of(&built_in));
    assert_eq!(needs_addon.status.code(), Some(1));
    let said = stderr_of(&needs_addon);
    assert!(said.contains("see 'iqleb addons'"), "{said}");
}
