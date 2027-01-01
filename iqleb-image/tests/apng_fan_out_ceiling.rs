mod support {
    #[allow(dead_code)]
    pub mod animation_fixtures;
    pub mod zero_png;
}

use iqleb_image::{frame_decode_concurrency, set_memory_budget_source};
use support::animation_fixtures::apng_declaring;
use support::zero_png::zero_png;

const BUDGET_FOR_512_MIB_LIMIT: u64 = 3 * 512 * 1024 * 1024;

fn ceiling(name: &str, bytes: &[u8]) -> usize {
    set_memory_budget_source(|| BUDGET_FOR_512_MIB_LIMIT);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    std::fs::write(&path, bytes).unwrap();
    frame_decode_concurrency(&path)
}

#[test]
fn a_canvas_that_fits_once_runs_one_worker() {
    assert_eq!(ceiling("big.png", &apng_declaring(4000, 4000)), 1);
}

#[test]
fn a_smaller_canvas_runs_as_many_workers_as_fit_the_limit_together() {
    assert_eq!(ceiling("mid.png", &apng_declaring(2000, 2000)), 6);
    assert_eq!(ceiling("small.png", &apng_declaring(1000, 1000)), 26);
}

#[test]
fn a_canvas_past_the_limit_still_runs_one_worker() {
    assert_eq!(ceiling("huge.png", &apng_declaring(6000, 6000)), 1);
}

#[test]
fn a_still_png_has_no_ceiling() {
    assert_eq!(
        ceiling("still.png", &zero_png(2000, 2000, 8, 6)),
        usize::MAX
    );
}
