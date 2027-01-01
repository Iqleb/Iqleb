#![cfg(target_os = "linux")]

use crate::common::address_space::cap_address_space_above_current;
use std::path::Path;
use std::process::Command;

use iqleb_core::rich_content::read_docx;

#[path = "common/docx_table_builder.rs"]
pub(super) mod support;

const CHILD_ENV: &str = "IQLEB_DOCX_TABLE_CHILD";
const HEADROOM: u64 = 600 * 1024 * 1024;
const SIZE: usize = 150_000;
const NAME: &str = "docx_table_memory::a_docx_table_is_refused_within_the_headroom";

#[test]
fn a_docx_table_is_refused_within_the_headroom() {
    if let Ok(path) = std::env::var(CHILD_ENV) {
        cap_address_space_above_current(HEADROOM);
        let error = read_docx(Path::new(&path)).expect_err("the table is refused");
        assert_eq!(error.kind(), "limit-exceeded", "{error}");
        assert!(error.to_string().contains("DOCX model nodes"), "{error}");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("table.docx");
    support::write_table_docx(&path, &support::seeded_table(3, SIZE));
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", NAME, "--nocapture"])
        .env(CHILD_ENV, &path)
        .output()
        .unwrap();
    assert!(
        crate::common::passed_one_test(&output),
        "child did not finish cleanly ({:?}):\n{}{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
