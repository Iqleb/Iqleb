use super::support::*;

#[test]
fn an_encoded_word_payload_of_the_longest_allowed_length_decodes() {
    let payload = "a".repeat(512);
    assert_eq!(
        subject_of(&format!("Subject: =?utf-8?Q?{payload}?=")),
        payload
    );
}

#[test]
fn an_encoded_word_payload_over_the_longest_allowed_length_stays_literal() {
    let word = format!("=?utf-8?Q?{}?=", "a".repeat(513));
    assert_eq!(subject_of(&format!("Subject: {word}")), word);
}

#[test]
fn a_charset_label_of_the_longest_allowed_length_is_read() {
    let label = "x".repeat(63);
    assert_eq!(subject_of(&format!("Subject: =?{label}?Q?abc?=")), "abc");
}

#[test]
fn a_charset_label_over_the_longest_allowed_length_stays_literal() {
    let word = format!("=?{}?Q?abc?=", "x".repeat(64));
    assert_eq!(subject_of(&format!("Subject: {word}")), word);
}

#[test]
fn an_encoded_word_language_suffix_is_ignored() {
    assert_eq!(subject_of("Subject: =?utf-8*en?Q?caf=C3=A9?="), "café");
}

#[test]
fn an_encoded_word_without_a_charset_stays_literal() {
    assert_eq!(subject_of("Subject: =??Q?abc?="), "=??Q?abc?=");
    assert_eq!(subject_of("Subject: =?*en?Q?abc?="), "=?*en?Q?abc?=");
}

#[test]
fn an_encoded_word_payload_holding_a_question_mark_stays_literal() {
    assert_eq!(subject_of("Subject: =?utf-8?Q?a?b?="), "=?utf-8?Q?a?b?=");
}

#[test]
fn every_bidirectional_embedding_and_isolate_control_is_removed_from_a_header() {
    assert_eq!(
        subject_of("Subject: =?utf-8?B?YeKAquKAq+KArOKAreKAruKBpuKBp+KBqOKBqWI=?="),
        "ab"
    );
}

#[test]
fn field_names_of_the_first_and_last_printable_ascii_byte_are_fields() {
    let document = eml("From: a@x\n!: first\n~: last\n\nbody\n");
    assert!(!reasons(&document).contains(&"mail-header-malformed".to_owned()));
}

#[test]
fn a_character_split_across_adjacent_encoded_words_is_kept() {
    assert_eq!(
        subject_of("Subject: =?utf-8?Q?caf=C3?= =?UTF-8?B?qSE=?="),
        "café!"
    );
    assert_eq!(
        subject_of("Subject: =?utf-8?B?2YXYsdit2Kg=?=\n =?utf-8?B?2Kc=?= x"),
        "مرحبا x"
    );
}

#[test]
fn adjacent_encoded_words_of_different_charsets_decode_apart() {
    assert_eq!(
        subject_of("Subject: =?iso-8859-1?Q?=E9?= =?utf-8?Q?=C3=A9?="),
        "éé"
    );
}
