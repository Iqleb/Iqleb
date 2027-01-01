use super::support::*;
use std::env;
use std::path::Path;
use std::process::Command;

#[test]
fn the_unprivileged_test_binary_copy_is_executable_by_everyone_and_removed_on_drop() {
    use std::os::unix::fs::PermissionsExt;
    let copy = TestBinaryCopy::new();
    let (dir, exe) = (copy.dir.clone(), copy.exe.clone());
    let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!((mode(&dir), mode(&exe)), (0o755, 0o755));
    assert!(dir.starts_with(env::temp_dir()));
    drop(copy);
    assert!(!dir.exists());
}

#[test]
fn starting_a_test_binary_copy_waits_for_a_writer_that_is_still_open() {
    let copy = TestBinaryCopy::new();
    let writer = std::fs::OpenOptions::new()
        .append(true)
        .open(&copy.exe)
        .unwrap();
    let release = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(100));
        drop(writer);
    });
    let output = output_retrying_text_file_busy(Command::new(&copy.exe).arg("--list"));
    release.join().unwrap();
    assert!(output.unwrap().status.success());
}

#[test]
fn starting_a_test_binary_copy_reports_errors_other_than_text_file_busy() {
    let (output, attempts) =
        output_counting_attempts(&mut Command::new("/nonexistent/sqlite-test"));
    assert_eq!(output.unwrap_err().kind(), std::io::ErrorKind::NotFound);
    assert_eq!(attempts, 1);
}
