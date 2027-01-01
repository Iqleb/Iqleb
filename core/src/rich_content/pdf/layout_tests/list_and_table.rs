use super::super::test_support::*;
use super::super::*;

fn order(content: &str) -> Vec<String> {
    let pdf = font_pdf(content, &[HELVETICA]);
    let report = parse_pdf(&pdf, &ProcessingLimits::default(), &WorkControl::default())
        .expect("page converts");
    page_order(&report, 0)
}

fn assert_refused(content: &str) {
    let pdf = font_pdf(content, &[HELVETICA]);
    assert!(refusal(&pdf).contains("side by side"));
}

fn item(x: i32, y: i32, text: &str) -> String {
    line(x, y, "-") + &line(x + 20, y, text)
}

fn table_at(top: i32) -> String {
    let mut content = String::new();
    for (y, cells) in [
        (top, ["Name", "Qty"]),
        (top - 20, ["a", "007"]),
        (top - 40, ["b", "-5"]),
    ] {
        content += &line(72, y, cells[0]);
        content += &line(272, y, cells[1]);
    }
    content
}

fn table() -> String {
    table_at(600)
}

#[test]
fn a_nested_list_above_a_table_reads_as_items_then_a_table() {
    let content =
        item(90, 680, "first") + &item(90, 660, "second") + &item(110, 640, "nested") + &table();
    assert_eq!(order(&content), ["first", "second", "nested", "table"]);
}

#[test]
fn a_list_below_a_table_reads_as_a_table_then_items() {
    let content = table() + &item(90, 520, "first") + &item(90, 500, "second");
    assert_eq!(order(&content), ["table", "first", "second"]);
}

#[test]
fn the_wrapped_lines_of_an_item_stay_with_the_list() {
    let content = item(90, 680, "first item that")
        + &line(104, 666, "goes on here")
        + &line(104, 652, "and ends here")
        + &table();
    assert_eq!(
        order(&content),
        [
            "- first item that",
            "goes on here",
            "and ends here",
            "table"
        ]
    );
}

#[test]
fn a_list_between_two_tables_reads_in_place() {
    let content = table() + &item(90, 520, "first") + &item(90, 500, "second") + &table_at(460);
    assert_eq!(order(&content), ["table", "first", "second", "table"]);
}

#[test]
fn an_item_under_the_second_column_of_a_table_stays_refused() {
    assert_refused(&(table() + &item(262, 520, "x")));
}

#[test]
fn an_item_that_reaches_into_the_rows_of_a_table_stays_refused() {
    assert_refused(&(table() + &item(90, 550, "first")));
    assert_refused(&(item(90, 610, "first") + &table()));
}

#[test]
fn indented_text_that_no_item_leads_to_stays_refused() {
    assert_refused(&(line(104, 640, "indented") + &table()));
    assert_refused(&(line(72, 654, "Left text") + &line(104, 640, "indented") + &table()));
    assert_refused(&(item(90, 680, "first") + &line(92, 640, "indented") + &table()));
    assert_refused(&(item(104, 660, "first") + &line(90, 646, "indented") + &table()));
}

#[test]
fn two_lists_side_by_side_above_a_table_stay_refused() {
    let left = item(90, 690, "one") + &item(90, 660, "two");
    let right = item(184, 675, "three") + &item(184, 645, "four");
    assert_refused(&(left.clone() + &right + &table()));
    assert_refused(&(left.replace("690", "668").replace("660", "638") + &right + &table()));
}

#[test]
fn an_item_beside_a_paragraph_above_a_table_stays_refused() {
    let paragraph = line(72, 690, "Left one") + &line(72, 660, "Left two");
    assert_refused(&(paragraph.clone() + &item(184, 675, "note") + &table()));
    assert_refused(&(paragraph + &item(184, 645, "note") + &table()));
}
