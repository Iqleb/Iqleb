#![cfg(target_os = "linux")]

use crate::common::address_space::cap_address_space_above_current;
use std::path::Path;
use std::process::Command;

use iqleb_core::rich_content::read_odp;

const CHILD_ENV: &str = "IQLEB_ODP_COLUMN_CHILD";
const HEADROOM: u64 = 600 * 1024 * 1024;
const SIZE: usize = 250_000;
const NAME: &str = "odp_column_memory::an_odp_table_is_read_within_the_headroom";

fn deck() -> String {
    let columns = "<table:table-column table:number-columns-repeated=\"257\"/>".repeat(SIZE);
    format!(
        "<office:document xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" office:mimetype=\"application/vnd.oasis.opendocument.presentation\" office:version=\"1.3\"><office:body><office:presentation><draw:page draw:name=\"A\"><draw:frame svg:width=\"6cm\" svg:height=\"2cm\"><table:table>{columns}<table:table-row><table:table-cell><text:p>r</text:p></table:table-cell></table:table-row></table:table></draw:frame></draw:page></office:presentation></office:body></office:document>"
    )
}

#[test]
fn an_odp_table_is_read_within_the_headroom() {
    if let Ok(path) = std::env::var(CHILD_ENV) {
        cap_address_space_above_current(HEADROOM);
        let report = read_odp(Path::new(&path)).expect("the deck is read");
        assert_eq!(report.presentation.slides.len(), 1);
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("deck.fodp");
    std::fs::write(&path, deck()).unwrap();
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
