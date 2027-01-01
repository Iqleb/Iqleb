use crate::common::{iqleb, listing as entries, run_on, stderr_of, stdout_of, write_file};
use std::path::Path;
use std::process::Output;

const MAILBOX: &[u8] = include_bytes!("../../core/tests/fixtures/mail/mboxrd.mbox");
const MIXED: &str = "From a@x Mon Oct 26 10:00:00 2026\nFrom: a@x\nSubject: ok\n\nfine\n\nFrom b@x Mon Oct 26 10:01:00 2026\nFrom: b@x\nContent-Type: multipart/encrypted; boundary=e\n\n--e\n\nx\n--e--\n\nFrom c@x Mon Oct 26 10:02:00 2026\nFrom: c@x\nSubject: after\n\nlast\n";

fn run(args: &[&str], input: &Path) -> Output {
    iqleb()
        .arg("convert")
        .args(args)
        .arg(input)
        .output()
        .expect("run iqleb")
}

#[test]
fn message_all_writes_one_numbered_file_per_message() {
    let directory = tempfile::tempdir().unwrap();
    let input = write_file(directory.path(), "inbox.mbox", MAILBOX);
    let output = run(&["--message", "all", "--to", "markdown"], &input);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(
        entries(directory.path()),
        [
            "inbox-0001.md",
            "inbox-0002.md",
            "inbox-0003.md",
            "inbox-0004.md",
            "inbox.mbox"
        ]
    );
    assert!(
        stdout_of(&output).contains("4 messages converted"),
        "{}",
        stdout_of(&output)
    );
    let second = std::fs::read_to_string(directory.path().join("inbox-0002.md")).unwrap();
    assert!(
        second.contains("Message 2 of 4: Message number 2"),
        "{second}"
    );
    assert!(!second.contains("Message number 3"), "{second}");
}

#[test]
fn the_other_spellings_fan_out_too() {
    for flag in ["--sheet", "--table"] {
        let directory = tempfile::tempdir().unwrap();
        let input = write_file(directory.path(), "inbox.mbox", MAILBOX);
        let output = run(&[flag, "all", "--to", "plain-text"], &input);
        assert!(output.status.success(), "{flag}: {}", stderr_of(&output));
        assert!(directory.path().join("inbox-0004.txt").is_file(), "{flag}");
    }
}

#[test]
fn one_message_is_selected_by_name_or_zero_based_index() {
    let directory = tempfile::tempdir().unwrap();
    let input = write_file(directory.path(), "inbox.mbox", MAILBOX);
    for (selector, destination) in [("0003", "by-name.txt"), ("2", "by-index.txt")] {
        let target = directory.path().join(destination);
        let output = run(
            &[
                "--message",
                selector,
                "--to",
                "plain-text",
                "-o",
                target.to_str().unwrap(),
            ],
            &input,
        );
        assert!(
            output.status.success(),
            "{selector}: {}",
            stderr_of(&output)
        );
        let text = std::fs::read_to_string(&target).unwrap();
        assert!(text.contains("Message 3 of 4: Message number 3"), "{text}");
    }
}

#[test]
fn a_message_outside_the_mailbox_is_refused_and_writes_nothing() {
    let directory = tempfile::tempdir().unwrap();
    let input = write_file(directory.path(), "inbox.mbox", MAILBOX);
    let output = run(&["--message", "7", "--to", "markdown"], &input);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr_of(&output).contains("selector-out-of-range"),
        "{}",
        stderr_of(&output)
    );
    assert_eq!(entries(directory.path()), ["inbox.mbox"]);
}

#[test]
fn all_cannot_be_combined_with_one_output_name() {
    let directory = tempfile::tempdir().unwrap();
    let input = write_file(directory.path(), "inbox.mbox", MAILBOX);
    let target = directory.path().join("all.md");
    let output = run(
        &[
            "--message",
            "all",
            "--to",
            "markdown",
            "-o",
            target.to_str().unwrap(),
        ],
        &input,
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr_of(&output).contains("'all' for --message writes one file per message"),
        "{}",
        stderr_of(&output)
    );
}

#[test]
fn an_unreadable_message_is_reported_for_its_own_output_and_the_rest_convert() {
    let directory = tempfile::tempdir().unwrap();
    let input = write_file(directory.path(), "inbox.mbox", MIXED);
    let output = run(&["--message", "all", "--to", "plain-text"], &input);
    assert_eq!(output.status.code(), Some(1), "{}", stderr_of(&output));
    assert!(
        stderr_of(&output).contains("inbox-0002.txt") || stderr_of(&output).contains("encrypted")
    );
    assert_eq!(
        entries(directory.path()),
        ["inbox-0001.txt", "inbox-0003.txt", "inbox.mbox"]
    );
}

#[test]
fn the_fanout_ceiling_refuses_a_mailbox_with_more_messages() {
    let directory = tempfile::tempdir().unwrap();
    let input = write_file(directory.path(), "inbox.mbox", MAILBOX);
    let output = iqleb()
        .env("IQLEB_FANOUT_TEST_MAX_OUTPUTS", "2")
        .args(["convert", "--message", "all", "--to", "markdown"])
        .arg(&input)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr_of(&output).contains("--message all") && stderr_of(&output).contains("4 messages"),
        "{}",
        stderr_of(&output)
    );
    assert_eq!(entries(directory.path()), ["inbox.mbox"]);
}

#[test]
fn existing_outputs_are_protected_like_any_fanout() {
    let directory = tempfile::tempdir().unwrap();
    let input = write_file(directory.path(), "inbox.mbox", MAILBOX);
    write_file(directory.path(), "inbox-0002.md", "keep");
    let output = run(
        &["--message", "all", "--to", "markdown", "--skip-existing"],
        &input,
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(
        std::fs::read_to_string(directory.path().join("inbox-0002.md")).unwrap(),
        "keep"
    );
    assert!(directory.path().join("inbox-0003.md").is_file());
}

#[test]
fn inspect_lists_messages_and_refuses_a_selector() {
    let directory = tempfile::tempdir().unwrap();
    let input = write_file(directory.path(), "inbox.mbox", MAILBOX);
    let listed = run_on(&["inspect", "--list-sheets"], &input);
    assert!(listed.status.success(), "{}", stderr_of(&listed));
    assert!(
        stdout_of(&listed).contains("0004"),
        "{}",
        stdout_of(&listed)
    );
    let selected = run_on(&["inspect", "--message", "1"], &input);
    assert_eq!(selected.status.code(), Some(1));
    assert!(
        stderr_of(&selected).contains("whole mailbox"),
        "{}",
        stderr_of(&selected)
    );
}

#[test]
fn an_eml_has_nothing_to_select() {
    let directory = tempfile::tempdir().unwrap();
    let input = write_file(directory.path(), "one.eml", "From: a@x\nSubject: s\n\nb\n");
    let output = run(&["--message", "all", "--to", "markdown"], &input);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr_of(&output).contains("only applies to"),
        "{}",
        stderr_of(&output)
    );
}
