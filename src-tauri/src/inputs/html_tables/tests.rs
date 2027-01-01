use std::path::{Path, PathBuf};

use iqleb_core::OutputFormat;

use super::*;

const PAGE: &str = "<p>Prices</p><table><tr><th>item</th></tr><tr><td>tea</td></tr></table>";

fn page(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, PAGE).unwrap();
    path
}

#[test]
fn a_table_target_reads_a_copy_that_is_gone_afterwards() {
    let dir = tempfile::tempdir().unwrap();
    let input = page(dir.path(), &format!("{}.html", "n".repeat(250)));
    let reading = Reading::for_target(&input, OutputFormat::Csv).unwrap();
    let alias = reading.path().to_path_buf();
    assert_eq!(std::fs::read_to_string(&alias).unwrap(), PAGE);
    drop(reading);
    assert!(!alias.exists());
    assert_eq!(std::fs::read_to_string(&input).unwrap(), PAGE);
}

#[test]
fn a_document_target_and_another_input_are_read_in_place() {
    let dir = tempfile::tempdir().unwrap();
    for (name, to) in [
        ("page.html", OutputFormat::Docx),
        ("page.htm", OutputFormat::Markdown),
        ("rows.csv", OutputFormat::Xlsx),
        ("page.html", OutputFormat::Png),
    ] {
        let input = page(dir.path(), name);
        let reading = Reading::for_target(&input, to).unwrap();
        assert_eq!(reading.path(), input, "{name} to {to:?}");
    }
}

#[test]
fn only_an_html_page_is_read_for_its_tables() {
    let dir = tempfile::tempdir().unwrap();
    let error = Reading::tables(&page(dir.path(), "rows.csv")).unwrap_err();
    assert_eq!(error.kind, "internal");
}

#[test]
fn an_error_names_the_page_and_not_the_copy() {
    let dir = tempfile::tempdir().unwrap();
    let input = page(dir.path(), "page.html");
    let reading = Reading::tables(&input).unwrap();
    let error = reading.naming_input(
        IqlebError::OutputIsInput {
            path: reading.path().display().to_string(),
        }
        .into(),
    );
    let shown = input.display().to_string();
    assert!(error.message.contains(&shown), "{}", error.message);
    assert_eq!(error.fields["path"], shown);
}

#[cfg(unix)]
#[test]
fn the_copy_is_in_a_folder_only_its_owner_can_open() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let reading = Reading::tables(&page(dir.path(), "page.html")).unwrap();
    let folder = reading.path().parent().unwrap().metadata().unwrap();
    assert_eq!(folder.permissions().mode() & 0o777, 0o700);
}
