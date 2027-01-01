use super::{inflated_parts_ceiling, resolved_text_ceiling};

#[test]
fn the_inflated_parts_ceiling_has_these_exact_numbers() {
    assert_eq!(inflated_parts_ceiling(0), 1_073_741_824);
    assert_eq!(inflated_parts_ceiling(10_737_418), 1_073_741_824);
    assert_eq!(inflated_parts_ceiling(10_737_419), 1_073_741_900);
    assert_eq!(inflated_parts_ceiling(1_000_000_000), 100_000_000_000);
    assert_eq!(inflated_parts_ceiling(u64::MAX), u64::MAX);
}

#[test]
fn the_resolved_text_ceiling_has_these_exact_numbers() {
    assert_eq!(resolved_text_ceiling(0), 1_073_741_824);
    assert_eq!(resolved_text_ceiling(2_147_483), 1_073_741_824);
    assert_eq!(resolved_text_ceiling(2_147_484), 1_073_742_000);
    assert_eq!(resolved_text_ceiling(1_000_000_000), 500_000_000_000);
    assert_eq!(resolved_text_ceiling(u64::MAX), u64::MAX);
}
