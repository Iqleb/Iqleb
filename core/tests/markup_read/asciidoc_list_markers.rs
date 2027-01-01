use super::support::*;
use iqleb_core::rich_content::DocumentBlock;

fn markers(source: &str) -> Vec<String> {
    adoc(source)
        .sections
        .iter()
        .flat_map(|section| &section.blocks)
        .filter_map(|block| match block {
            DocumentBlock::Paragraph(paragraph) => paragraph.list.as_ref(),
            _ => None,
        })
        .map(|item| item.marker.clone())
        .collect()
}

#[test]
fn nested_ordered_lists_change_format_with_each_dot() {
    assert_eq!(
        markers(". x\n.. x\n.. x\n... x\n... x\n.... x\n..... x\n.. x\n. x\n.. x\n"),
        ["1.", "a.", "b.", "i.", "ii.", "A.", "I.", "c.", "2.", "a."]
    );
}

#[test]
fn a_list_style_sets_the_format_of_one_list() {
    assert_eq!(
        markers(
            "[loweralpha]\n. x\n. x\n\n[upperroman,start=4]\n. x\n. x\n[arabic]\n.. x\n.. x\n\n\
             text\n\n. x\n\n[UPPERALPHA]\n. x\n\n[lowerroman#id.role]\n. x\n\n[square]\n. x\n"
        ),
        ["a.", "b.", "IV.", "V.", "1.", "2.", "1.", "A.", "i.", "1."]
    );
}

#[test]
fn explicit_numbers_and_lists_in_bullets_stay_as_written() {
    assert_eq!(
        markers("5. x\n6. x\n\ntext\n\n[loweralpha]\n0. x\n1. x\n\ntext\n\n* x\n.. x\n.. x\n* x\n"),
        ["5.", "6.", "0.", "a.", "•", "a.", "b.", "•"]
    );
}

#[test]
fn an_attribute_line_directly_under_an_item_does_not_end_its_list() {
    assert_eq!(
        markers(
            ". x\n. Press\n[Enter]\n. x\n[loweralpha]\n. x\n[upperroman]\n.. x\n[.role]\n\n. x\n"
        ),
        ["1.", "2.", "3.", "4.", "I.", "5."]
    );
    assert_eq!(
        markers(". x\n+\n--\n* x\n\n--\n[.role]\n. x\n"),
        ["1.", "•", "2."]
    );
    assert_eq!(markers(". x\n\n. x\n[.role]\n. x\n"), ["1.", "2.", "3."]);
}

#[test]
fn a_nested_style_ends_with_its_list() {
    assert_eq!(
        markers(". x\n[upperroman]\n.. x\n. x\n.. x\n"),
        ["1.", "I.", "2.", "a."]
    );
}

#[test]
fn a_list_can_start_at_zero() {
    assert_eq!(markers("[start=0]\n. x\n. x\n"), ["0.", "1."]);
    assert_eq!(
        markers("[loweralpha,start=0]\n. x\n. x\n. x\n"),
        ["0.", "a.", "b."]
    );
}

#[test]
fn stacked_attribute_lines_all_apply_to_the_list() {
    assert_eq!(
        markers("[start=4]\n[loweralpha]\n. x\n. x\n\ntext\n\n[upperroman]\n[.role]\n. x\n"),
        ["d.", "e.", "I."]
    );
    assert_eq!(
        markers("[loweralpha,start=4]\n[arabic,start=2]\n. x\n\ntext\n\n. x\n"),
        ["2.", "1."]
    );
}
