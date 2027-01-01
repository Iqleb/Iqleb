use iqleb_core::model::ModelLimits;

#[test]
fn a_small_budget_lowers_every_count_and_byte_limit() {
    let small = ModelLimits::for_budget(1 << 20);
    let full = ModelLimits::default();
    assert!(small.input_bytes < full.input_bytes);
    assert!(small.vertices < full.vertices);
    assert!(small.faces < full.faces);
    assert!(small.sibling_bytes < full.sibling_bytes);
}

#[test]
fn a_huge_budget_keeps_the_fixed_ceilings() {
    assert_eq!(ModelLimits::for_budget(usize::MAX), ModelLimits::default());
}

#[test]
fn the_budget_is_divided_by_four_and_by_the_bytes_each_element_holds() {
    let budget = 1usize << 30;
    let limits = ModelLimits::for_budget(budget);
    assert_eq!(limits.vertices, budget / 4 / 82);
    assert_eq!(limits.faces, budget / 4 / 108);
    let double = ModelLimits::for_budget(2 * budget);
    assert_eq!(double.vertices, 2 * budget / 4 / 82);
    assert_eq!(double.faces, 2 * budget / 4 / 108);
}
