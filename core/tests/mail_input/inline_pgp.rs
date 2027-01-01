use super::support::{all_text, eml, message, refusal};
use iqleb_core::rich_content::MailKind;

const ARMOR: &str = "-----BEGIN PGP MESSAGE-----";
const HTML: &str = "Content-Type: text/html; charset=utf-8\n";
const MIXED: &str = "Content-Type: multipart/mixed; boundary=b\n";
const ALTERNATIVE: &str = "Content-Type: multipart/alternative; boundary=b\n";

fn assert_refused(headers: &str, body: &str) {
    let (code, text) = refusal(message(headers, body), MailKind::Eml);
    assert_eq!(code, "encrypted", "{headers}{body:.200}");
    assert!(text.contains("OpenPGP (inline PGP MESSAGE)"), "{text}");
}

#[test]
fn an_armor_line_past_the_first_64_kib_is_refused() {
    let body = format!(
        "{}{ARMOR}\n\nabc\n",
        "a line of a long preamble\n".repeat(4_000)
    );
    assert_refused("", &body);
}

#[test]
fn an_armor_line_in_an_html_part_is_refused() {
    for body in [
        format!("<pre>Hello\n{ARMOR}\n\nabc\n</pre>"),
        format!("<p>Hello<br>{ARMOR}<br><br>abc</p>"),
        format!("<div>Hello</div><div><span>{ARMOR}</span></div><div>abc</div>"),
        "<p>-----BEGIN PGP\nMESSAGE-----<br>abc</p>".to_owned(),
        format!("<table><tr><td>Hello</td><td>{ARMOR}<br>abc</td></tr></table>"),
    ] {
        assert_refused(HTML, &body);
    }
}

#[test]
fn an_armor_line_in_any_text_part_is_refused() {
    let armored = format!("--b\n\n{ARMOR}\n\nabc\n--b--\n");
    assert_refused(MIXED, &format!("--b\n\nHello\n{armored}"));
    let html = format!("--b\n{HTML}\n<p>{ARMOR}<br>abc</p>\n--b--\n");
    assert_refused(ALTERNATIVE, &format!("--b\n\nHello\n{html}"));
    assert_refused(ALTERNATIVE, &format!("--b\n\nHello\n{armored}"));
}

#[test]
fn an_armor_line_is_found_after_the_part_is_decoded() {
    assert_refused(
        "Content-Transfer-Encoding: quoted-printable\n",
        "Hello\n-----BEGIN PGP =\nMESSAGE-----\n\nabc\n",
    );
    assert_refused(
        "Content-Type: text/plain; charset=utf-16le\nContent-Transfer-Encoding: base64\n",
        "LQAtAC0ALQAtAEIARQBHAEkATgAgAFAARwBQACAATQBFAFMAUwBBAEcARQAtAC0ALQAtAC0ACgBhAGIAYwAKAA==\n",
    );
}

#[test]
fn an_html_part_is_checked_as_it_is_shown() {
    let utf16: Vec<u8> = format!("\u{feff}<p>Hello<br>{ARMOR}<br>abc</p>")
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    let mut bytes = message("Content-Type: text/html\n", "");
    bytes.extend(utf16);
    assert_eq!(refusal(&bytes, MailKind::Eml).0, "encrypted");
    for line in [
        "&#45;----BEGIN PGP MESSAGE-----",
        "-----BEGIN &#80;GP MESSAGE-----",
        "-----BEGIN <b>P</b>GP MESSAGE-----",
    ] {
        assert_refused(HTML, &format!("<p>{line}<br>abc</p>"));
    }
}

#[test]
fn a_dropped_control_character_does_not_hide_the_armor_line() {
    assert_refused("", &format!("\u{1}{ARMOR}\n\nabc\n"));
}

#[test]
fn an_alternative_that_is_not_shown_and_cannot_be_read_does_not_refuse_the_message() {
    let deep = format!("{}About PGP{}", "<div>".repeat(300), "</div>".repeat(300));
    let (code, _) = refusal(message(HTML, &deep), MailKind::Eml);
    assert_eq!(code, "limit-exceeded");
    let body = format!("--b\n\nHello\n--b\n{HTML}\n{deep}\n--b--\n");
    let text = all_text(&eml(message(ALTERNATIVE, &body)));
    assert!(text.contains("Hello") && !text.contains("PGP"), "{text}");
}

#[test]
fn an_indented_or_numbered_armor_line_is_refused() {
    assert_refused("", &format!("Hello\r\n  {ARMOR} \t\r\n\r\nabc\r\n"));
    assert_refused("", "-----BEGIN PGP MESSAGE, PART 1/2-----\n\nabc\n");
}

#[test]
fn text_that_only_mentions_the_armor_line_converts() {
    for (headers, body) in [
        ("", format!("Look for the line {ARMOR} in the file.\n")),
        ("", format!("{ARMOR} is the first line of the file.\n")),
        ("", format!("The first line is {ARMOR}\n")),
        (
            "",
            format!("You wrote:\n> {ARMOR}\n> abc\n\nI cannot read it.\n"),
        ),
        (
            HTML,
            format!("<p>Look for <code>{ARMOR}</code> in the file.</p>"),
        ),
    ] {
        let document = eml(message(headers, &body));
        assert!(all_text(&document).contains(ARMOR), "{body}");
    }
}

#[test]
fn other_armored_blocks_convert() {
    for kind in ["SIGNED MESSAGE", "PUBLIC KEY BLOCK", "SIGNATURE"] {
        let line = format!("-----BEGIN PGP {kind}-----");
        for (headers, body) in [
            ("", format!("{line}\n\nabc\n")),
            (HTML, format!("<pre>{line}\n\nabc\n</pre>")),
        ] {
            assert!(all_text(&eml(message(headers, &body))).contains(&line));
        }
    }
}

#[test]
fn an_attached_encrypted_file_is_listed() {
    let body = format!(
        "--b\n\nHello\n--b\nContent-Type: text/plain; name=note.asc\nContent-Disposition: attachment\n\n{ARMOR}\n\nabc\n--b--\n"
    );
    let text = all_text(&eml(message(MIXED, &body)));
    assert!(
        text.contains("Hello") && text.contains("note.asc"),
        "{text}"
    );
}
