use super::support::*;
use super::*;
use crate::read::dimensions::limits::ODS_STRING_CELL_BYTES;
use crate::read::dimensions::ods::OdsScanError;
use crate::read::dimensions::ods_text::check_ods_text;

const CELL: &str = r#"<table:table-cell office:value-type="string" table:number-columns-repeated="2"><text:p>abc</text:p><text:p>de</text:p></table:table-cell>"#;

fn totals(xml: &str) -> Result<Vec<u64>, OdsScanError> {
    ods_text_bytes(xml.as_bytes())
        .map(|sheets| sheets.into_iter().map(|sheet| sheet.bytes).collect())
}

fn largest_cells(xml: &str) -> Vec<u64> {
    ods_text_bytes(xml.as_bytes())
        .unwrap()
        .into_iter()
        .map(|sheet| sheet.largest)
        .collect()
}

pub(super) fn table(name: &str, rows: &str) -> String {
    format!("<table:table table:name=\"{name}\">{rows}</table:table>")
}

pub(super) fn repeated_row(repeat: u64, cells: &str) -> String {
    format!("<table:table-row table:number-rows-repeated=\"{repeat}\">{cells}</table:table-row>")
}

#[test]
fn text_is_counted_once_per_repeated_row_and_column() {
    let xml = table("a", &repeated_row(3, CELL));
    assert_eq!(totals(&xml).unwrap(), [30]);
}

#[test]
fn each_sheet_is_tallied_on_its_own() {
    let xml = format!(
        "{}{}<table:table table:name=\"empty\"/>{}",
        table("a", &repeated_row(1, CELL)),
        table("b", &repeated_row(2, CELL)),
        table("c", ""),
    );
    assert_eq!(totals(&xml).unwrap(), [10, 20, 0, 0]);
}

#[test]
fn a_string_value_attribute_counts_with_its_repeats() {
    let cell = r#"<table:table-cell office:value-type="string" office:string-value="abcd" table:number-columns-repeated="5"/>"#;
    let xml = table("a", &repeated_row(2, cell));
    assert_eq!(totals(&xml).unwrap(), [40]);
}

#[test]
fn covered_cells_and_cdata_count() {
    let row = "<table:table-row><table:covered-table-cell><text:p><![CDATA[abcdef]]></text:p></table:covered-table-cell></table:table-row>";
    assert_eq!(totals(&table("a", row)).unwrap(), [6]);
}

#[test]
fn text_outside_a_cell_is_not_counted() {
    let row = "<table:table-row>padding<table:table-cell/>padding</table:table-row>";
    assert_eq!(totals(&table("a", row)).unwrap(), [0]);
}

#[test]
fn a_zero_row_repeat_is_malformed() {
    assert!(totals(&table("a", &repeated_row(0, CELL))).is_err());
}

pub(super) fn charged(xml: &str, budget: u64) -> Result<(), IqlebError> {
    let sheets = ods_sheets(xml.as_bytes()).unwrap();
    let texts = ods_text_bytes(xml.as_bytes()).unwrap();
    check_ods_text(
        &sheets,
        texts,
        &ods_budget(Path::new("far.ods"), budget),
        budget,
    )
}

#[test]
fn the_charge_is_three_copies_of_the_text_plus_the_cells() {
    let xml = table("a", &repeated_row(3, CELL));
    let sheets = ods_sheets(xml.as_bytes()).unwrap();
    let (rows, columns) = sheets[0].1;
    let exact = rows * columns * ODS_CELL_BYTES + 6 * ODS_STRING_CELL_BYTES + (30 + 4) * 3;
    assert_eq!(exact, 3 * 2 * 96 + 6 * 64 + 102);
    let budget = (exact / 32 + 1) * 32;
    charged(&xml, budget).unwrap();
    let err = charged(&xml, budget - 32).unwrap_err();
    assert_eq!(err.kind(), "needs-memory");
}

#[test]
fn a_text_cell_repeated_past_the_budget_is_refused_naming_the_sheet() {
    let xml = table("Data", &repeated_row(1_000_000, CELL));
    let message = charged(&xml, 64 * 1024 * 1024).unwrap_err().to_string();
    assert!(message.contains("sheet 'Data'"), "{message}");
    assert!(message.contains("safety limit"), "{message}");
}

#[test]
fn sheets_share_one_text_budget() {
    let one = repeated_row(1, CELL);
    let xml = format!("{}{}", table("a", &one), table("b", &one));
    charged(&xml, 4096).unwrap();
    let err = charged(&xml, 480).unwrap_err().to_string();
    assert!(err.contains("sheet 'b'"), "{err}");
}

#[test]
fn a_short_cell_repeated_a_million_times_still_fits_an_ordinary_budget() {
    let cell =
        r#"<table:table-cell office:value-type="string"><text:p>x</text:p></table:table-cell>"#;
    let xml = table(
        "a",
        &format!(
            "{}{}",
            ods_rows(&[(1, true)]),
            repeated_row(1_048_575, cell)
        ),
    );
    charged(&xml, 256 * 1024 * 1024).unwrap();
}

