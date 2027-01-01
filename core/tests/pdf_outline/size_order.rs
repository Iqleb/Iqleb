use super::support::headings_of;

fn ranked(headings: &[(&str, &str)]) -> Vec<String> {
    let mut content = String::new();
    for (index, (size, text)) in headings.iter().enumerate() {
        content.push_str(&format!(
            "BT /F1 {size} Tf 72 {} Td ({text}) Tj ET\n",
            760 - 60 * index
        ));
    }
    for index in 0..8 {
        content.push_str(&format!(
            "BT /F1 10 Tf 72 {} Td (Body sentence number {index} stays at the modal size.) Tj ET\n",
            500 - 40 * index
        ));
    }
    headings_of(&content)
}

#[test]
fn a_smaller_heading_before_a_larger_one_still_ranks_below_it() {
    assert_eq!(
        ranked(&[("14", "Smaller Heading"), ("20", "Larger Heading")]),
        ["## Smaller Heading", "# Larger Heading"]
    );
}

#[test]
fn headings_in_ascending_size_order_get_levels_by_size() {
    assert_eq!(
        ranked(&[
            ("13", "Third Level"),
            ("16", "Second Level"),
            ("22", "First Level")
        ]),
        ["### Third Level", "## Second Level", "# First Level"]
    );
}

#[test]
fn headings_of_one_size_share_a_level_and_do_not_push_the_next_size_down() {
    assert_eq!(
        ranked(&[
            ("20", "First Large"),
            ("20", "Second Large"),
            ("14", "Then Smaller")
        ]),
        ["# First Large", "# Second Large", "## Then Smaller"]
    );
}
