use iqleb_core::OutputFormat;

use super::support::{convert_table, csv_from_html, csv_of, staged, staged_fixture};

#[test]
fn spans_expand_by_repeating_text_and_header_rows_join_into_column_names() {
    let csv = csv_of("wikipedia.html", None);
    let mut lines = csv.lines();
    assert_eq!(
        lines.next().unwrap(),
        "City,Population 2010,Population 2020,Notes"
    );
    assert_eq!(
        lines.next().unwrap(),
        "Rome & surroundings,\"2,761,477\",\"2,872,800\",Capital[1]"
    );
    assert_eq!(
        lines.next().unwrap(),
        "Rome & surroundings,\"2,761,000\",\"2,873,000\",Metro\u{a0}area"
    );
    assert_eq!(
        lines.next().unwrap(),
        "Paris,\"2,148,271\",\"2,148,271\",inner cell"
    );
    assert_eq!(lines.next(), None);
}

#[test]
fn the_report_counts_expanded_cells_and_nested_tables() {
    let dir = tempfile::tempdir().unwrap();
    let input = staged_fixture(dir.path(), "wikipedia.html");
    let (_, report) = convert_table(&input, OutputFormat::Csv, None).unwrap();
    assert_eq!(report.rows, 3);
    let note = report
        .notes
        .iter()
        .find(|note| note.starts_with("HTML tables:"))
        .expect("an HTML tables note");
    assert!(
        note.contains("'table-1' read as 3 rows with 4 columns"),
        "{note}"
    );
    assert!(note.contains("5 cells repeat the text"), "{note}");
    assert!(note.contains("1 nested tables kept as text"), "{note}");
}

#[test]
fn a_spreadsheet_export_without_headers_names_columns_by_position() {
    let csv = csv_of("spreadsheet_export.html", None);
    assert_eq!(
        csv,
        "column_1,column_2,column_3\n001,apple,1.50\n002,pear,2.25\n003,\u{a0},\n"
    );
}

#[test]
fn a_real_libreoffice_export_reads_both_sheets_with_merged_and_foreign_cells() {
    assert_eq!(
        csv_of("libreoffice_calc.html", Some("table-1")),
        "column_1,column_2,column_3,column_4\nProduct,Product,Price,Share\n001,Olive oil,\"1,234.50\",12%\n002,تمر,8.25,88%\n003,A & B <C>,-3.00,\n"
    );
    assert_eq!(
        csv_of("libreoffice_calc.html", Some("table-2")),
        "column_1,column_2\nCity,Open\nRome,1\n"
    );
}

#[test]
fn arabic_text_and_numeric_character_references_survive() {
    let csv = csv_of("arabic.html", None);
    assert_eq!(csv, "المدينة,السكان\nالقاهرة,٩٬٥٠٠٬٠٠٠\nعمّان,٢٤٣٤٦٥٣\n");
}

#[test]
fn inline_elements_add_no_space_but_block_boundaries_separate_words() {
    let csv = csv_from_html(
        "<table><tr><th>Formula</th><th>Price</th><th>Site</th><th>Lines</th></tr>\
         <tr><td>H<sub>2</sub>O</td><td>$<span>12</span>.50</td>\
         <td><a href=\"x\">exam</a>ple.<b>c</b><i>om</i></td>\
         <td>one<br>two<p>three</p><div>four</div>and<select><option>five</option><option>six</option></select></td></tr></table>",
    );
    assert_eq!(
        csv,
        "Formula,Price,Site,Lines\nH2O,$12.50,example.com,one two three four and five six\n"
    );
}

#[test]
fn a_tfoot_written_before_tbody_comes_after_the_body_rows() {
    let csv = csv_from_html(
        "<table><thead><tr><th>Item</th><th>Qty</th></tr></thead>\
         <tfoot><tr><td>Total</td><td>3</td></tr></tfoot>\
         <tbody><tr><td>a</td><td>1</td></tr><tr><td>b</td><td>2</td></tr></tbody></table>",
    );
    assert_eq!(csv, "Item,Qty\na,1\nb,2\nTotal,3\n");
}

#[test]
fn a_multi_row_header_keeps_a_sub_header_that_ends_the_text_above_it() {
    let csv = csv_from_html(
        "<table><thead><tr><th colspan=\"3\">Test 1</th></tr>\
         <tr><th>1</th><th>2</th><th>3</th></tr></thead>\
         <tbody><tr><td>a</td><td>b</td><td>c</td></tr></tbody></table>",
    );
    assert_eq!(csv, "Test 1 1,Test 1 2,Test 1 3\na,b,c\n");
}

#[test]
fn a_multi_row_header_keeps_a_sub_header_equal_to_the_text_above_it() {
    let csv = csv_from_html(
        "<table><thead><tr><th colspan=\"3\">1</th></tr>\
         <tr><th>1</th><th>2</th><th>3</th></tr></thead>\
         <tbody><tr><td>a</td><td>b</td><td>c</td></tr></tbody></table>",
    );
    assert_eq!(csv, "1 1,1 2,1 3\na,b,c\n");
}

