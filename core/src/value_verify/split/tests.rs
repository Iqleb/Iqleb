use super::*;
use arrow::array::{Int64Array, StringArray};
use arrow::datatypes::{Field, Schema};
use rust_xlsxwriter::Workbook;

type Sheet<'a> = (&'a str, Vec<(i64, &'a str)>);

const ROWS: [(i64, &str); 6] = [
    (1, "Paris"),
    (2, "Aleppo"),
    (3, "Paris"),
    (4, "Paris"),
    (5, "Aleppo"),
    (6, "Rome"),
];

fn by_city() -> Vec<Sheet<'static>> {
    ["Paris", "Aleppo", "Rome"]
        .map(|city| (city, ROWS.into_iter().filter(|(_, c)| *c == city).collect()))
        .into()
}

fn by_two_rows() -> Vec<Sheet<'static>> {
    ["Sheet1", "Sheet2", "Sheet3"]
        .into_iter()
        .zip(ROWS.chunks(2).map(<[_]>::to_vec))
        .collect()
}

fn digest(column: Option<usize>, rows_per_sheet: u32) -> SharedSplitDigest {
    let schema = Arc::new(Schema::new(vec![
        Field::new("id", DataType::Int64, false),
        Field::new("city", DataType::Utf8, true),
    ]));
    let batch = RecordBatch::try_new(
        schema.clone(),
        vec![
            Arc::new(Int64Array::from_iter_values(ROWS.map(|(id, _)| id))),
            Arc::new(StringArray::from_iter_values(ROWS.map(|(_, city)| city))),
        ],
    )
    .unwrap();
    let source = BatchSource {
        schema,
        total_rows: None,
        bytes_read: None,
        batches: Box::new([Ok(batch.slice(0, 4)), Ok(batch.slice(4, 2))].into_iter()),
        note: None,
        metadata_stats: None,
    };
    let (source, digest) = tap(source, Path::new("in.csv"), column, rows_per_sheet);
    assert_eq!(source.batches.count(), 2);
    digest
}

fn save(path: &Path, header: [&str; 2], sheets: &[Sheet]) {
    let mut workbook = Workbook::new();
    for (name, rows) in sheets {
        let sheet = workbook.add_worksheet().set_name(*name).unwrap();
        sheet.write_row(0, 0, header).unwrap();
        for (at, (id, city)) in rows.iter().enumerate() {
            sheet.write(at as u32 + 1, 0, *id).unwrap();
            sheet.write(at as u32 + 1, 1, *city).unwrap();
        }
    }
    workbook.save(path).unwrap();
}

fn verify(expected: &SharedSplitDigest, header: [&str; 2], sheets: &[Sheet]) -> Option<String> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("out.xlsx");
    save(&path, header, sheets);
    verify_staged(expected, &path, &path, &ConversionCancellation::new())
        .err()
        .map(|error| {
            assert_eq!(error.kind(), "verify-image-mismatch");
            error.to_string()
        })
}

const HEADER: [&str; 2] = ["id", "city"];

#[track_caller]
fn assert_caught(expected: &SharedSplitDigest, sheets: &[Sheet], difference: &str) {
    let message = verify(expected, HEADER, sheets).expect("the change is caught");
    assert!(message.contains(difference), "{message}");
}

#[test]
fn correct_splits_pass() {
    assert_eq!(verify(&digest(Some(1), 100), HEADER, &by_city()), None);
    assert_eq!(verify(&digest(None, 2), HEADER, &by_two_rows()), None);
}

#[test]
fn a_dropped_row_is_caught() {
    let mut sheets = by_city();
    sheets[1].1.pop();
    assert_caught(
        &digest(Some(1), 100),
        &sheets,
        "sheet 'Aleppo' has 1 row(s), expected 2",
    );
}

