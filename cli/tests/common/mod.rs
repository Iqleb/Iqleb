#![allow(dead_code)]

use std::ffi::OsStr;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

pub(crate) fn iqleb() -> Command {
    Command::new(env!("CARGO_BIN_EXE_iqleb"))
}

#[track_caller]
fn finish(command: &mut Command) -> Output {
    command.output().expect("run iqleb")
}

#[track_caller]
pub(crate) fn run_args(args: &[&str]) -> Output {
    finish(iqleb().args(args))
}

#[track_caller]
pub(crate) fn run_in(dir: impl AsRef<Path>, args: &[&str]) -> Output {
    finish(iqleb().current_dir(dir).args(args))
}

#[track_caller]
pub(crate) fn convert_in(dir: impl AsRef<Path>, args: &[&str]) -> Output {
    finish(iqleb().current_dir(dir).arg("convert").args(args))
}

#[track_caller]
pub(crate) fn run_on(args: &[&str], path: impl AsRef<OsStr>) -> Output {
    finish(iqleb().args(args).arg(path))
}

#[track_caller]
pub(crate) fn run_on_two(
    args: &[&str],
    first: impl AsRef<OsStr>,
    second: impl AsRef<OsStr>,
) -> Output {
    finish(iqleb().args(args).arg(first).arg(second))
}

#[track_caller]
pub(crate) fn run_between(args: &[&str], path: impl AsRef<OsStr>, tail: &[&str]) -> Output {
    finish(iqleb().args(args).arg(path).args(tail))
}

#[track_caller]
pub(crate) fn run_on_last(
    args: &[&str],
    first: impl AsRef<OsStr>,
    middle: &[&str],
    last: impl AsRef<OsStr>,
) -> Output {
    finish(iqleb().args(args).arg(first).args(middle).arg(last))
}

#[track_caller]
fn json_of(output: &Output) -> serde_json::Value {
    assert!(output.status.success(), "stderr: {}", stderr_of(output));
    serde_json::from_slice(&output.stdout).expect("valid JSON")
}

#[track_caller]
pub(crate) fn formats_json() -> serde_json::Value {
    json_of(&run_args(&["formats", "--json"]))
}

#[track_caller]
pub(crate) fn inspect_json(path: impl AsRef<OsStr>) -> serde_json::Value {
    json_of(&run_on(&["inspect", "--json"], path))
}

pub(crate) fn inspect_text(name: &str, contents: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let output = run_on(&["inspect"], write_file(dir.path(), name, contents));
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    stdout_of(&output)
}

pub(crate) fn utf16le(text: &str) -> Vec<u8> {
    let mut bytes = vec![0xFF, 0xFE];
    bytes.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
    bytes
}

pub(crate) fn has_four_logical_cpus() -> bool {
    std::thread::available_parallelism().is_ok_and(|cpus| cpus.get() >= 4)
}

pub(crate) fn core_fixture(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../core/tests/fixtures")
        .join(path)
}

pub(crate) fn listing(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[cfg(windows)]
pub(crate) fn make_junction(link: &Path, target: &Path) {
    let status = Command::new("cmd")
        .args(["/d", "/c", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .stdout(Stdio::null())
        .status()
        .expect("run mklink");
    assert!(status.success(), "mklink /J failed");
}

pub(crate) fn write_file(dir: &Path, name: &str, content: impl AsRef<[u8]>) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, content).expect("write test input");
    path
}

pub(crate) const LATE_WRITER: &[u8] = b"bytes from a concurrent writer";

pub(crate) fn big_csv() -> String {
    let mut csv = String::from("id,name,score\n");
    for row in 0..150_000 {
        csv.push_str(&format!("{row},name-{row},{}\n", row * 3));
    }
    csv
}

fn has_staging_file(dir: &Path) -> bool {
    std::fs::read_dir(dir).is_ok_and(|entries| {
        entries
            .flatten()
            .any(|entry| entry.file_name().to_string_lossy().ends_with(".iqleb-tmp"))
    })
}

pub(crate) fn run_publishing_when_staged(
    mut command: Command,
    stdin: &[u8],
    dir: &Path,
    destination: &Path,
) -> Option<Output> {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn iqleb");
    let mut input = child.stdin.take().expect("piped stdin");
    let stdin = stdin.to_vec();
    let feeder = std::thread::spawn(move || {
        let _ = input.write_all(&stdin);
    });
    let mut published = false;
    while child.try_wait().expect("poll iqleb").is_none() {
        if has_staging_file(dir) {
            published = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(destination)
                .and_then(|mut file| file.write_all(LATE_WRITER))
                .is_ok();
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let output = child.wait_with_output().expect("wait for iqleb");
    feeder.join().expect("join stdin feeder");
    published.then_some(output)
}

pub(crate) fn until_published_first<T>(mut attempt: impl FnMut() -> Option<T>) -> T {
    (0..30)
        .find_map(|_| attempt())
        .expect("the test never published its destination before the conversion committed")
}

pub(crate) fn no_staging_file_remains(dir: &Path) -> bool {
    !has_staging_file(dir)
}

// Whether `dir` gives two spellings that differ only by case the same file.
// Windows and default macOS do, typical Linux does not, and either can be
// configured the other way, so the expectation has to come from the directory
// the test actually runs in. Identity is proven by reading the bytes back
// through the other spelling: `canonicalize` does not fold case on Linux, and
// a case-insensitive FUSE mount can report a different inode per spelling.
pub(crate) fn merges_case(dir: &Path) -> bool {
    let probe = dir.join("MixedCase.probe");
    std::fs::write(&probe, b"case probe").expect("write case probe");
    let merged = std::fs::read(dir.join("mixedcase.probe"))
        .map(|bytes| bytes == b"case probe")
        .unwrap_or(false);
    std::fs::remove_file(&probe).expect("remove case probe");
    merged
}

// Sorted names of the outputs `dir` holds with the given extension. Where the
// filesystem merges case, asking whether one spelling exists answers for the
// other too, so a collision has to be judged by what the directory actually
// contains.
pub(crate) fn outputs_named(dir: &Path, extension: &str) -> Vec<String> {
    let suffix = format!(".{extension}");
    let mut names = listing(dir);
    names.retain(|name| name.ends_with(&suffix));
    names
}

pub(crate) fn stdout_of(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

pub(crate) fn stderr_of(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

pub(crate) fn run_with_stdin(args: &[&str], stdin: impl AsRef<[u8]>) -> Output {
    run_with_stdin_env(args, &[], stdin)
}

pub(crate) fn run_with_stdin_env(
    args: &[&str],
    env: &[(&str, &str)],
    stdin: impl AsRef<[u8]>,
) -> Output {
    let mut command = iqleb();
    for (name, value) in env {
        command.env(name, value);
    }
    let mut child = command
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn iqleb");
    let _ = child
        .stdin
        .take()
        .expect("piped stdin")
        .write_all(stdin.as_ref());
    child.wait_with_output().expect("wait for iqleb")
}
