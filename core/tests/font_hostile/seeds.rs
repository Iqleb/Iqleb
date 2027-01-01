use super::support::*;

fn glyf_font(glyphs: u16, sizes: [u32; 7], body: &[u8]) -> Vec<u8> {
    let mut glyf = vec![0, 0, 0, 0];
    glyf.extend_from_slice(&glyphs.to_be_bytes());
    glyf.extend_from_slice(&[0, 0]);
    for size in sizes {
        glyf.extend_from_slice(&size.to_be_bytes());
    }
    glyf.extend_from_slice(body);
    let tables = [
        Woff2Table {
            flags: 10,
            tag: *b"glyf",
            original: 12,
            transformed: Some(glyf.len() as u32),
        },
        Woff2Table {
            flags: 11,
            tag: *b"loca",
            original: 4,
            transformed: Some(0),
        },
    ];
    woff2(&tables, &glyf, glyf.len() as u32)
}

fn overlapping_blocks(name: &str, at: usize) -> Vec<u8> {
    let mut bytes = fixture(name);
    let (offset, length) = (get_u32(&bytes, at), get_u32(&bytes, at + 4));
    set_u32(&mut bytes, at + 12, offset);
    set_u32(&mut bytes, at + 16, length);
    bytes
}

pub fn pinned() -> Vec<(&'static str, Vec<u8>)> {
    let zeros = |length: usize| vec![0_u8; length];
    let mut wrapped = fixture("latin.ttf");
    set_u32(&mut wrapped, 12 + 8, u32::MAX - 2);
    set_u32(&mut wrapped, 12 + 12, 8);
    let mut packed_larger = fixture("latin.fonttools.woff");
    let original = get_u32(&packed_larger, 44 + 12);
    set_u32(&mut packed_larger, 44 + 8, original + 1);
    let mut reserved = fixture("latin.fonttools.woff2");
    set_u16(&mut reserved, 14, 1);
    let mut huge_table = fixture("latin.ttf");
    set_u32(&mut huge_table, 12 + 12, u32::MAX);
    vec![
        (
            "hostile_woff_zlib_bomb",
            woff(&[WoffTable {
                tag: *b"abcd",
                stored: zlib(&zeros(64 << 20)),
                original: 128 << 10,
            }]),
        ),
        (
            "hostile_woff2_brotli_bomb",
            woff2(&[arbitrary(1024)], &zeros(64 << 20), 1024),
        ),
        (
            "hostile_woff2_declared_at_limit",
            woff2(&[arbitrary(100 << 20)], &zeros(1024), 100 << 20),
        ),
        (
            "hostile_woff2_glyf_streams_beyond_table",
            glyf_font(1, [1000, 0, 0, 0, 0, 4, 0], &[0; 8]),
        ),
        (
            "hostile_woff2_glyf_max_glyphs_no_bbox",
            glyf_font(u16::MAX, [0; 7], &[]),
        ),
        ("hostile_sfnt_offset_wraps", wrapped),
        ("hostile_sfnt_table_length_4g", huge_table),
        ("hostile_woff_packed_exceeds_original", packed_larger),
        ("hostile_woff2_reserved_nonzero", reserved),
        (
            "hostile_woff_blocks_overlap",
            overlapping_blocks("metadata.woff", 24),
        ),
        (
            "hostile_woff2_blocks_overlap",
            overlapping_blocks("metadata.woff2", 28),
        ),
    ]
}

#[test]
fn the_committed_hostile_seeds_are_the_ones_the_builders_make() {
    for (name, bytes) in pinned() {
        let committed =
            std::fs::read(corpus().join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(committed == bytes, "{name} differs from its builder");
        assert!(bytes.len() <= 256 * 1024, "{name} is over the seed cap");
    }
}

#[test]
fn every_pinned_seed_is_classified_and_none_is_accepted() {
    for (name, bytes) in pinned() {
        assert_ne!(outcome(&bytes), "accepted", "{name}");
    }
}

#[test]
#[ignore = "writes the pinned seeds into fuzz/corpus/font_decode"]
fn regenerate_pinned_seeds() {
    for (name, bytes) in pinned() {
        std::fs::write(corpus().join(name), bytes).unwrap();
    }
}
