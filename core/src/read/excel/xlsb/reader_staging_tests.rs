use super::cumulative_tests::package;
use super::*;

fn sheet_part() -> Vec<u8> {
    let mut part = BEGIN_SHEET.to_vec();
    part.push(0);
    part.extend([0x00, 4, 0, 0, 0, 0]);
    part.extend([0x0F, 5, 0, 0, 0, 0, 1]);
    part.extend([0x92, 0x01, 0x00]);
    part
}

fn lookup_steps(sheets: usize) -> u64 {
    let dir = tempfile::tempdir().unwrap();
    let path = package(dir.path(), &vec![sheet_part(); sheets]);
    PART_LOOKUP_STEPS.with(|steps| steps.set(0));
    assert!(normalize_io(&path, u64::MAX).ok().unwrap().0.is_some());
    PART_LOOKUP_STEPS.with(|steps| steps.get())
}

#[test]
fn staged_copy_work_grows_linearly_with_the_part_count() {
    let small = lookup_steps(100);
    let large = lookup_steps(800);
    assert!(large <= 8 * small + 64, "{small} {large}");
}
