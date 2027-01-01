use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use crate::common::{stderr, stdout};

const MIB: usize = 1024 * 1024;

fn checkout(linked: bool) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    if linked {
        std::fs::write(root.path().join(".git"), "gitdir: elsewhere\n").unwrap();
    } else {
        std::fs::create_dir(root.path().join(".git")).unwrap();
    }
    root
}

fn populate(target: &Path) {
    std::fs::create_dir_all(target).unwrap();
    std::fs::write(
        target.join("CACHEDIR.TAG"),
        b"Signature: 8a477f597d28d172789f06886806bc55",
    )
    .unwrap();
    let incremental = target.join("debug/incremental");
    std::fs::create_dir_all(&incremental).unwrap();
    std::fs::write(incremental.join("x"), vec![0u8; MIB]).unwrap();
    let deps = target.join("debug/deps");
    std::fs::create_dir_all(&deps).unwrap();
    std::fs::write(deps.join("y"), b"keep").unwrap();
}

fn xtask(root: &Path, target_dir: Option<&Path>, args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_xtask"));
    command
        .current_dir(root)
        .env("CARGO_MANIFEST_DIR", root.join("xtask"))
        .args(args)
        .stdin(Stdio::null());
    match target_dir {
        Some(dir) => command.env("CARGO_TARGET_DIR", dir),
        None => command.env_remove("CARGO_TARGET_DIR"),
    };
    command.output().expect("run xtask")
}

#[test]
fn agent_clean_removes_incremental_only_and_reports_the_size_freed() {
    let root = checkout(false);
    let target = root.path().join("target");
    populate(&target);

    let output = xtask(root.path(), None, &["clean", "--agent"]);

    assert!(output.status.success(), "{}", stderr(&output));
    assert!(!target.join("debug/incremental").exists());
    assert!(target.join("debug/deps/y").exists());
    let text = stdout(&output);
    assert!(
        text.contains(
            &target
                .join("debug")
                .join("incremental")
                .display()
                .to_string()
        ),
        "{text}"
    );
    assert!(text.contains("freed 1 MiB; "), "{text}");
}

#[test]
fn agent_clean_reaches_incremental_below_a_target_triple() {
    let root = checkout(false);
    let target = root.path().join("target");
    populate(&target.join("x86_64-unknown-linux-gnu"));
    std::fs::write(target.join("CACHEDIR.TAG"), b"").unwrap();

    let output = xtask(root.path(), None, &["clean", "--agent"]);

    assert!(output.status.success(), "{}", stderr(&output));
    assert!(!target
        .join("x86_64-unknown-linux-gnu/debug/incremental")
        .exists());
    assert!(target
        .join("x86_64-unknown-linux-gnu/debug/deps/y")
        .exists());
}

#[test]
fn agent_clean_also_cleans_fuzz_and_tauri_targets() {
    let root = checkout(false);
    populate(&root.path().join("core/fuzz/target"));
    populate(&root.path().join("src-tauri/target"));

    let output = xtask(root.path(), None, &["clean", "--agent"]);

    assert!(output.status.success(), "{}", stderr(&output));
    assert!(!root
        .path()
        .join("core/fuzz/target/debug/incremental")
        .exists());
    assert!(!root
        .path()
        .join("src-tauri/target/debug/incremental")
        .exists());
    assert!(stdout(&output).contains("freed 2 MiB; "));
}

#[test]
fn dry_run_prints_what_a_real_run_deletes_and_deletes_nothing() {
    let root = checkout(false);
    let target = root.path().join("target");
    populate(&target);

    let dry = xtask(root.path(), None, &["clean", "--agent", "--dry-run"]);

    assert!(dry.status.success(), "{}", stderr(&dry));
    assert!(target.join("debug/incremental/x").exists());
    let dry_text = stdout(&dry);
    assert!(dry_text.contains("freed 1 MiB; "), "{dry_text}");

    let real = xtask(root.path(), None, &["clean", "--agent"]);
    assert_eq!(dry_text.lines().next(), stdout(&real).lines().next());
}

#[test]
fn cargo_target_dir_is_cleaned_and_the_repo_target_is_not_touched() {
    let root = checkout(false);
    let repo_target = root.path().join("target");
    populate(&repo_target);
    let scratch = tempfile::tempdir().unwrap();
    let custom = scratch.path().join("cargo-out");
    populate(&custom);

    let output = xtask(root.path(), Some(&custom), &["clean", "--agent"]);

    assert!(output.status.success(), "{}", stderr(&output));
    assert!(!custom.join("debug/incremental").exists());
    assert!(custom.join("debug/deps/y").exists());
    assert!(repo_target.join("debug/incremental/x").exists());
}

