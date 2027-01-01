use super::support::*;

fn transform(glyphs: u16, index_format: u16, sizes: [u32; 7], body: &[u8]) -> Vec<u8> {
    let mut out = vec![0, 0, 0, 0];
    out.extend_from_slice(&glyphs.to_be_bytes());
    out.extend_from_slice(&index_format.to_be_bytes());
    for size in sizes {
        out.extend_from_slice(&size.to_be_bytes());
    }
    out.extend_from_slice(body);
    out
}

fn font_with_glyf(glyf: &[u8], glyf_original: u32, loca_original: u32) -> Vec<u8> {
    let tables = [
        Woff2Table {
            flags: 10,
            tag: *b"glyf",
            original: glyf_original,
            transformed: Some(glyf.len() as u32),
        },
        Woff2Table {
            flags: 11,
            tag: *b"loca",
            original: loca_original,
            transformed: Some(0),
        },
    ];
    woff2(&tables, glyf, glyf.len() as u32)
}

#[test]
fn glyph_streams_larger_than_the_table_are_damage() {
    let glyf = transform(1, 0, [1000, 0, 0, 0, 0, 4, 0], &[0; 8]);
    damaged(&font_with_glyf(&glyf, 12, 4), "larger than the table");
}

#[test]
fn glyph_streams_of_four_gibibytes_each_are_damage_not_an_overflow() {
    let glyf = transform(1, 0, [u32::MAX; 7], &[0; 8]);
    damaged(&font_with_glyf(&glyf, 12, 4), "larger than the table");
}

#[test]
fn the_most_glyphs_with_no_bounding_box_stream_are_damage() {
    let glyf = transform(u16::MAX, 0, [0; 7], &[]);
    damaged(&font_with_glyf(&glyf, 12, 4), "too short");
}

#[test]
fn the_most_glyphs_with_empty_contour_streams_are_damage() {
    let bitmap = vec![0_u8; 4 * (usize::from(u16::MAX).div_ceil(32))];
    let glyf = transform(
        u16::MAX,
        0,
        [0, 0, 0, 0, 0, bitmap.len() as u32, 0],
        &bitmap,
    );
    assert_ne!(outcome(&font_with_glyf(&glyf, 12, 4)), "accepted");
}

#[test]
fn an_index_format_beyond_one_is_damage() {
    let glyf = transform(1, 2, [0; 7], &[]);
    damaged(&font_with_glyf(&glyf, 12, 4), "index format");
}

#[test]
fn a_composite_glyph_with_an_empty_composite_stream_is_damage() {
    let contours = (-1_i16).to_be_bytes();
    let bbox = [0_u8; 4];
    let sizes = [2, 0, 0, 0, 0, 4, 0];
    let mut body = contours.to_vec();
    body.extend_from_slice(&bbox);
    let glyf = transform(1, 0, sizes, &body);
    assert_ne!(outcome(&font_with_glyf(&glyf, 12, 4)), "accepted");
}

#[test]
fn a_transformed_glyf_without_a_transformed_loca_after_it_is_damage() {
    let glyf = transform(0, 0, [0; 7], &[]);
    let tables = [Woff2Table {
        flags: 10,
        tag: *b"glyf",
        original: 0,
        transformed: Some(glyf.len() as u32),
    }];
    damaged(
        &woff2(&tables, &glyf, glyf.len() as u32),
        "no transformed loca",
    );
}

#[test]
fn a_loca_before_its_glyf_is_damage() {
    let glyf = transform(0, 0, [0; 7], &[]);
    let tables = [
        Woff2Table {
            flags: 11,
            tag: *b"loca",
            original: 0,
            transformed: Some(0),
        },
        Woff2Table {
            flags: 10,
            tag: *b"glyf",
            original: 0,
            transformed: Some(glyf.len() as u32),
        },
    ];
    damaged(
        &woff2(&tables, &glyf, glyf.len() as u32),
        "no transformed loca",
    );
}

#[test]
fn a_rebuilt_loca_that_differs_in_size_from_the_directory_is_damage() {
    let glyf = transform(0, 0, [0; 7], &[]);
    damaged(&font_with_glyf(&glyf, 0, 4), "loca table differs in size");
}

#[test]
fn a_transformed_hmtx_without_a_transformed_glyf_is_damage() {
    let tables = [Woff2Table {
        flags: 3 | (1 << 6),
        tag: *b"hmtx",
        original: 4,
        transformed: Some(1),
    }];
    assert_ne!(outcome(&woff2(&tables, &[0], 1)), "accepted");
}
