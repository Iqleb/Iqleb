#![cfg(unix)]

use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

struct Scratch {
    repo: tempfile::TempDir,
    outside: tempfile::TempDir,
}

impl Scratch {
    fn new() -> Self {
        let repo = tempfile::tempdir().unwrap();
        std::fs::create_dir(repo.path().join(".git")).unwrap();
        std::fs::create_dir(repo.path().join("xtask")).unwrap();
        std::fs::write(repo.path().join("xtask/Cargo.toml"), "").unwrap();
        std::fs::create_dir(repo.path().join("dist")).unwrap();
        Self {
            repo,
            outside: tempfile::tempdir().unwrap(),
        }
    }

    fn dist(&self) -> PathBuf {
        self.repo.path().join("dist")
    }

    fn readonly_dir(&self) -> PathBuf {
        let dir = self.outside.path().join("ro");
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("file"), b"keep").unwrap();
        chmod(&dir.join("file"), 0o444);
        chmod(&dir, 0o555);
        dir
    }

    fn readonly_file(&self) -> PathBuf {
        let file = self.outside.path().join("ro-file");
        std::fs::write(&file, b"keep").unwrap();
        chmod(&file, 0o444);
        file
    }

    fn clean(&self, args: &[&str]) {
        let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
            .current_dir(self.repo.path())
            .env("CARGO_MANIFEST_DIR", self.repo.path().join("xtask"))
            .env_remove("CARGO_TARGET_DIR")
            .arg("clean")
            .args(args)
            .stdin(Stdio::null())
            .output()
            .expect("run xtask");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::set_permissions(
            self.outside.path().join("ro"),
            std::fs::Permissions::from_mode(0o755),
        );
    }
}

fn chmod(path: &Path, mode: u32) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

fn mode(path: &Path) -> u32 {
    std::fs::symlink_metadata(path)
        .unwrap()
        .permissions()
        .mode()
        & 0o777
}

fn gone(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_err()
}

#[test]
fn a_link_to_a_readonly_directory_leaves_the_target_untouched() {
    let s = Scratch::new();
    let ro = s.readonly_dir();
    symlink(&ro, s.dist().join("lnkdir")).unwrap();

    s.clean(&[]);

    assert!(gone(&s.dist()));
    assert_eq!(mode(&ro), 0o555);
    assert_eq!(mode(&ro.join("file")), 0o444);
    assert_eq!(std::fs::read(ro.join("file")).unwrap(), b"keep");
}

#[test]
fn a_link_to_a_readonly_file_leaves_the_target_untouched() {
    let s = Scratch::new();
    let file = s.readonly_file();
    symlink(&file, s.dist().join("lnkfile")).unwrap();

    s.clean(&[]);

    assert!(gone(&s.dist()));
    assert_eq!(mode(&file), 0o444);
    assert_eq!(std::fs::read(&file).unwrap(), b"keep");
}

#[test]
fn links_nested_below_a_linked_directory_are_not_followed() {
    let s = Scratch::new();
    let ro = s.readonly_dir();
    let file = s.readonly_file();
    let middle = s.outside.path().join("middle");
    std::fs::create_dir(&middle).unwrap();
    symlink(&ro, middle.join("deeper-dir")).unwrap();
    symlink(&file, middle.join("deeper-file")).unwrap();
    symlink(&middle, s.dist().join("lnk")).unwrap();

    s.clean(&[]);

    assert!(gone(&s.dist()));
    assert_eq!(mode(&ro), 0o555);
    assert_eq!(mode(&ro.join("file")), 0o444);
    assert_eq!(mode(&file), 0o444);
    assert!(middle.join("deeper-dir").exists());
}

#[test]
fn a_link_loop_and_a_self_link_and_a_dangling_link_are_removed_as_links() {
    let s = Scratch::new();
    let inner = s.dist().join("a");
    std::fs::create_dir(&inner).unwrap();
    symlink(&inner, inner.join("loop")).unwrap();
    symlink(s.dist(), s.dist().join("self")).unwrap();
    symlink(s.outside.path().join("missing"), s.dist().join("dangling")).unwrap();

    s.clean(&[]);

    assert!(gone(&s.dist()));
    assert!(s.outside.path().exists());
}

#[test]
fn a_cleaned_directory_that_is_itself_a_link_is_removed_as_a_link() {
    let s = Scratch::new();
    let ro = s.readonly_dir();
    std::fs::remove_dir(s.dist()).unwrap();
    symlink(&ro, s.dist()).unwrap();

    s.clean(&[]);

    assert!(gone(&s.dist()));
    assert_eq!(mode(&ro), 0o555);
    assert_eq!(mode(&ro.join("file")), 0o444);
}

#[test]
fn agent_deep_clean_does_not_follow_links_inside_a_target() {
    let s = Scratch::new();
    std::fs::remove_dir(s.repo.path().join(".git")).unwrap();
    std::fs::write(s.repo.path().join(".git"), "gitdir: elsewhere\n").unwrap();
    let target = s.repo.path().join("target");
    std::fs::create_dir_all(target.join("debug/incremental")).unwrap();
    std::fs::write(
        target.join("CACHEDIR.TAG"),
        b"Signature: 8a477f597d28d172789f06886806bc55",
    )
    .unwrap();
    let ro = s.readonly_dir();
    let file = s.readonly_file();
    symlink(&ro, target.join("debug/incremental/lnkdir")).unwrap();
    symlink(&file, target.join("debug/lnkfile")).unwrap();

    s.clean(&["--agent", "--deep"]);

    assert!(gone(&target));
    assert_eq!(mode(&ro), 0o555);
    assert_eq!(mode(&ro.join("file")), 0o444);
    assert_eq!(mode(&file), 0o444);
}

#[test]
fn a_readonly_tree_inside_the_cleaned_directory_is_still_removed() {
    let s = Scratch::new();
    let tree = s.dist().join("registry");
    std::fs::create_dir_all(tree.join("sub")).unwrap();
    std::fs::write(tree.join("sub/a.rlib"), b"x").unwrap();
    std::fs::write(tree.join("b.rlib"), b"x").unwrap();
    chmod(&tree.join("sub/a.rlib"), 0o444);
    chmod(&tree.join("b.rlib"), 0o444);
    chmod(&tree.join("sub"), 0o555);
    chmod(&tree, 0o555);

    s.clean(&[]);

    assert!(gone(&s.dist()));
}

#[test]
fn a_directory_without_any_permission_bits_is_still_removed() {
    let s = Scratch::new();
    let locked = s.dist().join("locked");
    std::fs::create_dir_all(locked.join("sub")).unwrap();
    std::fs::write(locked.join("sub/a.rlib"), b"x").unwrap();
    chmod(&locked.join("sub"), 0o000);
    chmod(&locked, 0o000);

    s.clean(&[]);

    assert!(gone(&s.dist()));
}
