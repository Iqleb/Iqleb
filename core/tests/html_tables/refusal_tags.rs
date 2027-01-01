use crate::common::error_fields::assert_tag;
use iqleb_core::{IqlebError, OutputFormat};
use std::path::Path;

use super::support::{convert_table, staged, staged_fixture};

fn refused(input: &Path, table: Option<&str>) -> IqlebError {
    convert_table(input, OutputFormat::Csv, table).expect_err("must be refused")
}

fn assert_ours(error: &IqlebError, fragment: &str) {
    assert_tag(error, "html-tables-refused", fragment);
}

#[test]
fn a_file_without_a_table_or_with_an_empty_one_is_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    let none = staged(dir.path(), "none", b"<p>no tables here</p>");
    assert_ours(&refused(&none, None), "no <table> element");
    let hollow = staged(dir.path(), "hollow", b"<table></table>");
    assert_ours(&refused(&hollow, None), "has no cells to read");
}

#[test]
fn a_table_choice_that_matches_nothing_is_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    let input = staged_fixture(dir.path(), "two_tables.html");
    assert_ours(&refused(&input, Some("prices")), "no table 'prices'");
    assert_ours(&refused(&input, Some("9")), "out of range");
}

#[test]
fn a_table_over_a_parsing_limit_is_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    let depth = 300;
    let deep = "<table><tr><td>".repeat(depth) + "x" + &"</td></tr></table>".repeat(depth);
    let input = staged(dir.path(), "deep", deep.as_bytes());
    assert_ours(&refused(&input, None), "nesting depth");
}
