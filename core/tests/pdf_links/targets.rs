use super::support::{document, line, links, plain, span, uri_annotation, EXAMPLE};

const TARGET_BYTES: usize = 2_048;

fn linked_target(length: usize) -> Vec<(String, String)> {
    let target = format!("{EXAMPLE}{}", "a".repeat(length - EXAMPLE.len()));
    let bytes = plain(
        &line(700, "Visit the site now"),
        &[uri_annotation(span(700, 10, 14), &target)],
    );
    links(&document(&bytes))
}

#[test]
fn a_target_of_exactly_the_byte_bound_is_linked() {
    let found = linked_target(TARGET_BYTES);

    assert_eq!(found.len(), 1);
    assert_eq!(found[0].1.len(), TARGET_BYTES);
}

#[test]
fn a_target_one_byte_past_the_bound_is_dropped() {
    assert_eq!(linked_target(TARGET_BYTES + 1), []);
}
