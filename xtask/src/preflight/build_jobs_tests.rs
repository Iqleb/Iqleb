use super::build_jobs::*;

#[test]
fn one_job_per_six_gib_of_memory_capped_by_the_cpu_count() {
    assert_eq!(jobs_for(31, 32), 6);
    assert_eq!(jobs_for(7, 4), 1);
    assert_eq!(jobs_for(63, 8), 8);
    assert_eq!(jobs_for(0, 4), 1);
    assert_eq!(jobs_for(31, 0), 1);
}

#[test]
fn memory_is_read_from_the_meminfo_total_line() {
    let meminfo = "MemFree:        1000 kB\nMemTotal:       32560992 kB\nMemAvailable:   2 kB\n";

    assert_eq!(meminfo_gib(meminfo), Some(31));
    assert_eq!(meminfo_gib("MemFree: 1 kB\n"), None);
    assert_eq!(meminfo_gib("MemTotal: many kB\n"), None);
}

#[test]
fn a_job_count_the_caller_chose_is_kept() {
    assert_eq!(default_jobs(true, Some(15)), None);
    assert_eq!(default_jobs(false, None), None);
}

#[test]
fn a_host_with_16_gib_or_less_rounds_the_job_count_down() {
    assert_eq!(jobs_for(15, 4), 2);
    assert_eq!(jobs_for(16, 4), 2);
    assert_eq!(jobs_for(11, 4), 1);
    assert_eq!(jobs_for(17, 4), 3);
}

#[test]
fn the_lanes_overlap_only_above_16_gib_or_when_memory_is_unknown() {
    assert!(!overlap_lanes(Some(15)));
    assert!(!overlap_lanes(Some(16)));
    assert!(overlap_lanes(Some(17)));
    assert!(overlap_lanes(None));
}

#[test]
fn a_check_job_needs_three_gib_and_a_chosen_job_count_is_kept() {
    assert_eq!(check_jobs(false, Some(15), 4), Some(4));
    assert_eq!(check_jobs(false, Some(31), 32), Some(10));
    assert_eq!(check_jobs(false, Some(7), 4), Some(2));
    assert_eq!(check_jobs(false, Some(1), 4), Some(1));
    assert_eq!(check_jobs(false, None, 4), None);
    assert_eq!(check_jobs(true, Some(31), 32), None);
}

#[test]
fn only_a_selection_on_an_earlier_test_build_gets_the_check_job_count() {
    let small = test_build_jobs(true, false, Some(15));
    let whole = test_build_jobs(false, false, Some(15));

    assert_eq!(small, check_jobs(false, Some(15), cpus()));
    assert_eq!(whole, default_jobs(false, Some(15)));
    assert_eq!(test_build_jobs(true, true, Some(15)), None);
}

#[test]
fn a_host_above_16_gib_or_of_unknown_memory_keeps_the_job_count_of_the_whole_build() {
    for memory in [Some(17), Some(31), None] {
        assert_eq!(
            test_build_jobs(true, false, memory),
            default_jobs(false, memory)
        );
    }
}
