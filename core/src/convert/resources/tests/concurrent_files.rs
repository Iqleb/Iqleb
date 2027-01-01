use super::*;

#[test]
fn a_mapped_file_sees_how_many_files_convert_at_once_and_the_caller_sees_one_again() {
    let arbiter = ResourceArbiter::new(4, 4096 * MIB);
    assert_eq!(concurrent_files(), 1);
    let seen = arbiter.map(&[0, 1, 2, 3], 4, |_| concurrent_files());
    assert_eq!(seen, vec![4, 4, 4, 4]);
    assert_eq!(concurrent_files(), 1);
    let seen = arbiter.map(&[0, 1], 2, |_| concurrent_files());
    assert_eq!(seen, vec![2, 2]);
    assert_eq!(concurrent_files(), 1);
}

#[test]
fn a_nested_single_file_map_restores_the_count_of_its_outer_batch() {
    let arbiter = ResourceArbiter::new(4, 4096 * MIB);
    let seen = arbiter.map(&[0, 1, 2], 3, |_| {
        let inner = arbiter.map(&[0], 1, |_| concurrent_files());
        (inner, concurrent_files())
    });
    assert_eq!(seen, vec![(vec![1], 3), (vec![1], 3), (vec![1], 3)]);
}

#[test]
fn a_share_above_the_file_floor_is_advised_for_the_jobs_an_unlimited_budget_runs() {
    assert_eq!(advised_files(FILE_FLOOR + 1), 1);
    for (cpu, unbudgeted) in [(4, 4), (2, 2), (1, 1)] {
        let arbiter = ResourceArbiter::new(cpu, FILE_FLOOR);
        let seen = arbiter.map(&[0, 1, 2, 3], 4, |_| {
            (
                concurrent_files(),
                advised_files(FILE_FLOOR),
                advised_files(FILE_FLOOR + 1),
            )
        });
        assert_eq!(seen[0], (1, 1, unbudgeted));
    }
    let two_files = ResourceArbiter::new(4, 16 * FILE_FLOOR);
    let seen = two_files.map(&[0, 1], 4, |_| advised_files(FILE_FLOOR + 1));
    assert_eq!(seen, [2, 2]);
    assert_eq!(advised_files(FILE_FLOOR + 1), 1);
}