#[test]
fn deep_removes_the_whole_target_of_a_linked_worktree() {
    let root = checkout(true);
    let target = root.path().join("target");
    populate(&target);

    let output = xtask(root.path(), None, &["clean", "--agent", "--deep"]);

    assert!(output.status.success(), "{}", stderr(&output));
    assert!(!target.exists());
    assert!(stdout(&output).contains("freed 1 MiB; "));
}

#[test]
fn deep_removes_a_custom_cargo_target_dir_of_a_linked_worktree() {
    let root = checkout(true);
    let scratch = tempfile::tempdir().unwrap();
    let custom = scratch.path().join("cargo-out");
    populate(&custom);

    let output = xtask(root.path(), Some(&custom), &["clean", "--agent", "--deep"]);

    assert!(output.status.success(), "{}", stderr(&output));
    assert!(!custom.exists());
}

#[test]
fn deep_dry_run_removes_nothing() {
    let root = checkout(true);
    let target = root.path().join("target");
    populate(&target);

    let output = xtask(
        root.path(),
        None,
        &["clean", "--agent", "--deep", "--dry-run"],
    );

    assert!(output.status.success(), "{}", stderr(&output));
    assert!(target.join("debug/deps/y").exists());
}

#[test]
fn deep_is_refused_in_the_primary_checkout() {
    let root = checkout(false);
    let target = root.path().join("target");
    populate(&target);

    let output = xtask(root.path(), None, &["clean", "--agent", "--deep"]);

    assert!(!output.status.success());
    assert!(
        stderr(&output).contains("primary checkout"),
        "{}",
        stderr(&output)
    );
    assert!(target.join("debug/incremental/x").exists());
}

#[test]
fn deep_is_refused_in_the_primary_checkout_for_a_custom_target_dir() {
    let root = checkout(false);
    let scratch = tempfile::tempdir().unwrap();
    let custom = scratch.path().join("cargo-out");
    populate(&custom);

    let output = xtask(root.path(), Some(&custom), &["clean", "--agent", "--deep"]);

    assert!(!output.status.success());
    assert!(custom.join("debug/deps/y").exists());
}

#[test]
fn help_prints_usage_and_deletes_nothing() {
    let root = checkout(true);
    let target = root.path().join("target");
    populate(&target);

    for flag in ["--help", "-h"] {
        let output = xtask(root.path(), None, &["clean", flag]);
        assert!(output.status.success(), "{}", stderr(&output));
        assert!(stdout(&output).contains("--agent"), "{}", stdout(&output));
        assert!(target.join("debug/incremental/x").exists());
    }
}

#[test]
fn a_cargo_target_dir_at_the_repo_root_home_or_filesystem_root_is_refused() {
    let root = checkout(true);
    populate(&root.path().join("target"));
    let home = tempfile::tempdir().unwrap();
    populate(home.path());
    let candidates: [PathBuf; 4] = [
        root.path().to_path_buf(),
        home.path().to_path_buf(),
        PathBuf::from("/"),
        root.path().join("target").join(".."),
    ];

    for candidate in &candidates {
        let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
            .current_dir(root.path())
            .env("CARGO_MANIFEST_DIR", root.path().join("xtask"))
            .env("CARGO_TARGET_DIR", candidate)
            .env("HOME", home.path())
            .args(["clean", "--agent", "--deep"])
            .stdin(Stdio::null())
            .output()
            .expect("run xtask");
        assert!(!output.status.success(), "{}", candidate.display());
        assert!(stderr(&output).contains("refus"), "{}", stderr(&output));
    }
    assert!(root.path().join("target/debug/incremental/x").exists());
    assert!(home.path().join("debug/incremental/x").exists());
}

#[cfg(unix)]
#[test]
fn symlinks_are_never_followed_or_removed() {
    let root = checkout(true);
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("precious"), b"keep").unwrap();
    let debug = root.path().join("target/debug");
    std::fs::create_dir_all(&debug).unwrap();
    std::fs::write(root.path().join("target/CACHEDIR.TAG"), b"").unwrap();
    std::os::unix::fs::symlink(outside.path(), debug.join("incremental")).unwrap();

    let output = xtask(root.path(), None, &["clean", "--agent"]);

    assert!(output.status.success(), "{}", stderr(&output));
    assert!(outside.path().join("precious").exists());
    assert!(debug.join("incremental").symlink_metadata().is_ok());
}

