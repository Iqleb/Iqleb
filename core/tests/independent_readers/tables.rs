use super::fixtures::tables;
use super::support::*;

#[test]
#[ignore]
fn soffice_reads_every_table_cell_in_order() {
    let odt = write_to_disk(&tables());
    let expected = iqleb_texts(&iqleb_reading(&odt));
    assert_same(&soffice_text(&odt), &expected);
}

#[test]
#[ignore]
fn soffice_exposes_two_tables_with_seven_cells() {
    let odt = write_to_disk(&tables());
    let html = soffice_convert(&odt, "html");
    assert_eq!(html.matches("<table").count(), 2, "{html}");
    assert_eq!(html.matches("<td").count(), 7, "{html}");
    assert_eq!(html.matches("<tr").count(), 3, "{html}");
}

#[test]
#[ignore]
fn pandoc_reads_every_table_cell_in_order() {
    let odt = write_to_disk(&tables());
    let expected = iqleb_texts(&iqleb_reading(&odt));
    assert_same(&pandoc_texts(&pandoc_json(&odt)), &expected);
}

#[test]
#[ignore]
fn pandoc_exposes_two_tables() {
    let odt = write_to_disk(&tables());
    let json = pandoc_json(&odt);
    let tables = json["blocks"]
        .as_array()
        .expect("blocks")
        .iter()
        .filter(|block| block["t"] == "Table")
        .count();
    assert_eq!(tables, 2);
}
