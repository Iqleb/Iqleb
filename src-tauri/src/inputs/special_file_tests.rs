use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use crate::commands::image_thumbnail;
use crate::commands::inspect::inspect_recorded;
use crate::error::AppError;
use crate::known_inputs::KnownInputs;
use crate::test_exec::LockedSpawn;

pub(crate) fn within<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(work());
    });
    receiver
        .recv_timeout(Duration::from_secs(10))
        .expect("the call blocked instead of refusing the special file")
}

pub(crate) fn make_fifo(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    let status = Command::new("mkfifo")
        .arg(&path)
        .stdin(Stdio::null())
        .locked_spawn()
        .and_then(|mut child| child.wait())
        .expect("run mkfifo");
    assert!(status.success());
    path
}

fn inspect(path: &Path) -> Result<(), AppError> {
    let path = path.to_path_buf();
    within(move || {
        inspect_recorded(&KnownInputs::default(), &path, None, &Default::default()).map(drop)
    })
}

fn assert_refused(error: &AppError, path: &Path, kind: &str) {
    assert_eq!(error.kind, "io");
    assert!(error.message.contains(&path.display().to_string()));
    assert!(error.message.contains(kind), "{}", error.message);
    assert!(error.message.contains("regular file"), "{}", error.message);
}

#[test]
fn inspecting_a_fifo_is_refused_at_once() {
    let dir = tempfile::tempdir().expect("temp dir");
    let fifo = make_fifo(dir.path(), "pipe.csv");

    assert_refused(&inspect(&fifo).expect_err("fifo"), &fifo, "FIFO");
}

#[test]
fn inspecting_a_socket_is_refused_at_once() {
    let dir = tempfile::tempdir().expect("temp dir");
    let socket = dir.path().join("socket.csv");
    let _listener = UnixListener::bind(&socket).expect("bind socket");

    assert_refused(&inspect(&socket).expect_err("socket"), &socket, "socket");
}

#[test]
fn inspecting_a_symlink_to_a_fifo_is_refused_at_once() {
    let dir = tempfile::tempdir().expect("temp dir");
    let fifo = make_fifo(dir.path(), "pipe.csv");
    let link = dir.path().join("link.csv");
    std::os::unix::fs::symlink(&fifo, &link).expect("symlink");

    assert_refused(&inspect(&link).expect_err("link"), &link, "FIFO");
}

#[test]
fn a_thumbnail_of_a_fifo_is_refused_at_once() {
    let dir = tempfile::tempdir().expect("temp dir");
    let fifo = make_fifo(dir.path(), "pipe.png");
    let path = fifo.display().to_string();

    let error = within(move || tauri::async_runtime::block_on(image_thumbnail(path, None)))
        .map(drop)
        .expect_err("fifo");

    assert_refused(&error, &fifo, "FIFO");
}

#[test]
fn regular_files_and_links_to_them_still_inspect() {
    let dir = tempfile::tempdir().expect("temp dir");
    let file = dir.path().join("ok.csv");
    std::fs::write(&file, "a,b\n1,x\n").expect("write input");
    let link = dir.path().join("link.csv");
    std::os::unix::fs::symlink(&file, &link).expect("symlink");

    inspect(&file).expect("file");
    inspect(&link).expect("link");
}
