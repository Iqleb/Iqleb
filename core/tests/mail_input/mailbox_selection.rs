use super::support::*;
use crate::common::write_file as stage;
use iqleb_core::rich_content::read_mailbox_message;
use iqleb_core::{convert, sheets, ConvertOptions, OutputFormat, SheetSelector};
use std::path::Path;

fn mailbox(count: usize) -> String {
    (1..=count)
        .map(|number| {
            format!(
                "From s@x Mon Oct 26 10:0{number}:00 2026\nFrom: s@x\nSubject: subject {number}\n\nbody {number}\n\n"
            )
        })
        .collect()
}

fn convert_with(input: &Path, selector: SheetSelector) -> String {
    let output = input.with_extension("txt");
    let options = ConvertOptions {
        to: OutputFormat::PlainText,
        sheet: Some(selector),
        ..ConvertOptions::default()
    };
    convert(input, &output, &options, |_| {}).expect("converts");
    std::fs::read_to_string(output).expect("output")
}

#[test]
fn two_mailboxes_read_one_after_the_other_are_not_mixed_up() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let first = stage(directory.path(), "first.mbox", mailbox(2));
    let second = stage(directory.path(), "second.mbox", mailbox(3));
    assert_eq!(sheets(&first).expect("lists").len(), 2);
    assert_eq!(sheets(&second).expect("lists").len(), 3);
    assert_eq!(sheets(&first).expect("lists").len(), 2);
}

#[test]
fn a_selected_message_is_numbered_by_its_place_in_the_mailbox() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let input = stage(directory.path(), "inbox.mbox", mailbox(3));
    let text = convert_with(&input, SheetSelector::Index(1));
    assert!(text.contains("Message 2 of 3: subject 2"), "{text}");
}

#[test]
fn a_byte_order_mark_does_not_disturb_the_selected_first_message() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(mailbox(2).as_bytes());
    let input = stage(directory.path(), "bom.mbox", bytes);
    let report = read_mailbox_message(&input, 0, &|| false).expect("reads");
    assert!(
        !reasons(&report.document).contains(&"mail-header-malformed".to_owned()),
        "{:?}",
        reasons(&report.document)
    );
}

#[test]
fn a_selector_on_a_single_message_file_is_ignored() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let input = stage(
        directory.path(),
        "one.eml",
        message("Content-Type: text/plain\n", "only body\n"),
    );
    let text = convert_with(&input, SheetSelector::Index(0));
    assert!(text.contains("only body"), "{text}");
    assert!(!text.contains("Message 1 of 1"), "{text}");
}

#[test]
fn the_all_selector_converts_every_message_into_one_output() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let input = stage(directory.path(), "inbox.mbox", mailbox(2));
    let text = convert_with(&input, SheetSelector::All);
    assert!(
        text.contains("Message 1 of 2") && text.contains("Message 2 of 2"),
        "{text}"
    );
}
