use super::other_platform::*;

#[test]
fn a_linux_host_checks_windows_and_a_windows_host_checks_linux() {
    assert_eq!(plan(false).target, "x86_64-pc-windows-gnu");
    assert_eq!(plan(true).target, "x86_64-unknown-linux-gnu");
}

#[test]
fn the_linux_target_leaves_out_the_webview_crate() {
    assert!(plan(true).excluded.contains(&"iqleb"));
    assert!(plan(false).excluded.is_empty());
}

#[test]
fn clippy_runs_every_target_of_the_workspace_with_warnings_denied() {
    let args = clippy_args(&plan(false));
    assert_eq!(args[..2], ["clippy", "--target"]);
    assert!(args.contains(&"x86_64-pc-windows-gnu"));
    for flag in ["--workspace", "--all-targets", "--locked"] {
        assert!(args.contains(&flag), "missing {flag}");
    }
    assert_eq!(args[args.len() - 3..], ["--", "-D", "warnings"]);
    assert!(!args.contains(&"--exclude"));
}

#[test]
fn excluded_packages_come_before_the_lint_arguments() {
    let args = clippy_args(&plan(true));
    let exclude = args.iter().position(|a| *a == "--exclude").unwrap();
    assert_eq!(args[exclude + 1], "iqleb");
    assert!(exclude < args.iter().position(|a| *a == "--").unwrap());
}

#[test]
fn rust_and_cargo_paths_are_inputs() {
    for path in [
        "core/src/lib.rs",
        "cli/tests/a.rs",
        "Cargo.toml",
        "core/Cargo.toml",
        "Cargo.lock",
        "rust-toolchain.toml",
    ] {
        assert!(is_rust_input(path), "{path}");
    }
}

#[test]
fn other_paths_are_not_inputs() {
    for path in [
        "notes/a.txt",
        "src/App.tsx",
        "Cargo.toml.bak",
        "x.rs.md",
        "",
    ] {
        assert!(!is_rust_input(path), "{path}");
    }
}

#[test]
fn a_missing_target_skips_with_the_command_that_installs_it() {
    let reason = skip_reason(&plan(false), false, true).unwrap();
    assert!(reason.contains("rustup target add x86_64-pc-windows-gnu"));
}

#[test]
fn a_missing_cross_compiler_skips_naming_it() {
    let reason = skip_reason(&plan(false), true, false).unwrap();
    assert!(reason.contains("x86_64-w64-mingw32-gcc"));
}

#[test]
fn a_windows_host_needs_zig_and_names_it_when_missing() {
    assert_eq!(plan(true).compiler, "zig");
    let reason = skip_reason(&plan(true), true, false).unwrap();
    assert!(reason.starts_with("zig not on PATH"), "{reason}");
}

#[test]
fn a_windows_host_compiles_linux_c_code_with_zig() {
    let env = plan(true).env;
    assert!(env.contains(&(
        "CC_x86_64_unknown_linux_gnu",
        "zig cc -target x86_64-linux-gnu"
    )));
    assert!(env.contains(&("AR_x86_64_unknown_linux_gnu", "zig ar")));
}

#[test]
fn a_windows_host_stops_cc_passing_a_target_triple_zig_rejects() {
    assert!(plan(true).env.contains(&("CRATE_CC_NO_DEFAULTS", "1")));
}

#[test]
fn a_linux_host_uses_mingw_from_path_without_extra_environment() {
    assert_eq!(plan(false).compiler, "x86_64-w64-mingw32-gcc");
    assert!(plan(false).env.is_empty());
}

#[test]
fn a_toolchain_skip_is_not_a_diff_safe_skip() {
    let reason = skip_reason(&plan(false), false, false).unwrap();
    assert!(!reason.contains("diff-safe"));
}

#[test]
fn the_target_and_cross_compiler_present_runs() {
    assert_eq!(skip_reason(&plan(false), true, true), None);
}

#[test]
fn the_host_target_is_installed_and_one_nobody_adds_is_not() {
    let version = std::process::Command::new("rustc")
        .arg("-vV")
        .output()
        .unwrap();
    let version = String::from_utf8(version.stdout).unwrap();
    let host = version
        .lines()
        .find_map(|line| line.strip_prefix("host: "))
        .unwrap();
    let root = std::env::current_dir().unwrap();
    assert_eq!(target_installed(&root, "rustc", host), Ok(true));
    assert_eq!(
        target_installed(&root, "rustc", "riscv64gc-unknown-none-elf"),
        Ok(false)
    );
}

fn paths(list: &[&str]) -> Result<Vec<String>, String> {
    Ok(list.iter().map(|p| p.to_string()).collect())
}

#[test]
fn only_the_root_lock_and_cargo_manifests_count_as_dependency_changes() {
    for path in [
        "Cargo.toml",
        "Cargo.lock",
        "core/Cargo.toml",
        "core/fuzz/Cargo.toml",
    ] {
        assert!(touches_dependencies(&paths(&[path])), "{path}");
    }
    for path in [
        "Cargo.toml.bak",
        "notes/Cargo.toml.md",
        "core/NotCargo.toml",
        "core/fuzz/Cargo.lock",
        "core/Cargo.lock",
        "rust-toolchain.toml",
        "core/src/lib.rs",
        "",
    ] {
        assert!(!touches_dependencies(&paths(&[path])), "{path}");
    }
    assert!(touches_dependencies(&paths(&[" Cargo.lock\n"])));
    assert!(touches_dependencies(&paths(&["a.md", "Cargo.lock"])));
    assert!(!touches_dependencies(&paths(&[])));
    assert!(!touches_dependencies(&Err("no diff".to_string())));
}

#[test]
fn a_missing_toolchain_fails_only_when_dependencies_changed() {
    let reason = || Some("target missing".to_string());
    assert!(matches!(gate(reason(), true, false), Gate::Fail(r) if r == "target missing"));
    assert!(matches!(gate(reason(), false, false), Gate::Skip(r) if r == "target missing"));
    assert!(matches!(gate(reason(), false, true), Gate::Skip(r) if r == "target missing"));
}

#[test]
fn an_allowed_skip_is_labelled() {
    assert!(matches!(
        gate(Some("target missing".to_string()), true, true),
        Gate::Skip(r) if r == "target missing (allowed)"
    ));
}

#[test]
fn an_installed_toolchain_runs_whatever_the_diff() {
    for (dependencies, allowed) in [(true, false), (true, true), (false, false)] {
        assert!(matches!(gate(None, dependencies, allowed), Gate::Run));
    }
}
