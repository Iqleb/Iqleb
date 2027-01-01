#![cfg(target_os = "linux")]

use crate::common::address_space::cap_address_space_above_current;
use std::path::Path;
use std::process::Command;

use super::docx_table_memory::support::write_table_docx;
use iqleb_core::rich_content::read_docx;

const CHILD_ENV: &str = "IQLEB_DOCX_PADDING_CHILD";
const HEADROOM: u64 = 600 * 1024 * 1024;
const SIDE: usize = 4000;

fn declared_grid_with_grid_before_on_every_row() -> String {
    let row = r#"<w:tr><w:trPr><w:gridBefore w:val="1000000"/></w:trPr><w:tc><w:p/></w:tc></w:tr>"#;
    format!(
        "<w:tbl><w:tblGrid>{}</w:tblGrid>{}</w:tbl>",
        "<w:gridCol/>".repeat(SIDE),
        row.repeat(SIDE)
    )
}

fn one_wide_row_and_many_short_rows() -> String {
    let cell = "<w:tc><w:p/></w:tc>";
    format!(
        "<w:tbl><w:tr>{}</w:tr>{}</w:tbl>",
        cell.repeat(SIDE),
        format!("<w:tr>{cell}</w:tr>").repeat(SIDE)
    )
}

fn refused_within_the_headroom(name: &str, table: &str) {
    if let Ok(path) = std::env::var(CHILD_ENV) {
        cap_address_space_above_current(HEADROOM);
        let error = read_docx(Path::new(&path)).expect_err("the padded table is refused");
        assert_eq!(error.kind(), "limit-exceeded", "{error}");
        assert!(error.to_string().contains("DOCX model nodes"), "{error}");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("table.docx");
    write_table_docx(&path, table);
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture"])
        .env(CHILD_ENV, &path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{name} did not finish cleanly ({:?}):\n{}{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn a_declared_grid_with_grid_before_on_every_row_is_refused_before_padding_is_allocated() {
    refused_within_the_headroom(
        "docx_table_padding_memory::a_declared_grid_with_grid_before_on_every_row_is_refused_before_padding_is_allocated",
        &declared_grid_with_grid_before_on_every_row(),
    );
}

#[test]
fn one_wide_row_with_many_short_rows_is_refused_before_padding_is_allocated() {
    refused_within_the_headroom(
        "docx_table_padding_memory::one_wide_row_with_many_short_rows_is_refused_before_padding_is_allocated",
        &one_wide_row_and_many_short_rows(),
    );
}
