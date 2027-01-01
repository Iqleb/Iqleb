use crate::common::{iqleb, stderr_of};

#[allow(dead_code)]
#[path = "../../core/tests/xpt/support.rs"]
mod support;
use support::{character, single, text, write};

#[test]
fn a_transport_file_over_the_memory_share_is_refused_and_fits_a_larger_one() {
    let dir = tempfile::tempdir().unwrap();
    let columns = ["A", "B", "C", "D", "E"].map(|name| character(name, 200));
    let rows = vec![vec![text("a", 200); 5]; 10_000];
    let bytes = single(columns.into(), rows);
    let input = write(dir.path(), "large.xpt", &bytes);
    let inspect = |budget_mb: &str| {
        iqleb()
            .env("IQLEB_MEMORY_BUDGET_MB", budget_mb)
            .arg("inspect")
            .arg(&input)
            .output()
            .unwrap()
    };
    let refused = inspect("8");
    let message = stderr_of(&refused);
    assert!(!refused.status.success());
    assert!(message.contains("SAS transport rows"), "{message}");
    let fits = inspect("512");
    assert!(fits.status.success(), "{}", stderr_of(&fits));
}