fn paragraph(content: &str) -> String {
    let cell = format!(
        r#"<table:table-cell office:value-type="string"><text:p>{content}</text:p></table:table-cell>"#
    );
    table("a", &repeated_row(2, &cell))
}

#[test]
fn a_space_run_counts_the_spaces_it_expands_to() {
    let xml = paragraph(r#"ab<text:s text:c="10"/>"#);
    assert_eq!(totals(&xml).unwrap(), [24]);
}

#[test]
fn a_space_element_without_a_count_is_one_space() {
    assert_eq!(totals(&paragraph("<text:s/>")).unwrap(), [2]);
    assert_eq!(totals(&paragraph("<text:s></text:s>")).unwrap(), [2]);
}

#[test]
fn a_space_count_is_read_as_the_cell_scan_reads_it() {
    let count = |value: &str| {
        let xml = paragraph(&format!(r#"<text:s text:c="{value}"/>"#));
        totals(&xml).unwrap()[0] / 2
    };
    assert_eq!(count("2147483647"), 2_147_483_647);
    assert_eq!(count("0"), 0);
    assert_eq!(count("-1"), 0);
    assert_eq!(count("-2147483648"), 0);
    assert_eq!(count("many"), 0);
    assert_eq!(count("2147483648"), 2_147_483_648);
    assert_eq!(count(""), 0);
}

#[test]
fn a_space_run_that_is_not_self_closing_counts_its_attribute() {
    let xml = paragraph(r#"<text:s text:c="7"></text:s>"#);
    assert_eq!(totals(&xml).unwrap(), [14]);
}

#[test]
fn every_character_and_entity_reference_is_charged_a_whole_character() {
    let xml = paragraph("&#x78;&amp;&#120;");
    assert_eq!(totals(&xml).unwrap(), [24]);
}

#[test]
fn text_in_an_annotation_is_not_charged_but_text_after_it_is() {
    let note = "<office:annotation><text:p>note note note</text:p></office:annotation>";
    let xml = paragraph(&format!("ab{note}cd"));
    assert_eq!(totals(&xml).unwrap(), [8]);
}

#[test]
fn a_space_run_in_an_annotation_is_not_charged() {
    let note = r#"<office:annotation><text:p><text:s text:c="99"/></text:p></office:annotation>"#;
    assert_eq!(totals(&paragraph(note)).unwrap(), [0]);
}

#[test]
fn a_space_run_outside_a_cell_is_not_charged() {
    let row = r#"<table:table-row><text:s text:c="99"/><table:table-cell/></table:table-row>"#;
    assert_eq!(totals(&table("a", row)).unwrap(), [0]);
}

#[test]
fn only_the_qualified_office_annotation_is_skipped() {
    for name in ["annotation", "text:annotation", "x:annotation"] {
        let note = format!("<{name}>note note</{name}>");
        assert_eq!(totals(&paragraph(&note)).unwrap(), [18], "{name}");
    }
}

#[test]
fn an_annotation_ends_at_its_first_closing_tag() {
    let note = "<office:annotation>a<office:annotation>b</office:annotation>cc</office:annotation>";
    assert_eq!(totals(&paragraph(note)).unwrap(), [4]);
}

#[test]
fn the_largest_cell_of_each_sheet_is_its_own_unrepeated_text() {
    let xml = format!(
        "{}{}",
        table("a", &repeated_row(3, CELL)),
        table("b", &repeated_row(2, &text_cell("abcdefgh", 4)))
    );
    assert_eq!(largest_cells(&xml), [5, 8]);
    let attribute =
        r#"<table:table-cell office:value-type="string" office:string-value="abcdefghijkl"/>"#;
    assert_eq!(
        largest_cells(&table("c", &repeated_row(2, attribute))),
        [12]
    );
}

const SINGLE_BUDGET: u64 = 3_600_000_000;

fn single_run(count: u64) -> Result<(), IqlebError> {
    let cell = format!(
        r#"<table:table-cell office:value-type="string"><text:p><text:s text:c="{count}"/></text:p></table:table-cell>"#
    );
    charged(&table("a", &repeated_row(1, &cell)), SINGLE_BUDGET)
}

#[test]
fn a_lone_space_run_is_charged_for_the_growth_of_its_string() {
    single_run(60_000_000).unwrap();
    assert_eq!(single_run(999_999_999).unwrap_err().kind(), "needs-memory");
}

#[test]
fn a_lone_space_run_is_refused_just_above_the_batch_limit_and_passes_just_below() {
    let limit = 64 * 1024 * 1024 - 1024 * 1024;
    single_run(limit).unwrap();
    assert_eq!(single_run(limit + 32).unwrap_err().kind(), "needs-memory");
}

fn text_cell(text: &str, columns: u64) -> String {
    format!(
        r#"<table:table-cell office:value-type="string" table:number-columns-repeated="{columns}"><text:p>{text}</text:p></table:table-cell>"#
    )
}

#[test]
fn an_unqualified_closing_tag_does_not_end_an_annotation() {
    let note = "<office:annotation><annotation>x</annotation>hidden</office:annotation>";
    assert_eq!(totals(&paragraph(note)).unwrap(), [0]);
}

#[test]
fn only_the_qualified_text_s_is_a_space_run() {
    assert_eq!(totals(&paragraph(r#"<x:s text:c="9"/>"#)).unwrap(), [0]);
}

#[test]
fn a_sheet_reports_its_own_largest_cell_not_the_previous_sheets() {
    let xml = format!(
        "{}{}",
        table("a", &repeated_row(2, &text_cell("abcdefgh", 1))),
        table("b", &repeated_row(2, &text_cell("abcde", 1)))
    );
    assert_eq!(largest_cells(&xml), [8, 5]);
}

#[test]
fn the_growth_charge_rounds_up_to_whole_bytes() {
    let one = |text: usize| table("a", &repeated_row(1, &text_cell(&"x".repeat(text), 1)));
    charged(&one(58), 480).unwrap();
    assert_eq!(charged(&one(58), 448).unwrap_err().kind(), "needs-memory");
}

#[test]
fn the_largest_cell_of_any_sheet_is_charged_for_growth() {
    let big = table("a", &repeated_row(1, &text_cell(&"x".repeat(58), 1)));
    let small = table("b", &repeated_row(1, &text_cell("x", 1)));
    let xml = format!("{big}{small}");
    charged(&xml, 640).unwrap();
    assert_eq!(charged(&xml, 608).unwrap_err().kind(), "needs-memory");
}

#[test]
fn every_attribute_is_read_by_its_qualified_name_alone() {
    let space =
        |attributes: &str| totals(&paragraph(&format!("<text:s {attributes}/>"))).unwrap()[0] / 2;
    assert_eq!(space(r#"text:c="5""#), 5);
    assert_eq!(space(r#"c="5""#), 1);
    assert_eq!(space(r#"c="5" text:c="7""#), 7);
    assert_eq!(space(r#"text:c="7" c="5""#), 7);
    assert_eq!(space(r#"text:c="7" text:c="5""#), 7);
    assert_eq!(space(r#"text:c="5" text:c="7""#), 5);

    let value = |attributes: &str| {
        let cell = format!(r#"<table:table-cell office:value-type="string" {attributes}/>"#);
        totals(&table("a", &repeated_row(1, &cell))).unwrap()[0]
    };
    assert_eq!(value(r#"office:string-value="abcd""#), 4);
    assert_eq!(value(r#"string-value="abcd""#), 0);
    assert_eq!(value(r#"string-value="ab" office:string-value="abcd""#), 4);
    assert_eq!(value(r#"office:string-value="abcd" string-value="ab""#), 4);

    let twice = r#"<table:table-cell office:string-value="ab" office:string-value="abcd"/>"#;
    assert!(totals(&table("a", &repeated_row(1, twice))).is_err());

    let columns = |attributes: &str| {
        let cell = format!(r#"<table:table-cell office:string-value="ab" {attributes}/>"#);
        totals(&table("a", &repeated_row(1, &cell))).unwrap()[0]
    };
    assert_eq!(columns(r#"table:number-columns-repeated="3""#), 6);
    assert_eq!(columns(r#"number-columns-repeated="3""#), 2);
    assert_eq!(
        columns(r#"number-columns-repeated="2" table:number-columns-repeated="3""#),
        6
    );
    assert_eq!(
        columns(r#"table:number-columns-repeated="3" number-columns-repeated="2""#),
        6
    );

    let rows = |attributes: &str| {
        let row = format!("<table:table-row {attributes}>{CELL}</table:table-row>");
        totals(&table("a", &row)).unwrap()[0]
    };
    assert_eq!(rows(r#"table:number-rows-repeated="3""#), 30);
    assert_eq!(rows(r#"number-rows-repeated="3""#), 10);
    assert_eq!(
        rows(r#"number-rows-repeated="2" table:number-rows-repeated="3""#),
        30
    );
    assert_eq!(
        rows(r#"table:number-rows-repeated="3" number-rows-repeated="2""#),
        30
    );
}

fn write_single_run_ods(path: &Path, count: u64) {
    let content = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8"?>"#,
            r#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" "#,
            r#"xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" "#,
            r#"xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0">"#,
            r#"<office:body><office:spreadsheet><table:table table:name="Sheet1">"#,
            r#"<table:table-row><table:table-cell office:value-type="string"><text:p>h</text:p></table:table-cell></table:table-row>"#,
            r#"<table:table-row><table:table-cell office:value-type="string"><text:p><text:s text:c="{count}"/></text:p></table:table-cell></table:table-row>"#,
            r#"</table:table></office:spreadsheet></office:body></office:document-content>"#,
        ),
        count = count
    );
    super::ods_scanning::write_ods(path, &content, 0, "");
}

#[test]
fn a_lone_space_run_past_the_batch_limit_is_refused_before_calamine_runs() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("run.ods");
    write_single_run_ods(&path, 150_000_000);
    let err =
        crate::read::dimensions::check_ods_document(&path, 4 * 1024 * 1024 * 1024).unwrap_err();
    assert_eq!(err.kind(), "needs-memory");
}
