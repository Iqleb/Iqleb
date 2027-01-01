use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use iqleb_core::map_frames;

#[path = "../../iqleb-image/tests/support/flat_webp.rs"]
mod flat_webp;

const FRAMES: usize = 5;
const JOBS: usize = 4;
const BUDGET_FOR_512_MIB_LIMIT: u64 = 3 * 512 * 1024 * 1024;

fn fixed_budget() {
    static BUDGET: std::sync::Once = std::sync::Once::new();
    BUDGET.call_once(|| std::env::set_var("IQLEB_MEMORY_BUDGET_MB", "4096"));
    iqleb_image::set_memory_budget_source(|| BUDGET_FOR_512_MIB_LIMIT);
}

fn write_animation(dir: &Path, side: u32) -> PathBuf {
    let frames: Vec<_> = (0..FRAMES as u8)
        .map(|i| {
            flat_webp::frame(
                0,
                0,
                8,
                8,
                &flat_webp::flat_lossless(8, 8, [40 * i, 90, 200, 255]),
            )
        })
        .collect();
    let path = dir.join(format!("canvas{side}.webp"));
    std::fs::write(&path, flat_webp::animation(side, side, &frames)).unwrap();
    path
}

fn fan_out(path: &Path, jobs: usize) -> (usize, Vec<usize>) {
    let live = AtomicUsize::new(0);
    let peak = AtomicUsize::new(0);
    let items: Vec<usize> = (0..FRAMES).collect();
    let results = map_frames(
        &items,
        jobs,
        |_| Some(path),
        |&index| {
            peak.fetch_max(live.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
            let until = Instant::now() + Duration::from_millis(150);
            while live.load(Ordering::SeqCst) < jobs && Instant::now() < until {
                std::thread::yield_now();
            }
            live.fetch_sub(1, Ordering::SeqCst);
            index
        },
    );
    (peak.into_inner(), results)
}

#[test]
fn a_page_all_fan_out_decodes_no_more_frames_at_once_than_fit_the_ceiling() {
    fixed_budget();
    let dir = tempfile::tempdir().unwrap();
    for (side, concurrent) in [(6000, 1), (4000, 2)] {
        let path = write_animation(dir.path(), side);
        assert_eq!(
            iqleb_image::frame_decode_concurrency(&path),
            concurrent,
            "{side}x{side}"
        );
        let (peak, results) = fan_out(&path, JOBS);
        assert_eq!(peak, concurrent, "{side}x{side}");
        assert_eq!(results, (0..FRAMES).collect::<Vec<_>>(), "{side}x{side}");
    }
}

#[test]
fn a_page_all_fan_out_of_a_small_canvas_is_not_limited() {
    fixed_budget();
    let dir = tempfile::tempdir().unwrap();
    let path = write_animation(dir.path(), 64);
    let (peak, results) = fan_out(&path, JOBS);
    assert!(peak > 1);
    assert_eq!(results, (0..FRAMES).collect::<Vec<_>>());
}

#[test]
fn a_fan_out_asked_for_fewer_jobs_than_fit_keeps_them() {
    fixed_budget();
    let dir = tempfile::tempdir().unwrap();
    let path = write_animation(dir.path(), 4000);
    let (peak, results) = fan_out(&path, 1);
    assert_eq!(peak, 1);
    assert_eq!(results, (0..FRAMES).collect::<Vec<_>>());
}
