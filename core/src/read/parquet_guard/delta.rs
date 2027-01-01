const MINIBLOCK_ALIGN: u64 = 32;

const BLOCK_ALIGN: u64 = 128;

const MAX_VALUES_PER_BLOCK: u64 = 4096;

#[derive(Clone)]
pub(super) struct Delta<'a> {
    data: &'a [u8],
    bits: u32,
    miniblocks: u64,
    per_miniblock: u64,
    pub(super) total: u64,
    left: u64,
    value: i64,
    started: bool,
    cursor: usize,
    block_left: u64,
    miniblock_left: u64,
    index_in_miniblock: u64,
    miniblock_at: usize,
    width: u32,
    min_delta: i64,
    widths_at: usize,
    miniblock: u64,
    end: usize,
}

fn uleb(data: &[u8], at: &mut usize) -> Option<u64> {
    let mut value = 0u64;
    for shift in (0..64).step_by(7) {
        let byte = *data.get(*at)?;
        *at += 1;
        value |= u64::from(byte & 0x7f).checked_shl(shift)?;
        if byte & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

fn zigzag(data: &[u8], at: &mut usize) -> Option<i64> {
    let raw = uleb(data, at)?;
    Some((raw >> 1) as i64 ^ -((raw & 1) as i64))
}

pub(super) fn bits_at(data: &[u8], bit: usize, width: u32) -> u64 {
    if width == 0 {
        return 0;
    }
    let byte = bit / 8;
    let shift = bit % 8;
    if width as usize + shift <= 64 {
        if let Some(word) = data.get(byte..byte + 8) {
            let word = u64::from_le_bytes(word.try_into().unwrap()) >> shift;
            return if width == 64 {
                word
            } else {
                word & ((1u64 << width) - 1)
            };
        }
    }
    let mut word = 0u128;
    for (index, &part) in data[byte..].iter().take(9).enumerate() {
        word |= u128::from(part) << (8 * index);
    }
    ((word >> shift) & ((1u128 << width) - 1)) as u64
}

impl<'a> Delta<'a> {
    pub(super) fn new(data: &'a [u8], bits: u32, max_values: u64) -> Option<Self> {
        let mut cursor = 0;
        let block_size = uleb(data, &mut cursor)?;
        let miniblocks = uleb(data, &mut cursor)?;
        let total = uleb(data, &mut cursor)?;
        let first = zigzag(data, &mut cursor)?;
        if block_size == 0
            || block_size % BLOCK_ALIGN != 0
            || miniblocks == 0
            || block_size % miniblocks != 0
            || (block_size / miniblocks) % MINIBLOCK_ALIGN != 0
            || total > max_values
        {
            return None;
        }
        let block_bytes = miniblocks.checked_add(1)?;
        let blocks_held = (data.len() - cursor) as u64 / block_bytes;
        let values_held = blocks_held
            .saturating_mul(block_size.min(MAX_VALUES_PER_BLOCK))
            .saturating_add(1);
        if total > values_held {
            return None;
        }
        Some(Self {
            data,
            bits,
            miniblocks,
            per_miniblock: block_size / miniblocks,
            total,
            left: total,
            value: first,
            started: false,
            cursor,
            block_left: 0,
            miniblock_left: 0,
            index_in_miniblock: 0,
            miniblock_at: 0,
            width: 0,
            min_delta: 0,
            widths_at: 0,
            miniblock: 0,
            end: cursor,
        })
    }

    pub(super) fn end(&self) -> usize {
        self.end
    }

    fn stream_end(mut self) -> Option<usize> {
        let mut remaining = self.total.saturating_sub(1);
        while remaining > 0 {
            self.start_block()?;
            for _ in 0..self.miniblocks {
                if remaining == 0 {
                    break;
                }
                self.start_miniblock()?;
                remaining -= remaining.min(self.per_miniblock);
            }
        }
        Some(self.cursor)
    }

    fn wrap(&self, value: i64) -> i64 {
        if self.bits == 32 {
            i64::from(value as i32)
        } else {
            value
        }
    }

    fn start_block(&mut self) -> Option<()> {
        self.min_delta = zigzag(self.data, &mut self.cursor)?;
        self.widths_at = self.cursor;
        self.cursor = self
            .cursor
            .checked_add(usize::try_from(self.miniblocks).ok()?)?;
        if self.cursor > self.data.len() {
            return None;
        }
        self.block_left = self.miniblocks * self.per_miniblock;
        self.miniblock = 0;
        self.miniblock_left = 0;
        Some(())
    }

    fn start_miniblock(&mut self) -> Option<()> {
        let width = u32::from(*self.data.get(self.widths_at + self.miniblock as usize)?);
        if width > self.bits {
            return None;
        }
        let bytes =
            usize::try_from((self.per_miniblock / 8).checked_mul(u64::from(width))?).ok()?;
        self.miniblock_at = self.cursor;
        self.cursor = self.cursor.checked_add(bytes)?;
        if self.cursor > self.data.len() {
            return None;
        }
        self.width = width;
        self.miniblock_left = self.per_miniblock;
        self.index_in_miniblock = 0;
        self.miniblock += 1;
        Some(())
    }

    pub(super) fn next_value(&mut self) -> Option<Option<i64>> {
        if self.left == 0 {
            return Some(None);
        }
        if !self.started {
            self.started = true;
            self.value = self.wrap(self.value);
        } else {
            if self.block_left == 0 {
                self.start_block()?;
            }
            if self.miniblock_left == 0 {
                self.start_miniblock()?;
            }
            let packed = bits_at(
                &self.data[self.miniblock_at..],
                (self.index_in_miniblock * u64::from(self.width)) as usize,
                self.width,
            );
            self.index_in_miniblock += 1;
            self.miniblock_left -= 1;
            self.block_left -= 1;
            let delta = self.min_delta.wrapping_add(packed as i64);
            self.value = self.wrap(self.value.wrapping_add(delta));
        }
        self.left -= 1;
        if self.left == 0 {
            self.end = self.cursor;
        }
        Some(Some(self.value))
    }
}

pub(super) fn well_formed(data: &[u8], bits: u32, max_values: u64) -> bool {
    Delta::new(data, bits, max_values)
        .and_then(Delta::stream_end)
        .is_some()
}

pub(super) fn widest_suffix_length(data: &[u8], max_values: u64) -> Option<u64> {
    let mut lengths = Delta::new(data, 32, max_values)?;
    let (mut bytes, mut widest) = (0u64, 0u64);
    loop {
        match lengths.next_value()? {
            None => break,
            Some(length) if length < 0 => return None,
            Some(length) => {
                bytes += length as u64;
                widest = widest.max(length as u64);
            }
        }
    }
    (data.len() - lengths.end() >= bytes as usize).then_some(widest)
}

pub(super) fn widest_prefixed_value(data: &[u8], max_values: u64) -> Option<u64> {
    let mut prefixes = Delta::new(data, 32, max_values)?;
    let prefix_end = prefixes.clone().stream_end()?;
    let mut suffixes = Delta::new(&data[prefix_end..], 32, max_values)?;
    if prefixes.total != suffixes.total {
        return None;
    }
    let (mut previous, mut bytes, mut widest) = (0i64, 0u64, 0i64);
    loop {
        match (prefixes.next_value()?, suffixes.next_value()?) {
            (None, None) => break,
            (Some(prefix), Some(suffix)) if (0..=previous).contains(&prefix) && suffix >= 0 => {
                previous = prefix + suffix;
                bytes += suffix as u64;
                widest = widest.max(previous);
            }
            _ => return None,
        }
    }
    (data.len() - prefix_end - suffixes.end() >= bytes as usize).then_some(widest as u64)
}
