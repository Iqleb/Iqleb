use iqleb_core::rich_content::MailKind;

use super::support::*;

const UUENCODED: &str = "begin 644 a.txt\n%:&5L;&\\\n`\nend\n";

fn read(encoding: &str, body: &str) -> String {
    all_text(&eml(message(
        &format!(
            "Content-Type: text/plain; charset=utf-8\nContent-Transfer-Encoding: {encoding}\n"
        ),
        body,
    )))
}

fn body(encoding: &str, body: &str) -> String {
    let document = eml(message(
        &format!(
            "Content-Type: text/plain; charset=utf-8\nContent-Transfer-Encoding: {encoding}\n"
        ),
        body,
    ));
    assert!(reasons(&document).is_empty(), "{:?}", reasons(&document));
    paragraph_texts(&document)[2..].join("\n")
}

fn listed(encoding: &str, body: &str) -> String {
    all_text(&eml(message(
        &format!(
            "Content-Type: application/octet-stream; name=a.bin\nContent-Transfer-Encoding: {encoding}\n"
        ),
        body,
    )))
}

#[test]
fn a_uuencoded_body_is_decoded_under_each_of_its_names() {
    for name in ["x-uuencode", "x-uue", "uuencode", "X-UU"] {
        assert_eq!(body(name, UUENCODED), "hello", "{name}");
    }
}

#[test]
fn uuencoded_lines_decode_with_a_checksum_spaces_and_carriage_returns() {
    assert_eq!(
        body(
            "x-uuencode",
            "begin 644 a\r\n#86)C\r\n#86)CX\r\n \r\nend\r\n"
        ),
        "abcabc"
    );
    assert_eq!(body("x-uuencode", "begin 644 a\n#04 B\n"), "A@\"");
}

#[test]
fn a_uuencoded_line_that_lost_its_trailing_spaces_keeps_its_length() {
    assert!(listed("x-uuencode", "begin 644 a\n#\nend\n").contains(" — 3 B"));
}

#[test]
fn a_uuencoded_line_that_ends_in_encoded_zeros_is_decoded() {
    let zeros = format!("begin 644 a\nM{}\n \nend\n", " ".repeat(60));
    assert!(listed("x-uuencode", &zeros).contains(" — 45 B"));
}

#[test]
fn a_full_uuencoded_line_of_45_bytes_is_decoded_and_a_longer_one_is_not() {
    let full = format!("begin 644 a\nM{}\n`\nend\n", "86)C".repeat(15));
    assert_eq!(body("x-uuencode", &full), "abc".repeat(15));
    let longer = format!("begin 644 a\nN{}\n`\nend\n", "86)C".repeat(16));
    assert!(read("x-uuencode", &longer).contains("(unnamed) — text/plain"));
}

#[test]
fn a_uuencoded_body_without_an_end_line_keeps_what_it_holds() {
    assert_eq!(body("x-uuencode", "begin 644 a\n#86)C\n"), "abc");
}

#[test]
fn a_malformed_uuencoded_body_is_listed_instead_of_losing_lines() {
    for text in [
        "just words\n",
        "words before\nbegin 644 a\n#86)C\n`\nend\n",
        "begin 644 a\n#86)C\n`\nend\nwords after\n",
        "begin 644 a\n#86)C\nwords inside\n`\nend\n",
        "begin 644 a\n#86)C\n INDENTED WORDS\n`\nend\n",
        "begin 644 a\n#86)C\nTHANKS\n`\nend\n",
        "begin 644 a\n#86)C\nBEST\n`\nend\n",
        "begin 644 a\n#86)C\n'86)C\n`\nend\n",
        "begin 644 a\n#86~C\n`\nend\n",
    ] {
        let read = read("x-uuencode", text);
        let line = format!("(unnamed) — text/plain — {} B", text.len());
        assert!(read.contains(&line), "{text}: {read}");
        assert!(!read.contains("86"), "{read}");
    }
}

#[test]
fn an_encoding_name_ends_at_a_semicolon() {
    assert_eq!(body("quoted-printable;", "h=C3=A9\n"), "hé");
    assert_eq!(body("base64;", "aGVsbG8=\n"), "hello");
}

#[test]
fn quoted_printable_written_with_a_space_is_decoded() {
    assert_eq!(body("quoted printable", "h=C3=A9\n"), "hé");
}

#[test]
fn a_soft_line_break_with_padding_joins_the_lines() {
    assert_eq!(body("quoted-printable", "one=  \n two\n"), "one two");
    assert_eq!(body("quoted-printable", "one=\t \r\n two=  "), "one two");
}

#[test]
fn an_equals_sign_before_spaces_and_text_stays() {
    assert_eq!(body("quoted-printable", "a=  b\n"), "a=  b");
}

#[test]
fn a_text_part_in_an_unknown_encoding_is_shown_as_written_with_a_note() {
    for name in ["utf-8", "us-ascii", "none", "7bit,", "\"7bit\"", "x-gzip64"] {
        let document = eml(message(
            &format!("Content-Type: text/plain\nContent-Transfer-Encoding: {name}\n"),
            "a=20b\n",
        ));
        assert_eq!(paragraph_texts(&document)[2], "a=20b", "{name}");
        assert_eq!(reasons(&document), ["mail-encoding-unknown"], "{name}");
    }
}

#[test]
fn an_attachment_in_an_unknown_encoding_is_listed_without_a_header_note() {
    let document = eml(message(
        "Content-Type: application/octet-stream\nContent-Transfer-Encoding: x-gzip64\n",
        "H4sIAAAA",
    ));
    assert_eq!(reasons(&document), ["mail-attachments-listed"]);
}

#[test]
fn unencoded_bodies_are_shown_under_the_common_misspellings() {
    for name in [
        "", "7bit", "8BIT", "binary", "7-bit", "8-bit", "7 bit", "8 bit", "7bits", "8bits",
    ] {
        assert_eq!(body(name, "a=20b\n"), "a=20b", "{name}");
    }
}

#[test]
fn an_attachment_is_listed_with_its_decoded_size() {
    assert!(listed("quoted-printable", "=C3=A9=C3=A9")
        .contains("a.bin — application/octet-stream — 4 B"));
    assert!(listed("quoted-printable", "a=  \nb").contains(" — 2 B"));
    assert!(listed("x-uuencode", UUENCODED).contains(" — 5 B"));
    assert!(listed("x-uuencode", "\n").contains(" — 0 B"));
    assert!(listed("x-uuencode", "no block").contains(" — 8 B"));
    assert!(listed("x-gzip64", "H4sIAAAA").contains(" — 8 B"));
    assert!(listed("8bit", "a=20").contains(" — 4 B"));
}

#[test]
fn a_uuencoded_body_that_expands_past_the_part_limit_is_refused() {
    let line = "#\n";
    let mut text = "begin 644 a\n".to_owned();
    text.push_str(&line.repeat(16 * 1024 * 1024 / 3));
    let headers = "Content-Type: text/plain\nContent-Transfer-Encoding: x-uuencode\n";
    eml(message(headers, &text));
    text.push_str(line);
    let (code, reason) = refusal(message(headers, &text), MailKind::Eml);
    assert_eq!(code, "limit-exceeded");
    assert!(reason.contains("decoded part bytes"), "{reason}");
}
