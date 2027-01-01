use super::charge_tests::record;
use super::*;
use crate::test_support::Lcg;

const SEED: u64 = 0x5EED_0001;
const FORMAT_ID: u16 = 200;
const FORMAT_UNITS_PER_STYLE: usize = 20;

fn styles_part(styles: usize, seed: u64) -> Vec<u8> {
    let format_len = styles * FORMAT_UNITS_PER_STYLE;
    let mut state = Lcg(seed);
    let mut format = FORMAT_ID.to_le_bytes().to_vec();
    format.extend((format_len as u32).to_le_bytes());
    for _ in 0..format_len {
        let unit = b"0#?"[state.next() as usize % 3];
        format.extend([unit, 0]);
    }
    let mut part = record(FMT, &format);
    part.extend(record(BEGIN_CELL_XFS, &[]));
    for _ in 0..styles {
        part.extend(record(XF, &[0, 0, FORMAT_ID as u8, 0]));
    }
    part.extend(record(END_CELL_XFS, &[]));
    part
}

fn format_chars_classified(styles: usize) -> u64 {
    STYLE_FORMAT_CHARS.with(|chars| chars.set(0));
    let flags = read_date_styles(&mut &styles_part(styles, SEED)[..], false).unwrap();
    assert_eq!(flags.len(), styles);
    STYLE_FORMAT_CHARS.with(|chars| chars.get())
}

#[test]
fn style_classification_work_grows_linearly_with_the_style_count() {
    let small = format_chars_classified(200);
    let large = format_chars_classified(1600);
    assert!(large <= 8 * small, "{small} {large}");
}