#[test]
fn a_header_cell_that_spans_down_is_named_once_and_a_separate_equal_cell_twice() {
    let csv = csv_from_html(
        "<table><thead><tr><th rowspan=\"3\">City</th><th>Total</th><th>x</th></tr>\
         <tr><th>Total</th><th rowspan=\"2\">y</th></tr><tr><th></th></tr></thead>\
         <tbody><tr><td>a</td><td>b</td><td>c</td></tr></tbody></table>",
    );
    assert_eq!(csv, "City,Total Total,x y\na,b,c\n");
}

#[test]
fn a_row_span_ends_with_its_table_section() {
    let csv = csv_from_html(
        "<table><thead><tr><th rowspan=\"9\">k</th><th>v</th></tr></thead>\
         <tfoot><tr><td>Total</td><td>3</td></tr></tfoot>\
         <tbody><tr><td rowspan=\"9\">a</td><td>1</td></tr><tr><td>2</td></tr></tbody></table>",
    );
    assert_eq!(csv, "k,v\na,1\na,2\nTotal,3\n");
}

#[test]
fn repeated_column_names_take_the_next_free_suffix() {
    let csv = csv_from_html(
        "<table><thead><tr><th>n</th><th>n</th><th>n_2</th><th>n</th><th>n</th>\
         <th>a</th><th>a_2</th><th>a</th></tr></thead>\
         <tbody><tr><td>1</td><td>2</td><td>3</td><td>4</td><td>5</td>\
         <td>6</td><td>7</td><td>8</td></tr></tbody></table>",
    );
    assert_eq!(csv, "n,n_2,n_2_2,n_3,n_4,a,a_2,a_3\n1,2,3,4,5,6,7,8\n");
}

#[test]
fn an_equation_in_a_cell_is_written_in_linear_form_and_counted() {
    let dir = tempfile::tempdir().unwrap();
    let input = staged(
        dir.path(),
        "math.html",
        b"<table><tr><th>dose</th></tr><tr><td>1<math><mfrac><mn>1</mn><mn>2</mn></mfrac></math> mg</td></tr></table>",
    );
    let (output, report) = convert_table(&input, OutputFormat::Csv, None).unwrap();
    assert_eq!(std::fs::read_to_string(output).unwrap(), "dose\n1 1/2 mg\n");
    assert!(
        report
            .notes
            .iter()
            .any(|note| note.contains("1 equations read as linear text")),
        "{:?}",
        report.notes
    );
}

#[test]
fn an_image_alone_in_a_cell_gives_its_alternative_text() {
    let csv = csv_from_html(
        "<table><tr><th>Item</th><th>Stock</th><th><img src=\"h.png\" alt=\"Rating\"></th></tr>\
         <tr><td>a</td><td> <img src=\"t.png\" alt=\"Yes\"> </td>\
         <td><a href=\"x\"><img alt=\"half\"><img alt=\" full  star \"></a></td></tr>\
         <tr><td>b</td><td><img src=\"t.png\"></td><td><img alt=\"icon\">3</td></tr></table>",
    );
    assert_eq!(csv, "Item,Stock,Rating\na,Yes,half full star\nb,,3\n");
}

#[test]
fn a_caption_is_named_in_the_report_of_its_own_table() {
    let dir = tempfile::tempdir().unwrap();
    let input = staged(
        dir.path(),
        "caption.html",
        b"<table><caption>Prices in <b>thousands</b>\n of euro</caption><tr><th>a</th></tr><tr><td>1</td></tr></table>\
          <table><caption> </caption><tr><th>a</th></tr><tr><td>1</td></tr></table>",
    );
    let note_of = |table| {
        let (_, report) = convert_table(&input, OutputFormat::Csv, Some(table)).unwrap();
        report
            .notes
            .iter()
            .find(|note| note.starts_with("HTML tables:"))
            .expect("an HTML tables note")
            .to_string()
    };
    assert!(
        note_of("table-1")
            .contains("not in the output: the table caption 'Prices in thousands of euro'"),
        "{}",
        note_of("table-1")
    );
    assert!(!note_of("table-2").contains("caption"));
}

#[test]
fn scripts_and_styles_are_neither_cells_nor_text() {
    let csv = csv_from_html(
        "<table><tr><th>a</th><th>b</th></tr>\
         <tr><script>one</script><td>1<script>two</script></td><td>2<style>three</style></td></tr></table>",
    );
    assert_eq!(csv, "a,b\n1,2\n");
}

#[test]
fn text_after_an_equation_and_adjacent_images_keep_a_space() {
    let csv = csv_from_html(
        "<table><tr><th>a</th><th>b</th></tr>\
         <tr><td><math><mi>x</mi></math>mg</td><td><img alt=\"one\"><img alt=\"two\"></td></tr></table>",
    );
    assert_eq!(csv, "a,b\nx mg,one two\n");
}

#[test]
fn a_row_span_after_the_last_cell_ends_with_its_count() {
    let csv = csv_from_html(
        "<table><tr><th>a</th><th>b</th></tr>\
         <tr><td>1</td><td rowspan=3>2</td></tr><tr></tr><tr></tr><tr></tr></table>",
    );
    assert_eq!(csv, "a,b\n1,2\n,2\n,2\n,\n");
}
