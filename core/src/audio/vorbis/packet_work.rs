use super::{ilog, Bits, CodecError};

const MAX_COUPLING_STEPS: u64 = 16;
const MAX_CURVE_STEPS: u64 = 1 << 17;

pub(super) fn exceeds(mut bits: Bits, channels: u8, long_block: usize) -> bool {
    scan(&mut bits, u64::from(channels), long_block as u64 / 2).unwrap_or(false)
}

fn scan(bits: &mut Bits, channels: u64, half: u64) -> Result<bool, CodecError> {
    for _ in 0..=bits.read(6)? {
        bits.skip(16)?;
    }
    for _ in 0..=bits.read(6)? {
        match bits.read(16)? {
            0 => {
                let order = bits.read(8)?;
                bits.skip(16)?;
                let map = bits.read(16)?;
                bits.skip(14)?;
                let books = bits.read(4)? + 1;
                bits.skip(books * 8)?;
                if order * map.min(half) > MAX_CURVE_STEPS {
                    return Ok(true);
                }
            }
            1 => skip_line_floor(bits)?,
            _ => return Ok(false),
        }
    }
    for _ in 0..=bits.read(6)? {
        if bits.read(16)? > 2 {
            return Ok(false);
        }
        bits.skip(72)?;
        let classes = bits.read(6)? + 1;
        bits.skip(8)?;
        let mut books = 0;
        for _ in 0..classes {
            let low = bits.read(3)?;
            let high = if bits.read(1)? == 1 { bits.read(5)? } else { 0 };
            books += u64::from((high << 3 | low).count_ones());
        }
        bits.skip(books * 8)?;
    }
    for _ in 0..=bits.read(6)? {
        if bits.read(16)? != 0 {
            return Ok(false);
        }
        let submaps = if bits.read(1)? == 1 {
            bits.read(4)? + 1
        } else {
            1
        };
        if bits.read(1)? == 1 {
            let steps = bits.read(8)? + 1;
            if steps > MAX_COUPLING_STEPS {
                return Ok(true);
            }
            bits.skip(steps * 2 * u64::from(ilog(channels - 1)))?;
        }
        bits.skip(2)?;
        if submaps > 1 {
            bits.skip(4 * channels)?;
        }
        bits.skip(24 * submaps)?;
    }
    Ok(false)
}

fn skip_line_floor(bits: &mut Bits) -> Result<(), CodecError> {
    let mut classes = [0; 32];
    let partitions = bits.read(5)? as usize;
    for class in &mut classes[..partitions] {
        *class = bits.read(4)? as usize;
    }
    let mut dimensions = [0; 16];
    if partitions > 0 {
        let highest = classes.iter().copied().max().unwrap_or(0);
        for dimension in &mut dimensions[..=highest] {
            *dimension = bits.read(3)? + 1;
            let subclass_bits = bits.read(2)?;
            if subclass_bits > 0 {
                bits.skip(8)?;
            }
            bits.skip(8 << subclass_bits)?;
        }
    }
    bits.skip(2)?;
    let range_bits = bits.read(4)?;
    let points: u64 = classes[..partitions]
        .iter()
        .map(|class| dimensions[*class])
        .sum();
    bits.skip(points * range_bits)
}
