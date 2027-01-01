// Copyright (c) 2011 Apple Inc. All rights reserved.
// Licensed under the Apache License, Version 2.0 (public/licenses/ALAC-Apache-2.0.txt).
// Modified by the Iqleb authors: ported from Apple's ALAC reference decoder and encoder to Rust.

pub(super) struct Bits<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Bits<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    pub fn position(&self) -> usize {
        self.pos
    }

    pub fn at(&self, pos: usize) -> Self {
        Self {
            data: self.data,
            pos,
        }
    }

    pub fn len(&self) -> usize {
        self.data.len() * 8
    }

    pub fn overrun(&self) -> bool {
        self.pos > self.len()
    }

    pub fn peek(&self, count: u32) -> u32 {
        if count == 0 {
            return 0;
        }
        let byte = self.pos / 8;
        let window = match self.data.get(byte..byte + 8) {
            Some(bytes) => u64::from_be_bytes(bytes.try_into().expect("eight bytes")),
            None => (0..8).fold(0, |window, offset| {
                window << 8 | u64::from(self.data.get(byte + offset).copied().unwrap_or(0))
            }),
        };
        ((window << (self.pos % 8)) >> (64 - count)) as u32
    }

    pub fn read(&mut self, count: u32) -> u32 {
        let value = self.peek(count);
        self.skip(count as usize);
        value
    }

    pub fn signed(&mut self, count: u32) -> i32 {
        let shift = 32 - count;
        ((self.read(count) << shift) as i32) >> shift
    }

    pub fn skip(&mut self, count: usize) {
        self.pos = self.pos.saturating_add(count).min(self.len() + 1);
    }

    pub fn align(&mut self) {
        self.pos = self.pos.next_multiple_of(8).min(self.len() + 1);
    }

    pub fn leading_ones(&self, cap: u32) -> u32 {
        (self.peek(cap) << (32 - cap)).leading_ones().min(cap)
    }
}

pub(super) struct BitWriter {
    bytes: Vec<u8>,
    bits: usize,
}

impl BitWriter {
    pub fn new() -> Self {
        Self {
            bytes: Vec::new(),
            bits: 0,
        }
    }

    pub fn position(&self) -> usize {
        self.bits
    }

    pub fn truncate(&mut self, bits: usize) {
        self.bits = bits;
        self.bytes.truncate(bits.div_ceil(8));
        if !bits.is_multiple_of(8) {
            let last = self.bytes.len() - 1;
            self.bytes[last] &= 0xFF << (8 - bits % 8);
        }
    }

    pub fn write(&mut self, value: u32, count: u32) {
        for shift in (0..count).rev() {
            if self.bits.is_multiple_of(8) {
                self.bytes.push(0);
            }
            let last = self.bytes.len() - 1;
            self.bytes[last] |= (((value >> shift) & 1) as u8) << (7 - self.bits % 8);
            self.bits += 1;
        }
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }
}
