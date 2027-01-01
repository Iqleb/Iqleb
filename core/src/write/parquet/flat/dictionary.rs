use std::hash::{BuildHasher, RandomState};
use std::ops::Range;

use super::DICTIONARY_BYTES;

const INDEX_BITS: u32 = 19;
const INDEX_MASK: u32 = (1 << INDEX_BITS) - 1;
const FIRST_SLOTS: usize = 1024;
const GROWTH: usize = 4;
const MOST_KEPT_SLOTS: usize = 1 << 18;

pub(super) struct Seeds(u64, u64);

impl Seeds {
    pub(super) fn random() -> Self {
        let state = RandomState::new();
        Self(state.hash_one(0u8), state.hash_one(1u8) | 1)
    }

    pub(super) fn mix(&self, value: u64) -> u64 {
        let product = u128::from(value ^ self.0) * u128::from(self.1);
        product as u64 ^ (product >> 64) as u64
    }
}

pub(super) struct Slots {
    slots: Vec<u32>,
    entries: usize,
}

impl Slots {
    pub(super) fn new() -> Self {
        Self {
            slots: Vec::new(),
            entries: 0,
        }
    }

    fn clear(&mut self, slots: usize) {
        self.slots.clear();
        self.slots.resize(slots, 0);
        self.entries = 0;
    }

    fn start(&mut self, expected: usize) {
        let mut slots = FIRST_SLOTS;
        while expected * 2 > slots && slots < MOST_KEPT_SLOTS {
            slots *= GROWTH;
        }
        self.clear(slots);
    }

    pub(super) fn find_or_insert(
        &mut self,
        hash: u64,
        mut same: impl FnMut(usize) -> bool,
    ) -> (usize, bool) {
        let mask = self.slots.len() - 1;
        let tag = (hash >> 32) as u32 & !INDEX_MASK;
        let mut at = hash as usize & mask;
        loop {
            let slot = self.slots[at & mask];
            if slot == 0 {
                self.entries += 1;
                self.slots[at & mask] = tag | self.entries as u32;
                return (self.entries - 1, true);
            }
            let index = (slot & INDEX_MASK) as usize - 1;
            if slot & !INDEX_MASK == tag && same(index) {
                return (index, false);
            }
            at += 1;
        }
    }

    pub(super) fn is_crowded(&self) -> bool {
        self.entries * 2 > self.slots.len()
    }

    pub(super) fn grow(&mut self, hashes: impl Iterator<Item = u64>) {
        self.clear(self.slots.len() * GROWTH);
        for hash in hashes {
            self.find_or_insert(hash, |_| false);
        }
    }
}

pub(super) struct Numbers {
    seeds: Seeds,
    slots: Slots,
    hashed: bool,
    pub(super) values: Vec<u64>,
}

impl Numbers {
    pub(super) fn new() -> Self {
        Self {
            seeds: Seeds::random(),
            slots: Slots::new(),
            hashed: false,
            values: Vec::new(),
        }
    }

    pub(super) fn clear(&mut self, expected: usize) {
        self.values.clear();
        self.hashed = false;
        self.slots.start(expected);
    }

    pub(super) fn append_new(
        &mut self,
        values: impl ExactSizeIterator<Item = u64>,
        indices: &mut Vec<u32>,
    ) {
        let first = self.values.len() as u32;
        indices.extend(first..first + values.len() as u32);
        self.values.extend(values);
    }

    pub(super) fn intern(&mut self, values: impl Iterator<Item = u64>, indices: &mut Vec<u32>) {
        let (seeds, slots, known) = (&self.seeds, &mut self.slots, &mut self.values);
        if !std::mem::replace(&mut self.hashed, true) {
            slots.start(slots.slots.len().max(known.len() * 2) / 2);
            for &value in known.iter() {
                slots.find_or_insert(seeds.mix(value), |_| false);
            }
        }
        indices.extend(values.map(|value| {
            let (index, added) =
                slots.find_or_insert(seeds.mix(value), |index| known[index] == value);
            if added {
                known.push(value);
                if slots.is_crowded() {
                    slots.grow(known.iter().map(|&value| seeds.mix(value)));
                }
            }
            index as u32
        }));
    }

    pub(super) fn only_appended(&self) -> bool {
        !self.hashed
    }
}

const WORD: usize = 8;
const TEXT_BYTES: usize = DICTIONARY_BYTES + DICTIONARY_BYTES / 16;

