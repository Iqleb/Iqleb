use iqleb_core::font::{read_font, write_font, Font, FontFormat, FontLimits, Table, Wrapper};

use super::support::{outline_versions, tables};

const ON: u8 = 1;
const X_SHORT: u8 = 2;
const Y_SHORT: u8 = 4;
const REPEAT: u8 = 8;
const X_SAME: u8 = 16;
const Y_SAME: u8 = 32;
const OVERLAP: u8 = 64;

fn put16(out: &mut Vec<u8>, value: i32) {
    out.extend_from_slice(&(value as i16).to_be_bytes());
}

fn pad4(out: &mut Vec<u8>) {
    while !out.len().is_multiple_of(4) {
        out.push(0);
    }
}

pub struct Simple {
    contours: Vec<Vec<(i32, i32, bool)>>,
    instructions: Vec<u8>,
    overlap: bool,
    explicit_bounds: Option<[i32; 4]>,
}

pub fn simple_bytes(glyph: &Simple) -> Vec<u8> {
    let points: Vec<_> = glyph.contours.iter().flatten().collect();
    let bounds = glyph.explicit_bounds.unwrap_or_else(|| {
        [
            points.iter().map(|p| p.0).min().unwrap(),
            points.iter().map(|p| p.1).min().unwrap(),
            points.iter().map(|p| p.0).max().unwrap(),
            points.iter().map(|p| p.1).max().unwrap(),
        ]
    });
    let mut out = Vec::new();
    put16(&mut out, glyph.contours.len() as i32);
    for value in bounds {
        put16(&mut out, value);
    }
    let mut end = -1_i32;
    for contour in &glyph.contours {
        end += contour.len() as i32;
        put16(&mut out, end);
    }
    put16(&mut out, glyph.instructions.len() as i32);
    out.extend_from_slice(&glyph.instructions);
    let (mut flags, mut xs, mut ys) = (Vec::<u8>::new(), Vec::new(), Vec::new());
    let (mut px, mut py, mut last, mut repeats, mut last_at) = (0, 0, 0_u8, 0_u8, 0_usize);
    for (index, point) in points.iter().enumerate() {
        let mut flag = if point.2 { ON } else { 0 };
        if glyph.overlap && index == 0 {
            flag |= OVERLAP;
        }
        let (dx, dy) = (point.0 - px, point.1 - py);
        (px, py) = (point.0, point.1);
        if dx == 0 {
            flag |= X_SAME;
        } else if dx.abs() <= 255 {
            flag |= X_SHORT | if dx > 0 { X_SAME } else { 0 };
            xs.push(dx.unsigned_abs() as u8);
        } else {
            put16(&mut xs, dx);
        }
        if dy == 0 {
            flag |= Y_SAME;
        } else if dy.abs() <= 255 {
            flag |= Y_SHORT | if dy > 0 { Y_SAME } else { 0 };
            ys.push(dy.unsigned_abs() as u8);
        } else {
            put16(&mut ys, dy);
        }
        if index > 0 && flag == last && repeats != 255 {
            flags[last_at] |= REPEAT;
            repeats += 1;
        } else {
            if repeats != 0 {
                flags.push(repeats);
            }
            last_at = flags.len();
            flags.push(flag);
            repeats = 0;
        }
        last = flag;
    }
    if repeats != 0 {
        flags.push(repeats);
    }
    out.extend_from_slice(&flags);
    out.extend_from_slice(&xs);
    out.extend_from_slice(&ys);
    pad4(&mut out);
    out
}

