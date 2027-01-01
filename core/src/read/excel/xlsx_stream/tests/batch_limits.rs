use super::support::*;
use super::*;

const BATCH_LIMIT_KEY: &str = "IQLEB_XLSX_TEST_BATCH_LIMIT";

static BATCH_LIMIT_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn open_shared_string_sheet(
    limit: usize,
    string_len: usize,
    rows: usize,
    refs_per_row: usize,
) -> Result<Vec<usize>, IqlebError> {
    let _guard = BATCH_LIMIT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    std::env::set_var(BATCH_LIMIT_KEY, limit.to_string());
    let table = format!(
        r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><si><t>{}</t></si><si><t>head</t></si></sst>"#,
        "x".repeat(string_len)
    );
    let header: String = (0..refs_per_row)
        .map(|c| format!(r#"<c r="{}1" t="s"><v>1</v></c>"#, (b'A' + c as u8) as char))
        .collect();
    let mut body = format!(r#"<row r="1">{header}</row>"#);
    for r in 2..=rows + 1 {
        let cells: String = (0..refs_per_row)
            .map(|c| {
                format!(
                    r#"<c r="{}{r}" t="s"><v>0</v></c>"#,
                    (b'A' + c as u8) as char
                )
            })
            .collect();
        body.push_str(&format!(r#"<row r="{r}">{cells}</row>"#));
    }
    let dir = tempfile::tempdir().unwrap();
    let path = write_xlsx_with(
        dir.path(),
        &sheet(&body),
        &[("xl/sharedStrings.xml", &table)],
    );
    let outcome = (|| {
        let Some(opened) = open(&path, None, &ConversionCancellation::new()) else {
            panic!("expected a resolved BatchSource");
        };
        opened?
            .batches
            .map(|batch| batch.map(|b| b.num_rows()))
            .collect()
    })();
    std::env::remove_var(BATCH_LIMIT_KEY);
    outcome
}

#[test]
fn a_batch_of_long_shared_string_references_is_cut_by_bytes() {
    let batches = open_shared_string_sheet(1_000_000, 100_000, 50, 1).unwrap();
    assert_eq!(batches.iter().sum::<usize>(), 50);
    assert!(batches.iter().all(|&rows| rows <= 6), "{batches:?}");
}

#[test]
fn one_shared_string_cell_over_the_batch_limit_is_refused_naming_sheet_and_row() {
    let error = open_shared_string_sheet(1_000_000, 1_500_000, 3, 1).unwrap_err();
    assert!(matches!(error, IqlebError::NeedsMemory { .. }), "{error}");
    let text = error.to_string();
    assert!(text.contains("'Sales'") && text.contains("row 2"), "{text}");
}

#[test]
fn a_row_of_shared_string_cells_over_the_batch_limit_is_refused() {
    let error = open_shared_string_sheet(1_000_000, 400_000, 3, 3).unwrap_err();
    assert!(matches!(error, IqlebError::NeedsMemory { .. }), "{error}");
    let text = error.to_string();
    assert!(text.contains("'Sales'") && text.contains("row 2"), "{text}");
}