fn kept(word: u64, bytes: usize) -> u64 {
    if bytes >= WORD {
        word
    } else {
        word & ((1 << (8 * bytes)) - 1)
    }
}

fn first_words(bytes: &[u8], cell: &Range<usize>) -> (u64, u64) {
    let mut ending = [0; 2 * WORD];
    let window = match bytes.get(cell.start..cell.start + 2 * WORD) {
        Some(window) => window,
        None => {
            let rest = &bytes[cell.start..];
            ending[..rest.len()].copy_from_slice(rest);
            &ending
        }
    };
    let words = window.as_chunks::<WORD>().0;
    (
        kept(u64::from_le_bytes(words[0]), cell.len()),
        kept(
            u64::from_le_bytes(words[1]),
            cell.len().saturating_sub(WORD),
        ),
    )
}

struct Entry {
    start: u32,
    length: u32,
    words: (u64, u64),
}

pub(super) struct Texts {
    seeds: Seeds,
    slots: Slots,
    entries: Vec<Entry>,
    pub(super) bytes: Vec<u8>,
    seen: Vec<bool>,
}

fn hash(seeds: &Seeds, bytes: &[u8], words: (u64, u64)) -> u64 {
    let mut hash = seeds.mix(words.0 ^ (bytes.len() as u64).rotate_right(8)) ^ words.1;
    if bytes.len() > 2 * WORD {
        for at in (2 * WORD..bytes.len()).step_by(2 * WORD) {
            let (first, second) = first_words(bytes, &(at..bytes.len()));
            hash = seeds.mix(seeds.mix(hash) ^ first) ^ second;
        }
    }
    seeds.mix(hash)
}

impl Texts {
    pub(super) fn new() -> Self {
        Self {
            seeds: Seeds::random(),
            slots: Slots::new(),
            entries: Vec::new(),
            bytes: Vec::new(),
            seen: Vec::new(),
        }
    }

    pub(super) fn clear(&mut self, expected: usize) {
        self.entries.clear();
        self.bytes.clear();
        if self.bytes.capacity() == 0 {
            self.bytes = Vec::with_capacity(TEXT_BYTES);
        }
        self.slots.start(expected);
    }

    pub(super) fn len(&self) -> usize {
        self.entries.len()
    }

    pub(super) fn intern(
        &mut self,
        data: &[u8],
        cells: impl Iterator<Item = Range<usize>>,
        indices: &mut Vec<u32>,
    ) -> i64 {
        let Self {
            seeds,
            slots,
            entries,
            bytes,
            ..
        } = self;
        let mut text_bytes = 0;
        indices.extend(cells.map(|cell| {
            text_bytes += cell.len() as i64;
            let words = first_words(data, &cell);
            let cell = &data[cell];
            let (index, added) = slots.find_or_insert(hash(seeds, cell, words), |index| {
                let entry: &Entry = &entries[index];
                entry.words == words
                    && entry.length as usize == cell.len()
                    && (cell.len() <= 2 * WORD || bytes[entry.start as usize..].starts_with(cell))
            });
            if added {
                bytes.extend_from_slice(&(cell.len() as u32).to_le_bytes());
                entries.push(Entry {
                    start: bytes.len() as u32,
                    length: cell.len() as u32,
                    words,
                });
                bytes.extend_from_slice(cell);
                if slots.is_crowded() {
                    slots.grow(entries.iter().map(|entry| {
                        let start = entry.start as usize;
                        let cell = &bytes[start..start + entry.length as usize];
                        hash(seeds, cell, entry.words)
                    }));
                }
            }
            index as u32
        }));
        text_bytes
    }

    pub(super) fn range(&mut self, indices: &[u32]) -> Option<(Vec<u8>, Vec<u8>)> {
        self.seen.clear();
        self.seen.resize(self.entries.len(), false);
        for &index in indices {
            self.seen[index as usize] = true;
        }
        let seen = &self.seen;
        let mut cells = self
            .entries
            .iter()
            .zip(seen)
            .filter(|(_, seen)| **seen)
            .map(|(entry, _)| {
                &self.bytes[entry.start as usize..(entry.start + entry.length) as usize]
            });
        let first = cells.next()?;
        let (low, high) = cells.fold((first, first), |(low, high), cell| {
            (low.min(cell), high.max(cell))
        });
        Some((low.to_vec(), high.to_vec()))
    }
}
