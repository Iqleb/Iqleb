use crate::common::options::options_for;
use std::path::Path;

use iqleb_core::{convert, inspect, OutputFormat, SheetSelector};

use crate::common::xlsx_book::{write_sheets, write_xlsx, Sheet};

const LONG_TEXT: usize = 1_000_000;

fn column_of_references(count: usize) -> String {
    (1..=count)
        .map(|row| {
            let cell = if row == 1 {
                r#"t="inlineStr"><is><t>header</t></is>"#.to_string()
            } else {
                r#"t="s"><v>0</v>"#.to_string()
            };
            format!(r#"<row r="{row}"><c r="A{row}" {cell}</c></row>"#)
        })
        .collect()
}

fn to_csv(book: &Path) -> (std::path::PathBuf, Result<(), iqleb_core::IqlebError>) {
    let output = book.with_extension("csv");
    let result = convert(book, &output, &options_for(OutputFormat::Csv), |_| {}).map(|_| ());
    (output, result)
}

#[test]
fn a_small_workbook_repeating_one_long_string_is_refused_before_any_output() {
    let dir = tempfile::tempdir().unwrap();
    let text = "x".repeat(LONG_TEXT);
    let book = write_xlsx(
        dir.path(),
        "repeat.xlsx",
        &column_of_references(1_100),
        &[&text],
    );
    let err = inspect(&book, None).unwrap_err();
    assert_eq!(err.kind(), "decompression-bomb", "{err}");
    assert!(err.to_string().contains("in sheet 'Data'"), "{err}");
    let (output, result) = to_csv(&book);
    assert_eq!(result.unwrap_err().kind(), "decompression-bomb");
    assert!(!output.exists());
}

#[test]
fn a_short_string_repeated_many_times_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    let book = write_xlsx(
        dir.path(),
        "short.xlsx",
        &column_of_references(5_000),
        &["ab"],
    );
    let (output, result) = to_csv(&book);
    result.unwrap();
    let text = std::fs::read_to_string(output).unwrap();
    assert_eq!(text.lines().count(), 5_000);
    assert!(text.lines().skip(1).all(|line| line == "ab"));
}

fn three_sheets_of_references(dir: &Path) -> std::path::PathBuf {
    let text = "x".repeat(LONG_TEXT);
    let sheets: Vec<Sheet> = [("One", 1), ("Two", 2), ("Three", 3)]
        .into_iter()
        .map(|(name, number)| Sheet {
            name,
            part: [
                "xl/worksheets/a.xml",
                "xl/worksheets/b.xml",
                "xl/worksheets/c.xml",
            ][number - 1],
            rows: column_of_references(400),
        })
        .collect();
    write_sheets(dir, "three.xlsx", &sheets, &[&text], &[])
}

#[test]
fn the_sheets_of_one_shared_conversion_draw_on_one_text_ceiling() {
    let dir = tempfile::tempdir().unwrap();
    let book = three_sheets_of_references(dir.path());
    for name in ["One", "Two", "Three"] {
        inspect(&book, Some(&SheetSelector::Name(name.into()))).unwrap();
    }
    let mut shared = iqleb_core::share_archives(&[]);
    shared.share_workbooks(std::slice::from_ref(&book));
    let outcomes: Vec<_> = ["One", "Two", "Three"]
        .into_iter()
        .map(|name| inspect(&book, Some(&SheetSelector::Name(name.into()))))
        .collect();
    assert!(outcomes[0].is_ok() && outcomes[1].is_ok());
    let err = outcomes[2].as_ref().unwrap_err();
    assert_eq!(err.kind(), "decompression-bomb", "{err}");
    assert!(err.to_string().contains("in sheet 'Three'"), "{err}");
}

#[test]
fn the_refusal_states_the_file_size_and_how_many_times_larger_the_text_is() {
    let dir = tempfile::tempdir().unwrap();
    let text = "x".repeat(LONG_TEXT);
    let book = write_xlsx(
        dir.path(),
        "factor.xlsx",
        &column_of_references(1_100),
        &[&text],
    );
    let file_len = std::fs::metadata(&book).unwrap().len();
    let factor = 1_074 * LONG_TEXT as u64 / file_len;
    let err = inspect(&book, None).unwrap_err();
    let sentence = err.to_string();
    let file = format!("{:.1} KiB", file_len as f64 / 1024.0);
    assert!(sentence.contains(&format!("{factor} times")), "{sentence}");
    assert!(sentence.contains(&file), "{sentence}");
    let fields = err.fields();
    let expanded = &fields.iter().find(|(key, _)| *key == "expanded").unwrap().1;
    assert!(expanded.contains(&format!("{factor} times")), "{expanded}");
    assert!(expanded.contains(&file), "{expanded}");
}
