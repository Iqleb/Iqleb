use super::support::*;
use iqleb_core::rich_content::Document;

const TEXT: &str = "--b\nContent-Type: text/plain\n\nfirst line\n";
const NESTED: &str = "--b\nContent-Type: multipart/alternative; boundary=c\n\n--c\nContent-Type: text/plain\n\nfirst line\n";

fn mixed(body: &str) -> Vec<u8> {
    message("Content-Type: multipart/mixed; boundary=b\n", body)
}

fn missing_closing_lines(document: &Document) -> Vec<String> {
    document
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.construct == "end of message")
        .map(|diagnostic| diagnostic.message.rsplit(' ').next().unwrap().to_owned())
        .collect()
}

#[test]
fn a_multipart_message_without_its_closing_line_is_noted() {
    for body in [
        TEXT.to_owned(),
        format!("{TEXT}--b\nContent-Type: application/pdf\n\n"),
    ] {
        let document = eml(mixed(&body));
        assert_eq!(missing_closing_lines(&document), ["1."], "{body}");
        assert!(paragraph_texts(&document).contains(&"first line".to_owned()));
    }
}

#[test]
fn each_missing_closing_line_of_a_nested_message_is_counted() {
    for (end, expected) in [
        ("--c--\n--b--\n", None),
        ("--c--\n", Some("1.")),
        ("--b--\n", Some("1.")),
        ("", Some("2.")),
    ] {
        let document = eml(mixed(&format!("{NESTED}{end}")));
        assert_eq!(
            missing_closing_lines(&document),
            expected.into_iter().collect::<Vec<_>>(),
            "ends in {end:?}"
        );
    }
}

#[test]
fn missing_closing_lines_add_up_across_the_messages_of_a_mailbox() {
    let one = |end: &str| {
        let message = String::from_utf8(mixed(&format!("{TEXT}{end}"))).unwrap();
        format!("From s@x Mon Oct 26 10:00:00 2026\n{message}\n")
    };
    let document = mbox(format!("{}{}{}", one(""), one("--b--\n"), one("")));
    assert_eq!(missing_closing_lines(&document), ["2."]);
}

#[test]
fn a_complete_message_and_one_without_parts_are_not_noted() {
    let plain = message("Content-Type: text/plain\n", "first line\n");
    for bytes in [
        plain,
        mixed(&format!("{TEXT}--b--")),
        mixed(&format!("{TEXT}--b--  \r\nepilogue\n")),
    ] {
        assert!(missing_closing_lines(&eml(bytes)).is_empty());
    }
}
