use super::support::levels_of;

#[test]
fn a_second_list_after_plain_text_starts_at_the_outer_level_wherever_it_is_indented() {
    let lines = [
        (72, "- first entry"),
        (72, "- second entry"),
        (72, "Plain line between the lists"),
        (100, "- third entry"),
        (100, "- fourth entry"),
    ];
    assert_eq!(levels_of(&lines), [0, 0, 0, 0]);
}
