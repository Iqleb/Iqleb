use super::support::levels_of;

fn levels_at(offsets: [u32; 3]) -> Vec<u8> {
    levels_of(&offsets.map(|offset| (72 + offset, "- entry text")))
}

#[test]
fn a_line_exactly_half_a_line_height_left_of_the_nested_level_stays_nested() {
    assert_eq!(levels_at([0, 6, 1]), [0, 1, 1]);
}

#[test]
fn a_line_more_than_half_a_line_height_left_of_the_nested_level_returns_to_the_outer_level() {
    assert_eq!(levels_at([0, 6, 0]), [0, 1, 0]);
}