#[cfg(unix)]
#[test]
fn a_symlinked_target_directory_is_not_followed() {
    let root = checkout(true);
    let outside = tempfile::tempdir().unwrap();
    populate(outside.path());
    std::os::unix::fs::symlink(outside.path(), root.path().join("target")).unwrap();

    let output = xtask(root.path(), None, &["clean", "--agent", "--deep"]);

    assert!(output.status.success(), "{}", stderr(&output));
    assert!(outside.path().join("debug/incremental/x").exists());
    assert!(root.path().join("target").symlink_metadata().is_ok());
}

#[test]
fn unknown_free_space_is_reported_and_the_run_continues() {
    let root = checkout(false);
    let target = root.path().join("target");
    populate(&target);
    let empty_path = tempfile::tempdir().unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .current_dir(root.path())
        .env("CARGO_MANIFEST_DIR", root.path().join("xtask"))
        .env_remove("CARGO_TARGET_DIR")
        .env("PATH", empty_path.path())
        .args(["clean", "--agent"])
        .stdin(Stdio::null())
        .output()
        .expect("run xtask");

    assert!(output.status.success(), "{}", stderr(&output));
    assert!(stdout(&output).contains("freed 1 MiB; free space unknown"));
    assert!(!target.join("debug/incremental").exists());
}

#[test]
fn free_space_names_the_mount_and_gib() {
    let root = checkout(false);
    populate(&root.path().join("target"));

    let output = xtask(root.path(), None, &["clean", "--agent", "--dry-run"]);

    let text = stdout(&output);
    let last = text.lines().last().unwrap();
    assert!(
        last.starts_with("freed 1 MiB; ") && last.contains(" GiB free on /"),
        "{last}"
    );
}

#[test]
fn dry_run_and_deep_require_agent_and_unknown_arguments_fail() {
    let root = checkout(true);
    let target = root.path().join("target");
    populate(&target);

    for args in [
        ["clean", "--dry-run"],
        ["clean", "--deep"],
        ["clean", "--bogus"],
    ] {
        let output = xtask(root.path(), None, &args);
        assert!(!output.status.success(), "{args:?}");
    }
    assert!(target.join("debug/incremental/x").exists());
}

#[test]
fn a_missing_target_directory_frees_nothing() {
    let root = checkout(false);

    let output = xtask(root.path(), None, &["clean", "--agent"]);

    assert!(output.status.success(), "{}", stderr(&output));
    assert!(stdout(&output).contains("freed 0 MiB; "));
}

#[test]
fn incremental_directories_deeper_than_a_profile_below_a_triple_are_kept() {
    let root = checkout(false);
    std::fs::create_dir_all(root.path().join("target")).unwrap();
    std::fs::write(root.path().join("target/CACHEDIR.TAG"), b"").unwrap();
    let deep = root.path().join("target/a/b/c/incremental");
    std::fs::create_dir_all(&deep).unwrap();
    std::fs::write(deep.join("x"), b"keep").unwrap();

    let output = xtask(root.path(), None, &["clean", "--agent"]);

    assert!(output.status.success(), "{}", stderr(&output));
    assert!(deep.join("x").exists());
}

#[cfg(unix)]
#[test]
fn a_symlinked_cargo_target_dir_is_refused() {
    let root = checkout(true);
    let outside = tempfile::tempdir().unwrap();
    populate(outside.path());
    let link = root.path().join("link");
    std::os::unix::fs::symlink(outside.path(), &link).unwrap();

    let output = xtask(root.path(), Some(&link), &["clean", "--agent"]);

    assert!(!output.status.success());
    assert!(outside.path().join("debug/incremental/x").exists());
}

#[test]
fn an_empty_cargo_target_dir_means_the_repo_target() {
    let root = checkout(false);
    let target = root.path().join("target");
    populate(&target);

    let output = xtask(root.path(), Some(Path::new("")), &["clean", "--agent"]);

    assert!(output.status.success(), "{}", stderr(&output));
    assert!(!target.join("debug/incremental").exists());
}

