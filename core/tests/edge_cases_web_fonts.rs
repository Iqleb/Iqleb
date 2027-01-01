use iqleb_core::OutputFormat;

use crate::common::edge_cases::run;
use crate::edge_cases_sfnt::FontFile;

pub(super) const WOFF: FontFile = FontFile {
    name: "case.woff",
    to: OutputFormat::Ttf,
    header: 44,
    table_count_at: 12,
    whole: include_bytes!("fixtures/fonts/arabic.fonttools.woff"),
};
pub(super) const WOFF2: FontFile = FontFile {
    name: "case.woff2",
    to: OutputFormat::Ttf,
    header: 48,
    table_count_at: 12,
    whole: include_bytes!("fixtures/fonts/arabic.fonttools.woff2"),
};
const FONTS: [FontFile; 2] = [WOFF, WOFF2];

#[test]
fn every_truncation_is_refused() {
    for font in FONTS {
        for length in (0..font.whole.len()).step_by(17) {
            font.refuses(&font.whole[..length]);
        }
        font.refuses(&font.whole[..font.whole.len() - 1]);
    }
}

#[test]
fn a_declared_length_that_disagrees_with_the_file_is_refused() {
    for font in FONTS {
        let whole = font.whole.len() as u32;
        for length in [0, 1, whole - 1, whole + 1, u32::MAX] {
            font.refuses(&font.patched(8, &length.to_be_bytes()));
        }
    }
}

#[test]
fn a_nonzero_reserved_field_is_refused() {
    for font in FONTS {
        font.refuses(&font.patched(14, &1u16.to_be_bytes()));
    }
}

#[test]
fn an_extreme_word_anywhere_in_the_header_returns_a_clean_result() {
    for font in FONTS {
        for at in (4..font.header).step_by(4) {
            for value in [0u32, u32::MAX, i32::MAX as u32] {
                run(font.name, &font.patched(at, &value.to_be_bytes()), font.to);
            }
        }
    }
}
