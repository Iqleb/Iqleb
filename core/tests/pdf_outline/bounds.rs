use super::support::{headings_of, items_of, levels_of};

fn page_with_candidate(body_size: &str, candidate_size: &str, candidate: &str) -> String {
    let mut content = format!("BT /F1 {candidate_size} Tf 72 760 Td ({candidate}) Tj ET\n");
    for index in 0..8 {
        content.push_str(&format!(
            "BT /F1 {body_size} Tf 72 {} Td (Body sentence number {index} stays at the modal size.) Tj ET\n",
            700 - 40 * index
        ));
    }
    content
}

#[test]
fn a_size_just_under_one_and_a_fifth_of_the_modal_size_is_not_a_heading() {
    let content = page_with_candidate("10.5", "12.5", "Almost Large");

    assert!(headings_of(&content).is_empty());
}

#[test]
fn a_size_of_exactly_one_and_a_fifth_of_the_modal_size_is_a_heading() {
    let content = page_with_candidate("10", "12", "Exactly Large");

    assert_eq!(headings_of(&content), ["# Exactly Large"]);
}

fn two_heading_lines(gap: u32) -> String {
    let mut content = format!(
        "BT /F1 12 Tf 72 760 Td (First Large Line) Tj ET\nBT /F1 12 Tf 72 {} Td (Second Large Line) Tj ET\n",
        760 - gap
    );
    for index in 0..8 {
        content.push_str(&format!(
            "BT /F1 10 Tf 72 {} Td (Body sentence number {index} stays at the modal size.) Tj ET\n",
            600 - 40 * index
        ));
    }
    content
}

#[test]
fn a_same_size_line_exactly_twice_its_height_below_continues_a_wrapped_heading() {
    assert!(headings_of(&two_heading_lines(24)).is_empty());
}

#[test]
fn a_same_size_line_more_than_twice_its_height_below_starts_its_own_heading() {
    assert_eq!(
        headings_of(&two_heading_lines(25)),
        ["# First Large Line", "# Second Large Line"]
    );
}

#[test]
fn an_ordinal_of_three_digits_is_a_list_marker() {
    assert_eq!(
        items_of(&[(72, "998. entry text"), (72, "999. entry text")]),
        [(0, "entry text".to_owned()), (0, "entry text".to_owned())]
    );
}

#[test]
fn an_ordinal_of_four_digits_stays_text() {
    assert!(items_of(&[(72, "1000. entry text"), (72, "1001. entry text")]).is_empty());
}

#[test]
fn an_indent_of_exactly_half_the_line_height_stays_on_the_same_level() {
    assert_eq!(
        levels_of(&[(72, "- first entry"), (77, "- second entry")]),
        [0, 0]
    );
}

#[test]
fn an_indent_of_more_than_half_the_line_height_nests_one_level() {
    assert_eq!(
        levels_of(&[(72, "- first entry"), (78, "- second entry")]),
        [0, 1]
    );
}
