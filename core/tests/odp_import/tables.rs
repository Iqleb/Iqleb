use super::support::*;
use iqleb_core::rich_content::ObjectContent;

#[test]
fn tables_keep_cells_widths_heights_and_fills() {
    let automatic = "<style:style style:name=\"co1\" style:family=\"table-column\"><style:table-column-properties style:column-width=\"3cm\"/></style:style>\
<style:style style:name=\"ro1\" style:family=\"table-row\"><style:table-row-properties style:row-height=\"1cm\"/></style:style>\
<style:style style:name=\"ce1\" style:family=\"table-cell\"><style:table-cell-properties fo:background-color=\"#ffcc00\"/></style:style>";
    let table = "<draw:frame svg:x=\"1cm\" svg:y=\"1cm\" svg:width=\"6cm\" svg:height=\"2cm\"><table:table>\
<table:table-column table:style-name=\"co1\" table:number-columns-repeated=\"2\"/>\
<table:table-row table:style-name=\"ro1\"><table:table-cell table:style-name=\"ce1\"><text:p>A</text:p></table:table-cell><table:table-cell><text:p>B</text:p></table:table-cell></table:table-row>\
<table:table-row table:style-name=\"ro1\"><table:table-cell table:number-columns-spanned=\"2\"><text:p>Wide</text:p></table:table-cell><table:covered-table-cell/></table:table-row>\
</table:table></draw:frame>";
    let deck = read_with(automatic, &page("A", table));
    let object = objects(&deck, 0)[0];
    let ObjectContent::Table(table) = &object.content else {
        panic!("expected table")
    };
    assert_eq!(table.rows.len(), 2);
    assert_eq!(table.rows[0].cells.len(), 2);
    let cell = |row: usize, column: usize| -> String {
        table.rows[row].cells[column]
            .paragraphs
            .iter()
            .flat_map(|paragraph| paragraph.runs.iter().map(|run| run.text.as_str()))
            .collect()
    };
    assert_eq!(
        (
            cell(0, 0).as_str(),
            cell(0, 1).as_str(),
            cell(1, 0).as_str()
        ),
        ("A", "B", "Wide")
    );
    let detail = object.detail.table.as_ref().expect("table detail");
    assert_eq!(detail.column_widths_emu, [1_080_000, 1_080_000]);
    assert_eq!(detail.row_heights_emu, [360_000, 360_000]);
    assert_eq!(detail.cell_fills[0][0].map(|color| color.red), Some(255));
    assert_eq!(detail.cell_fills[0][1], None);
    deck.validate().unwrap();
}

#[test]
fn header_rows_and_ragged_rows_are_normalised() {
    let table = "<draw:frame svg:width=\"6cm\" svg:height=\"2cm\"><table:table><table:table-column table:number-columns-repeated=\"2\"/>\
<table:table-header-rows><table:table-row><table:table-cell><text:p>H</text:p></table:table-cell><table:table-cell/></table:table-row></table:table-header-rows>\
<table:table-row><table:table-cell><text:p>only</text:p></table:table-cell></table:table-row></table:table></draw:frame>";
    let deck = read_pages(&page("A", table));
    let ObjectContent::Table(table) = &objects(&deck, 0)[0].content else {
        panic!("expected table")
    };
    assert!(table.rows.iter().all(|row| row.cells.len() == 2));
    deck.validate().unwrap();
}

fn spanned(table_body: &str) -> iqleb_core::rich_content::Presentation {
    let table = format!("<draw:frame svg:width=\"9cm\" svg:height=\"3cm\"><table:table><table:table-column table:number-columns-repeated=\"3\"/>{table_body}</table:table></draw:frame>");
    read_pages(&page("A", &table))
}

fn spans_of(deck: &iqleb_core::rich_content::Presentation) -> Vec<(usize, usize, usize, usize)> {
    objects(deck, 0)[0]
        .detail
        .table
        .as_ref()
        .unwrap()
        .spans
        .iter()
        .map(|span| (span.row, span.column, span.rows, span.columns))
        .collect()
}

#[test]
fn a_table_keeps_the_width_of_its_last_allowed_column() {
    let automatic = "<style:style style:name=\"co1\" style:family=\"table-column\"><style:table-column-properties style:column-width=\"3cm\"/></style:style>\
<style:style style:name=\"co2\" style:family=\"table-column\"><style:table-column-properties style:column-width=\"1cm\"/></style:style>";
    let table = "<draw:frame svg:width=\"6cm\" svg:height=\"2cm\"><table:table><table:table-column table:style-name=\"co1\" table:number-columns-repeated=\"255\"/>\
<table:table-column table:style-name=\"co2\" table:number-columns-repeated=\"9\"/><table:table-column table:style-name=\"co1\"/>\
<table:table-row><table:table-cell><text:p>A</text:p></table:table-cell></table:table-row></table:table></draw:frame>";
    let deck = read_with(automatic, &page("A", table));
    let detail = objects(&deck, 0)[0].detail.table.as_ref().unwrap();
    assert_eq!(detail.column_widths_emu.len(), 256);
    assert_eq!(detail.column_widths_emu[254..], [1_080_000, 360_000]);
}

