use super::support::{document, line, links, plain, span, texts, uri_annotation, EXAMPLE};

fn widget(rect: &str, value: &str) -> String {
    format!("<< /Type /Annot /Subtype /Widget /FT /Tx /V ({value}) /Rect {rect} >>")
}

#[test]
fn a_line_extended_by_a_widget_value_carries_no_link() {
    let annots = [
        uri_annotation(span(700, 0, 5), EXAMPLE),
        widget("[130 698 330 712]", "Alice"),
    ];

    let document = document(&plain(&line(700, "Name:"), &annots));

    assert_eq!(texts(&document), ["Name: Alice"]);
    assert!(links(&document).is_empty());
}

#[test]
fn a_line_without_a_widget_keeps_its_link() {
    let annots = [uri_annotation(span(700, 0, 5), EXAMPLE)];

    let document = document(&plain(&line(700, "Name:"), &annots));

    assert_eq!(links(&document), [("Name:".to_owned(), EXAMPLE.to_owned())]);
}
