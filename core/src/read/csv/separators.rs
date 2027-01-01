const LANES: u64 = 0x0101_0101_0101_0101;
const LOW_BITS: u64 = 0x7f7f_7f7f_7f7f_7f7f;
const GATHER: u64 = 0x0102_0408_1020_4080;
const BLOCK: usize = 64;

fn equal_bytes(word: u64, pattern: u64) -> u64 {
    let difference = word ^ pattern;
    !(((difference & LOW_BITS) + LOW_BITS) | difference | LOW_BITS)
}

fn gathered(high_bits: u64) -> u64 {
    (high_bits >> 7).wrapping_mul(GATHER) >> 56
}

fn gather(block: &[u8; BLOCK], equal: impl Fn(u64) -> u64) -> u64 {
    let words = block.as_chunks::<8>().0.iter().enumerate();
    words.fold(0, |mask, (at, word)| {
        mask | gathered(equal(u64::from_le_bytes(*word))) << (8 * at)
    })
}

fn is_newline(byte: u8) -> bool {
    matches!(byte, b'\n' | b'\r')
}

#[derive(Default)]
pub(super) struct Ends {
    slots: Vec<u32>,
    filled: usize,
}

impl Ends {
    pub(super) fn found(&self) -> &[u32] {
        &self.slots[..self.filled]
    }

    pub(super) fn push(&mut self, end: usize) {
        self.push_block(end, 1);
    }

    fn push_block(&mut self, base: usize, mut mask: u64) {
        if self.slots.len() < self.filled + BLOCK {
            self.slots
                .extend(std::iter::repeat_n(0, self.filled + BLOCK));
        }
        let mut at = self.filled;
        self.filled += mask.count_ones() as usize;
        while at < self.filled {
            let slots = self.slots[at..]
                .first_chunk_mut::<8>()
                .expect("a whole block of slots is free");
            for slot in slots {
                *slot = (base + mask.trailing_zeros() as usize) as u32;
                mask &= mask.wrapping_sub(1);
            }
            at += 8;
        }
    }
}

pub(super) fn field_ends(
    records: &[u8],
    delimiter: u8,
    unix_lines: bool,
    ends: &mut Ends,
) -> Option<()> {
    ends.filled = 0;
    let is = |byte: u8| move |word| equal_bytes(word, u64::from(byte) * LANES);
    let quote_from = |at: usize| {
        let rest = records.get(at..).unwrap_or_default();
        memchr::memchr(b'"', rest).map_or(usize::MAX, |found| at + found)
    };
    let mut next_quote = quote_from(0);
    let (mut quoted, mut skipped, mut after_newline) = (false, None, 1);
    let (blocks, tail) = records.as_chunks::<BLOCK>();
    let mut last = [0; BLOCK];
    last[..tail.len()].copy_from_slice(tail);
    for (at, block) in blocks.iter().chain(std::iter::once(&last)).enumerate() {
        let base = at * BLOCK;
        let either = |a: u8, b: u8| gather(block, move |word| is(a)(word) | is(b)(word));
        let (found, blank) = if unix_lines {
            (either(delimiter, b'\n'), 0)
        } else {
            let newlines = either(b'\n', b'\r');
            let blank = newlines & (newlines << 1 | after_newline);
            after_newline = newlines >> (BLOCK - 1);
            (newlines | gather(block, is(delimiter)), blank)
        };
        let mut quotes = 0;
        if next_quote < base + BLOCK {
            quotes = gather(block, is(b'"'));
            next_quote = quote_from(base + BLOCK);
        }
        let inside = records.len() - base;
        let kept = if inside < BLOCK {
            (1 << inside) - 1
        } else {
            u64::MAX
        };
        let mut separators = found & !blank & kept;
        if quotes == 0 {
            if !quoted {
                ends.push_block(base, separators);
            }
            continue;
        }
        while quotes != 0 {
            let bit = quotes.trailing_zeros();
            quotes &= quotes - 1;
            let hit = base + bit as usize;
            let before = (1u64 << bit) - 1;
            if quoted {
                if skipped == Some(hit) {
                    continue;
                }
                match records.get(hit + 1) {
                    Some(b'"') => skipped = Some(hit + 1),
                    Some(&byte) if byte != delimiter && !is_newline(byte) => return None,
                    _ => {
                        quoted = false;
                        separators &= !before;
                    }
                }
            } else {
                ends.push_block(base, separators & before);
                separators &= !before;
                quoted = hit == 0 || records[hit - 1] == delimiter || is_newline(records[hit - 1]);
            }
        }
        if !quoted {
            ends.push_block(base, separators);
        }
    }
    (!quoted).then_some(())
}
