use std::process::Command;
use std::sync::mpsc::channel;
use std::time::Duration;

#[test]
fn a_pipe_that_took_the_place_of_a_file_is_opened_without_waiting_for_a_writer() {
    let folder = tempfile::tempdir().unwrap();
    let pipe = folder.path().join("pipe");
    assert!(Command::new("mkfifo")
        .arg(&pipe)
        .status()
        .unwrap()
        .success());
    let (done, opened) = channel();
    std::thread::spawn(move || done.send(super::open_without_waiting(&pipe).is_ok()));
    assert_eq!(opened.recv_timeout(Duration::from_secs(10)), Ok(true));
}
