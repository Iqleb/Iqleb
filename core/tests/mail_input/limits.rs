use super::support::*;
use iqleb_core::rich_content::MailKind;
use iqleb_core::{IqlebError, OutputFormat};

#[test]
fn a_file_over_the_input_limit_is_refused_before_it_is_read() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let input = directory.path().join("huge.eml");
    std::fs::File::create(&input)
        .and_then(|file| file.set_len(64 * 1024 * 1024 + 1))
        .expect("sparse file");
    let output = directory.path().join("huge.md");
    match run(&input, &output, OutputFormat::Markdown).expect_err("refused") {
        IqlebError::DocumentRefused { code, stage, .. } => {
            assert_eq!((code, stage), ("limit-exceeded", "mail-input"));
        }
        other => panic!("unexpected error {other:?}"),
    }
    assert!(!output.exists());
}

#[test]
fn a_text_part_over_the_part_limit_is_refused() {
    let body = "a".repeat(17 * 1024 * 1024);
    let (code, message) = refusal(message("Content-Type: text/plain\n", &body), MailKind::Eml);
    assert_eq!(code, "limit-exceeded");
    assert!(message.contains("decoded part bytes"), "{message}");
}

#[test]
fn a_mailbox_over_the_message_limit_is_refused() {
    let mut mailbox = String::new();
    for index in 0..10_001 {
        mailbox.push_str(&format!(
            "From s@x Mon Oct 26 10:00:00 2026\nSubject: {index}\n\nb\n\n"
        ));
    }
    let (code, message) = refusal(mailbox, MailKind::Mbox);
    assert_eq!(code, "limit-exceeded");
    assert!(message.contains("mailbox messages"), "{message}");
}

#[test]
fn a_failed_conversion_leaves_no_output_behind() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let input = directory.path().join("bad.eml");
    std::fs::write(&input, "no headers at all\n").expect("write");
    let output = directory.path().join("bad.md");
    assert!(run(&input, &output, OutputFormat::Markdown).is_err());
    assert!(!output.exists());
}

#[test]
fn a_text_part_of_exactly_the_part_limit_is_read() {
    let mut body = "a".repeat(16 * 1024 * 1024 - 1);
    body.push('\n');
    let document = eml(message("Content-Type: text/plain\n", &body));
    assert!(all_text(&document).contains("aaaaaaaa"));
}
