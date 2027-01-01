use super::support::{grid_content, to_xlsx, write_pages};
use iqleb_core::rich_content::{MAX_TABLES, MAX_TABLE_COLUMNS};
use iqleb_core::IqlebError;

fn refusal(error: IqlebError) -> String {
    match error {
        IqlebError::DocumentRefused { code, message, .. } => {
            assert_eq!(code, "limit-exceeded");
            message
        }
        other => panic!("expected a limit refusal, found {other:?}"),
    }
}

#[test]
fn the_sheet_ceiling_converts_at_the_limit_and_refuses_one_over() {
    let page = grid_content(&[&["A", "B"], &["C", "D"], &["E", "F"]]);
    let directory = tempfile::tempdir().unwrap();
    let at = write_pages(&directory, "at.pdf", "", &vec![page.clone(); MAX_TABLES]);
    let (result, _) = to_xlsx(&at);
    result.expect("the ceiling converts");
    let over = write_pages(&directory, "over.pdf", "", &vec![page; MAX_TABLES + 1]);
    let (result, output) = to_xlsx(&over);
    let message = refusal(result.expect_err("one table over"));
    assert!(
        message.contains(&format!("({}) is over the {MAX_TABLES}", MAX_TABLES + 1)),
        "{message}"
    );
    assert!(!output.exists());
}

#[test]
fn the_column_ceiling_converts_at_the_limit_and_refuses_one_over() {
    let directory = tempfile::tempdir().unwrap();
    for (columns, converts) in [(MAX_TABLE_COLUMNS, true), (MAX_TABLE_COLUMNS + 1, false)] {
        let input = directory.path().join(format!("wide-{columns}.pdf"));
        std::fs::write(&input, wide_pdf(columns)).unwrap();
        let (result, output) = to_xlsx(&input);
        if converts {
            result.expect("the ceiling converts");
        } else {
            let message = refusal(result.expect_err("one column over"));
            assert!(
                message.contains(&format!("({columns}) is over the {MAX_TABLE_COLUMNS}")),
                "{message}"
            );
            assert!(!output.exists());
        }
    }
}

#[test]
fn a_string_over_the_importer_ceiling_is_refused_before_any_cell_is_written() {
    let long = "x".repeat(4_097);
    let content = grid_content(&[&[&long, "B"], &["C", "D"], &["E", "F"]]);
    let directory = tempfile::tempdir().unwrap();
    let input = write_pages(&directory, "cell.pdf", "", &[content]);
    let (result, output) = to_xlsx(&input);
    match result.expect_err("cell over the ceiling") {
        IqlebError::DocumentRefused { message, .. } => {
            assert!(message.contains("longer than 4,096 bytes"), "{message}");
        }
        other => panic!("expected a refusal, found {other:?}"),
    }
    assert!(!output.exists());
}

pub(super) fn wide_pdf(columns: usize) -> Vec<u8> {
    let mut content = String::from("BT /F1 4 Tf ");
    for row in 0..3 {
        for column in 0..columns {
            content.push_str(&format!(
                "1 0 0 1 {} {} Tm (x) Tj ",
                10 + 10 * column,
                700 - 10 * row
            ));
        }
    }
    content.push_str("ET");
    format!(
        "%PDF-1.7\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n\
         2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n\
         3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 14400 792] /Contents 4 0 R >>\nendobj\n\
         4 0 obj\n<< /Length {} >>\nstream\n{content}\nendstream\nendobj\n\
         trailer << /Root 1 0 R >>\n%%EOF\n",
        content.len()
    )
    .into_bytes()
}
