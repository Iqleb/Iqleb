use std::process::Command;
use std::time::Duration;

use super::tool::run_within;

#[test]
fn a_tool_that_does_not_end_is_stopped_with_its_children() {
    let directory = tempfile::tempdir().unwrap();
    let late = directory.path().join("late");
    let error = run_within(
        Command::new("sh")
            .args(["-c", "(sleep 2; touch \"$0\") & wait"])
            .arg(&late),
        Duration::from_millis(300),
    )
    .unwrap_err();
    assert!(error.contains("ran longer than 300ms"), "{error}");
    std::thread::sleep(Duration::from_secs(3));
    assert!(!late.exists(), "a child of the tool kept running");
}

#[test]
fn the_output_and_the_failure_of_a_tool_are_reported() {
    let run = |script: &str| run_within(Command::new("sh").args(["-c", script]), LONG);
    assert_eq!(
        run("echo text; echo note >&2").unwrap(),
        ("text\n".to_owned(), "note\n".to_owned())
    );
    let error = run("echo reason >&2; exit 3").unwrap_err();
    assert!(error.contains("reason"), "{error}");
}

const LONG: Duration = Duration::from_secs(60);
