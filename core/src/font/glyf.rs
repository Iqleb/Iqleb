use super::bytes::{pad4, put_u16, put_u255_16, Reader};
use super::error::FontError;
use super::limits::MAX_GLYPHS;

const ON_CURVE: u8 = 0x01;
const X_SHORT: u8 = 0x02;
const Y_SHORT: u8 = 0x04;
const REPEAT: u8 = 0x08;
const X_SAME: u8 = 0x10;
const Y_SAME: u8 = 0x20;
const OVERLAP: u8 = 0x40;

const ARG_WORDS: u16 = 0x0001;
const HAVE_SCALE: u16 = 0x0008;
const MORE_COMPONENTS: u16 = 0x0020;
const HAVE_XY_SCALE: u16 = 0x0040;
const HAVE_TWO_BY_TWO: u16 = 0x0080;
const HAVE_INSTRUCTIONS: u16 = 0x0100;

const HEADER_BYTES: usize = 36;

pub(super) struct Reconstructed {
    pub glyf: Vec<u8>,
    pub loca: Vec<u8>,
    pub x_min: Vec<i16>,
}

struct Point {
    x: i16,
    y: i16,
    on_curve: bool,
}

fn with_sign(flag: u8, base: i32) -> i32 {
    if flag & 1 == 1 {
        base
    } else {
        -base
    }
}

fn triplet(flag: u8, stream: &mut Reader<'_>) -> Result<(i32, i32), FontError> {
    let flag = flag & 0x7F;
    let flag_i = i32::from(flag);
    Ok(match flag {
        0..=9 => {
            let byte = i32::from(stream.u8()?);
            (0, with_sign(flag, ((flag_i & 14) << 7) + byte))
        }
        10..=19 => {
            let byte = i32::from(stream.u8()?);
            (with_sign(flag, (((flag_i - 10) & 14) << 7) + byte), 0)
        }
        20..=83 => {
            let b0 = flag_i - 20;
            let b1 = i32::from(stream.u8()?);
            (
                with_sign(flag, 1 + (b0 & 0x30) + (b1 >> 4)),
                with_sign(flag >> 1, 1 + ((b0 & 0x0C) << 2) + (b1 & 0x0F)),
            )
        }
        84..=119 => {
            let b0 = flag_i - 84;
            let first = i32::from(stream.u8()?);
            let second = i32::from(stream.u8()?);
            (
                with_sign(flag, 1 + ((b0 / 12) << 8) + first),
                with_sign(flag >> 1, 1 + (((b0 % 12) >> 2) << 8) + second),
            )
        }
        120..=123 => {
            let b = stream.take(3)?;
            let (b0, b1, b2) = (i32::from(b[0]), i32::from(b[1]), i32::from(b[2]));
            (
                with_sign(flag, (b0 << 4) + (b1 >> 4)),
                with_sign(flag >> 1, ((b1 & 0x0F) << 8) + b2),
            )
        }
        _ => {
            let b = stream.take(4)?;
            let (b0, b1, b2, b3) = (
                i32::from(b[0]),
                i32::from(b[1]),
                i32::from(b[2]),
                i32::from(b[3]),
            );
            (
                with_sign(flag, (b0 << 8) + b1),
                with_sign(flag >> 1, (b2 << 8) + b3),
            )
        }
    })
}

fn encode_triplet(dx: i32, dy: i32, on_curve: bool, flags: &mut Vec<u8>, glyph: &mut Vec<u8>) {
    let (abs_x, abs_y) = (dx.abs(), dy.abs());
    let x_sign = i32::from(dx >= 0);
    let y_sign = i32::from(dy >= 0);
    let signs = x_sign + 2 * y_sign;
    let off_curve = if on_curve { 0 } else { 0x80 };
    let flag;
    if dx == 0 && abs_y < 1280 {
        flag = ((abs_y & 0xF00) >> 7) + y_sign;
        glyph.push((abs_y & 0xFF) as u8);
    } else if dy == 0 && abs_x < 1280 {
        flag = 10 + ((abs_x & 0xF00) >> 7) + x_sign;
        glyph.push((abs_x & 0xFF) as u8);
    } else if abs_x < 65 && abs_y < 65 {
        flag = 20 + ((abs_x - 1) & 0x30) + (((abs_y - 1) & 0x30) >> 2) + signs;
        glyph.push(((((abs_x - 1) & 0xF) << 4) | ((abs_y - 1) & 0xF)) as u8);
    } else if abs_x < 769 && abs_y < 769 {
        flag = 84 + 12 * (((abs_x - 1) & 0x300) >> 8) + (((abs_y - 1) & 0x300) >> 6) + signs;
        glyph.push(((abs_x - 1) & 0xFF) as u8);
        glyph.push(((abs_y - 1) & 0xFF) as u8);
    } else if abs_x < 4096 && abs_y < 4096 {
        flag = 120 + signs;
        glyph.push((abs_x >> 4) as u8);
        glyph.push((((abs_x & 0xF) << 4) | (abs_y >> 8)) as u8);
        glyph.push((abs_y & 0xFF) as u8);
    } else {
        flag = 124 + signs;
        glyph.push((abs_x >> 8) as u8);
        glyph.push((abs_x & 0xFF) as u8);
        glyph.push((abs_y >> 8) as u8);
        glyph.push((abs_y & 0xFF) as u8);
    }
    flags.push(flag as u8 | off_curve);
}

