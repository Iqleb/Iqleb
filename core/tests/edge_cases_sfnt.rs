use iqleb_core::OutputFormat;

use crate::common::edge_cases::{refused, run};
use crate::edge_cases_web_fonts::{WOFF, WOFF2};

#[derive(Clone, Copy)]
pub(super) struct FontFile {
    pub(super) name: &'static str,
    pub(super) to: OutputFormat,
    pub(super) header: usize,
    pub(super) table_count_at: usize,
    pub(super) whole: &'static [u8],
}

impl FontFile {
    pub(super) fn refuses(self, bytes: &[u8]) {
        let (inspected, converted) = refused(self.name, bytes, self.to);
        assert_eq!(
            inspected.kind(),
            converted.kind(),
            "{}: {} bytes",
            self.name,
            bytes.len()
        );
    }

    pub(super) fn patched(self, at: usize, value: &[u8]) -> Vec<u8> {
        let mut bytes = self.whole.to_vec();
        bytes[at..at + value.len()].copy_from_slice(value);
        bytes
    }
}

const OTF: FontFile = FontFile {
    name: "case.otf",
    to: OutputFormat::Woff,
    header: 64,
    table_count_at: 4,
    whole: include_bytes!("fixtures/fonts/cff.otf"),
};
const TTF: FontFile = FontFile {
    name: "case.ttf",
    to: OutputFormat::Woff2,
    header: 64,
    table_count_at: 4,
    whole: include_bytes!("fixtures/fonts/arabic.ttf"),
};
const FONTS: [FontFile; 4] = [OTF, TTF, WOFF, WOFF2];

#[test]
fn the_unchanged_font_converts() {
    for font in FONTS {
        let outcome = run(font.name, font.whole, font.to);
        outcome.inspected.expect(font.name);
        outcome.converted.expect(font.name);
        assert!(!outcome.output.is_empty(), "{}", font.name);
    }
}

#[test]
fn empty_and_single_byte_files_are_refused() {
    for font in FONTS {
        font.refuses(b"");
        for byte in [0x00, 0x01, b'O', b't', b'w', 0xFF] {
            font.refuses(&[byte]);
        }
    }
}

#[test]
fn a_truncated_header_is_refused() {
    for font in FONTS {
        for length in 0..font.header {
            font.refuses(&font.whole[..length]);
        }
    }
}

#[test]
fn foreign_and_garbage_content_is_refused() {
    let hostile: [&[u8]; 6] = [
        b"PK\x03\x04\x14\x00\x00\x00",
        b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR",
        b"plain words in a font file\n",
        b"\xef\xbb\xbfwOFF",
        &[0x00; 256],
        &[0xFF; 256],
    ];
    for font in FONTS {
        for bytes in hostile {
            font.refuses(bytes);
        }
    }
}

#[test]
fn an_unknown_signature_is_refused() {
    for font in FONTS {
        for signature in [b"ABCD", b"wOF3", b"\0\0\0\0"] {
            font.refuses(&font.patched(0, signature));
        }
    }
}

#[test]
fn zero_and_impossible_table_counts_are_refused() {
    for font in FONTS {
        for count in [0u16, 0x7FFF, u16::MAX] {
            font.refuses(&font.patched(font.table_count_at, &count.to_be_bytes()));
        }
    }
}

#[test]
fn every_truncation_returns_a_clean_result() {
    for font in [OTF, TTF] {
        for length in (64..font.whole.len().saturating_sub(4)).step_by(41) {
            font.refuses(&font.whole[..length]);
        }
    }
}

#[test]
fn table_ranges_outside_the_file_are_refused() {
    for font in [OTF, TTF] {
        for value in [u32::MAX, u32::MAX - 3, i32::MAX as u32] {
            font.refuses(&font.patched(12 + 8, &value.to_be_bytes()));
            font.refuses(&font.patched(12 + 12, &value.to_be_bytes()));
        }
    }
}

#[test]
fn a_repeated_table_tag_is_refused() {
    for font in [OTF, TTF] {
        font.refuses(&font.patched(12 + 16, &font.whole[12..16]));
    }
}