#[test]
fn column_and_row_spans_are_modelled_with_their_text_in_the_first_cell() {
    let deck = spanned(
        "<table:table-row><table:table-cell table:number-columns-spanned=\"2\" table:number-rows-spanned=\"2\"><text:p>Block</text:p></table:table-cell><table:covered-table-cell/><table:table-cell><text:p>C</text:p></table:table-cell></table:table-row>\
<table:table-row><table:covered-table-cell/><table:covered-table-cell/><table:table-cell><text:p>F</text:p></table:table-cell></table:table-row>",
    );
    assert_eq!(spans_of(&deck), [(0, 0, 2, 2)]);
    deck.validate().unwrap();
}

#[test]
fn spans_past_the_grid_are_clamped() {
    let deck = spanned(
        "<table:table-row><table:table-cell/><table:table-cell table:number-columns-spanned=\"9\"/><table:covered-table-cell/></table:table-row>\
<table:table-row><table:table-cell table:number-rows-spanned=\"5\"/><table:table-cell table:number-columns-spanned=\"2\"/><table:covered-table-cell/></table:table-row>",
    );
    assert_eq!(spans_of(&deck), [(0, 1, 1, 2), (1, 1, 1, 2)]);
    deck.validate().unwrap();
}

#[test]
fn an_overlapping_span_is_dropped() {
    let deck = spanned(
        "<table:table-row><table:table-cell table:number-columns-spanned=\"2\" table:number-rows-spanned=\"2\"/><table:covered-table-cell/><table:table-cell/></table:table-row>\
<table:table-row><table:covered-table-cell/><table:table-cell table:number-columns-spanned=\"2\"/><table:covered-table-cell/></table:table-row>",
    );
    assert_eq!(spans_of(&deck), [(0, 0, 2, 2)]);
    deck.validate().unwrap();
}

#[test]
fn a_one_by_one_span_and_invalid_counts_add_nothing() {
    let deck = spanned(
        "<table:table-row><table:table-cell table:number-columns-spanned=\"1\"/><table:table-cell table:number-columns-spanned=\"0\"/><table:table-cell table:number-columns-spanned=\"x\"/></table:table-row>",
    );
    assert!(spans_of(&deck).is_empty());
}

fn repeated(rows: &str, text: &str) -> String {
    format!("<draw:frame svg:width=\"9cm\" svg:height=\"3cm\"><table:table><table:table-row table:number-rows-repeated=\"{rows}\"><table:table-cell/><table:table-cell table:number-columns-repeated=\"255\"><text:p>{text}</text:p></table:table-cell></table:table-row></table:table></draw:frame>")
}

#[test]
fn a_table_above_the_byte_limit_is_refused() {
    let deck = Odp::slides(&page("A", &repeated("256", &"r".repeat(8 << 10))));
    assert_eq!(refusal(&deck).0, "limit-exceeded");
}

#[test]
fn repeated_cells_and_rows_keep_their_order_and_text() {
    let deck = read_pages(&page("A", &repeated("390", "r")));
    let ObjectContent::Table(table) = &objects(&deck, 0)[0].content else {
        panic!("expected table")
    };
    assert_eq!(table.rows.len(), 390);
    for row in &table.rows {
        assert_eq!(row.cells.len(), 256);
        assert!(row.cells[0].paragraphs.is_empty());
        assert!(row.cells[1..]
            .iter()
            .all(|cell| cell.paragraphs[0].runs[0].text == "r"));
    }
    deck.validate().unwrap();
}

#[test]
fn a_table_above_the_row_or_cell_limit_is_refused() {
    for rows in ["391", "4097", "18446744073709551615"] {
        let deck = Odp::slides(&page("A", &repeated(rows, "r")));
        assert_eq!(refusal(&deck).0, "limit-exceeded", "{rows}");
    }
}

#[test]
fn the_row_limit_itself_is_accepted() {
    let row = "<table:table-row table:number-rows-repeated=\"4096\"><table:table-cell><text:p>r</text:p></table:table-cell></table:table-row>";
    let deck = spanned(row);
    let ObjectContent::Table(table) = &objects(&deck, 0)[0].content else {
        panic!("expected table")
    };
    assert_eq!(table.rows.len(), 4_096);
    let over = Odp::slides(&page(
        "A",
        &format!("<draw:frame svg:width=\"9cm\" svg:height=\"3cm\"><table:table>{row}<table:table-row><table:table-cell/></table:table-row></table:table></draw:frame>"),
    ));
    assert_eq!(refusal(&over).0, "limit-exceeded");
}

#[test]
fn counts_near_the_largest_number_do_not_wrap() {
    let huge = usize::MAX;
    let row = format!("<table:table-row><table:table-cell/><table:table-cell table:number-columns-repeated=\"{huge}\"><text:p>r</text:p></table:table-cell></table:table-row>");
    let deck = Odp::slides(&page("A", &format!("<draw:frame svg:width=\"9cm\" svg:height=\"3cm\"><table:table>{row}</table:table></draw:frame>")));
    assert_eq!(refusal(&deck).0, "limit-exceeded");
    let deck = spanned(
        "<table:table-row><table:table-cell table:number-columns-spanned=\"4294967296\" table:number-rows-spanned=\"4294967296\"/><table:covered-table-cell/></table:table-row>",
    );
    assert_eq!(spans_of(&deck), [(0, 0, 1, 3)]);
}
