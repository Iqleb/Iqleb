use super::support::*;
use iqleb_core::{convert, sheets, ConvertOptions, IqlebError, OutputFormat, SheetSelector};
use std::path::{Path, PathBuf};

fn stage(directory: &Path, bytes: impl AsRef<[u8]>) -> PathBuf {
    let path = directory.join("inbox.mbox");
    std::fs::write(&path, bytes).expect("write mailbox");
    path
}

fn convert_message(input: &Path, selector: SheetSelector) -> Result<String, IqlebError> {
    let output = input.with_extension("txt");
    let options = ConvertOptions {
        to: OutputFormat::PlainText,
        sheet: Some(selector),
        ..ConvertOptions::default()
    };
    convert(input, &output, &options, |_| {})?;
    Ok(std::fs::read_to_string(output).expect("output"))
}

fn mailbox(count: usize) -> String {
    (1..=count)
        .map(|number| {
            format!("From s@x Mon Oct 26 10:00:00 2026\nFrom: s{number}@x\nSubject: number {number}\n\nbody {number}\n\n")
        })
        .collect()
}

#[test]
fn a_mailbox_lists_one_zero_padded_name_per_message() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let input = stage(directory.path(), fixture_bytes("mboxrd.mbox"));
    let listed = sheets(&input).expect("lists");
    assert!(listed
        .iter()
        .all(|sheet| !sheet.hidden && sheet.kind.holds_cells()));
    let names: Vec<String> = listed.into_iter().map(|sheet| sheet.name).collect();
    assert_eq!(names, ["0001", "0002", "0003", "0004"]);
}

#[test]
fn names_widen_with_the_mailbox() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let input = stage(directory.path(), mailbox(10_000));
    let listed = sheets(&input).expect("lists");
    assert_eq!(listed.len(), 10_000);
    assert_eq!(listed[0].name, "00001");
    assert_eq!(listed[9_999].name, "10000");
}

#[test]
fn a_selector_picks_one_message_by_name_or_zero_based_index() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let input = stage(directory.path(), fixture_bytes("mboxrd.mbox"));
    for selector in [
        SheetSelector::Name("0003".to_owned()),
        SheetSelector::Numeric {
            text: "0003".to_owned(),
            index: 3,
        },
        SheetSelector::Index(2),
    ] {
        let text = convert_message(&input, selector).expect("converts");
        assert!(text.contains("Message 3 of 4: Message number 3"), "{text}");
        assert!(!text.contains("Message number 2"), "{text}");
    }
}

#[test]
fn a_selected_message_keeps_its_title_and_author() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let input = stage(directory.path(), fixture_bytes("mboxrd.mbox"));
    let output = directory.path().join("one.html");
    let options = ConvertOptions {
        to: OutputFormat::Html,
        sheet: Some(SheetSelector::Index(1)),
        ..ConvertOptions::default()
    };
    convert(&input, &output, &options, |_| {}).expect("converts");
    let html = std::fs::read_to_string(output).expect("html");
    assert!(html.contains("<title>"), "{html}");
    assert!(html.contains("sender2@example.com"), "{html}");
}

#[test]
fn a_selector_outside_the_mailbox_is_refused_before_any_output() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let input = stage(directory.path(), fixture_bytes("mboxrd.mbox"));
    for selector in [
        SheetSelector::Index(4),
        SheetSelector::Name("0005".to_owned()),
        SheetSelector::Name("subject".to_owned()),
    ] {
        match convert_message(&input, selector).expect_err("refused") {
            IqlebError::DocumentRefused { code, .. } => assert_eq!(code, "selector-out-of-range"),
            other => panic!("unexpected error {other:?}"),
        }
        assert!(!input.with_extension("txt").exists());
    }
}

#[test]
fn an_unreadable_selected_message_is_refused_not_replaced_by_a_marker() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let input = stage(
        directory.path(),
        "From a@x Mon Oct 26 10:00:00 2026\nFrom: a@x\nSubject: ok\n\nfine\n\nFrom b@x Mon Oct 26 10:01:00 2026\nFrom: b@x\nContent-Type: multipart/encrypted; boundary=e\n\n--e\n\nx\n--e--\n",
    );
    assert!(convert_message(&input, SheetSelector::Index(0))
        .expect("readable")
        .contains("fine"));
    match convert_message(&input, SheetSelector::Index(1)).expect_err("refused") {
        IqlebError::DocumentRefused { code, .. } => assert_eq!(code, "encrypted"),
        other => panic!("unexpected error {other:?}"),
    }
}

#[test]
fn a_changed_mailbox_is_read_again_not_served_from_the_last_read() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let input = stage(directory.path(), mailbox(2));
    assert!(convert_message(&input, SheetSelector::Index(1))
        .expect("converts")
        .contains("body 2"));
    std::fs::write(&input, mailbox(3).replace("body 2", "changed 2")).expect("rewrite");
    assert!(convert_message(&input, SheetSelector::Index(1))
        .expect("converts")
        .contains("changed 2"));
    assert_eq!(sheets(&input).expect("lists").len(), 3);
}

#[test]
fn without_a_selector_the_mailbox_stays_one_output() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let input = stage(directory.path(), fixture_bytes("mboxrd.mbox"));
    let output = directory.path().join("all.txt");
    convert(
        &input,
        &output,
        &ConvertOptions {
            to: OutputFormat::PlainText,
            ..ConvertOptions::default()
        },
        |_| {},
    )
    .expect("converts");
    let text = std::fs::read_to_string(output).expect("text");
    assert!(
        text.contains("Message 1 of 4") && text.contains("Message 4 of 4"),
        "{text}"
    );
}