#[test]
fn each_path_line_shows_its_size_in_mib() {
    let root = checkout(false);
    let target = root.path().join("target");
    populate(&target);

    let output = xtask(root.path(), None, &["clean", "--agent", "--dry-run"]);

    let expected = format!(
        "{} 1 MiB",
        target.join("debug").join("incremental").display()
    );
    assert_eq!(stdout(&output).lines().next(), Some(expected.as_str()));
}

#[test]
fn the_free_space_line_matches_df_for_the_target_mount() {
    let root = checkout(false);
    populate(&root.path().join("target"));
    let free_line = || {
        let df = Command::new("df")
            .arg("-Pk")
            .arg(root.path())
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&df.stdout).into_owned();
        let fields: Vec<&str> = text.lines().nth(1).unwrap().split_whitespace().collect();
        let gib = fields[3].parse::<u64>().unwrap() >> 20;
        format!("freed 1 MiB; {gib} GiB free on {}", fields[5..].join(" "))
    };

    let before = free_line();
    let output = xtask(root.path(), None, &["clean", "--agent", "--dry-run"]);
    let after = free_line();

    let last = stdout(&output)
        .lines()
        .last()
        .unwrap_or_default()
        .to_owned();
    assert!(
        last == before || last == after,
        "{last:?} matches neither {before:?} nor {after:?}"
    );
}

#[test]
fn the_free_space_line_names_the_mount_of_a_custom_target_dir() {
    let shm = Path::new("/dev/shm");
    if !shm.is_dir() {
        return;
    }
    let root = checkout(false);
    let scratch = tempfile::tempdir_in(shm).unwrap();
    let custom = scratch.path().join("cargo-out");
    populate(&custom);

    let output = xtask(
        root.path(),
        Some(&custom),
        &["clean", "--agent", "--dry-run"],
    );

    assert!(
        stdout(&output)
            .lines()
            .last()
            .unwrap()
            .ends_with(" on /dev/shm"),
        "{}",
        stdout(&output)
    );
}

fn populate_without_marker(target: &Path) {
    populate(target);
    std::fs::remove_file(target.join("CACHEDIR.TAG")).unwrap();
}

#[test]
fn a_default_target_without_a_cargo_marker_is_skipped_with_and_without_deep() {
    let root = checkout(true);
    let target = root.path().join("target");
    populate_without_marker(&target);

    for args in [
        &["clean", "--agent"][..],
        &["clean", "--agent", "--deep"][..],
    ] {
        let output = xtask(root.path(), None, args);
        assert!(output.status.success(), "{}", stderr(&output));
        let expected = format!(
            "skipping {}: not a cargo target directory",
            target.display()
        );
        assert!(stdout(&output).contains(&expected), "{}", stdout(&output));
        assert!(target.join("debug/incremental/x").exists());
    }
}

#[test]
fn an_explicit_cargo_target_dir_without_a_cargo_marker_is_an_error_that_deletes_nothing() {
    let root = checkout(true);
    let scratch = tempfile::tempdir().unwrap();
    let custom = scratch.path().join("cargo-out");
    populate_without_marker(&custom);
    populate(&root.path().join("target"));

    for args in [
        &["clean", "--agent"][..],
        &["clean", "--agent", "--deep"][..],
    ] {
        let output = xtask(root.path(), Some(&custom), args);
        assert!(!output.status.success());
        assert!(
            stderr(&output).contains("not a cargo target directory"),
            "{}",
            stderr(&output)
        );
        assert!(custom.join("debug/incremental/x").exists());
        assert!(root.path().join("target/debug/incremental/x").exists());
    }
}

#[test]
fn either_cargo_marker_makes_a_directory_a_cargo_target() {
    let root = checkout(false);
    let target = root.path().join("target");
    populate_without_marker(&target);
    std::fs::write(target.join(".rustc_info.json"), b"{}").unwrap();

    let output = xtask(root.path(), None, &["clean", "--agent"]);

    assert!(output.status.success(), "{}", stderr(&output));
    assert!(!target.join("debug/incremental").exists());
}

#[test]
fn a_cargo_target_dir_that_does_not_exist_yet_frees_nothing() {
    let root = checkout(false);
    let scratch = tempfile::tempdir().unwrap();

    let output = xtask(
        root.path(),
        Some(&scratch.path().join("not-built-yet")),
        &["clean", "--agent"],
    );

    assert!(output.status.success(), "{}", stderr(&output));
    assert!(stdout(&output).contains("freed 0 MiB; "));
}
