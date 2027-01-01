use super::*;

#[test]
fn sec_doc_limits_are_pinned() {
    let limits = ProcessingLimits::default();
    assert_eq!(MAX_EXPANSION_RATIO, 500);
    assert_eq!(SMALL_EXPANSION_FLOOR, 64 * MIB);
    assert_eq!(MAX_STRUCTURAL_DEPTH, 32);
    assert_eq!(limits.package.max_input_bytes, 512 * MIB);
    assert_eq!(limits.package.max_entries, 10_000);
    assert_eq!(limits.package.max_expanded_bytes, 2 * GIB);
    assert_eq!(limits.package.max_entry_bytes, 256 * MIB);
    assert_eq!(limits.xml.max_part_bytes, 64 * MIB);
    assert_eq!(limits.xml.max_package_xml_bytes, 256 * MIB);
    assert_eq!(limits.pdf.max_objects, 250_000);
    assert_eq!(limits.pdf.max_pages, 10_000);
    assert_eq!(limits.pdf.max_interpreted_content_bytes, 128 * MIB);
}

#[test]
fn expansion_policy_has_the_existing_floor_ratio_and_hard_cap() {
    assert_eq!(expansion_ceiling(1, 256 * MIB), 64 * MIB);
    assert_eq!(expansion_ceiling(MIB, 2 * GIB), 500 * MIB);
    assert_eq!(expansion_ceiling(10 * MIB, 2 * GIB), 2 * GIB);
    assert_eq!(expansion_ceiling(u64::MAX, 256 * MIB), 256 * MIB);
}
