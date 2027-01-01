use super::support::*;
use super::*;

fn capped_plan_file() -> (tempfile::TempDir, PathBuf, usize) {
    let lines = 3_200_000;
    let (dir, path) = write_temp(&b"{}\n".repeat(lines));
    (dir, path, lines)
}

#[test]
fn a_record_cap_splits_a_chunk_that_the_byte_target_would_keep_whole() {
    let (_dir, path, lines) = capped_plan_file();
    let uncapped = plan_after(&path, false, None, 0).unwrap().unwrap();
    let capped = plan_capped(&path, false, None, 0, 1_000).unwrap().unwrap();
    assert!(capped.ranges.len() > uncapped.ranges.len());
    let mut starts: Vec<usize> = capped.ranges.iter().map(|r| r.2).collect();
    starts.push(lines);
    assert!(starts.windows(2).all(|pair| pair[1] - pair[0] <= 1_000));
    assert!(capped.ranges.windows(2).all(|pair| pair[0].1 == pair[1].0));
    assert_eq!(capped.ranges.last().unwrap().1, (lines * 3) as u64);
}

#[test]
fn a_record_cap_that_needs_too_many_chunks_declines_the_plan() {
    let (_dir, path, _) = capped_plan_file();
    assert!(plan_capped(&path, false, None, 0, 1).unwrap().is_none());
    assert!(plan_capped(&path, false, None, 0, 0).unwrap().is_none());
}

#[test]
fn a_zero_record_cap_declines_a_plan_that_few_records_would_satisfy() {
    let line = format!("{}\n", "x".repeat(1 << 20));
    let (_dir, path) = write_temp(line.repeat(10).as_bytes());
    assert!(plan_capped(&path, false, None, 0, 1).unwrap().is_some());
    assert!(plan_capped(&path, false, None, 0, 0).unwrap().is_none());
}
