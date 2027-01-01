use super::errors::{over_expansion, over_limit};
use std::path::Path;

#[test]
fn the_batch_budget_refusals_are_tagged_as_ours() {
    let path = Path::new("a.arrow");
    let tag = ("detailTag", "batch-over-budget".to_string());
    for error in [
        over_limit(path, 1 << 30, 1 << 20),
        over_expansion(path, "v", 1 << 30, 1 << 20),
    ] {
        assert!(error.fields().contains(&tag), "{error}");
    }
}
