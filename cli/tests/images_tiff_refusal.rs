use crate::common::{run_between, stderr_of, write_file};

#[path = "../../iqleb-image/tests/support/tiff_walk_fixtures.rs"]
mod fixtures;

use fixtures::{heavy_tiff, HEAVY_PAGES};

#[test]
fn page_all_keeps_the_pages_before_a_refused_walk_and_refuses_the_rest() {
    for jobs in ["1", "4"] {
        let dir = tempfile::tempdir().unwrap();
        let input = write_file(dir.path(), "pages.tiff", heavy_tiff());
        let output = run_between(
            &["convert"],
            &input,
            &["--to", "png", "--page", "all", "--jobs", jobs],
        );
        let stderr = stderr_of(&output);
        assert!(!output.status.success(), "{stderr}");
        let written: Vec<bool> = (1..=HEAVY_PAGES)
            .map(|page| dir.path().join(format!("pages-{page}.png")).exists())
            .collect();
        let read = written.iter().take_while(|ok| **ok).count();
        assert!(read > 0 && read < HEAVY_PAGES, "{read}: {stderr}");
        assert!(!written[read..].contains(&true), "{written:?}");
        let refused = HEAVY_PAGES - read;
        assert!(
            stderr.contains(&format!("{refused} of {HEAVY_PAGES} conversions failed")),
            "{stderr}"
        );
    }
}
