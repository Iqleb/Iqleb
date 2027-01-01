use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use crate::common::write_executable;

fn wrapper_in(dir: &Path) -> PathBuf {
    let wrapper = dir
        .join("iqleb-rustc-wrapper")
        .with_extension(std::env::consts::EXE_EXTENSION);
    write_executable(
        &wrapper,
        std::fs::read(env!("CARGO_BIN_EXE_xtask")).unwrap(),
    );
    wrapper
}

const TEXT_FILE_BUSY: i32 = 26;
const START_ATTEMPTS: u32 = 50;

fn run(command: &mut Command) -> Output {
    command.stdin(Stdio::null());
    for _ in 1..START_ATTEMPTS {
        match command.output() {
            Err(error) if error.raw_os_error() == Some(TEXT_FILE_BUSY) => {
                std::thread::sleep(std::time::Duration::from_millis(10))
            }
            result => return result.expect("run"),
        }
    }
    command.output().expect("run")
}

fn cargo_build(workspace: &Path, target: &Path, wrapper: Option<&Path>) -> Command {
    let mut cargo = Command::new("cargo");
    cargo
        .current_dir(workspace)
        .args(["build", "--offline"])
        .env("CARGO_TARGET_DIR", target)
        .env_remove("CARGO_BUILD_BUILD_DIR")
        .env_remove("RUSTC_WORKSPACE_WRAPPER");
    if let Some(wrapper) = wrapper {
        cargo.env("RUSTC_WORKSPACE_WRAPPER", wrapper);
    }
    cargo
}

fn library_names(workspace: &Path, target: &Path, wrapper: Option<&Path>) -> Vec<String> {
    let mut cargo = cargo_build(workspace, target, wrapper);
    let output = run(&mut cargo);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let mut names = Vec::new();
    let deps = target.join("debug/deps");
    if deps.is_dir() {
        for entry in std::fs::read_dir(&deps).unwrap() {
            let name = entry.unwrap().file_name().to_string_lossy().into_owned();
            if name.ends_with(".rlib") {
                names.push(name);
            }
        }
    } else {
        for package in std::fs::read_dir(target.join("debug/build")).unwrap() {
            for build in std::fs::read_dir(package.unwrap().path()).unwrap() {
                let out = build.unwrap().path().join("out");
                if !out.is_dir() {
                    continue;
                }
                for entry in std::fs::read_dir(out).unwrap() {
                    let name = entry.unwrap().file_name().to_string_lossy().into_owned();
                    if name.ends_with(".rlib") {
                        names.push(name);
                    }
                }
            }
        }
    }
    names.sort();
    names
}

#[test]
fn a_copy_named_as_the_wrapper_runs_its_arguments_and_exits_with_their_status() {
    let dir = tempfile::tempdir().unwrap();
    let wrapper = wrapper_in(dir.path());
    let xtask = env!("CARGO_BIN_EXE_xtask");

    let help = run(Command::new(&wrapper).args([xtask, "--help"]));
    assert_eq!(help.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&help.stdout).contains("usage: cargo xtask"));

    let unknown = run(Command::new(&wrapper).args([xtask, "no-such-command"]));
    assert_eq!(unknown.status.code(), Some(1));

    let missing = run(Command::new(&wrapper).arg(dir.path().join("absent")));
    assert_eq!(missing.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&missing.stderr).starts_with("iqleb-rustc-wrapper: "));

    let bare = run(&mut Command::new(&wrapper));
    assert_eq!(bare.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&bare.stderr).trim(),
        "iqleb-rustc-wrapper: no program to run"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn a_copy_still_open_for_writing_runs_once_the_writer_closes() {
    let dir = tempfile::tempdir().unwrap();
    let wrapper = wrapper_in(dir.path());
    let writer = std::fs::OpenOptions::new()
        .write(true)
        .open(&wrapper)
        .unwrap();
    let closer = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(100));
        drop(writer);
    });
    let help = run(Command::new(&wrapper).args([env!("CARGO_BIN_EXE_xtask"), "--help"]));
    closer.join().unwrap();
    assert_eq!(help.status.code(), Some(0));
}

#[test]
fn a_workspace_built_under_the_wrapper_keeps_its_artifacts_apart_in_a_shared_target() {
    let dir = tempfile::tempdir().unwrap();
    let wrapper = wrapper_in(dir.path());
    let workspace = dir.path().join("workspace");
    let target = dir.path().join("target");
    std::fs::create_dir_all(workspace.join("member/src")).unwrap();
    std::fs::write(
        workspace.join("Cargo.toml"),
        "[workspace]\nmembers = [\"member\"]\nresolver = \"2\"\n",
    )
    .unwrap();
    std::fs::write(
        workspace.join("member/Cargo.toml"),
        "[package]\nname = \"member\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    std::fs::write(
        workspace.join("member/src/lib.rs"),
        "pub fn one() -> u8 {\n    1\n}\n",
    )
    .unwrap();

    let checkout = library_names(&workspace, &target, None);
    assert_eq!(checkout.len(), 1, "{checkout:?}");
    let both = library_names(&workspace, &target, Some(&wrapper));
    assert_eq!(both.len(), 2, "{both:?}");
    assert!(both.contains(&checkout[0]), "{both:?}");
    assert_eq!(library_names(&workspace, &target, None), both);
}

#[test]
fn cargo_build_clears_inherited_cargo_build_build_dir() {
    let command = cargo_build(Path::new("workspace"), Path::new("target"), None);
    assert!(command
        .get_envs()
        .any(|(key, value)| key == "CARGO_BUILD_BUILD_DIR" && value.is_none()));
}
