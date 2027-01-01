use super::test_support::*;
use super::visual_order_tests::{assert_right_to_left, lines, DESCENDANT, TYPE0};

fn chromium_pdf(segments: &[(&str, Option<char>)]) -> Vec<u8> {
    let mut alphabet: Vec<char> = segments.iter().flat_map(|(text, _)| text.chars()).collect();
    alphabet.sort_unstable();
    alphabet.dedup();
    let code = |character: char| alphabet.binary_search(&character).unwrap() + 1;
    let entries: String = alphabet
        .iter()
        .map(|character| format!("<{:04X}> <{:04X}>\n", code(*character), *character as u32))
        .collect();
    let map = cmap(
        TWO_BYTE_CODES,
        &format!("{} beginbfchar\n{entries}endbfchar", alphabet.len()),
    );
    let shown: String = segments
        .iter()
        .map(|(text, actual)| {
            let hex: String = text.chars().map(|c| format!("{:04X}", code(c))).collect();
            match actual {
                Some(actual) => {
                    format!("/Span <</ActualText (\\{actual})>> BDC <{hex}> Tj EMC\n")
                }
                None => format!("<{hex}> Tj\n"),
            }
        })
        .collect();
    let content = format!("BT /F1 12 Tf 72 700 Td\n{shown}ET\n");
    font_pdf(&content, &[TYPE0, &map, DESCENDANT])
}

fn text_of(segments: &[(&str, Option<char>)]) -> Vec<super::visual_order_tests::Line> {
    lines(&chromium_pdf(segments))
}

#[test]
fn a_pair_marked_with_its_logical_brackets_after_a_latin_word_is_a_right_to_left_pair() {
    let found = text_of(&[
        ("בוט world ", None),
        ("(", Some(')')),
        ("hello", None),
        (")", Some('(')),
        (" םלוע", None),
    ]);
    assert_eq!(found.len(), 1);
    assert_right_to_left(&found[0], "עולם (hello) world טוב");
}

#[test]
fn a_nest_marked_with_its_logical_brackets_after_a_latin_word_keeps_its_groups() {
    let found = text_of(&[
        ("םלוע ", None),
        ("(", Some(')')),
        ("b ", None),
        ("(", Some(')')),
        ("a", None),
        (")", Some('(')),
        (")", Some('(')),
        (" םולש", None),
    ]);
    assert_eq!(found.len(), 1);
    assert_right_to_left(&found[0], "שלום ((a) b) עולם");
}

#[test]
fn a_pair_without_marked_brackets_after_a_latin_word_stays_part_of_the_word() {
    let found = text_of(&[("בוט world (hello) םלוע", None)]);
    assert_eq!(found.len(), 1);
    assert_right_to_left(&found[0], "עולם world (hello) טוב");
}
