use super::support::{document, line, links, plain, span, texts, uri_annotation, EXAMPLE};

const SENTENCE: &str = "Visit the site now";

#[test]
fn a_link_over_a_word_wraps_only_that_word() {
    let bytes = plain(
        &line(700, SENTENCE),
        &[uri_annotation(span(700, 10, 14), EXAMPLE)],
    );

    let document = document(&bytes);

    assert_eq!(links(&document), [("site".to_owned(), EXAMPLE.to_owned())]);
    assert_eq!(texts(&document), [SENTENCE]);
}

#[test]
fn a_link_over_a_whole_line_wraps_the_line() {
    let bytes = plain(
        &line(700, SENTENCE),
        &[uri_annotation(span(700, 0, SENTENCE.len()), EXAMPLE)],
    );

    let document = document(&bytes);

    assert_eq!(
        links(&document),
        [(SENTENCE.to_owned(), EXAMPLE.to_owned())]
    );
}

#[test]
fn two_links_on_one_line_keep_their_own_targets() {
    let other = "mailto:reader@example.com";
    let bytes = plain(
        &line(700, SENTENCE),
        &[
            uri_annotation(span(700, 0, 5), EXAMPLE),
            uri_annotation(span(700, 10, 14), other),
        ],
    );

    let document = document(&bytes);

    assert_eq!(
        links(&document),
        [
            ("Visit".to_owned(), EXAMPLE.to_owned()),
            ("site".to_owned(), other.to_owned()),
        ]
    );
    assert_eq!(texts(&document), [SENTENCE]);
}

#[test]
fn a_rectangle_that_matches_no_text_is_dropped() {
    let bytes = plain(
        &line(700, SENTENCE),
        &[
            uri_annotation(span(400, 0, 10), EXAMPLE),
            uri_annotation([400.0, 698.0, 500.0, 712.0], EXAMPLE),
        ],
    );

    let document = document(&bytes);

    assert_eq!(links(&document), []);
    assert_eq!(texts(&document), [SENTENCE]);
}

#[test]
fn a_link_after_a_space_inserted_between_two_shown_strings_covers_the_whole_word() {
    let content = "BT /F1 10 Tf 72 700 Td [(Visit) -300 (site)] TJ ET\n";
    let bytes = plain(
        content,
        &[uri_annotation([105.0, 698.0, 129.0, 712.0], EXAMPLE)],
    );

    let document = document(&bytes);

    assert_eq!(texts(&document), ["Visit site"]);
    assert_eq!(links(&document), [("site".to_owned(), EXAMPLE.to_owned())]);
}
