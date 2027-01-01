use std::ffi::OsStr;

use super::*;

fn command_for(args: &[&str]) -> Command {
    cargo_command(Path::new("worktree"), Path::new("target"), &owned(args))
}

fn env_of<'a>(command: &'a Command, name: &str) -> Option<&'a OsStr> {
    command
        .get_envs()
        .find(|(key, _)| *key == OsStr::new(name))
        .and_then(|(_, value)| value)
}

fn args_of(command: &Command) -> Vec<String> {
    command
        .get_args()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect()
}

#[test]
fn clippy_steps_carry_an_argument_the_checkout_never_passes() {
    let steps = steps();
    let clippy_steps: Vec<&Step> = steps
        .iter()
        .filter(|step| step.args.first().is_some_and(|arg| arg == "clippy"))
        .collect();
    assert_eq!(clippy_steps.len(), 2);
    for step in clippy_steps {
        let args = args_of(&cargo_command(
            Path::new("worktree"),
            Path::new("target"),
            &step.args,
        ));
        let lint_args = &args[args.iter().position(|arg| arg == "--").unwrap() + 1..];
        assert_eq!(args[..step.args.len()], step.args[..], "{}", step.name);
        assert_eq!(
            lint_args.last().unwrap(),
            "--cfg=iqleb_merge_check_tree",
            "{}",
            step.name
        );
    }
    let bare = args_of(&command_for(&["clippy", "--workspace"]));
    assert_eq!(bare[2..], ["--", "--cfg=iqleb_merge_check_tree"]);
}

#[test]
fn build_and_test_steps_compile_workspace_crates_under_a_wrapper() {
    for args in [&["test", "--workspace"][..], &["xtask", "alloc-lint"]] {
        let command = command_for(args);
        assert_eq!(args_of(&command), owned(args));
        assert_eq!(
            env_of(&command, "RUSTC_WORKSPACE_WRAPPER"),
            Some(workspace_wrapper(Path::new("target")).as_os_str())
        );
    }
    let clippy = command_for(&["clippy", "--workspace"]);
    assert_eq!(env_of(&clippy, "RUSTC_WORKSPACE_WRAPPER"), None);
}

#[test]
fn build_and_test_steps_set_a_workspace_wrapper_on_every_platform() {
    let target = tempfile::tempdir().unwrap();
    let shared = target.path().join("shared");
    install_wrapper(&shared).unwrap();
    install_wrapper(&shared).unwrap();
    for args in [&["test", "--workspace"][..], &["xtask", "alloc-lint"]] {
        let command = cargo_command(Path::new("worktree"), &shared, &owned(args));
        let wrapper = Path::new(env_of(&command, "RUSTC_WORKSPACE_WRAPPER").unwrap());
        assert!(wrapper.is_file(), "{}", wrapper.display());
        assert_eq!(wrapper.starts_with(&shared), !cfg!(unix));
    }
}

#[test]
fn every_cargo_step_keeps_the_callers_target_directory() {
    let command = command_for(&["fmt", "--check"]);
    assert_eq!(
        env_of(&command, "CARGO_TARGET_DIR"),
        Some(OsStr::new("target"))
    );
    assert_eq!(command.get_current_dir(), Some(Path::new("worktree")));
}

fn quoted(text: &str) -> Vec<&str> {
    text.split('"').skip(1).step_by(2).collect()
}

fn table<'a>(manifest: &'a str, header: &str) -> &'a str {
    let Some(start) = manifest.find(header) else {
        return "";
    };
    let body = &manifest[start + header.len()..];
    &body[..body.find("\n[").unwrap_or(body.len())]
}

#[test]
fn a_workspace_crate_with_an_unhashed_artifact_depends_on_a_workspace_crate() {
    let root = crate::repo_root().unwrap();
    let workspace = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    let members_list = &workspace[workspace.find("members = [").unwrap()..];
    let members = quoted(&members_list[..members_list.find(']').unwrap()]);
    let local: Vec<&str> = table(&workspace, "[workspace.dependencies]")
        .lines()
        .filter(|line| line.contains("path = "))
        .filter_map(|line| line.split_whitespace().next())
        .collect();
    assert!(local.contains(&"iqleb-formats"), "{local:?}");
    let mut unhashed = Vec::new();
    for member in members {
        let manifest = std::fs::read_to_string(root.join(member).join("Cargo.toml")).unwrap();
        let unhashed_library = manifest
            .lines()
            .find(|line| line.starts_with("crate-type"))
            .is_some_and(|kinds| {
                ["cdylib", "dylib", "staticlib"]
                    .iter()
                    .any(|kind| quoted(kinds).contains(kind))
            });
        let source = root.join(member).join("src");
        let binary = source.join("main.rs").is_file() || source.join("bin").is_dir();
        if !unhashed_library && !binary {
            continue;
        }
        let depends_on_the_workspace = table(&manifest, "[dependencies]")
            .lines()
            .filter_map(|line| line.split_whitespace().next())
            .any(|name| local.contains(&name));
        assert!(depends_on_the_workspace, "{member}");
        unhashed.push(member);
    }
    assert_eq!(
        unhashed,
        ["cli", "src-tauri", "src-tauri/shell-ext", "xtask", "bench"]
    );
}

#[cfg(windows)]
#[test]
fn a_wrapper_another_run_holds_is_kept_and_an_unwritable_one_is_an_error() {
    use std::os::windows::fs::OpenOptionsExt;
    let target = tempfile::tempdir().unwrap();
    install_wrapper(target.path()).unwrap();
    let held = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(workspace_wrapper(target.path()))
        .unwrap();
    install_wrapper(target.path()).unwrap();
    drop(held);
    let file = target.path().join("file");
    std::fs::write(&file, "").unwrap();
    let error = install_wrapper(&file).unwrap_err();
    assert!(
        error.starts_with("could not write the rustc wrapper "),
        "{error}"
    );
}
