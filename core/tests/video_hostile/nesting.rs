use iqleb_core::video::Container;

use super::support::*;

pub fn nested_wave(depth: usize) -> Vec<u8> {
    (0..depth).fold(Vec::new(), |nested, _| bx(b"wave", &nested))
}

#[test]
fn boxes_nested_ten_thousand_deep_are_refused_without_overflowing_the_stack() {
    let mut mp4 = Mp4::samples(4, 50);
    mp4.entry_extra = nested_wave(10_000);
    let outcome = convert_bytes(&mp4.build(), "mp4", Container::Mkv);
    assert_refused_with(&outcome, "video-nesting-limit", "10,000 nested wave boxes");
}

#[test]
fn boxes_nested_at_the_limit_convert_and_one_deeper_is_refused() {
    let mut mp4 = Mp4::samples(4, 50);
    mp4.entry_extra = nested_wave(1);
    let depth = nesting_depth(&mp4.build(), "mp4");
    let at_limit = limited(|l| l.max_nesting_depth = depth);
    convert_with(&mp4.build(), "mp4", Container::Mkv, &at_limit)
        .result
        .unwrap();
    mp4.entry_extra = nested_wave(2);
    let outcome = convert_with(&mp4.build(), "mp4", Container::Mkv, &at_limit);
    assert_refused_with(&outcome, "video-nesting-limit", "one box deeper");
}

#[test]
fn an_element_flood_is_refused_at_the_element_limit_in_both_families() {
    let floods = 5000;
    let mut mp4 = Mp4::samples(4, 50);
    mp4.extra_top = (0..floods).flat_map(|_| bx(b"free", &[])).collect();
    let small = limited(|l| l.max_elements = 1000);
    let outcome = convert_with(&mp4.build(), "mp4", Container::Mkv, &small);
    assert_refused_with(&outcome, "video-element-limit", "5000 free boxes");
    let mut mkv = Mkv::with_blocks(&frames(4, 50));
    mkv.header_extra = (0..floods).flat_map(|_| el(0xEC, &[])).collect();
    let outcome = convert_with(&mkv.build(), "mkv", Container::Mp4, &small);
    assert_refused_with(&outcome, "video-element-limit", "5000 void elements");
}

#[test]
fn elements_nested_ten_thousand_deep_are_skipped_without_recursing() {
    let mut mkv = Mkv::with_blocks(&frames(4, 50));
    mkv.header_extra = deep_elements(10_000);
    let outcome = convert_bytes(&mkv.build(), "mkv", Container::Mp4);
    assert_clean_outcome(&outcome, "10,000 nested elements");
    let mut mkv = Mkv::with_blocks(&frames(4, 50));
    mkv.track_extra = (0..10_000).fold(Vec::new(), |nested, _| el(0xE0, &nested));
    let outcome = convert_bytes(&mkv.build(), "mkv", Container::Mp4);
    assert_clean_outcome(&outcome, "10,000 nested Video elements");
}
