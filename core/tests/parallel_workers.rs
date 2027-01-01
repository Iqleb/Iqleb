use crate::common::parallel::bounded_workers;

#[test]
fn a_sweep_uses_every_processor_unless_a_smaller_limit_is_set() {
    assert_eq!(bounded_workers(32, None), 32);
    assert_eq!(bounded_workers(32, Some("20")), 20);
    assert_eq!(bounded_workers(8, Some("20")), 8);
    assert_eq!(bounded_workers(8, Some("0")), 1);
    assert_eq!(bounded_workers(8, Some("many")), 8);
}
