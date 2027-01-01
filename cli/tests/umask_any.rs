#![cfg(unix)]

use crate::staging_mode::mode_of;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const UMASKS: [u32; 2] = [0o222, 0o777];
const NOBODY: u32 = 65534;
const TEXT_FILE_BUSY: i32 = 26;

struct Sandbox {
    root: tempfile::TempDir,
    exe: PathBuf,
}

impl Sandbox {
    fn new() -> Option<Sandbox> {
        let root = tempfile::tempdir().ok()?;
        let open = |path: &Path| {
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).ok()
        };
        open(root.path())?;
        let exe = root.path().join("iqleb");
        std::fs::copy(env!("CARGO_BIN_EXE_iqleb"), &exe).ok()?;
        open(&exe)?;
        let sandbox = Sandbox { root, exe };
        let probe = sandbox.command(sandbox.root.path(), "022", &["--version"]);
        run_retrying(probe)
            .is_some_and(|output| output.status.success())
            .then_some(sandbox)
    }

    fn workspace(&self) -> PathBuf {
        let dir = tempfile::Builder::new()
            .tempdir_in(self.root.path())
            .unwrap()
            .keep();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::os::unix::fs::chown(&dir, Some(NOBODY), Some(NOBODY)).unwrap();
        dir
    }

    fn command(&self, dir: &Path, umask: &str, args: &[&str]) -> Command {
        let mut command = Command::new("sh");
        command
            .arg("-c")
            .arg(format!("umask {umask}; exec \"$0\" \"$@\""))
            .arg(&self.exe)
            .args(args)
            .current_dir(dir)
            .env("TMPDIR", dir)
            .stdin(Stdio::null())
            .uid(NOBODY)
            .gid(NOBODY);
        command
    }
}

fn run_retrying(mut command: Command) -> Option<Output> {
    for _ in 0..50 {
        match command.output() {
            Err(error) if error.raw_os_error() == Some(TEXT_FILE_BUSY) => {
                std::thread::sleep(std::time::Duration::from_millis(10))
            }
            result => return result.ok(),
        }
    }
    None
}

fn input(dir: &Path, name: &str, text: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, text).unwrap();
    std::os::unix::fs::chown(&path, Some(NOBODY), Some(NOBODY)).unwrap();
    path
}

fn run(sandbox: &Sandbox, umask: u32, dir: &Path, args: &[&str]) -> Output {
    run_retrying(sandbox.command(dir, &format!("{umask:03o}"), args)).unwrap()
}

fn assert_success(output: &Output, label: &str) {
    assert!(
        output.status.success(),
        "{label}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn sandbox() -> Option<Sandbox> {
    let sandbox = Sandbox::new();
    if sandbox.is_none() {
        eprintln!("SKIPPED: the converter cannot be started as uid {NOBODY}");
    }
    sandbox
}

#[test]
fn a_file_output_converts_and_takes_the_umask_filtered_mode() {
    let Some(sandbox) = sandbox() else { return };
    for umask in UMASKS {
        let dir = sandbox.workspace();
        input(&dir, "data.csv", "a,b\n1,2\n");
        for extension in ["parquet", "jsonl", "json", "xlsx"] {
            let out = format!("out.{extension}");
            let output = run(&sandbox, umask, &dir, &["convert", "data.csv", "-o", &out]);
            assert_success(&output, &format!("{umask:03o} {extension}"));
            assert_eq!(mode_of(&dir.join(&out)), 0o666 & !umask);
        }
    }
}

#[test]
fn an_overwrite_converts_and_keeps_the_existing_mode() {
    let Some(sandbox) = sandbox() else { return };
    for umask in UMASKS {
        let dir = sandbox.workspace();
        input(&dir, "data.csv", "a,b\n1,2\n");
        let kept = input(&dir, "kept.jsonl", "old");
        std::fs::set_permissions(&kept, std::fs::Permissions::from_mode(0o640)).unwrap();
        let output = run(
            &sandbox,
            umask,
            &dir,
            &["convert", "--overwrite", "data.csv", "-o", "kept.jsonl"],
        );
        assert_success(&output, &format!("{umask:03o} overwrite"));
        assert_eq!(mode_of(&kept), 0o640);
    }
}

#[test]
fn a_folder_output_converts_every_input() {
    let Some(sandbox) = sandbox() else { return };
    for umask in UMASKS {
        let dir = sandbox.workspace();
        input(&dir, "one.csv", "a,b\n1,2\n");
        input(&dir, "two.csv", "a,b\n3,4\n");
        let output = run(
            &sandbox,
            umask,
            &dir,
            &[
                "convert",
                "one.csv",
                "two.csv",
                "--to",
                "jsonl",
                "--output-dir",
                "od",
            ],
        );
        assert_success(&output, &format!("{umask:03o} folder"));
        for name in ["one.jsonl", "two.jsonl"] {
            assert_eq!(mode_of(&dir.join("od").join(name)), 0o666 & !umask);
        }
    }
}

#[test]
fn standard_input_and_standard_output_convert() {
    let Some(sandbox) = sandbox() else { return };
    for umask in UMASKS {
        let dir = sandbox.workspace();
        let data = input(&dir, "data.csv", "a,b\n1,2\n");
        let mut piped = sandbox.command(
            &dir,
            &format!("{umask:03o}"),
            &["convert", "-", "--from", "csv", "--to", "jsonl", "-o", "-"],
        );
        piped.stdin(std::fs::File::open(&data).unwrap());
        let piped = run_retrying(piped).unwrap();
        assert_success(&piped, &format!("{umask:03o} stdin"));
        assert!(String::from_utf8_lossy(&piped.stdout).contains("\"a\""));
        let direct = run(
            &sandbox,
            umask,
            &dir,
            &["convert", "data.csv", "--to", "jsonl", "-o", "-"],
        );
        assert_success(&direct, &format!("{umask:03o} stdout"));
    }
}

#[test]
fn a_document_output_converts_and_takes_the_umask_filtered_mode() {
    let Some(sandbox) = sandbox() else { return };
    for umask in UMASKS {
        let dir = sandbox.workspace();
        input(&dir, "doc.md", "# Title\n\nbody\n");
        let output = run(
            &sandbox,
            umask,
            &dir,
            &["convert", "doc.md", "-o", "doc.docx"],
        );
        assert_success(&output, &format!("{umask:03o} docx"));
        assert_eq!(mode_of(&dir.join("doc.docx")), 0o666 & !umask);
    }
}
