use super::support::*;
use super::*;
use crate::read::text_parallel::AFTER_FIRST_PASS;

const TABLE: &str = r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><si><t>abcde</t></si></sst>"#;
const REFERENCE_LEN: u64 = 5;
const SHEET_PART: &str = "xl/worksheets/sheet1.xml";

fn body(references: u64) -> String {
    let mut rows = r#"<row r="1"><c r="A1" t="inlineStr"><is><t>h</t></is></c></row>"#.to_string();
    for row in 2..=references + 1 {
        rows.push_str(&format!(
            r#"<row r="{row}"><c r="A{row}" t="s"><v>0</v></c></row>"#
        ));
    }
    sheet(&rows)
}

fn write(dir: &Path, references: u64) -> PathBuf {
    write_xlsx_with(dir, &body(references), &[("xl/sharedStrings.xml", TABLE)])
}

fn write_inline(dir: &Path, rows: u64) -> PathBuf {
    write_xlsx_with(dir, &inline_body(rows), &[])
}

fn after_the_first_pass(change: impl FnOnce() + 'static) {
    AFTER_FIRST_PASS.with(|hook| *hook.borrow_mut() = Some(Box::new(change)));
}

fn ceilings(shared_text: u64, part: u64) {
    TEST_CEILINGS.with(|slot| {
        slot.set(Some(Ceilings {
            shared_text,
            part,
            file_len: 1,
        }))
    });
}

fn reset() {
    TEST_CEILINGS.with(|slot| slot.set(None));
    AFTER_FIRST_PASS.with(|hook| hook.borrow_mut().take());
}

fn read_all(path: &Path) -> Result<usize, IqlebError> {
    let Some(opened) = open(path, None, &ConversionCancellation::new()) else {
        panic!("expected a resolved BatchSource");
    };
    opened?
        .batches
        .map(|batch| batch.map(|batch| batch.num_rows()))
        .sum()
}

fn bomb(error: IqlebError, path: &Path) -> (String, String) {
    match error {
        IqlebError::DecompressionBomb {
            path: named,
            expanded,
            limit,
        } => {
            assert_eq!(named, path.display().to_string());
            (expanded, limit)
        }
        other => panic!("{other}"),
    }
}

#[test]
fn references_totalling_the_ceiling_convert() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), 4);
    ceilings(4 * REFERENCE_LEN, u64::MAX);
    let rows = read_all(&path);
    reset();
    assert_eq!(rows.unwrap(), 4);
}

#[test]
fn one_byte_over_the_ceiling_is_refused_by_the_first_pass_naming_the_workbook_and_sheet() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), 4);
    ceilings(4 * REFERENCE_LEN - 1, u64::MAX);
    let outcome = open(&path, None, &ConversionCancellation::new());
    reset();
    let error = outcome.unwrap().err().expect("refused before any batch");
    let (expanded, limit) = bomb(error, &path);
    assert!(expanded.contains("in sheet 'Sales'"), "{expanded}");
    assert!(
        expanded.contains("20 times the size of this 1 B file"),
        "{expanded}"
    );
    assert_eq!(limit, "19 B");
}

#[test]
fn the_second_pass_is_bounded_when_the_workbook_changed_between_passes() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), 4);
    let grown_dir = dir.path().to_path_buf();
    after_the_first_pass(move || {
        write(&grown_dir, 5);
    });
    ceilings(4 * REFERENCE_LEN, u64::MAX);
    let outcome = read_all(&path);
    reset();
    bomb(outcome.unwrap_err(), &path);
}

#[test]
fn parts_totalling_the_ceiling_are_read_and_one_byte_more_is_refused_naming_the_largest() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_inline(dir.path(), 4);
    let total = inline_body(4).len() as u64;
    ceilings(u64::MAX, total);
    let rows = read_all(&path);
    ceilings(u64::MAX, total - 1);
    let refused = open(&path, None, &ConversionCancellation::new());
    let listed = sheets(&path);
    reset();
    assert_eq!(rows.unwrap(), 4);
    let (expanded, limit) = bomb(refused.unwrap().err().unwrap(), &path);
    assert!(expanded.contains(SHEET_PART), "{expanded}");
    assert_eq!(limit, format!("{} B", total - 1));
    bomb(listed.unwrap().unwrap_err(), &path);
}

#[test]
fn the_second_pass_bounds_the_sheet_part_when_it_grew_between_passes() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_inline(dir.path(), 4);
    let total = inline_body(4).len() as u64;
    let grown_dir = dir.path().to_path_buf();
    after_the_first_pass(move || {
        write_inline(&grown_dir, 5);
    });
    ceilings(u64::MAX, total);
    let outcome = read_all(&path);
    reset();
    let (expanded, limit) = bomb(outcome.unwrap_err(), &path);
    assert!(expanded.contains(SHEET_PART), "{expanded}");
    assert_eq!(limit, format!("{total} B"));
}

#[test]
fn a_vanished_workbook_is_an_io_error_not_a_ceiling_of_zero() {
    let dir = tempfile::tempdir().unwrap();
    let error = Ceilings::of(&dir.path().join("gone.xlsx")).err().unwrap();
    assert!(matches!(error, IqlebError::Io { .. }), "{error}");
}

#[test]
fn a_verified_workbook_is_checked_again_when_the_ceiling_or_the_file_changes() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_inline(dir.path(), 4);
    let total = inline_body(4).len() as u64;
    inflated::check(&path, &related_parts_of(&path).unwrap(), total).unwrap();
    inflated::check(&path, &related_parts_of(&path).unwrap(), total).unwrap();
    bomb(
        inflated::check(&path, &related_parts_of(&path).unwrap(), total - 1).unwrap_err(),
        &path,
    );
    write_inline(dir.path(), 9);
    bomb(
        inflated::check(&path, &related_parts_of(&path).unwrap(), total).unwrap_err(),
        &path,
    );
}

fn swapped_after_the_first_pass(part_ceiling: u64) -> Result<usize, IqlebError> {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), 1);
    let grown_dir = dir.path().to_path_buf();
    after_the_first_pass(move || {
        write(&grown_dir, 5);
    });
    ceilings(u64::MAX, part_ceiling);
    let outcome = read_all(&path);
    reset();
    outcome
}

#[test]
fn a_part_swapped_in_after_the_first_pass_that_is_exactly_the_ceiling_converts() {
    assert_eq!(
        swapped_after_the_first_pass(body(5).len() as u64).unwrap(),
        5
    );
}

#[test]
fn a_part_swapped_in_after_the_first_pass_that_is_one_byte_over_the_ceiling_is_refused() {
    let error = swapped_after_the_first_pass(body(5).len() as u64 - 1).unwrap_err();
    assert_eq!(error.kind(), "decompression-bomb");
}
