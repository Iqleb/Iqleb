use std::io::Read;

const RUN_LOOKAHEAD: usize = 16 * 1024;
const RUN_CHUNK: u64 = 2 * RUN_LOOKAHEAD as u64;

fn width(code: u8) -> u32 {
    match code {
        0..=23 => u32::from(code) + 1,
        24 => 26,
        25 => 28,
        26 => 30,
        27 => 32,
        28 => 40,
        29 => 48,
        30 => 56,
        _ => 64,
    }
}

fn closest_width(bits: u32) -> Option<u32> {
    match bits {
        0 => Some(1),
        1..=24 => Some(bits),
        25..=26 => Some(26),
        27..=28 => Some(28),
        29..=30 => Some(30),
        31..=32 => Some(32),
        33..=40 => Some(40),
        41..=48 => Some(48),
        49..=56 => Some(56),
        57..=64 => Some(64),
        _ => None,
    }
}

struct Bits<'a> {
    bytes: &'a [u8],
    at: usize,
    used: u32,
}

impl Bits<'_> {
    fn read(&mut self, count: u32) -> Option<u64> {
        let mut value = 0u64;
        let mut need = count;
        while need > 0 {
            let byte = *self.bytes.get(self.at)?;
            let free = 8 - self.used;
            let take = need.min(free);
            let chunk = u64::from(byte >> (free - take)) & ((1u64 << take) - 1);
            value = (value << take) | chunk;
            self.used += take;
            need -= take;
            if self.used == 8 {
                self.at += 1;
                self.used = 0;
            }
        }
        Some(value)
    }

    fn finish(&mut self) -> usize {
        if self.used > 0 {
            self.at += 1;
            self.used = 0;
        }
        self.at
    }
}

