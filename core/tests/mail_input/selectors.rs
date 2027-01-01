use super::support::*;
use iqleb_core::{
    check_listed_selector, convert, ConvertOptions, InputFormat, IqlebError, OutputFormat,
    SheetSelector,
};
use std::path::{Path, PathBuf};

fn stage(directory: &Path) -> PathBuf {
    let path = directory.join("inbox.mbox");
    std::fs::write(&path, fixture_bytes("mboxrd.mbox")).expect("write mailbox");
    path
}

#[test]
fn a_numeric_selector_that_names_no_message_falls_back_to_its_index() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let input = stage(directory.path());
    let output = directory.path().join("one.txt");
    let options = ConvertOptions {
        to: OutputFormat::PlainText,
        sheet: Some(SheetSelector::Numeric {
            text: "3".to_owned(),
            index: 2,
        }),
        ..ConvertOptions::default()
    };
    convert(&input, &output, &options, |_| {}).expect("converts");
    let text = std::fs::read_to_string(output).expect("output");
    assert!(text.contains("Message 3 of 4: Message number 3"), "{text}");
}

#[test]
fn an_index_one_past_the_last_message_is_refused_by_the_selector_check() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let input = stage(directory.path());
    match check_listed_selector(&input, InputFormat::Mbox, &SheetSelector::Index(4))
        .expect_err("refused")
    {
        IqlebError::DocumentRefused { code, stage, .. } => {
            assert_eq!(code, "selector-out-of-range");
            assert_eq!(stage, "mail-select");
        }
        other => panic!("unexpected error {other:?}"),
    }
    check_listed_selector(&input, InputFormat::Mbox, &SheetSelector::Index(3)).expect("last");
}

#[test]
fn the_all_selector_is_accepted_for_a_mailbox() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let input = stage(directory.path());
    check_listed_selector(&input, InputFormat::Mbox, &SheetSelector::All).expect("all");
}
