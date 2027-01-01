use super::support::{document, line, links, plain, uri_annotation, CHAR, EXAMPLE, LEFT};

fn linked_through(top: f64) -> Vec<(String, String)> {
    let rect = [LEFT + CHAR * 10.0, 700.0, LEFT + CHAR * 14.0, top];
    let bytes = plain(
        &line(700, "Visit the site now"),
        &[uri_annotation(rect, EXAMPLE)],
    );
    links(&document(&bytes))
}

#[test]
fn a_rectangle_covering_exactly_half_the_line_height_links_the_word() {
    assert_eq!(
        linked_through(705.0),
        [("site".to_owned(), EXAMPLE.to_owned())]
    );
}

#[test]
fn a_rectangle_covering_less_than_half_the_line_height_links_nothing() {
    assert_eq!(linked_through(704.0), []);
}

fn single_glyph_link(right: f64) -> Vec<(String, String)> {
    let rect = [LEFT, 698.0, LEFT + right, 710.0];
    let bytes = plain(&line(700, "A"), &[uri_annotation(rect, EXAMPLE)]);
    links(&document(&bytes))
}

#[test]
fn a_single_glyph_is_linked_when_the_rectangle_reaches_its_centre() {
    assert_eq!(
        single_glyph_link(3.5),
        [("A".to_owned(), EXAMPLE.to_owned())]
    );
}

#[test]
fn a_single_glyph_is_not_linked_when_the_rectangle_stops_short_of_its_centre() {
    assert_eq!(single_glyph_link(2.0), []);
}

fn linked_between(left: f64, right: f64) -> Vec<(String, String)> {
    let rect = [left, 698.0, right, 710.0];
    let bytes = plain(
        &line(700, "Visit the site now"),
        &[uri_annotation(rect, EXAMPLE)],
    );
    links(&document(&bytes))
}

#[test]
fn a_rectangle_ending_before_the_centre_of_a_word_does_not_link_it() {
    assert_eq!(linked_between(135.0, 142.5), []);
}

#[test]
fn a_rectangle_starting_after_the_centre_of_a_word_does_not_link_it() {
    assert_eq!(linked_between(145.5, 152.0), []);
}

#[test]
fn a_rectangle_around_the_centre_of_a_word_links_it() {
    assert_eq!(
        linked_between(143.0, 145.0),
        [("site".to_owned(), EXAMPLE.to_owned())]
    );
}
