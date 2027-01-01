use super::support::*;

fn style(format: &str) -> String {
    format!(
        "<text:list-style style:name=\"S\"><text:list-level-style-number text:level=\"1\" style:num-suffix=\".\" style:num-format=\"{format}\"/></text:list-style>"
    )
}

fn marker(format: &str, number: u32) -> String {
    let document = read_with(
        &style(format),
        &format!(
            "<text:list text:style-name=\"S\"><text:list-item text:start-value=\"{number}\"><text:p>x</text:p></text:list-item></text:list>"
        ),
    );
    paragraphs(&document)[0]
        .list
        .as_ref()
        .expect("a list item")
        .marker
        .clone()
}

#[test]
fn alphabetic_counters_carry_after_z() {
    for (number, expected) in [
        (1, "a."),
        (26, "z."),
        (27, "aa."),
        (52, "az."),
        (53, "ba."),
        (702, "zz."),
        (703, "aaa."),
    ] {
        assert_eq!(marker("a", number), expected);
        assert_eq!(marker("A", number), expected.to_ascii_uppercase());
    }
}

#[test]
fn roman_counters_use_subtractive_pairs() {
    for (number, expected) in [
        (4, "iv."),
        (9, "ix."),
        (40, "xl."),
        (90, "xc."),
        (400, "cd."),
        (444, "cdxliv."),
        (900, "cm."),
        (3999, "mmmcmxcix."),
    ] {
        assert_eq!(marker("i", number), expected);
        assert_eq!(marker("I", number), expected.to_ascii_uppercase());
    }
}

#[test]
fn roman_counters_above_3999_fall_back_to_decimal() {
    assert_eq!(marker("i", 4000), "4000.");
    assert_eq!(marker("I", 4000), "4000.");
}
