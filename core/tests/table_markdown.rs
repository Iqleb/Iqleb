use crate::common::{to_markdown, write_file};
use iqleb_core::{convert, convert_to_writer, ConvertOptions, OutputFormat, SheetSelector};

fn markdown_of(name: &str, content: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), name, content);
    let output = dir.path().join("out.md");
    to_markdown(&input, &output).expect("conversion should succeed");
    std::fs::read_to_string(output).unwrap()
}

#[test]
fn values_keep_their_source_spelling() {
    assert_eq!(
        markdown_of(
            "a.csv",
            "order_id,zip,big,code,amount\n1,00123,9007199254740993,1E5,-0.10\n"
        ),
        "| order_id | zip | big | code | amount |\n| --- | --- | --- | --- | --- |\n| 1 | 00123 | 9007199254740993 | 1E5 | -0.10 |\n"
    );
}

#[test]
fn characters_that_markdown_would_read_are_escaped() {
    assert_eq!(
        markdown_of(
            "a.csv",
            "v\n\"a|b\"\nc\\d\n*x*\n_y_\nsnake_case\n`z`\n[l](u)\n~~s~~\n<b>\n1 < 2\n&amp;\nR&D\n#1 + 2!\n"
        ),
        "| v |\n| --- |\n| a\\|b |\n| c\\\\d |\n| \\*x\\* |\n| \\_y\\_ |\n| snake_case |\n| \\`z\\` |\n| \\[l](u) |\n| \\~\\~s\\~\\~ |\n| \\<b> |\n| 1 < 2 |\n| \\&amp; |\n| R&D |\n| #1 + 2! |\n"
    );
}

#[test]
fn a_cell_that_is_only_a_web_address_is_written_as_it_is() {
    assert_eq!(
        markdown_of(
            "a.csv",
            "u\nhttps://e.test/__init__.py\nhttp://e.test:80/~b?a[0]=1\n<1@a.test>\n"
        ),
        "| u |\n| --- |\n| https://e.test/__init__.py |\n| http://e.test:80/~b?a[0]=1 |\n| \\<1@a.test> |\n"
    );
}

#[test]
fn anything_beside_or_inside_an_address_is_escaped_as_text() {
    assert_eq!(
        markdown_of(
            "a.csv",
            "u\n\"http://e.test\n*n*\"\nsee http://e.test/~b\nhttp://my_host/__i__\nhttp://*a*\nhttp://e.test/?q=1&copy;\nhttp://e.test/a|_\nhttp://e.test/?q=&copy;.\nhttp://./__a__\n"
        ),
        "| u |\n| --- |\n| http://e.test<br>\\*n\\* |\n| see http://e.test/\\~b |\n| http://my_host/\\_\\_i\\_\\_ |\n| http://\\*a\\* |\n| http://e.test/?q=1\\&copy; |\n| http://e.test/a\\|\\_ |\n| http://e.test/?q=\\&copy;. |\n| http://./\\_\\_a\\_\\_ |\n"
    );
}

#[test]
fn line_breaks_outer_blanks_and_empty_cells_stay_in_their_cell() {
    assert_eq!(
        markdown_of("a.csv", "a,b\n\"x\r\ny\nz\",\"  p \"\n,q\n"),
        "| a | b |\n| --- | --- |\n| x<br>y<br>z | &#32;&#32;p&#32; |\n|  | q |\n"
    );
}

#[test]
fn an_empty_value_in_a_single_column_keeps_its_row() {
    assert_eq!(
        markdown_of("a.jsonl", "{\"a\":1}\n{\"a\":null}\n{\"a\":3}\n"),
        "| a |\n| --- |\n| 1 |\n|  |\n| 3 |\n"
    );
}

#[test]
fn a_stream_writes_the_same_table() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "a.csv", "a,b\n1,2\n");
    let options = ConvertOptions {
        to: OutputFormat::Markdown,
        ..Default::default()
    };
    let mut out = Vec::new();
    let report = convert_to_writer(&input, &options, &mut out, |_| {}).unwrap();
    assert_eq!(report.rows, 1);
    assert_eq!(
        String::from_utf8(out).unwrap(),
        "| a | b |\n| --- | --- |\n| 1 | 2 |\n"
    );
}

#[test]
fn a_workbook_writes_the_named_sheet() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "a.csv", "name\nLina\n");
    let workbook = crate::common::convert_to(&input, OutputFormat::Xlsx);
    let options = ConvertOptions {
        to: OutputFormat::Markdown,
        sheet: Some(SheetSelector::Index(0)),
        ..Default::default()
    };
    let output = dir.path().join("out.md");
    convert(&workbook, &output, &options, |_| {}).unwrap();
    assert_eq!(
        std::fs::read_to_string(output).unwrap(),
        "| name |\n| --- |\n| Lina |\n"
    );
}