fn composite_bytes(
    parts: &[(u16, u16, i32, i32)],
    instructions: &[u8],
    bounds: [i32; 4],
) -> Vec<u8> {
    let mut out = Vec::new();
    put16(&mut out, -1);
    for value in bounds {
        put16(&mut out, value);
    }
    for (index, (flags, glyph, dx, dy)) in parts.iter().enumerate() {
        let mut flags = *flags;
        if index + 1 < parts.len() {
            flags |= 0x20;
        }
        if !instructions.is_empty() && index + 1 == parts.len() {
            flags |= 0x100;
        }
        out.extend_from_slice(&flags.to_be_bytes());
        out.extend_from_slice(&glyph.to_be_bytes());
        if flags & 1 != 0 {
            put16(&mut out, *dx);
            put16(&mut out, *dy);
        } else {
            out.push(*dx as u8);
            out.push(*dy as u8);
        }
        if flags & 8 != 0 {
            out.extend_from_slice(&0x4000_u16.to_be_bytes());
        } else if flags & 0x40 != 0 {
            out.extend_from_slice(&[0x40, 0x00, 0x20, 0x00]);
        } else if flags & 0x80 != 0 {
            out.extend_from_slice(&[0x40, 0, 0, 0, 0, 0, 0x40, 0]);
        }
    }
    if !instructions.is_empty() {
        put16(&mut out, instructions.len() as i32);
        out.extend_from_slice(instructions);
    }
    pad4(&mut out);
    out
}

pub fn square(size: i32, instructions: &[u8], overlap: bool) -> Simple {
    Simple {
        contours: vec![vec![
            (0, 0, true),
            (0, size, true),
            (size, size, false),
            (size, 0, true),
        ]],
        instructions: instructions.to_vec(),
        overlap,
        explicit_bounds: None,
    }
}

pub fn build(glyphs: &[Vec<u8>], long_loca: bool, advances: usize) -> Font {
    let mut glyf = Vec::new();
    let mut loca = Vec::new();
    let mut offsets = Vec::new();
    for glyph in glyphs {
        offsets.push(glyf.len());
        glyf.extend_from_slice(glyph);
    }
    offsets.push(glyf.len());
    for offset in &offsets {
        if long_loca {
            loca.extend_from_slice(&(*offset as u32).to_be_bytes());
        } else {
            loca.extend_from_slice(&((*offset / 2) as u16).to_be_bytes());
        }
    }
    let mut head = vec![0; 54];
    head[..4].copy_from_slice(&0x0001_0000_u32.to_be_bytes());
    head[4..8].copy_from_slice(&0x0002_8000_u32.to_be_bytes());
    head[12..16].copy_from_slice(&0x5F0F_3CF5_u32.to_be_bytes());
    head[18..20].copy_from_slice(&1000_u16.to_be_bytes());
    head[50..52].copy_from_slice(&u16::from(long_loca).to_be_bytes());
    let mut maxp = vec![0; 32];
    maxp[..4].copy_from_slice(&0x0001_0000_u32.to_be_bytes());
    maxp[4..6].copy_from_slice(&(glyphs.len() as u16).to_be_bytes());
    let mut hhea = vec![0; 36];
    hhea[..4].copy_from_slice(&0x0001_0000_u32.to_be_bytes());
    hhea[34..36].copy_from_slice(&(advances as u16).to_be_bytes());
    let mut hmtx = Vec::new();
    for index in 0..glyphs.len() {
        if index < advances {
            hmtx.extend_from_slice(&(500 + index as u16).to_be_bytes());
        }
        hmtx.extend_from_slice(&0_i16.to_be_bytes());
    }
    let tables = [
        (*b"glyf", glyf),
        (*b"head", head),
        (*b"hhea", hhea),
        (*b"hmtx", hmtx),
        (*b"loca", loca),
        (*b"maxp", maxp),
    ]
    .into_iter()
    .map(|(tag, data)| Table { tag, data })
    .collect();
    Font {
        flavor: 0x0001_0000,
        tables,
        wrapper: Wrapper::default(),
    }
}

fn assert_transformed_round_trip(font: &Font) {
    let wrapped = write_font(font, FontFormat::Woff2).unwrap();
    assert_eq!(outline_versions(&wrapped), (Some(0), Some(0)));
    let (_, restored) = read_font(&wrapped, &FontLimits::default()).unwrap();
    assert_eq!(tables(&restored), tables(font));
}

