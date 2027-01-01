use super::super::test_support::*;
use super::super::*;

fn rules() -> String {
    let mut content = String::from("0.25 w ");
    for y in [790, 773, 756, 739] {
        content += &format!("56 {y} m 140 {y} l S ");
    }
    for x in [56, 92, 140] {
        content += &format!("{x} 790 m {x} 739 l S ");
    }
    content
}

fn first_rows() -> String {
    line(58, 777, "Name")
        + &line(96, 777, "Max kg")
        + &line(58, 760, "Alpha")
        + &line(96, 760, "42")
}

fn cells() -> String {
    cells_at(96)
}

fn cells_at(right_column: i32) -> String {
    first_rows() + &line(58, 743, "Beta") + &line(right_column, 743, "7")
}

fn last_row(left: &str, x: &str, right: &str) -> String {
    line(58, 777, "Name")
        + &line(96, 777, "Max kg")
        + &line(58, 760, "A")
        + &line(96, 760, "42")
        + &line(58, 743, left)
        + &format!("BT /F1 12 Tf {x} 743 Td ({right}) Tj ET ")
}

fn pdf(content: &str, annots: &[&str]) -> Vec<u8> {
    let content = rules() + content;
    let references: Vec<String> = (0..annots.len())
        .map(|index| format!("{} 0 R", index + 6))
        .collect();
    let mut data = b"%PDF-1.4\n".to_vec();
    data.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");
    data.extend_from_slice(b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n");
    data.extend_from_slice(
        format!(
            "3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R /Annots [{}] >>\nendobj\n",
            references.join(" ")
        )
        .as_bytes(),
    );
    data.extend_from_slice(
        format!(
            "4 0 obj\n<< /Length {} >>\nstream\n{content}\nendstream\nendobj\n",
            content.len()
        )
        .as_bytes(),
    );
    data.extend_from_slice(format!("5 0 obj\n{HELVETICA}\nendobj\n").as_bytes());
    for (index, annot) in annots.iter().enumerate() {
        data.extend_from_slice(format!("{} 0 obj\n{annot}\nendobj\n", index + 6).as_bytes());
    }
    data.extend_from_slice(b"trailer\n<< /Size 9 /Root 1 0 R >>\n%%EOF\n");
    data
}

fn link(rect: &str) -> String {
    format!(
        "<< /Type /Annot /Subtype /Link /Rect [{rect}] /A << /S /URI /URI (https://example.com/) >> >>"
    )
}

fn report(content: &str, annots: &[&str]) -> Result<PdfImportReport, String> {
    parse_pdf(
        &pdf(content, annots),
        &ProcessingLimits::default(),
        &WorkControl::default(),
    )
    .map_err(|error| error.to_string())
}

fn read(content: &str) -> Result<Vec<String>, String> {
    report(content, &[]).map(|report| page_order(&report, 0))
}

fn table(content: &str, annots: &[&str]) -> SimpleTable {
    let report = report(content, annots).expect("page converts");
    let DocumentPageContent::Semantic(elements) = &report.document.pages[0].content else {
        panic!("page is not semantic");
    };
    elements
        .iter()
        .find_map(|element| match &element.content {
            PageElementContent::Table(table) => Some(table.clone()),
            _ => None,
        })
        .expect("page holds a table")
}

fn cell_texts(table: &SimpleTable) -> Vec<Vec<String>> {
    table
        .rows
        .iter()
        .map(|row| {
            row.cells
                .iter()
                .map(|cell| {
                    cell.paragraphs
                        .iter()
                        .flat_map(|paragraph| paragraph.runs.iter().map(|run| run.text.as_str()))
                        .collect()
                })
                .collect()
        })
        .collect()
}

fn side_note(baseline: &str) -> String {
    format!("BT /F1 12 Tf 20 {baseline} Td (Side note) Tj ET ")
}

fn refused(content: &str) -> bool {
    read(content).unwrap_err().contains("side by side")
}

#[test]
fn paragraphs_touching_a_ruled_grid_read_around_a_table() {
    let content = line(57, 802, "Intro.") + &cells() + &line(57, 728, "After.");
    assert_eq!(read(&content).unwrap(), ["Intro.", "table", "After."]);
}

#[test]
fn a_refused_ruled_grid_with_joined_cells_is_one_table() {
    assert_eq!(
        cell_texts(&table(&cells(), &[])),
        [["Name", "Max kg"], ["Alpha", "42"], ["Beta", "7"]]
    );
}

#[test]
fn a_ruled_grid_whose_rows_read_as_lines_today_is_unchanged() {
    assert_eq!(
        read(&cells_at(94)).unwrap(),
        ["Name Max kg", "Alpha 42", "Beta 7"]
    );
}

#[test]
fn a_line_centred_on_the_bottom_rule_reads_after_the_table() {
    let content = cells() + &side_note("733");
    assert_eq!(read(&content).unwrap(), ["table", "Side note"]);
}

#[test]
fn a_line_centred_just_above_the_bottom_rule_declines_the_grid() {
    assert!(refused(&(cells() + &side_note("733.001"))));
}

#[test]
fn a_line_centred_on_the_top_rule_reads_before_the_table() {
    let content = side_note("784") + &cells();
    assert_eq!(read(&content).unwrap(), ["Side note", "table"]);
}

#[test]
fn a_line_centred_just_below_the_top_rule_declines_the_grid() {
    assert!(refused(&(side_note("783.999") + &cells())));
}

#[test]
fn a_header_row_of_two_cells_over_a_ruled_grid_stays_refused() {
    let content = line(58, 802, "Left") + &line(110, 802, "Right") + &cells();
    assert!(refused(&content));
}

#[test]
fn a_cell_ending_at_the_slack_past_its_right_rule_is_kept() {
    assert_eq!(read(&last_row("Beta", "132", "eii")).unwrap(), ["table"]);
}

#[test]
fn a_cell_ending_beyond_the_slack_past_its_right_rule_declines_the_grid() {
    assert!(refused(&last_row("Beta", "132.001", "eii")));
}

#[test]
fn a_cell_starting_at_the_slack_before_its_left_rule_is_kept() {
    assert_eq!(read(&last_row("B", "88", "eii")).unwrap(), ["table"]);
}

#[test]
fn a_cell_starting_beyond_the_slack_before_its_left_rule_declines_the_grid() {
    assert!(refused(&last_row("B", "87.999", "eii")));
}

#[test]
fn a_joined_word_starting_on_a_column_rule_is_cut_into_that_column() {
    assert_eq!(
        cell_texts(&table(&last_row("Beta", "92", "eii"), &[]))[2],
        ["Beta", "eii"]
    );
}

#[test]
fn a_joined_word_starting_just_before_a_column_rule_declines_the_grid() {
    assert!(refused(&last_row("Beta", "91.999", "eii")));
}

#[test]
fn a_linked_cell_keeps_its_link_in_the_table() {
    let content = line(57, 801, "Intro.")
        + &line(58, 777, "A")
        + &line(96, 777, "Max kg")
        + &line(58, 760, "B")
        + &line(110, 760, "42")
        + &line(58, 743, "C")
        + &line(100, 743, "7");
    let table = table(&content, &[&link("99 742 108 754")]);
    let run = &table.rows[2].cells[1].paragraphs[0].runs[0];
    assert_eq!(run.text, "7");
    assert!(run.link.is_some());
}

#[test]
fn a_joined_line_on_a_page_with_a_link_is_not_cut() {
    let content = line(58, 777, "A")
        + &line(96, 777, "Max kg")
        + &line(58, 760, "B")
        + &line(110, 760, "42")
        + &line(58, 743, "Beta")
        + &line(92, 743, "7");
    let Err(error) = report(&content, &[&link("300 300 310 310")]) else {
        panic!("page converts");
    };
    assert!(error.contains("side by side"), "{error}");
}
