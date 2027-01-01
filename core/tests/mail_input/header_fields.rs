use super::support::*;

#[test]
fn a_field_name_may_be_followed_by_blanks_before_the_colon() {
    assert_eq!(subject_of("Subject : spaced out\n"), "spaced out");
    assert_eq!(subject_of("Subject\t: tabbed\n"), "tabbed");
}

#[test]
fn the_first_of_two_fields_with_the_same_name_is_used() {
    assert_eq!(subject_of("Subject: first\nSubject: second\n"), "first");
}

#[test]
fn field_names_are_matched_without_regard_to_case() {
    assert_eq!(subject_of("SUBJECT: loud\n"), "loud");
    let document = eml(message(
        "CONTENT-TYPE: MULTIPART/Mixed; BOUNDARY=\"b\"\n",
        "--b\nContent-Type: text/plain\n\nmixed case body\n--b--\n",
    ));
    assert!(all_text(&document).contains("mixed case body"));
}

#[test]
fn control_characters_in_a_field_collapse_to_one_space() {
    assert_eq!(subject_of("Subject: a\u{1}\u{2}\u{3}b\n"), "a b");
}

#[test]
fn parameter_names_are_matched_without_regard_to_case() {
    let document = eml(message(
        "Content-Type: multipart/mixed; BOUNDARY=zz\n",
        "--zz\nContent-Type: application/zip; NAME=upper.zip\n\nx\n--zz--\n",
    ));
    assert!(all_text(&document).contains("upper.zip"));
}
