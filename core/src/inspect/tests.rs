use super::image::multi_frame_note;
use super::names::{LISTED_SHEETS_PER_KIND, LISTED_SHEET_NAME_CHARS};
use super::sample::{next_batch, SAMPLE_CELL_MAX_CHARS};
use super::{available_names, cap_sample_cell, no_cell_sheets_error};
use crate::format::{InputFormat, Sheet, SheetKind};
use crate::IqlebError;
use arrow::array::RecordBatch;
use std::path::Path;

#[test]
fn sample_cells_are_capped_on_char_boundaries() {
    assert_eq!(cap_sample_cell(None), None);
    assert_eq!(cap_sample_cell(Some("abc".into())), Some("abc".into()));
    let exact = "x".repeat(SAMPLE_CELL_MAX_CHARS);
    assert_eq!(cap_sample_cell(Some(exact.clone())), Some(exact));
    let long = cap_sample_cell(Some("x".repeat(5000))).unwrap();
    assert_eq!(long.chars().count(), SAMPLE_CELL_MAX_CHARS + 1);
    assert!(long.ends_with('…'));
    for unit in ["😀", "ع"] {
        let capped = cap_sample_cell(Some(unit.repeat(1000))).unwrap();
        assert_eq!(capped, format!("{}…", unit.repeat(SAMPLE_CELL_MAX_CHARS)));
    }
}

#[test]
fn the_multi_frame_advisory_holds_no_run_of_consecutive_spaces() {
    let note = multi_frame_note(3, InputFormat::Gif).text;
    assert_eq!(
        note,
        "3 frames — a conversion keeps the first unless another is chosen (--page N \
         for one of them or --page all for a file per frame on the command line)."
    );
}

#[test]
fn a_panic_while_pulling_a_batch_is_a_read_error() {
    let mut batches = std::iter::from_fn(|| -> Option<Result<RecordBatch, IqlebError>> {
        panic!("index out of bounds")
    });
    let error = next_batch(&mut batches, Path::new("x.parquet"))
        .unwrap()
        .unwrap_err();
    let tag = ("detailTag", "read-refused".to_string());
    assert!(error.fields().contains(&tag), "{error}");
    let error = error.to_string();
    assert!(
        error.contains("the reader panicked while decoding a batch: index out of bounds"),
        "{error}"
    );
    assert!(error.contains("x.parquet"), "{error}");
}

fn names(count: usize) -> Vec<String> {
    (0..count).map(|i| format!("S{i}")).collect()
}

#[test]
fn not_found_lists_at_most_three_names_then_counts_the_rest() {
    let hint = "('iqleb inspect <file> --list-sheets' lists them all on the command line)";
    for count in 0..=LISTED_SHEETS_PER_KIND {
        let all = names(count);
        assert_eq!(
            available_names(all.iter().map(String::as_str), "--list-sheets"),
            all.join(", ")
        );
    }
    let four = names(LISTED_SHEETS_PER_KIND + 1);
    assert_eq!(
        available_names(four.iter().map(String::as_str), "--list-sheets"),
        format!("S0, S1, S2 and 1 more {hint}")
    );
    let many = names(4000);
    assert_eq!(
        available_names(many.iter().map(String::as_str), "--list-tables"),
        "S0, S1, S2 and 3997 more ('iqleb inspect <file> --list-tables' lists them all on the command line)"
    );
}

#[test]
fn listed_names_are_cut_at_sixty_four_characters_in_every_list() {
    let exact = "n".repeat(LISTED_SHEET_NAME_CHARS);
    let long = "é".repeat(LISTED_SHEET_NAME_CHARS + 1);
    let cut = format!("{}…", "é".repeat(LISTED_SHEET_NAME_CHARS));
    let sheets = [exact.as_str(), long.as_str()];
    assert_eq!(
        available_names(sheets.iter().copied(), "--list-sheets"),
        format!("{exact}, {cut}")
    );
    let charts: Vec<Sheet> = (0..4)
        .map(|i| Sheet {
            name: if i == 0 {
                long.clone()
            } else {
                format!("C{i}")
            },
            kind: SheetKind::Chart,
            hidden: false,
        })
        .collect();
    let message = no_cell_sheets_error(Path::new("c.xlsx"), &charts)
        .unwrap()
        .to_string();
    assert!(
        message.contains(&format!("({cut}, C1, C2 and 1 more)")),
        "{message}"
    );
}
