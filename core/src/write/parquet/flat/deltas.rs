use super::hybrid::{packed, varint, width_of, GROUP};

const BLOCK: usize = 128;
const MINI_BLOCKS: usize = 4;
const MINI_BLOCK: usize = BLOCK / MINI_BLOCKS;

fn zigzag(out: &mut Vec<u8>, value: i32) {
    varint(out, u64::from((value << 1 ^ value >> 31) as u32));
}

pub(super) struct Deltas {
    first: i32,
    last: i32,
    count: usize,
    pending: usize,
    block: [i32; BLOCK],
    blocks: Vec<u8>,
}

impl Deltas {
    pub(super) fn new() -> Self {
        Self {
            first: 0,
            last: 0,
            count: 0,
            pending: 0,
            block: [0; BLOCK],
            blocks: Vec::new(),
        }
    }

    pub(super) fn block_bytes(&self) -> usize {
        self.blocks.len()
    }

    pub(super) fn push(&mut self, value: i32) {
        self.count += 1;
        if self.count == 1 {
            (self.first, self.last) = (value, value);
            return;
        }
        self.block[self.pending] = value - self.last;
        self.last = value;
        self.pending += 1;
        if self.pending == BLOCK {
            self.end_block();
        }
    }

    fn end_block(&mut self) {
        let Some(&lowest) = self.block[..self.pending].iter().min() else {
            return;
        };
        zigzag(&mut self.blocks, lowest);
        let widths = self.blocks.len();
        self.blocks.extend_from_slice(&[0; MINI_BLOCKS]);
        for (at, deltas) in self.block[..self.pending].chunks(MINI_BLOCK).enumerate() {
            let mut offsets = [0; MINI_BLOCK];
            for (offset, delta) in offsets.iter_mut().zip(deltas) {
                *offset = delta.wrapping_sub(lowest) as u32;
            }
            let width = width_of(offsets.iter().fold(0, |all, offset| all | offset));
            self.blocks[widths + at] = width as u8;
            for group in offsets.as_chunks::<GROUP>().0 {
                self.blocks
                    .extend_from_slice(&packed(group, width)[..width]);
            }
        }
        self.pending = 0;
    }

    pub(super) fn finish(&mut self, out: &mut Vec<u8>) {
        self.end_block();
        varint(out, BLOCK as u64);
        varint(out, MINI_BLOCKS as u64);
        varint(out, self.count as u64);
        zigzag(out, self.first);
        out.extend_from_slice(&self.blocks);
        self.blocks.clear();
        (self.first, self.last, self.count) = (0, 0, 0);
    }
}
