use super::support::*;

fn body_of(headers: &str, body: &str) -> String {
    paragraph_texts(&eml(message(headers, body))).remove(2)
}

const QUOTED_PRINTABLE: &str =
    "Content-Type: text/plain; charset=utf-8\nContent-Transfer-Encoding: quoted-printable\n";

#[test]
fn a_quoted_printable_body_ending_in_a_lone_equals_sign_drops_it() {
    assert_eq!(body_of(QUOTED_PRINTABLE, "abc="), "abc");
}

#[test]
fn a_quoted_printable_soft_break_with_a_carriage_return_joins_the_lines() {
    assert_eq!(body_of(QUOTED_PRINTABLE, "a=\r\nb\r\n"), "ab");
}

#[test]
fn a_quoted_printable_escape_with_lowercase_hex_digits_decodes() {
    assert_eq!(body_of(QUOTED_PRINTABLE, "caf=c3=a9\n"), "café");
}

#[test]
fn a_q_encoded_word_with_a_bad_escape_keeps_every_character() {
    assert_eq!(subject_of("Subject: =?utf-8?Q?a=zzb?="), "a=zzb");
}

#[test]
fn base64_plus_and_slash_decode_to_their_own_values() {
    assert_eq!(
        body_of(
            "Content-Type: text/plain; charset=windows-1252\nContent-Transfer-Encoding: base64\n",
            "+/+/\n"
        ),
        "ûÿ¿"
    );
    assert_eq!(
        body_of(
            "Content-Type: text/plain; charset=windows-1252\nContent-Transfer-Encoding: base64\n",
            "/+/+\n"
        ),
        "ÿïþ"
    );
}

#[test]
fn a_base64_body_of_separately_padded_chunks_decodes() {
    assert_eq!(
        body_of(
            "Content-Type: text/plain; charset=utf-8\nContent-Transfer-Encoding: base64\n",
            "SGVsbG8=\nIHdvcg==\nbGQh\n"
        ),
        "Hello world!"
    );
}

#[test]
fn a_transfer_encoding_with_a_comment_is_applied() {
    assert_eq!(
        body_of(
            "Content-Type: text/plain\nContent-Transfer-Encoding: base64 (mime)\n",
            "SGVsbG8=\n"
        ),
        "Hello"
    );
}