fn bounds(points: &[Point]) -> [i16; 4] {
    let mut bounds = [i16::MAX, i16::MAX, i16::MIN, i16::MIN];
    for point in points {
        bounds[0] = bounds[0].min(point.x);
        bounds[1] = bounds[1].min(point.y);
        bounds[2] = bounds[2].max(point.x);
        bounds[3] = bounds[3].max(point.y);
    }
    if points.is_empty() {
        [0; 4]
    } else {
        bounds
    }
}

fn write_simple(
    out: &mut Vec<u8>,
    end_points: &[u16],
    bounds: [i16; 4],
    instructions: &[u8],
    points: &[Point],
    overlap: bool,
) {
    put_u16(out, end_points.len() as u16);
    for value in bounds {
        put_u16(out, value as u16);
    }
    for end in end_points {
        put_u16(out, *end);
    }
    put_u16(out, instructions.len() as u16);
    out.extend_from_slice(instructions);
    let mut flags: Vec<u8> = Vec::new();
    let mut xs = Vec::new();
    let mut ys = Vec::new();
    let (mut last, mut repeats, mut last_at) = (0_u8, 0_u8, 0_usize);
    let (mut px, mut py) = (0_i32, 0_i32);
    for (index, point) in points.iter().enumerate() {
        let mut flag = if point.on_curve { ON_CURVE } else { 0 };
        if overlap && index == 0 {
            flag |= OVERLAP;
        }
        let dx = i32::from(point.x) - px;
        let dy = i32::from(point.y) - py;
        px = i32::from(point.x);
        py = i32::from(point.y);
        if dx == 0 {
            flag |= X_SAME;
        } else if (-255..=255).contains(&dx) {
            flag |= X_SHORT | if dx > 0 { X_SAME } else { 0 };
            xs.push(dx.unsigned_abs() as u8);
        } else {
            xs.extend_from_slice(&(dx as i16).to_be_bytes());
        }
        if dy == 0 {
            flag |= Y_SAME;
        } else if (-255..=255).contains(&dy) {
            flag |= Y_SHORT | if dy > 0 { Y_SAME } else { 0 };
            ys.push(dy.unsigned_abs() as u8);
        } else {
            ys.extend_from_slice(&(dy as i16).to_be_bytes());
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
}

fn component_length(flags: u16) -> usize {
    4 + if flags & ARG_WORDS != 0 { 4 } else { 2 }
        + if flags & HAVE_SCALE != 0 {
            2
        } else if flags & HAVE_XY_SCALE != 0 {
            4
        } else if flags & HAVE_TWO_BY_TWO != 0 {
            8
        } else {
            0
        }
}

pub(super) fn reconstruct(data: &[u8]) -> Result<Reconstructed, FontError> {
    let mut header = Reader::new(data);
    header.u16()?;
    let option_flags = header.u16()?;
    let glyphs = usize::from(header.u16()?);
    let index_format = header.u16()?;
    if index_format > 1 {
        return Err(FontError::damaged("a glyph index format is not 0 or 1"));
    }
    let mut sizes = [0_usize; 7];
    for size in &mut sizes {
        *size = header.u32()? as usize;
    }
    let bitmap_bytes = (glyphs + 7) >> 3;
    let streams_total = sizes
        .iter()
        .try_fold(HEADER_BYTES, |sum, size| sum.checked_add(*size))
        .ok_or_else(|| FontError::damaged("the glyph streams are larger than the table"))?;
    let overlap_bytes = if option_flags & 1 == 1 {
        bitmap_bytes
    } else {
        0
    };
    if streams_total + overlap_bytes > data.len() {
        return Err(FontError::damaged(
            "the glyph streams are larger than the table",
        ));
    }
    let mut at = HEADER_BYTES;
    let mut next = |size: usize| {
        let slice = &data[at..at + size];
        at += size;
        slice
    };
    let mut contours = Reader::new(next(sizes[0]));
    let mut point_counts = Reader::new(next(sizes[1]));
    let mut flag_stream = Reader::new(next(sizes[2]));
    let mut glyph_stream = Reader::new(next(sizes[3]));
    let mut composite_stream = Reader::new(next(sizes[4]));
    let bbox_data = next(sizes[5]);
    let mut instruction_stream = Reader::new(next(sizes[6]));
    let overlap_map = &data[at..at + overlap_bytes];
    let bitmap_len = 4 * ((glyphs + 31) >> 5);
    if bbox_data.len() < bitmap_len {
        return Err(FontError::damaged(
            "the glyph bounding box stream is too short",
        ));
    }
    let (bbox_bitmap, bbox_values) = bbox_data.split_at(bitmap_len);
    let mut bbox_stream = Reader::new(bbox_values);

    let mut glyf = Vec::new();
    let mut offsets = Vec::new();
    let mut x_min = Vec::new();
    for glyph in 0..glyphs {
        offsets.push(glyf.len());
        let explicit = bbox_bitmap[glyph >> 3] & (0x80 >> (glyph & 7)) != 0;
        let count = contours.i16()?;
        if count == 0 {
            if explicit {
                return Err(FontError::damaged("an empty glyph has a bounding box"));
            }
            x_min.push(0);
            continue;
        }
        if count > 0 {
            let mut end_points = Vec::new();
            let mut total: usize = 0;
            for _ in 0..count {
                total += usize::from(point_counts.u255_16()?);
                if total == 0 || total > 0x1_0000 {
                    return Err(FontError::damaged("a glyph has an invalid point count"));
                }
                end_points.push((total - 1) as u16);
            }
            let flags = flag_stream.take(total)?;
            let mut points = Vec::new();
            let (mut x, mut y) = (0_i32, 0_i32);
            for flag in flags {
                let (dx, dy) = triplet(*flag, &mut glyph_stream)?;
                x += dx;
                y += dy;
                let (Ok(px), Ok(py)) = (i16::try_from(x), i16::try_from(y)) else {
                    return Err(FontError::damaged(
                        "a glyph point is outside the 16-bit range",
                    ));
                };
                points.push(Point {
                    x: px,
                    y: py,
                    on_curve: flag & 0x80 == 0,
                });
            }
            let instruction_length = usize::from(glyph_stream.u255_16()?);
            let instructions = instruction_stream.take(instruction_length)?;
            let computed = bounds(&points);
            let bounds = if explicit {
                [
                    bbox_stream.i16()?,
                    bbox_stream.i16()?,
                    bbox_stream.i16()?,
                    bbox_stream.i16()?,
                ]
            } else {
                computed
            };
            x_min.push(bounds[0]);
            let overlap = overlap_map
                .get(glyph >> 3)
                .is_some_and(|byte| byte & (0x80 >> (glyph & 7)) != 0);
            write_simple(
                &mut glyf,
                &end_points,
                bounds,
                instructions,
                &points,
                overlap,
            );
        } else if count == -1 {
            if !explicit {
                return Err(FontError::damaged("a composite glyph has no bounding box"));
            }
            let bounds = [
                bbox_stream.i16()?,
                bbox_stream.i16()?,
                bbox_stream.i16()?,
                bbox_stream.i16()?,
            ];
            x_min.push(bounds[0]);
            put_u16(&mut glyf, 0xFFFF);
            for value in bounds {
                put_u16(&mut glyf, value as u16);
            }
            let mut instructed = false;
            loop {
                let before = composite_stream.position();
                let flags = composite_stream.u16()?;
                composite_stream.take(component_length(flags) - 2)?;
                glyf.extend_from_slice(composite_stream.slice(before, composite_stream.position()));
                instructed |= flags & HAVE_INSTRUCTIONS != 0;
                if flags & MORE_COMPONENTS == 0 {
                    break;
                }
            }
            if instructed {
                let length = usize::from(glyph_stream.u255_16()?);
                put_u16(&mut glyf, length as u16);
                glyf.extend_from_slice(instruction_stream.take(length)?);
            }
        } else {
            return Err(FontError::damaged(
                "a glyph has a negative contour count other than -1",
            ));
        }
        pad4(&mut glyf);
    }
    offsets.push(glyf.len());
    let mut loca = Vec::new();
    if index_format == 0 {
        if glyf.len() > 0x1_FFFE {
            return Err(FontError::damaged(
                "the glyphs are too large for short offsets",
            ));
        }
        for offset in offsets {
            put_u16(&mut loca, (offset / 2) as u16);
        }
    } else {
        for offset in offsets {
            loca.extend_from_slice(&(offset as u32).to_be_bytes());
        }
    }
    Ok(Reconstructed { glyf, loca, x_min })
}

struct Streams {
    contours: Vec<u8>,
    point_counts: Vec<u8>,
    flags: Vec<u8>,
    glyph: Vec<u8>,
    composite: Vec<u8>,
    bbox_bitmap: Vec<u8>,
    bbox_values: Vec<u8>,
    instructions: Vec<u8>,
    overlap: Vec<u8>,
}

fn simple_glyph(data: &[u8], streams: &mut Streams, glyph: usize) -> Option<()> {
    let mut reader = Reader::new(data);
    let count = reader.i16().ok()?;
    let bounds = [
        reader.i16().ok()?,
        reader.i16().ok()?,
        reader.i16().ok()?,
        reader.i16().ok()?,
    ];
    streams.contours.extend_from_slice(&count.to_be_bytes());
    let mut ends = Vec::new();
    for _ in 0..count {
        ends.push(usize::from(reader.u16().ok()?));
    }
    let mut previous: Option<usize> = None;
    for end in &ends {
        let counted = match previous {
            None => end + 1,
            Some(prior) if *end > prior => end - prior,
            Some(_) => return None,
        };
        put_u255_16(&mut streams.point_counts, u16::try_from(counted).ok()?);
        previous = Some(*end);
    }
    let total = ends.last()? + 1;
    let instruction_length = usize::from(reader.u16().ok()?);
    let instructions = reader.take(instruction_length).ok()?;
    let mut flags = Vec::new();
    while flags.len() < total {
        let flag = reader.u8().ok()?;
        flags.push(flag);
        if flag & REPEAT != 0 {
            let repeat = reader.u8().ok()?;
            for _ in 0..repeat {
                flags.push(flag);
            }
        }
    }
    if flags.len() != total {
        return None;
    }
    if flags[0] & OVERLAP != 0 {
        streams.overlap[glyph >> 3] |= 0x80 >> (glyph & 7);
    }
    let mut points = Vec::new();
    let mut x = 0_i32;
    for flag in &flags {
        let delta = if flag & X_SHORT != 0 {
            let magnitude = i32::from(reader.u8().ok()?);
            if flag & X_SAME != 0 {
                magnitude
            } else {
                -magnitude
            }
        } else if flag & X_SAME != 0 {
            0
        } else {
            i32::from(reader.i16().ok()?)
        };
        x += delta;
        points.push(Point {
            x: i16::try_from(x).ok()?,
            y: 0,
            on_curve: flag & ON_CURVE != 0,
        });
    }
    let mut y = 0_i32;
    for (flag, point) in flags.iter().zip(points.iter_mut()) {
        let delta = if flag & Y_SHORT != 0 {
            let magnitude = i32::from(reader.u8().ok()?);
            if flag & Y_SAME != 0 {
                magnitude
            } else {
                -magnitude
            }
        } else if flag & Y_SAME != 0 {
            0
        } else {
            i32::from(reader.i16().ok()?)
        };
        y += delta;
        point.y = i16::try_from(y).ok()?;
    }
    let (mut px, mut py) = (0_i32, 0_i32);
    for point in &points {
        let (dx, dy) = (i32::from(point.x) - px, i32::from(point.y) - py);
        px = i32::from(point.x);
        py = i32::from(point.y);
        encode_triplet(
            dx,
            dy,
            point.on_curve,
            &mut streams.flags,
            &mut streams.glyph,
        );
    }
    put_u255_16(&mut streams.glyph, u16::try_from(instruction_length).ok()?);
    streams.instructions.extend_from_slice(instructions);
    if bounds != self::bounds(&points) {
        streams.bbox_bitmap[glyph >> 3] |= 0x80 >> (glyph & 7);
        for value in bounds {
            streams.bbox_values.extend_from_slice(&value.to_be_bytes());
        }
    }
    Some(())
}

fn composite_glyph(data: &[u8], streams: &mut Streams, glyph: usize) -> Option<()> {
    let mut reader = Reader::new(data);
    reader.i16().ok()?;
    let bounds = reader.take(8).ok()?;
    streams.contours.extend_from_slice(&(-1_i16).to_be_bytes());
    streams.bbox_bitmap[glyph >> 3] |= 0x80 >> (glyph & 7);
    streams.bbox_values.extend_from_slice(bounds);
    let mut instructed = false;
    loop {
        let before = reader.position();
        let flags = reader.u16().ok()?;
        reader.take(component_length(flags) - 2).ok()?;
        streams
            .composite
            .extend_from_slice(reader.slice(before, reader.position()));
        instructed |= flags & HAVE_INSTRUCTIONS != 0;
        if flags & MORE_COMPONENTS == 0 {
            break;
        }
    }
    if instructed {
        let length = usize::from(reader.u16().ok()?);
        put_u255_16(&mut streams.glyph, length as u16);
        streams
            .instructions
            .extend_from_slice(reader.take(length).ok()?);
    }
    Some(())
}

pub(super) fn transform(
    glyf: &[u8],
    loca: &[u8],
    glyphs: usize,
    index_format: u16,
) -> Option<Vec<u8>> {
    let entry = if index_format == 0 { 2 } else { 4 };
    if loca.len() != (glyphs + 1) * entry || index_format > 1 {
        return None;
    }
    let mut offsets = Vec::new();
    let mut reader = Reader::new(loca);
    for _ in 0..=glyphs {
        offsets.push(if index_format == 0 {
            usize::from(reader.u16().ok()?) * 2
        } else {
            reader.u32().ok()? as usize
        });
    }
    let mut streams = Streams {
        contours: Vec::new(),
        point_counts: Vec::new(),
        flags: Vec::new(),
        glyph: Vec::new(),
        composite: Vec::new(),
        bbox_bitmap: vec![0; 4 * ((glyphs.min(MAX_GLYPHS) + 31) >> 5)],
        bbox_values: Vec::new(),
        instructions: Vec::new(),
        overlap: vec![0; (glyphs.min(MAX_GLYPHS) + 7) >> 3],
    };
    for glyph in 0..glyphs {
        let (start, end) = (offsets[glyph], offsets[glyph + 1]);
        if end < start || end > glyf.len() {
            return None;
        }
        let data = &glyf[start..end];
        if data.is_empty() {
            streams.contours.extend_from_slice(&0_i16.to_be_bytes());
            continue;
        }
        match i16::from_be_bytes([*data.first()?, *data.get(1)?]) {
            0 => return None,
            count if count > 0 => simple_glyph(data, &mut streams, glyph)?,
            -1 => composite_glyph(data, &mut streams, glyph)?,
            _ => return None,
        }
    }
    let has_overlap = streams.overlap.iter().any(|byte| *byte != 0);
    let mut out = Vec::new();
    put_u16(&mut out, 0);
    put_u16(&mut out, u16::from(has_overlap));
    put_u16(&mut out, u16::try_from(glyphs).ok()?);
    put_u16(&mut out, index_format);
    let bbox_len = streams.bbox_bitmap.len() + streams.bbox_values.len();
    for size in [
        streams.contours.len(),
        streams.point_counts.len(),
        streams.flags.len(),
        streams.glyph.len(),
        streams.composite.len(),
        bbox_len,
        streams.instructions.len(),
    ] {
        out.extend_from_slice(&u32::try_from(size).ok()?.to_be_bytes());
    }
    for stream in [
        &streams.contours,
        &streams.point_counts,
        &streams.flags,
        &streams.glyph,
        &streams.composite,
        &streams.bbox_bitmap,
        &streams.bbox_values,
        &streams.instructions,
    ] {
        out.extend_from_slice(stream);
    }
    if has_overlap {
        out.extend_from_slice(&streams.overlap);
    }
    let rebuilt = reconstruct(&out).ok()?;
    (rebuilt.glyf == glyf && rebuilt.loca == loca).then_some(out)
}
