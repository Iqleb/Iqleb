use super::support::*;
use super::*;

fn loads_of(path: &Path) -> usize {
    count_in(&crate::read::excel::LOADS, path)
}

fn copied(dir: &tempfile::TempDir, fixture: &str, name: &str) -> PathBuf {
    let path = dir.path().join(name);
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    std::fs::copy(fixtures.join(fixture), &path).unwrap();
    path
}

const LEGACY_FIXTURES: [(&str, InputFormat); 3] = [
    ("error-cells/errors.ods", InputFormat::Ods),
    ("error-cells/errors.xls", InputFormat::Xls),
    ("error-cells/errors.xlsb", InputFormat::Xlsb),
];

fn loads_for_sheet_jobs(fixture: &str, format: InputFormat, jobs: usize, shared: bool) -> usize {
    let dir = tempfile::tempdir().unwrap();
    let path = copied(&dir, fixture, fixture.rsplit('/').next().unwrap());
    let _shared = shared.then(|| {
        let mut shared = share_archives(&[]);
        shared.share_workbooks(std::slice::from_ref(&path));
        shared
    });
    for _ in 0..jobs {
        open_sheet(&path, format, SheetSelector::Index(0)).unwrap();
    }
    loads_of(&path)
}

#[test]
fn a_shared_legacy_workbook_is_loaded_once_for_every_sheet_job() {
    for (fixture, format) in LEGACY_FIXTURES {
        assert_eq!(
            loads_for_sheet_jobs(fixture, format, 4, true),
            1,
            "{fixture}"
        );
    }
}

#[test]
fn an_unshared_legacy_workbook_is_loaded_per_sheet_job() {
    for (fixture, format) in LEGACY_FIXTURES {
        assert_eq!(
            loads_for_sheet_jobs(fixture, format, 4, false),
            4,
            "{fixture}"
        );
    }
}

#[test]
fn a_shared_legacy_workbook_is_released_when_the_run_moves_to_another_input() {
    let dir = tempfile::tempdir().unwrap();
    let paths = ["a.xls", "b.xls"].map(|name| copied(&dir, "error-cells/errors.xls", name));
    let mut shared = share_archives(&[]);
    shared.share_workbooks(&paths);
    for path in [&paths[0], &paths[1], &paths[0]] {
        open_sheet(path, InputFormat::Xls, SheetSelector::Index(0)).unwrap();
    }
    assert_eq!(paths.iter().map(|path| loads_of(path)).sum::<usize>(), 3);
}

#[test]
fn a_shared_ods_workbook_reads_its_cell_corrections_once() {
    let scans = |shared| {
        let dir = tempfile::tempdir().unwrap();
        let path = copied(&dir, "error-cells/errors.ods", "book.ods");
        let mut guard = share_archives(&[]);
        if shared {
            guard.share_workbooks(std::slice::from_ref(&path));
        }
        for _ in 0..4 {
            open_sheet(&path, InputFormat::Ods, SheetSelector::Index(0)).unwrap();
        }
        count_in(&crate::read::excel::SCANS, &path)
    };
    assert_eq!((scans(true), scans(false)), (1, 4));
}

#[test]
fn a_workbook_is_not_retained_once_the_run_ends() {
    let dir = tempfile::tempdir().unwrap();
    let path = copied(&dir, "error-cells/errors.xls", "book.xls");
    let mut guard = share_archives(&[]);
    guard.share_workbooks(std::slice::from_ref(&path));
    let open = || {
        open_sheet(&path, InputFormat::Xls, SheetSelector::Index(0)).unwrap();
    };
    open();
    open();
    assert_eq!(workbook_loads(&path), Some(1));
    drop(guard);
    open();
    open();
    assert_eq!((loads_of(&path), workbook_loads(&path)), (3, Some(1)));
}

#[test]
fn a_finished_run_keeps_its_workbook_loads_when_another_run_ends_after_it() {
    let dir = tempfile::tempdir().unwrap();
    let paths = ["a.xls", "b.xls"].map(|name| copied(&dir, "error-cells/errors.xls", name));
    let mut runs: Vec<SharedArchives> = paths
        .iter()
        .map(|path| {
            let mut run = share_archives(&[]);
            run.share_workbooks(std::slice::from_ref(path));
            run
        })
        .collect();
    for path in &paths {
        open_sheet(path, InputFormat::Xls, SheetSelector::Index(0)).unwrap();
    }
    runs.clear();
    assert_eq!(
        paths
            .iter()
            .map(|path| workbook_loads(path))
            .collect::<Vec<_>>(),
        [Some(1), Some(1)]
    );
}

#[test]
fn an_xls_workbook_is_never_probed_as_a_zip_package() {
    let dir = tempfile::tempdir().unwrap();
    let path = copied(&dir, "error-cells/errors.xls", "book.xls");
    open_sheet(&path, InputFormat::Xls, SheetSelector::Index(0)).unwrap();
    assert_eq!(parses_of(&path), 0);
}
