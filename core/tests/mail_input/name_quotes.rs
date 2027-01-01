use super::support::*;

const DOE: &str = "=?utf-8?q?Doe=2C_J=C3=A9?=";

fn shown(field: &str, value: &str) -> String {
    let document = eml(format!("Subject: s\n{field}: {value}\n\nbody\n"));
    paragraph_texts(&document).remove(1)
}

fn to(value: &str) -> String {
    shown("To", value)
        .strip_prefix("To: ")
        .expect("a To line")
        .to_owned()
}

#[test]
fn a_decoded_name_with_a_comma_is_quoted_in_every_address_field() {
    for field in ["From", "To", "Cc"] {
        assert_eq!(
            shown(field, &format!("{DOE} <a@example.org>")),
            format!("{field}: \"Doe, Jé\" <a@example.org>")
        );
    }
}

#[test]
fn the_author_of_the_document_is_quoted_too() {
    let document = eml(format!("From: {DOE} <a@example.org>\n\nbody\n"));
    assert_eq!(document.metadata.authors, ["\"Doe, Jé\" <a@example.org>"]);
}

#[test]
fn every_special_character_of_a_decoded_name_asks_for_quotes() {
    for special in "()<>[]:;@,.".chars() {
        let word = format!("=?utf-8?q?=C3=A9={:02X}x?=", u32::from(special));
        assert_eq!(
            to(&format!("{word} <a@example.org>")),
            format!("\"é{special}x\" <a@example.org>")
        );
    }
    assert_eq!(
        to("=?utf-8?q?=22J=22_=5C_=C3=A9?= <a@example.org>"),
        "\"\\\"J\\\" \\\\ é\" <a@example.org>"
    );
}

#[test]
fn a_decoded_name_without_a_special_character_has_no_quotes() {
    assert_eq!(
        to("=?utf-8?q?J=C3=A9_=26_Co?= <a@example.org>"),
        "Jé & Co <a@example.org>"
    );
}

#[test]
fn adjacent_words_and_plain_text_form_one_quoted_name() {
    for (value, expected) in [
        (
            "=?utf-8?q?Doe=2C_?= =?utf-8?q?J=C3=A9?= <a@x>",
            "\"Doe, Jé\" <a@x>",
        ),
        (
            "=?utf-8?q?Doe=2C_?=  =?koi8-r?q?=E4?= <a@x>",
            "\"Doe, Д\" <a@x>",
        ),
        (
            "=?utf-8?q?J=C3=A9?= Q. Public <a@x>",
            "\"Jé Q. Public\" <a@x>",
        ),
        (
            "\"Doe, J.\" =?utf-8?q?J=C3=A9?= <a@x>",
            "\"Doe, J. Jé\" <a@x>",
        ),
        ("b@x,=?utf-8?q?Doe=2C_J?=<a@x>", "b@x,\"Doe, J\"<a@x>"),
    ] {
        assert_eq!(to(value), expected, "{value}");
    }
}

#[test]
fn a_name_that_is_quoted_already_stays_as_it_is() {
    for (value, expected) in [
        ("\"Doe, J\" <a@x>", "\"Doe, J\" <a@x>"),
        ("\"a \\\"b\\\" <c\" <a@x>", "\"a \\\"b\\\" <c\" <a@x>"),
        ("\"=?utf-8?q?Doe=2C_J=C3=A9?=\" <a@x>", "\"Doe, Jé\" <a@x>"),
        ("\"=?utf-8?q?J=C3=A9?=\" <a@x>", "\"Jé\" <a@x>"),
        (
            "\"a \\\"b\\\" =?utf-8?q?=C3=A9?=\" <a@x>",
            "\"a \\\"b\\\" é\" <a@x>",
        ),
        ("\"=?utf-8?q?a=22b?=\" <a@x>", "\"a\\\"b\" <a@x>"),
    ] {
        assert_eq!(to(value), expected, "{value}");
    }
}

#[test]
fn comments_groups_and_plain_addresses_stay_as_they_are() {
    for (value, expected) in [
        ("J. Doe <a@x>", "J. Doe <a@x>"),
        ("a@x, b@x", "a@x, b@x"),
        ("a@x (=?utf-8?q?Doe=2C_J=C3=A9?=)", "a@x (Doe, Jé)"),
        (
            "a@x (c (d, \\) <e>) =?utf-8?q?f=2C?=)",
            "a@x (c (d, \\) <e>) f,)",
        ),
        ("(=?utf-8?q?=C3=A9?=) <a@x>", "(é) <a@x>"),
        ("T: a@x, b@x;", "T: a@x, b@x;"),
        ("=?utf-8?q?=C3=A9?=: a@x;", "é: a@x;"),
        ("<@a,@b:c@x>, d@x", "<@a,@b:c@x>, d@x"),
        ("=?utf-8?q?a=40x?=, b@x", "a@x, b@x"),
        ("\"a,b\"@x, c@x", "\"a,b\"@x, c@x"),
    ] {
        assert_eq!(to(value), expected, "{value}");
    }
}

#[test]
fn a_decoded_group_name_with_a_comma_is_quoted() {
    for (value, expected) in [
        ("=?utf-8?q?T=2C_=C3=A9?=: a@x, b@x;", "\"T, é\": a@x, b@x;"),
        (
            "=?utf-8?q?T=2C?= (c): =?utf-8?q?D=2C?= <a@x>;",
            "\"T,\" (c): \"D,\" <a@x>;",
        ),
    ] {
        assert_eq!(to(value), expected, "{value}");
    }
}

#[test]
fn names_beside_comments_and_in_groups_are_quoted() {
    for (value, expected) in [
        (
            format!("{DOE} (work, x) <a@x>"),
            "\"Doe, Jé\" (work, x) <a@x>",
        ),
        (format!("(work) {DOE} <a@x>"), "(work) \"Doe, Jé\" <a@x>"),
        (
            format!("T: {DOE} <a@x>, b@x;"),
            "T: \"Doe, Jé\" <a@x>, b@x;",
        ),
        (format!("b@x, {DOE} <a@x>"), "b@x, \"Doe, Jé\" <a@x>"),
    ] {
        assert_eq!(to(&value), expected, "{value}");
    }
}

#[test]
fn a_quote_or_comment_that_never_ends_keeps_the_decoded_text() {
    for (open, expected) in [("\"x", "\"x Doe, Jé <a@x>"), ("(x", "(x Doe, Jé <a@x>")] {
        assert_eq!(to(&format!("{open} {DOE} <a@x>")), expected);
    }
}

#[test]
fn a_subject_is_not_quoted() {
    let document = eml(format!("Subject: {DOE} <a@x>\n\nbody\n"));
    assert_eq!(paragraph_texts(&document)[0], "Doe, Jé <a@x>");
}

#[test]
fn an_unread_charset_in_a_name_is_counted_once() {
    let document = eml("To: =?iso-8859-6?q?=2C=A1?= <a@x>\nSubject: s\n\nbody\n");
    assert!(document.diagnostics.iter().any(|diagnostic| diagnostic
        .message
        .contains("not valid iso-8859-6 were replaced with U+FFFD: 1.")));
}
