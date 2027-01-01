use crate::common::{iqleb, stderr_of, write_file};
use std::os::unix::fs::symlink;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

fn run_bounded(command: &mut Command) -> Output {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn iqleb");
    let deadline = Instant::now() + Duration::from_secs(10);
    while child.try_wait().expect("poll iqleb").is_none() {
        if Instant::now() > deadline {
            child.kill().expect("kill iqleb");
            child.wait().expect("reap iqleb");
            panic!("iqleb did not finish within 10 seconds");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    child.wait_with_output().expect("collect iqleb output")
}

fn make_fifo(path: &Path) {
    let made = Command::new("mkfifo")
        .arg(path)
        .status()
        .expect("run mkfifo");
    assert!(made.success(), "mkfifo {}", path.display());
}

fn assert_refused(output: &Output, path: &Path, kind: &str) {
    let stderr = stderr_of(output);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert!(
        stderr.contains(&format!(
            "'{}' is {kind}, not a regular file; pipe it in with '-' instead.",
            path.display()
        )),
        "{stderr}"
    );
}

#[test]
fn a_fifo_input_is_refused_by_convert_and_inspect() {
    let dir = tempfile::tempdir().unwrap();
    let fifo = dir.path().join("x.csv");
    make_fifo(&fifo);

    let convert = run_bounded(
        iqleb()
            .args(["convert", "--to", "json", "-o", "-"])
            .arg(&fifo),
    );
    assert_refused(&convert, &fifo, "a FIFO");
    let to_file = run_bounded(iqleb().args(["convert", "--to", "json"]).arg(&fifo));
    assert_refused(&to_file, &fifo, "a FIFO");
    let inspect = run_bounded(iqleb().arg("inspect").arg(&fifo));
    assert_refused(&inspect, &fifo, "a FIFO");
    let sheets = run_bounded(iqleb().arg("inspect").arg(&fifo).arg("--list-sheets"));
    assert_refused(&sheets, &fifo, "a FIFO");
    let every_sheet = run_bounded(
        iqleb()
            .args(["convert", "--sheet", "all", "--to", "csv"])
            .arg(&fifo),
    );
    assert!(!every_sheet.status.success());
    assert!(stderr_of(&every_sheet).contains("not a regular file"));
}

#[test]
fn a_symlink_to_a_fifo_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let fifo = dir.path().join("pipe");
    make_fifo(&fifo);
    let link = dir.path().join("x.csv");
    symlink(&fifo, &link).unwrap();

    let output = run_bounded(iqleb().args(["convert", "--to", "json"]).arg(&link));
    assert_refused(&output, &link, "a FIFO");
}

#[test]
fn a_socket_input_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("x.csv");
    let _listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();

    let output = run_bounded(iqleb().args(["convert", "--to", "json"]).arg(&socket));
    assert_refused(&output, &socket, "a socket");
}

#[test]
fn a_character_device_input_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let link = dir.path().join("x.csv");
    symlink("/dev/null", &link).unwrap();

    let output = run_bounded(iqleb().args(["convert", "--to", "json"]).arg(&link));
    assert_refused(&output, &link, "a character device");
}

#[test]
fn in_a_batch_only_the_non_regular_input_fails() {
    let dir = tempfile::tempdir().unwrap();
    let fifo = dir.path().join("a.csv");
    make_fifo(&fifo);
    let good = write_file(dir.path(), "b.csv", "id,name\n1,Amina\n");

    let output = run_bounded(
        iqleb()
            .args(["convert", "--to", "json"])
            .arg(&fifo)
            .arg(&good),
    );

    assert!(!output.status.success());
    assert!(
        stderr_of(&output).contains("not a regular file"),
        "{}",
        stderr_of(&output)
    );
    assert!(dir.path().join("b.json").exists());
    assert!(!dir.path().join("a.json").exists());
}

#[test]
fn a_symlink_to_a_regular_file_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    let target = write_file(dir.path(), "real.dat", "id,name\n1,Amina\n");
    let link = dir.path().join("x.csv");
    symlink(&target, &link).unwrap();

    let output = run_bounded(
        iqleb()
            .args(["convert", "--to", "json", "-o", "-"])
            .arg(&link),
    );

    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(String::from_utf8_lossy(&output.stdout).contains("Amina"));
}
