use iqleb_core::shared_input_cap;

#[test]
fn an_unreadable_limit_keeps_the_full_bound() {
    assert_eq!(shared_input_cap(None, 4), 64);
}

#[test]
fn a_roomy_limit_keeps_the_full_bound() {
    assert_eq!(shared_input_cap(Some(1024), 4), 64);
    assert_eq!(shared_input_cap(Some(148), 4), 64);
}

#[test]
fn a_tight_limit_leaves_room_for_the_jobs_the_margin_and_two_descriptors_per_input() {
    assert_eq!(shared_input_cap(Some(147), 4), 63);
    assert_eq!(shared_input_cap(Some(64), 1), 23);
    assert_eq!(shared_input_cap(Some(24), 4), 2);
}

#[test]
fn a_limit_below_the_margin_disables_sharing() {
    assert_eq!(shared_input_cap(Some(22), 4), 1);
    assert_eq!(shared_input_cap(Some(21), 4), 0);
    assert_eq!(shared_input_cap(Some(20), 4), 0);
    assert_eq!(shared_input_cap(Some(16), 1), 0);
    assert_eq!(shared_input_cap(Some(0), 1), 0);
}

#[test]
fn more_jobs_shrink_the_bound() {
    assert_eq!(shared_input_cap(Some(60), 1), 21);
    assert_eq!(shared_input_cap(Some(60), 16), 14);
}

#[cfg(target_os = "linux")]
#[test]
fn the_process_limit_sets_the_applied_bound() {
    let limits = std::fs::read_to_string("/proc/self/limits").unwrap();
    let soft: u64 = limits
        .lines()
        .find_map(|line| line.strip_prefix("Max open files"))
        .and_then(|rest| rest.split_whitespace().next()?.parse().ok())
        .unwrap_or(u64::MAX);
    let expected = shared_input_cap(Some(soft), 4);
    assert_eq!(iqleb_core::bound_sharing_by_open_files(4), expected);
}
