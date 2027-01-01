use super::support::items_of;

#[test]
fn a_marked_line_after_plain_text_with_no_line_below_stays_text() {
    assert!(items_of(&[(72, "Plain introduction"), (72, "- lone entry")]).is_empty());
}

#[test]
fn a_marked_line_alone_on_the_page_stays_text() {
    assert!(items_of(&[(72, "- lone entry")]).is_empty());
}

#[test]
fn a_marked_line_followed_by_another_marked_line_is_a_list_item() {
    assert_eq!(
        items_of(&[
            (72, "Plain introduction"),
            (72, "- first entry"),
            (72, "- second entry")
        ])
        .len(),
        2
    );
}
