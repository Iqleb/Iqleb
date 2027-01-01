use super::support::corpus_dir;
use iqleb_formats::{hex, Sha256};

const ARTIST: u16 = 0x013B;
const COPYRIGHT: u16 = 0x8298;
const SEEDS: [&str; 3] = [
    "real_cr2_5d3_head",
    "real_cr3_r5_head",
    "real_nef_d800_head",
];
const REVIEWED: [(&str, &str); 4] = [
    (
        "real_cr2_5d3_head",
        "6cf8061798a52aab9807e319addcda3f8183bbd0c55ac7c330b60547f03154fc",
    ),
    (
        "real_cr3_r5_head",
        "4f5c0cb5bcac00f7873946ccd63fc7d8249629c29af3c9260bda1ed84d64d502",
    ),
    (
        "real_nef_d800_head",
        "46887a7f459a43a891a903d5bbbde9a786f04218e7965c1a24da2ad62aee4f8d",
    ),
    (
        "real_pef_kr_head",
        "b7c0e578b9a2d0741bec28c7de5ca01f00137f233971f77f3b034721518a90e3",
    ),
];

fn u16_at(bytes: &[u8], at: usize, little: bool) -> usize {
    let raw = [bytes[at], bytes[at + 1]];
    usize::from(if little {
        u16::from_le_bytes(raw)
    } else {
        u16::from_be_bytes(raw)
    })
}

fn u32_at(bytes: &[u8], at: usize, little: bool) -> usize {
    let raw = [bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]];
    (if little {
        u32::from_le_bytes(raw)
    } else {
        u32::from_be_bytes(raw)
    }) as usize
}

fn tiff_base(bytes: &[u8]) -> usize {
    match bytes.windows(4).position(|w| w == b"CMT1") {
        Some(at) => at + 4,
        None => 0,
    }
}

fn personal_tags(bytes: &[u8]) -> Vec<(u16, Vec<u8>)> {
    let base = tiff_base(bytes);
    let little = &bytes[base..base + 2] == b"II";
    let ifd = base + u32_at(bytes, base + 4, little);
    let count = u16_at(bytes, ifd, little);
    let mut found = Vec::new();
    for index in 0..count {
        let entry = ifd + 2 + 12 * index;
        let tag = u16_at(bytes, entry, little) as u16;
        if tag != ARTIST && tag != COPYRIGHT {
            continue;
        }
        let length = u32_at(bytes, entry + 4, little);
        let start = if length <= 4 {
            entry + 8
        } else {
            base + u32_at(bytes, entry + 8, little)
        };
        found.push((tag, bytes[start..start + length].to_vec()));
    }
    found
}

fn is_blank(value: &[u8]) -> bool {
    value.iter().all(|b| matches!(b, b' ' | 0))
}

#[test]
fn raw_seed_heads_hold_no_artist_or_copyright_text() {
    for seed in SEEDS {
        let bytes = std::fs::read(corpus_dir("raw_preview_decode").join(seed)).expect("read seed");
        let tags = personal_tags(&bytes);
        assert_eq!(tags.len(), 2, "{seed}: Artist and Copyright tags not found");
        for (tag, value) in tags {
            let allowed = tag == COPYRIGHT && value == b"CC0\0";
            assert!(
                allowed || is_blank(&value),
                "{seed}: tag {tag:#06x} holds non-blank text"
            );
        }
    }
}

#[test]
fn raw_seed_heads_hold_no_email_shaped_text() {
    for seed in SEEDS {
        let bytes = std::fs::read(corpus_dir("raw_preview_decode").join(seed)).expect("read seed");
        let at = bytes.iter().position(|&b| b == b'@');
        let email_shaped = at.is_some_and(|i| {
            i > 0
                && bytes[i - 1].is_ascii_alphanumeric()
                && bytes.get(i + 1).is_some_and(u8::is_ascii_alphanumeric)
        });
        assert!(!email_shaped, "{seed}: holds email-shaped text");
    }
}

#[test]
fn raw_seed_heads_match_their_reviewed_bytes() {
    for (seed, reviewed) in REVIEWED {
        let bytes = std::fs::read(corpus_dir("raw_preview_decode").join(seed)).expect("read seed");
        let mut sum = Sha256::new();
        sum.update(&bytes);
        assert_eq!(
            hex(&sum.finish()),
            reviewed,
            "{seed}: not the reviewed bytes"
        );
    }
}
