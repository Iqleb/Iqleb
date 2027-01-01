use super::support::{document, grid, links, plain, LINKS_PER_PAGE};

fn linked(count: usize) -> Vec<(String, String)> {
    let (content, annots) = grid(count);
    links(&document(&plain(&content, &annots)))
}

fn expected(count: usize) -> Vec<(String, String)> {
    (0..count)
        .map(|index| ("a".to_owned(), format!("https://example.com/{index}")))
        .collect()
}

#[test]
fn exactly_the_bound_of_links_on_a_page_are_all_read() {
    assert_eq!(linked(LINKS_PER_PAGE), expected(LINKS_PER_PAGE));
}

#[test]
fn one_link_past_the_bound_is_ignored_not_refused() {
    assert_eq!(linked(LINKS_PER_PAGE + 1), expected(LINKS_PER_PAGE));
}

#[test]
fn eight_times_the_bound_reads_only_the_bound() {
    assert_eq!(linked(8 * LINKS_PER_PAGE), expected(LINKS_PER_PAGE));
}
