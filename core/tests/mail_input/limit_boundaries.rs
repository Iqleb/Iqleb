use super::support::*;
use iqleb_core::rich_content::MailKind;

const HEADER_BLOCK_LIMIT: usize = 256 * 1024;
const FIELD_LIMIT: usize = 64 * 1024;

fn nested_multiparts(levels: usize) -> Vec<u8> {
    let mut body = String::new();
    for index in 0..levels - 1 {
        body.push_str(&format!(
            "--b{index}\nContent-Type: multipart/mixed; boundary=b{}\n\n",
            index + 1
        ));
    }
    body.push_str(&format!(
        "--b{}\nContent-Type: text/plain\n\nleaf text\n",
        levels - 1
    ));
    message("Content-Type: multipart/mixed; boundary=b0\n", &body)
}

fn empty_parts(count: usize) -> Vec<u8> {
    let mut body = "--x\n\n".repeat(count);
    body.push_str("--x--\n");
    message("Content-Type: multipart/mixed; boundary=x\n", &body)
}

fn header_block_of(length: usize) -> String {
    let mut headers = String::from("From: a@example.com\n");
    while length - headers.len() >= 1010 {
        headers.push_str(&format!("X-Pad: {}\n", "p".repeat(993)));
    }
    let rest = length - headers.len();
    headers.push_str(&format!("X-Rest: {}\n", "r".repeat(rest - 9)));
    assert_eq!(headers.len(), length);
    headers
}

#[test]
fn nesting_at_the_depth_limit_is_read_and_one_level_deeper_is_refused() {
    assert!(all_text(&eml(nested_multiparts(16))).contains("leaf text"));
    let (code, message) = refusal(nested_multiparts(17), MailKind::Eml);
    assert_eq!(code, "limit-exceeded");
    assert!(message.contains("MIME nesting depth"), "{message}");
}

#[test]
fn a_message_of_exactly_the_part_limit_is_read_and_one_more_part_is_refused() {
    eml(empty_parts(999));
    let (code, message) = refusal(empty_parts(1_000), MailKind::Eml);
    assert_eq!(code, "limit-exceeded");
    assert!(message.contains("MIME parts"), "{message}");
}

#[test]
fn a_header_block_of_exactly_the_limit_is_read_and_one_byte_more_is_refused() {
    let mut exact = header_block_of(HEADER_BLOCK_LIMIT);
    exact.push_str("\nbody\n");
    eml(exact);
    let mut over = header_block_of(HEADER_BLOCK_LIMIT + 1);
    over.push_str("\nbody\n");
    let (code, message) = refusal(over, MailKind::Eml);
    assert_eq!(code, "limit-exceeded");
    assert!(message.contains("header block bytes"), "{message}");
}

#[test]
fn exactly_the_field_limit_of_header_fields_is_read_and_one_more_is_refused() {
    let fields = |count: usize| {
        let mut bytes = String::from("From: a@example.com\n");
        for index in 1..count {
            bytes.push_str(&format!("X-{index}: v\n"));
        }
        bytes.push_str("\nbody\n");
        bytes
    };
    eml(fields(1_000));
    let (code, message) = refusal(fields(1_001), MailKind::Eml);
    assert_eq!(code, "limit-exceeded");
    assert!(message.contains("header fields"), "{message}");
}

#[test]
fn a_folded_field_of_exactly_the_byte_limit_is_read_and_one_byte_more_is_refused() {
    let folded = |tail: usize| {
        format!(
            "From: a@example.com\nSubject: {}\n {}\n\nbody\n",
            "s".repeat(FIELD_LIMIT / 2),
            "t".repeat(tail)
        )
    };
    let exact = FIELD_LIMIT - FIELD_LIMIT / 2 - 1;
    let document = eml(folded(exact));
    assert!(paragraph_texts(&document)[0].ends_with("ttt"));
    let (code, message) = refusal(folded(exact + 1), MailKind::Eml);
    assert_eq!(code, "limit-exceeded");
    assert!(message.contains("header field bytes"), "{message}");
}

#[test]
fn a_single_line_field_of_exactly_the_byte_limit_is_read_and_longer_is_skipped() {
    let single = |length: usize| {
        format!(
            "From: a@example.com\nSubject: {}\n\nbody\n",
            "s".repeat(length)
        )
    };
    let exact = eml(single(FIELD_LIMIT));
    assert_eq!(paragraph_texts(&exact)[0].len(), FIELD_LIMIT);
    let longer = eml(single(FIELD_LIMIT + 1));
    assert_eq!(paragraph_texts(&longer)[0], "(no subject)");
    assert!(reasons(&longer).contains(&"mail-header-malformed".to_owned()));
}