#[test]
fn a_duplicated_row_is_caught() {
    let mut sheets = by_city();
    sheets[0].1.push((4, "Paris"));
    assert_caught(
        &digest(Some(1), 100),
        &sheets,
        "sheet 'Paris' has 4 row(s), expected 3",
    );
    sheets[0].1 = vec![(1, "Paris"), (1, "Paris"), (4, "Paris")];
    assert_caught(
        &digest(Some(1), 100),
        &sheets,
        "sheet 'Paris' differs from the source in row 2",
    );
}

#[test]
fn a_misplaced_row_is_caught() {
    let mut sheets = by_city();
    let last = sheets[0].1.pop().unwrap();
    sheets[0].1.push((5, "Aleppo"));
    sheets[1].1[1] = last;
    assert_caught(
        &digest(Some(1), 100),
        &sheets,
        "sheet 'Paris' differs from the source in row 3",
    );

    let mut sheets = by_two_rows();
    sheets[1].1.swap(0, 1);
    assert_caught(
        &digest(None, 2),
        &sheets,
        "sheet 'Sheet2' differs from the source in row 1",
    );
}

#[test]
fn a_missing_sheet_a_wrong_order_and_a_wrong_header_are_caught() {
    let mut sheets = by_city();
    sheets.swap(1, 2);
    assert_caught(
        &digest(Some(1), 100),
        &sheets,
        "sheet 'Rome' has 1 row(s), expected 2",
    );
    sheets.pop();
    assert_caught(&digest(Some(1), 100), &sheets, "2 sheet(s), expected 3");
    let message = verify(&digest(Some(1), 100), ["id", "town"], &by_city()).unwrap();
    assert!(message.contains("header row of sheet 'Paris'"), "{message}");
}

#[test]
fn a_full_group_is_expected_on_a_follow_on_sheet() {
    let mut sheets = by_city();
    let rest = sheets[0].1.split_off(2);
    sheets.insert(1, ("Paris (2)", rest));
    assert_eq!(verify(&digest(Some(1), 2), HEADER, &sheets), None);
}

#[test]
fn serial_days_follow_the_excel_calendar() {
    for (unix_days, serial) in [
        (-25_567, 1.0),
        (-25_509, 59.0),
        (-25_508, 61.0),
        (0, 25_569.0),
    ] {
        assert_eq!(serial_day(unix_days), serial);
    }
}

#[test]
fn an_error_cell_never_matches_text() {
    let digest_of = |cell: Cell| {
        let mut mixer = Mixer(super::super::SEED);
        cell.hash(&mut mixer);
        mixer.0
    };
    let error = Data::Error(calamine::CellErrorType::NA);
    assert!(matches!(written_cell(&error), Cell::Error));
    assert_ne!(
        digest_of(written_cell(&error)),
        digest_of(Cell::Text("\u{4}"))
    );
    assert_ne!(digest_of(written_cell(&error)), digest_of(Cell::Empty));
}

#[test]
fn a_changed_split_is_never_published() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.csv");
    let output = dir.path().join("out.xlsx");
    let rows = ROWS.map(|(id, city)| format!("{id},{city}\n")).concat();
    std::fs::write(&input, format!("id,city\n{rows}")).unwrap();
    std::fs::write(&output, "kept").unwrap();
    super::super::BEFORE_COMPARE.with(|hook| {
        *hook.borrow_mut() = Some(Box::new(|staged| {
            let mut sheets = by_city();
            sheets[1].1[1] = (4, "Aleppo");
            save(staged, HEADER, &sheets);
        }));
    });
    let options = crate::ConvertOptions {
        to: crate::OutputFormat::Xlsx,
        split: Some(crate::TableSplit::Column("city".to_string())),
        verify_values: true,
        ..Default::default()
    };
    let result = crate::convert(&input, &output, &options, |_| {});
    super::super::BEFORE_COMPARE.with(|hook| *hook.borrow_mut() = None);
    let error = result.unwrap_err();
    assert_eq!(error.kind(), "verify-image-mismatch", "{error}");
    assert!(error.to_string().contains("sheet 'Aleppo'"), "{error}");
    assert_eq!(std::fs::read(&output).unwrap(), b"kept");
}
