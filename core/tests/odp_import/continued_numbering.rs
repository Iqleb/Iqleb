use iqleb_core::rich_content::Bullet;

use super::support::*;

const NUMBERED: &str = "<text:list-style style:name=\"L1\"><text:list-level-style-number text:level=\"1\" style:num-format=\"1\" style:num-suffix=\".\"/></text:list-style>";
const PLAIN: &str = "<text:p>between</text:p>";

fn list(attributes: &str, items: usize) -> String {
    let items = "<text:list-item><text:p>item</text:p></text:list-item>".repeat(items);
    format!("<text:list text:style-name=\"L1\" {attributes}>{items}</text:list>")
}

fn numbers(paragraphs: &[String]) -> Vec<(u32, u32)> {
    let deck = read_with(
        NUMBERED,
        &page(
            "A",
            &text_box("1cm", "1cm", "10cm", "4cm", &paragraphs.concat()),
        ),
    );
    shape_text(objects(&deck, 0)[0])
        .iter()
        .filter_map(|paragraph| {
            let number = paragraph.paragraph.list.as_ref()?.number?;
            let Bullet::AutoNumber { start_at, .. } = paragraph.bullet else {
                panic!("not numbered");
            };
            Some((number, start_at))
        })
        .collect()
}

#[test]
fn a_list_that_continues_numbering_takes_up_after_the_previous_one() {
    let continued = "text:continue-numbering=\"true\"";
    assert_eq!(
        numbers(&[
            list("", 1),
            PLAIN.to_owned(),
            list(continued, 2),
            PLAIN.to_owned(),
            list(continued, 1),
        ]),
        [(1, 1), (2, 2), (3, 2), (4, 4)]
    );
}

#[test]
fn a_continued_list_named_by_id_is_taken_up_across_another_list() {
    assert_eq!(
        numbers(&[
            list("xml:id=\"first\"", 2),
            PLAIN.to_owned(),
            list("", 1),
            PLAIN.to_owned(),
            list("text:continue-list=\"first\"", 1),
        ]),
        [(1, 1), (2, 1), (1, 1), (3, 3)]
    );
}

#[test]
fn a_list_that_does_not_continue_restarts_after_other_text() {
    assert_eq!(
        numbers(&[
            list("", 2),
            PLAIN.to_owned(),
            list("text:continue-numbering=\"false\"", 1),
            PLAIN.to_owned(),
            list("text:continue-list=\"nowhere\"", 1),
        ]),
        [(1, 1), (2, 1), (1, 1), (1, 1)]
    );
}

#[test]
fn a_nested_list_starts_again_under_each_item() {
    let nested = |count| {
        format!(
            "<text:list-item><text:p>item</text:p>{}</text:list-item>",
            list("", count)
        )
    };
    let outer = format!(
        "<text:list text:style-name=\"L1\">{}{}</text:list>",
        nested(2),
        nested(1)
    );
    let found: Vec<u32> = numbers(&[outer])
        .iter()
        .map(|(number, _)| *number)
        .collect();
    assert_eq!(found, [1, 1, 2, 2, 1]);
}

#[test]
fn a_start_value_on_an_item_restarts_a_continued_list() {
    let restarted = "<text:list text:style-name=\"L1\" text:continue-numbering=\"true\"><text:list-item text:start-value=\"1\"><text:p>item</text:p></text:list-item><text:list-item><text:p>item</text:p></text:list-item></text:list>";
    assert_eq!(
        numbers(&[list("", 2), PLAIN.to_owned(), restarted.to_owned()]),
        [(1, 1), (2, 1), (1, 1), (2, 1)]
    );
}
