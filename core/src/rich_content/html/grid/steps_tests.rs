use super::{
    find_tables, parse, read_tables, table_work, GridBudget, HtmlReadError, DOCUMENT,
    MAX_GRID_CELLS, MAX_HTML_INPUT_BYTES, MAX_REPEATED_TEXT_BYTES,
};
use crate::test_support::Xorshift;
use std::collections::HashMap;

fn seeded_table(columns: usize, rows: usize) -> String {
    let mut seed = Xorshift(6334);
    let mut html = String::from("<table>");
    for row in 0..rows {
        html.push_str("<tr>");
        let cells = if row % 8 == 0 { columns } else { seed.index(4) };
        for _ in 0..cells {
            let down = if seed.index(columns) == 0 { 4 } else { 1 };
            html.push_str(&format!("<td rowspan={down}>a</td>"));
        }
        html.push_str("</tr>");
    }
    html + "</table>"
}

#[test]
fn table_steps_grow_linearly_with_the_column_count() {
    let (at_n, _) = table_work(&seeded_table(200, 64));
    let (at_8n, _) = table_work(&seeded_table(1600, 64));
    assert!(at_n > 0);
    assert!(at_8n <= 12 * at_n, "{at_n} then {at_8n}");
}

#[test]
fn a_table_charges_its_width_times_its_rows() {
    let html = "<table><tr><td>a</td><td>b</td><td>c</td></tr><tr><td>d</td></tr></table>";
    let (_, cells) = table_work(html);
    assert_eq!(cells, 6);
}

fn seeded_text_table(size: usize) -> String {
    let mut seed = Xorshift(6383);
    let mut html = String::from("<table>");
    for row in 0..size {
        html.push_str("<tr>");
        for _ in 0..1 + seed.index(2) {
            let text = if row == 0 { size } else { 1 };
            let down = if row == 0 { size } else { 1 };
            html.push_str(&format!("<td rowspan={down}>{}</td>", "a".repeat(text)));
        }
        html.push_str("</tr>");
    }
    html + "</table>"
}

fn text_held(html: &str) -> usize {
    let read = read_tables(html.as_bytes(), &|| false).unwrap_or_else(|_| panic!("the page reads"));
    let allocations: HashMap<_, _> = read.tables[0]
        .rows
        .iter()
        .flatten()
        .map(|text| (text.as_ptr(), text.len()))
        .collect();
    allocations.values().sum()
}

#[test]
fn the_text_a_table_holds_grows_linearly_with_the_page() {
    let at_n = text_held(&seeded_text_table(64));
    let at_8n = text_held(&seeded_text_table(512));
    assert!(at_n > 0);
    assert!(at_8n <= 12 * at_n, "{at_n} then {at_8n}");
}

fn seeded_page(lead: usize, across: usize, down: usize) -> String {
    let mut seed = Xorshift(6383);
    let text = "a".repeat(2_000_000 + seed.index(1_000));
    let lead = "<td>a</td>".repeat(lead);
    let rows = "<tr></tr>".repeat(down);
    format!("<table><tr>{lead}<td colspan={across} rowspan={down}>{text}</td></tr>{rows}</table>")
}

#[test]
fn a_page_over_the_text_limit_is_refused() {
    for page in [
        seeded_page(0, 40, 1),
        seeded_page(0, 1, 40),
        seeded_page(1, 1, 40),
    ] {
        let Err(error) = read_tables(page.as_bytes(), &|| false) else {
            panic!("the page is over the limit");
        };
        assert!(error.to_string().contains("repeated table text bytes"));
    }
}

#[test]
fn a_table_charges_the_text_it_repeats() {
    let html = "<table><tr><td colspan=3>ab</td><td rowspan=2>c</td></tr><tr></tr></table>";
    let dom = parse(html, &|| false).unwrap_or_else(|_| panic!("the page parses"));
    let mut budget = GridBudget::default();
    let mut tables = Vec::new();
    assert!(find_tables(&dom, DOCUMENT, &mut tables, &mut budget, &|| false).is_ok());
    assert_eq!(budget.repeated, 5);
    let rows: Vec<Vec<&str>> = tables[0]
        .rows
        .iter()
        .map(|row| row.iter().map(|text| &**text).collect())
        .collect();
    assert_eq!(rows, [["ab", "ab", "ab", "c"], ["", "", "", "c"]]);
}

#[test]
fn the_text_limit_itself_is_accepted() {
    let mut budget = GridBudget::default();
    assert!(budget.repeat("a", MAX_REPEATED_TEXT_BYTES as usize).is_ok());
    assert!(budget.repeat("a", 1).is_err());
}

#[test]
fn the_cell_limit_itself_is_accepted_and_a_huge_count_is_refused() {
    let mut budget = GridBudget::default();
    assert!(budget.take(MAX_GRID_CELLS).is_ok());
    assert!(budget.take(u64::MAX).is_err());
}

#[test]
fn a_page_of_the_size_limit_is_read_and_one_byte_more_is_refused() {
    let mut page = b"<meta charset=\"shift_jis\">".to_vec();
    page.resize(MAX_HTML_INPUT_BYTES, b' ');
    assert!(matches!(
        read_tables(&page, &|| false),
        Err(HtmlReadError::UnsupportedEncoding { .. })
    ));
    page.push(b' ');
    assert!(matches!(
        read_tables(&page, &|| false),
        Err(HtmlReadError::InputTooLarge { .. })
    ));
}

#[test]
fn a_search_for_tables_stops_when_cancelled() {
    let dom = parse("<p>x</p>", &|| false).unwrap_or_else(|_| panic!("the page parses"));
    let mut budget = GridBudget::default();
    assert!(matches!(
        find_tables(&dom, DOCUMENT, &mut Vec::new(), &mut budget, &|| true),
        Err(HtmlReadError::Cancelled)
    ));
}
