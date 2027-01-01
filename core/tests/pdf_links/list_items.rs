use super::support::{document, line, paragraphs, pdf, span, uri_annotation, EXAMPLE};

#[test]
fn a_linked_list_item_loses_exactly_its_marker_run() {
    let content = format!(
        "{}{}",
        line(700, "- first entry"),
        line(686, "- second entry")
    );
    let annots = [
        uri_annotation(span(700, 2, 13), EXAMPLE),
        uri_annotation(span(686, 2, 14), EXAMPLE),
    ];

    let document = document(&pdf(&content, "", &[], &annots));

    let items: Vec<Vec<(String, bool)>> = paragraphs(&document)
        .into_iter()
        .filter(|paragraph| paragraph.list.is_some())
        .map(|paragraph| {
            paragraph
                .runs
                .iter()
                .map(|run| (run.text.clone(), run.link.is_some()))
                .collect()
        })
        .collect();
    assert_eq!(
        items,
        [
            vec![("first entry".to_owned(), true)],
            vec![("second entry".to_owned(), true)],
        ]
    );
}