fn varint(bytes: &[u8], at: &mut usize) -> Option<u64> {
    let mut value = 0u64;
    for shift in (0..u64::BITS).step_by(7) {
        let byte = *bytes.get(*at)?;
        *at += 1;
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

fn unsigned(value: i128) -> Option<u64> {
    u64::try_from(value).ok()
}

fn big_endian(bytes: &[u8], at: &mut usize, count: usize) -> Option<u64> {
    let slice = bytes.get(*at..)?.get(..count)?;
    *at += count;
    Some(
        slice
            .iter()
            .fold(0u64, |value, byte| (value << 8) | u64::from(*byte)),
    )
}

fn header_length(first: u8, bytes: &[u8], at: &mut usize) -> Option<usize> {
    let second = *bytes.get(*at)?;
    *at += 1;
    Some((usize::from(first & 1) << 8 | usize::from(second)) + 1)
}

fn direct(first: u8, bytes: &[u8], at: &mut usize, out: &mut Vec<u64>) -> Option<()> {
    let bits = width((first >> 1) & 0x1f);
    let count = header_length(first, bytes, at)?;
    let mut reader = Bits {
        bytes,
        at: *at,
        used: 0,
    };
    for _ in 0..count {
        out.push(reader.read(bits)?);
    }
    *at = reader.finish();
    Some(())
}

fn patched(first: u8, bytes: &[u8], at: &mut usize, out: &mut Vec<u64>) -> Option<()> {
    let bits = width((first >> 1) & 0x1f);
    let count = header_length(first, bytes, at)?;
    let third = *bytes.get(*at)?;
    let fourth = *bytes.get(*at + 1)?;
    *at += 2;
    let base_bytes = usize::from(third >> 5) + 1;
    let patch_bits = width(third & 0x1f);
    let gap_bits = u32::from(fourth >> 5) + 1;
    let patches = usize::from(fourth & 0x1f);
    let raw = big_endian(bytes, at, base_bytes)?;
    let sign = 1u64 << (base_bytes * 8 - 1);
    let magnitude = (raw & !sign) as i64;
    let base = if raw & sign != 0 {
        -magnitude
    } else {
        magnitude
    };
    let mut reader = Bits {
        bytes,
        at: *at,
        used: 0,
    };
    let mut data = Vec::new();
    for _ in 0..count {
        data.push(reader.read(bits)?);
    }
    reader.finish();
    let entry_bits = closest_width(gap_bits + patch_bits)?;
    let mask = if patch_bits >= 64 {
        u64::MAX
    } else {
        (1u64 << patch_bits) - 1
    };
    let (mut index, mut applied, mut stalled) = (0usize, None, false);
    for _ in 0..patches {
        let entry = reader.read(entry_bits)?;
        let gap = entry.checked_shr(patch_bits).unwrap_or(0);
        index = index.checked_add(usize::try_from(gap).ok()?)?;
        let patch = entry & mask;
        if gap == 255 && patch == 0 {
            continue;
        }
        stalled |= applied.replace(index) == Some(index);
        if let (false, Some(value)) = (stalled, data.get_mut(index)) {
            *value |= patch.checked_shl(bits)?;
        }
    }
    *at = reader.finish();
    for value in data {
        out.push(u64::try_from((value as i64).wrapping_add(base)).ok()?);
    }
    Some(())
}

fn delta(first: u8, bytes: &[u8], at: &mut usize, out: &mut Vec<u64>) -> Option<()> {
    let code = (first >> 1) & 0x1f;
    let bits = if code == 0 { 0 } else { width(code) };
    let count = header_length(first, bytes, at)?;
    let base = varint(bytes, at)?;
    let raw = varint(bytes, at)?;
    let step = (raw >> 1) as i64 ^ -((raw & 1) as i64);
    out.push(base);
    if count == 1 {
        return Some(());
    }
    if bits == 0 {
        for index in 1..count {
            out.push(unsigned(
                i128::from(base) + index as i128 * i128::from(step),
            )?);
        }
        return Some(());
    }
    let mut previous = unsigned(i128::from(base) + i128::from(step))?;
    out.push(previous);
    let mut reader = Bits {
        bytes,
        at: *at,
        used: 0,
    };
    for _ in 2..count {
        let change = reader.read(bits)? as i64;
        previous = unsigned(if step > 0 {
            i128::from(previous) + i128::from(change)
        } else {
            i128::from(previous) - i128::from(change)
        })?;
        out.push(previous);
    }
    *at = reader.finish();
    Some(())
}

fn run_v2(bytes: &[u8], at: &mut usize, out: &mut Vec<u64>) -> Option<()> {
    let first = *bytes.get(*at)?;
    *at += 1;
    match first >> 6 {
        0 => {
            let size = usize::from((first >> 3) & 7) + 1;
            let count = usize::from(first & 7) + 3;
            let value = big_endian(bytes, at, size)?;
            for _ in 0..count {
                out.push(value);
            }
            Some(())
        }
        1 => direct(first, bytes, at, out),
        2 => patched(first, bytes, at, out),
        _ => delta(first, bytes, at, out),
    }
}

fn run_v1(bytes: &[u8], at: &mut usize, out: &mut Vec<u64>) -> Option<()> {
    let control = *bytes.get(*at)? as i8;
    *at += 1;
    if control >= 0 {
        let count = control as usize + 3;
        let step = *bytes.get(*at)? as i8;
        *at += 1;
        let base = varint(bytes, at)?;
        for index in 0..count {
            out.push(unsigned(
                i128::from(base) + index as i128 * i128::from(step),
            )?);
        }
    } else {
        for _ in 0..-i16::from(control) {
            out.push(varint(bytes, at)?);
        }
    }
    Some(())
}

pub(super) fn each_length(
    bytes: &[u8],
    wide: bool,
    mut keep_going: impl FnMut(u64) -> bool,
) -> Option<()> {
    let mut at = 0usize;
    let mut run = Vec::new();
    while at < bytes.len() {
        run.clear();
        if wide {
            run_v2(bytes, &mut at, &mut run)?;
        } else {
            run_v1(bytes, &mut at, &mut run)?;
        }
        for value in &run {
            if !keep_going(*value) {
                return Some(());
            }
        }
    }
    Some(())
}

pub(super) fn stream_lengths(
    mut stream: impl Read,
    wide: bool,
    mut keep_going: impl FnMut(u64) -> bool,
) -> Option<()> {
    let (mut bytes, mut at, mut ended) = (Vec::new(), 0usize, false);
    let mut run = Vec::new();
    loop {
        if !ended && bytes.len() - at < RUN_LOOKAHEAD {
            bytes.drain(..at);
            at = 0;
            let before = bytes.len();
            let read = stream.by_ref().take(RUN_CHUNK).read_to_end(&mut bytes);
            ended = read.is_err() || ((bytes.len() - before) as u64) < RUN_CHUNK;
            continue;
        }
        if at == bytes.len() {
            return Some(());
        }
        run.clear();
        if wide {
            run_v2(&bytes, &mut at, &mut run)?;
        } else {
            run_v1(&bytes, &mut at, &mut run)?;
        }
        for value in &run {
            if !keep_going(*value) {
                return Some(());
            }
        }
    }
}
