use super::support::{document, line, links, plain, rect_text, span, EXAMPLE};

const SENTENCE: &str = "Visit the site now";

fn annotation(rect: [f64; 4]) -> String {
    format!(
        "<< /Type /Annot /Subtype /Link /Rect {} /A << /S /URI /URI ({EXAMPLE}) >> >>",
        rect_text(rect)
    )
}

#[test]
fn rectangle_corners_in_any_order_give_the_same_link() {
    let [left, bottom, right, top] = span(700, 10, 14);
    for rect in [
        [right, bottom, left, top],
        [left, top, right, bottom],
        [right, top, left, bottom],
    ] {
        let bytes = plain(&line(700, SENTENCE), &[annotation(rect)]);

        assert_eq!(
            links(&document(&bytes)),
            [("site".to_owned(), EXAMPLE.to_owned())],
            "rect {rect:?}"
        );
    }
}

#[test]
fn a_rectangle_with_no_width_is_dropped() {
    let [left, bottom, _, top] = span(700, 10, 14);
    let centre = left + 12.0;
    let bytes = plain(
        &line(700, SENTENCE),
        &[annotation([centre, bottom, centre, top])],
    );

    assert_eq!(links(&document(&bytes)), []);
}
