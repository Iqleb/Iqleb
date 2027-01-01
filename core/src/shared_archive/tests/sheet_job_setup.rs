use super::support::*;
use super::*;

fn package_checks_of(path: &Path) -> usize {
    count_in(&crate::read::excel::xlsx_stream::PACKAGE_CHECKS, path)
}

fn kind_sniffs_of(path: &Path) -> usize {
    count_in(&crate::read::excel::KIND_SNIFFS, path)
}

#[test]
fn the_package_is_checked_once_for_a_shared_fan_out_of_any_width() {
    for sheets in [2, 40, 160] {
        assert_eq!(
            counted_for_sheet_jobs(sheets, true, package_checks_of),
            1,
            "{sheets} sheets"
        );
    }
}

#[test]
fn an_unshared_conversion_checks_the_package_per_job() {
    assert_eq!(counted_for_sheet_jobs(3, false, package_checks_of), 3);
}

#[test]
fn the_package_kind_is_sniffed_once_for_a_shared_fan_out_of_any_width() {
    for sheets in [2, 40, 160] {
        assert_eq!(
            counted_for_sheet_jobs(sheets, true, kind_sniffs_of),
            1,
            "{sheets} sheets"
        );
    }
}

#[test]
fn an_unshared_conversion_sniffs_the_package_kind_per_job() {
    assert!(counted_for_sheet_jobs(3, false, kind_sniffs_of) >= 3);
}

#[test]
fn a_damaged_local_name_is_refused_for_every_sheet_job_shared_or_not() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.xlsx");
    write_sheets(&path, false, 3);
    let mut bytes = std::fs::read(&path).unwrap();
    bytes[30] = b'#';
    std::fs::write(&path, bytes).unwrap();
    let separate = fan_out_outputs(&path, 3, false);
    let shared = fan_out_outputs(&path, 3, true);
    assert_eq!(shared, separate);
    assert!(shared.iter().all(Result::is_err));
}

#[test]
fn a_shared_fan_out_reads_the_same_sheets_as_separate_jobs() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.xlsx");
    write_sheets(&path, false, 5);
    assert_eq!(
        fan_out_outputs(&path, 5, true),
        fan_out_outputs(&path, 5, false)
    );
}

#[test]
fn the_sheet_list_is_one_allocation_for_every_job_of_a_shared_fan_out() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.xlsx");
    write_sheets(&path, false, 3);
    let _shared = share_archives(std::slice::from_ref(&path));
    let lists: Vec<_> = (0..3)
        .map(|_| crate::read::dimensions::workbook_sheet_list(&path).unwrap())
        .collect();
    assert_eq!(lists[0].len(), 3);
    assert!(lists.iter().all(|list| Arc::ptr_eq(list, &lists[0])));
}

#[test]
fn an_unshared_conversion_lists_the_sheets_per_job() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.xlsx");
    write_sheets(&path, false, 3);
    let first = crate::read::dimensions::workbook_sheet_list(&path).unwrap();
    let second = crate::read::dimensions::workbook_sheet_list(&path).unwrap();
    assert!(!Arc::ptr_eq(&first, &second));
}