#[test]
fn every_coordinate_width_of_the_triplet_encoding_round_trips() {
    let deltas = [
        (0, 3),
        (0, 1200),
        (900, 0),
        (-40, 25),
        (64, -64),
        (-300, 700),
        (768, 768),
        (-3000, 2500),
        (4095, -4095),
        (9000, -12000),
        (1, 1),
        (-1, -1),
        (0, -1279),
        (-1279, 0),
        (1280, 0),
        (0, 1280),
    ];
    let mut points = Vec::new();
    let (mut x, mut y) = (0, 0);
    for (index, (dx, dy)) in deltas.iter().enumerate() {
        x += dx;
        y += dy;
        points.push((x, y, index % 3 != 0));
    }
    let glyph = Simple {
        contours: vec![
            points.clone(),
            vec![(5, 5, true), (9, 9, true), (13, 5, false)],
        ],
        instructions: vec![0xB0, 0x01, 0x2B],
        overlap: false,
        explicit_bounds: None,
    };
    let font = build(&[Vec::new(), simple_bytes(&glyph)], false, 2);
    assert_transformed_round_trip(&font);
}

#[test]
fn composite_glyphs_with_scales_and_instructions_round_trip() {
    let parts = [
        (0x0003_u16, 1_u16, 10, -20),
        (0x0008 | 0x0001, 1, 300, 400),
        (0x0040 | 0x0001, 1, -5, 5),
        (0x0080 | 0x0003, 1, 7, 8),
    ];
    let glyphs = vec![
        simple_bytes(&square(100, &[], false)),
        simple_bytes(&square(200, &[1, 2, 3], false)),
        composite_bytes(&parts, &[0xB0, 0x00], [0, 0, 400, 400]),
        composite_bytes(&parts[..1], &[], [-5, -5, 300, 300]),
        Vec::new(),
    ];
    assert_transformed_round_trip(&build(&glyphs, false, 3));
}

#[test]
fn overlap_flags_and_explicit_bounding_boxes_round_trip() {
    let mut odd = square(300, &[], true);
    odd.explicit_bounds = Some([-3, -4, 310, 320]);
    let glyphs = vec![
        simple_bytes(&square(100, &[], false)),
        simple_bytes(&odd),
        simple_bytes(&square(80, &[9; 300], true)),
    ];
    assert_transformed_round_trip(&build(&glyphs, false, 1));
}

#[test]
fn long_loca_and_a_monospaced_metric_tail_round_trip() {
    let glyphs: Vec<_> = (1..40)
        .map(|size| simple_bytes(&square(size * 7, &[], size % 5 == 0)))
        .collect();
    assert_transformed_round_trip(&build(&glyphs, true, 2));
}

#[test]
fn many_points_use_the_wide_point_count_codes() {
    let contour: Vec<_> = (0..700)
        .map(|i| (i % 50, (i * 7) % 90, i % 2 == 0))
        .collect();
    let glyph = Simple {
        contours: vec![contour, vec![(1, 1, true); 253], vec![(2, 2, false); 506]],
        instructions: Vec::new(),
        overlap: false,
        explicit_bounds: None,
    };
    assert_transformed_round_trip(&build(&[simple_bytes(&glyph)], true, 1));
}

#[test]
fn a_loca_that_does_not_match_its_glyphs_leaves_the_tables_untransformed() {
    let mut font = build(&[simple_bytes(&square(100, &[], false))], false, 1);
    for table in &mut font.tables {
        if &table.tag == b"loca" {
            table.data.truncate(2);
        }
    }
    let wrapped = write_font(&font, FontFormat::Woff2).unwrap();
    assert_eq!(outline_versions(&wrapped), (Some(3), Some(3)));
    let (_, restored) = read_font(&wrapped, &FontLimits::default()).unwrap();
    assert_eq!(tables(&restored), tables(&font));
}

#[test]
fn a_glyph_the_transform_cannot_express_leaves_the_tables_untransformed() {
    let mut glyph = simple_bytes(&square(100, &[], false));
    let last = glyph.len() - 1;
    glyph[last] = 7;
    let font = build(&[glyph], false, 1);
    let wrapped = write_font(&font, FontFormat::Woff2).unwrap();
    assert_eq!(outline_versions(&wrapped), (Some(3), Some(3)));
}
