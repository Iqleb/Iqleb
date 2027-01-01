use iqleb_core::font::{read_collection, FontError, FontLimits};

use super::support::*;

#[test]
fn a_member_directory_inside_the_signature_fields_overlaps_the_header() {
    let mut bytes = signed_collection(&[SINGLE], 8);
    let header_end = 12 + 4 + 12;
    set_u32(&mut bytes, 12, header_end as u32 - 4);
    match read_collection(&bytes, &FontLimits::default()) {
        Err(FontError::Damaged(reason)) => {
            assert!(reason.contains("the collection header"), "{reason}");
            assert!(reason.contains("overlap"), "{reason}");
        }
        other => panic!("{other:?}"),
    }
}
