use std::cell::Cell;

use super::super::audio_file::xiph_headers;
use super::super::stream::Codec;

#[cfg(test)]
mod tests;

const OPUS_RATE: u32 = 48_000;
const OPUS_MAX_SAMPLES: u32 = 5_760;
const MODE_BITS: usize = 41;
const MODE_COUNT_BITS: usize = 6;
const MAX_MODES: usize = 64;

pub(super) enum FrameSamples {
    Opus,
    Vorbis(VorbisBlocks),
}

pub(in super::super) struct VorbisBlocks {
    rate: u32,
    short: u32,
    long: u32,
    modes: Vec<bool>,
    previous: Cell<Option<u32>>,
}

impl FrameSamples {
    pub(super) fn new(codec: &Codec, private: &[u8]) -> Option<Self> {
        match codec {
            Codec::Opus => Some(Self::Opus),
            Codec::Vorbis => VorbisBlocks::new(private).map(Self::Vorbis),
            _ => None,
        }
    }

    pub(super) fn rate(&self) -> u32 {
        match self {
            Self::Opus => OPUS_RATE,
            Self::Vorbis(blocks) => blocks.rate,
        }
    }

    pub(super) fn count(&self, frame: &[u8]) -> u32 {
        match self {
            Self::Opus => opus_samples(frame),
            Self::Vorbis(blocks) => blocks.samples(frame),
        }
    }
}

fn opus_samples(frame: &[u8]) -> u32 {
    let Some(&toc) = frame.first() else {
        return 0;
    };
    let size = usize::from((toc >> 3) & 3);
    let each = match toc >> 3 {
        0..=11 => [480, 960, 1920, 2880][size],
        12..=15 => [480, 960][size & 1],
        _ => [120, 240, 480, 960][size],
    };
    let count = match toc & 3 {
        0 => 1,
        1 | 2 => 2,
        _ => frame.get(1).map_or(0, |byte| u32::from(byte & 0x3F)),
    };
    (each * count).min(OPUS_MAX_SAMPLES)
}

impl VorbisBlocks {
    fn new(private: &[u8]) -> Option<Self> {
        let blocks = Self::decoded(private)?;
        blocks.previous.set(Some(blocks.short));
        Some(blocks)
    }

    pub(in super::super) fn decoded(private: &[u8]) -> Option<Self> {
        let [ident, _, setup] = xiph_headers(private)?;
        let ident = ident.strip_prefix(b"\x01vorbis")?;
        let rate = u32::from_le_bytes(ident.get(5..9)?.try_into().ok()?);
        let sizes = *ident.get(21)?;
        let (short, long) = (sizes & 0x0F, sizes >> 4);
        if rate == 0 || !(6..=13).contains(&short) || !(short..=13).contains(&long) {
            return None;
        }
        Some(Self {
            rate,
            short: 1 << short,
            long: 1 << long,
            modes: modes(setup.strip_prefix(b"\x05vorbis")?)?,
            previous: Cell::new(None),
        })
    }

    pub(in super::super) fn samples(&self, frame: &[u8]) -> u32 {
        let Some(&first) = frame.first() else {
            return 0;
        };
        let bits = usize::BITS - (self.modes.len() - 1).leading_zeros();
        let mode = usize::from(first >> 1) & ((1 << bits) - 1);
        if first & 1 != 0 || mode >= self.modes.len() {
            return 0;
        }
        let block = if self.modes[mode] {
            self.long
        } else {
            self.short
        };
        self.previous
            .replace(Some(block))
            .map_or(0, |previous| (previous + block) / 4)
    }
}

fn field(data: &[u8], at: usize, width: usize) -> u32 {
    (0..width).fold(0, |value, bit| {
        let place = at + bit;
        value | u32::from((data[place / 8] >> (place % 8)) & 1) << bit
    })
}

fn modes(setup: &[u8]) -> Option<Vec<bool>> {
    let last = setup.iter().rposition(|byte| *byte != 0)?;
    let end = last * 8 + 7 - setup[last].leading_zeros() as usize;
    let mut flags = Vec::new();
    let mut found = None;
    let mut at = end;
    while flags.len() < MAX_MODES && at >= MODE_BITS + MODE_COUNT_BITS {
        at -= MODE_BITS;
        let is_mode = field(setup, at + 1, 32) == 0 && field(setup, at + 33, 8) < 64;
        if !is_mode {
            break;
        }
        flags.push(field(setup, at, 1) == 1);
        if field(setup, at - MODE_COUNT_BITS, MODE_COUNT_BITS) as usize + 1 == flags.len() {
            found = Some(flags.len());
        }
    }
    flags.truncate(found?);
    flags.reverse();
    Some(flags)
}
