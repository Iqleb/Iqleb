use super::fast_test_clippy::{packages, run, PACKAGES};
use std::path::Path;
use std::process::Command;

fn staged(paths: &[&str]) -> Vec<String> {
    paths.iter().map(|path| path.to_string()).collect()
}

#[test]
fn staged_paths_map_to_their_packages() {
    assert_eq!(
        packages(&staged(&[
            "src-tauri/shell-ext/src/lib.rs",
            "src-tauri/src/inputs/mirror/tests.rs",
            "core/tests/round_trip.rs",
            "core-formats/src/lib.rs",
            "core/src/lib.rs",
            "docs/ci.md",
            "core/Cargo.toml",
            "build.rs",
        ])),
        vec!["iqleb-shell-ext", "iqleb", "iqleb-core", "iqleb-formats"]
    );
    assert!(packages(&staged(&["docs/ci.md", "src/App.tsx"])).is_empty());
}

#[test]
fn the_package_table_matches_the_workspace_members() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    let members = manifest
        .split("members = [")
        .nth(1)
        .and_then(|rest| rest.split(']').next())
        .unwrap();
    let mut listed: Vec<String> = members
        .split(',')
        .map(|member| member.trim().trim_matches('"'))
        .filter(|member| !member.is_empty())
        .map(|member| format!("{member}/"))
        .collect();
    let mut table: Vec<String> = PACKAGES.iter().map(|(dir, _)| dir.to_string()).collect();
    listed.sort();
    table.sort();
    assert_eq!(listed, table);
    for (dir, package) in PACKAGES {
        let member = std::fs::read_to_string(root.join(dir).join("Cargo.toml")).unwrap();
        assert!(
            member.contains(&format!("\nname = \"{package}\"\n")),
            "{dir}Cargo.toml does not name {package}"
        );
    }
}

#[test]
fn nothing_runs_when_no_rust_file_is_staged() {
    let mut called = false;
    run(&staged(&["docs/ci.md"]), |_| {
        called = true;
        Ok(())
    })
    .unwrap();
    assert!(!called);
}

fn cargo_command(root: &Path, args: &[&str]) -> Command {
    let mut command = Command::new("cargo");
    command
        .current_dir(root)
        .env("CARGO_TARGET_DIR", root.join("target"))
        .env_remove("CARGO_BUILD_BUILD_DIR")
        .args(args);
    command
}

#[test]
fn cargo_command_clears_inherited_cargo_build_build_dir() {
    let command = cargo_command(Path::new("scratch-root"), &["clippy"]);
    assert!(command
        .get_envs()
        .any(|(key, value)| key == "CARGO_BUILD_BUILD_DIR" && value.is_none()));
}

#[test]
fn a_staged_test_file_with_a_clippy_lint_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let write = |path: &str, text: &str| {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write(
        "Cargo.toml",
        "[workspace]\nresolver = \"2\"\nmembers = [\"core\"]\n",
    );
    write(
        "Cargo.lock",
        "version = 4\n\n[[package]]\nname = \"iqleb-core\"\nversion = \"0.1.0\"\n",
    );
    write(
        "core/Cargo.toml",
        "[package]\nname = \"iqleb-core\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    );
    write("core/src/lib.rs", "pub fn one() -> usize {\n    1\n}\n");
    write(
        "core/tests/t.rs",
        "#[test]\nfn sums() {\n    let values = vec![1, 2, 3];\n    assert_eq!(values.iter().sum::<i32>(), 6);\n}\n",
    );
    let mut output = String::new();
    let result = run(&staged(&["core/tests/t.rs"]), |args| {
        let captured = cargo_command(root, args).output().unwrap();
        output.push_str(&String::from_utf8_lossy(&captured.stderr));
        if captured.status.success() {
            Ok(())
        } else {
            Err(format!("cargo {} failed", args.join(" ")))
        }
    });
    assert!(result.is_err(), "{output}");
    assert!(output.contains("useless_vec"), "{output}");
}
