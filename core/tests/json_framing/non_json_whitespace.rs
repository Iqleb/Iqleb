use super::support::*;

#[test]
fn a_form_feed_around_array_elements_is_rejected() {
    assert_all_rejected(&[
        (
            "form feed (0x0C) before first array element",
            "[\x0C{\"a\": 1}]",
        ),
        (
            "form feed (0x0C) delimiter between array elements",
            "[{\"a\": 1}\x0C,{\"a\": 2}]",
        ),
        (
            "form feed (0x0C) trailing after root array closure",
            "[{\"a\": 1}]\x0C",
        ),
    ]);
}

#[test]
fn a_foreign_blank_before_an_element_reports_its_own_line() {
    for (content, context, position) in [
        (
            "[\n{\"a\": 1},\n{\"a\": 2},\n\x0c{\"a\": 3}\n]",
            "form feed before the element on line 4",
            "at line 4,",
        ),
        (
            "[\n{\"a\": 1},\n\x0b{\"a\": 2}\n]",
            "vertical tab before the element on line 3",
            "at line 3,",
        ),
        (
            "[\n{\"a\": 1},\n\u{a0}{\"a\": 2}\n]",
            "NBSP before the element on line 3",
            "at line 3,",
        ),
    ] {
        assert_rejected_at("foreign_blank.json", content, context, position);
    }
}
