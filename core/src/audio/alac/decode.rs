// Copyright (c) 2011 Apple Inc. All rights reserved.
// Licensed under the Apache License, Version 2.0 (public/licenses/ALAC-Apache-2.0.txt).
// Modified by the Iqleb authors: ported from Apple's ALAC reference decoder to Rust.

use super::super::bytes::damaged;
use super::super::error::CodecError;
use super::bits::Bits;
use super::config::{AlacConfig, MAX_FRAME_LENGTH};
use super::predictor::{first_order, predict, residuals, Rice};

const SCE: u32 = 0;
const CPE: u32 = 1;
const LFE: u32 = 3;
const DSE: u32 = 4;
const FIL: u32 = 6;
const END: u32 = 7;
const FRAME_CAP: usize = MAX_FRAME_LENGTH as usize;
const SAMPLE_CAP: usize = FRAME_CAP * 8;
const MAX_ORDER: usize = 31;

pub(in super::super) const OUTPUT_ORDER: [&[usize]; 8] = [
    &[0],
    &[0, 1],
    &[2, 0, 1],
    &[2, 0, 1, 3],
    &[2, 0, 1, 3, 4],
    &[2, 0, 1, 4, 5, 3],
    &[2, 0, 1, 4, 5, 6, 3],
    &[2, 6, 7, 0, 1, 4, 5, 3],
];

struct Header {
    frames: usize,
    shift: u32,
    escape: bool,
}

pub(in super::super) struct AlacFrames {
    config: AlacConfig,
    residual: Vec<i32>,
    mix: [Vec<i32>; 2],
    shifts: Vec<u16>,
    samples: Vec<i32>,
    frames: usize,
}

impl AlacFrames {
    pub fn new(config: AlacConfig) -> Self {
        let length = config.frame_length as usize;
        Self {
            config,
            residual: vec![0; length.min(FRAME_CAP)],
            mix: [
                vec![0; length.min(FRAME_CAP)],
                vec![0; length.min(FRAME_CAP)],
            ],
            shifts: vec![0; (length * 2).min(FRAME_CAP * 2)],
            samples: vec![0; (length * usize::from(config.channels)).min(SAMPLE_CAP)],
            frames: 0,
        }
    }

    pub fn working_set_bytes(&self) -> usize {
        (self.residual.len() * 3 + self.samples.len()) * size_of::<i32>()
            + self.shifts.len() * size_of::<u16>()
    }

    pub fn samples(&self) -> &[i32] {
        &self.samples[..self.frames * usize::from(self.config.channels)]
    }

    pub fn decode(&mut self, packet: &[u8]) -> Result<usize, CodecError> {
        let channels = usize::from(self.config.channels);
        let mut bits = Bits::new(packet);
        let mut channel = 0;
        let mut frames = None;
        while channel < channels {
            if bits.position() >= bits.len() {
                return Err(damaged("an ALAC packet ends before all its channels"));
            }
            match bits.read(3) {
                SCE | LFE => {
                    let count = self.element(&mut bits, false)?;
                    self.store(channel, 1, count, *frames.get_or_insert(count))?;
                    channel += 1;
                }
                CPE if channel + 2 <= channels => {
                    let count = self.element(&mut bits, true)?;
                    self.store(channel, 2, count, *frames.get_or_insert(count))?;
                    channel += 2;
                }
                DSE => {
                    bits.skip(4);
                    let aligned = bits.read(1) == 1;
                    let mut count = bits.read(8);
                    if count == 255 {
                        count += bits.read(8);
                    }
                    if aligned {
                        bits.align();
                    }
                    bits.skip(count as usize * 8);
                }
                FIL => {
                    let mut count = bits.read(4);
                    if count == 15 {
                        count = count + bits.read(8) - 1;
                    }
                    bits.skip(count as usize * 8);
                }
                END => return Err(damaged("an ALAC packet ends before all its channels")),
                tag => {
                    return Err(damaged(format!(
                        "an ALAC packet holds element {tag}, which ALAC does not use here"
                    )))
                }
            }
            if bits.overrun() {
                return Err(damaged("an ALAC packet is shorter than its elements"));
            }
        }
        self.frames = frames.unwrap_or(0);
        Ok(self.frames)
    }

    fn header(&self, bits: &mut Bits<'_>) -> Result<Header, CodecError> {
        bits.skip(4);
        if bits.read(12) != 0 {
            return Err(damaged("an ALAC element header has reserved bits set"));
        }
        let flags = bits.read(4);
        let shift = (flags >> 1) & 3;
        if shift == 3 {
            return Err(damaged("an ALAC element shifts by an impossible amount"));
        }
        let mut frames = self.config.frame_length;
        if flags & 8 != 0 {
            frames = bits.read(32);
            if frames > self.config.frame_length {
                return Err(damaged(format!(
                    "an ALAC packet holds {frames} samples, more than the {} it declares",
                    self.config.frame_length
                )));
            }
        }
        Ok(Header {
            frames: frames as usize,
            shift: shift * 8,
            escape: flags & 1 == 1,
        })
    }

    fn element(&mut self, bits: &mut Bits<'_>, pair: bool) -> Result<usize, CodecError> {
        let header = self.header(bits)?;
        let depth = u32::from(self.config.bit_depth);
        let streams = if pair { 2 } else { 1 };
        let frames = header.frames;
        if header.escape {
            let width = if pair { depth } else { depth - header.shift };
            if width == 0 {
                return Err(damaged("an ALAC element holds no sample bits"));
            }
            for index in 0..frames {
                for channel in self.mix.iter_mut().take(streams) {
                    channel[index] = bits.signed(width);
                }
            }
            self.mix_down(frames, streams, 0, 0, 0);
            return Ok(frames);
        }
        let width = depth - header.shift + u32::from(pair);
        if width == 0 || width > 32 {
            return Err(damaged("an ALAC element holds an impossible sample width"));
        }
        let mix_bits = bits.read(8);
        let mix_res = bits.read(8) as u8 as i8 as i32;
        let mut predictors = Vec::with_capacity(2);
        for _ in 0..streams {
            let mode = bits.read(4);
            let den_shift = bits.read(4);
            let pb_factor = bits.read(3);
            let order = bits.read(5) as usize;
            let coefs: Vec<i16> = (0..order.min(MAX_ORDER))
                .map(|_| bits.read(16) as u16 as i16)
                .collect();
            predictors.push((mode, den_shift, pb_factor, coefs));
        }
        let shift_at = bits.position();
        bits.skip(header.shift as usize * streams * frames);
        for (stream, (mode, den_shift, pb_factor, mut coefs)) in predictors.into_iter().enumerate()
        {
            let rice = Rice {
                mb: u32::from(self.config.mb),
                pb: u32::from(self.config.pb) * pb_factor / 4,
                kb: u32::from(self.config.kb),
            };
            let residual = &mut self.residual[..frames];
            residuals(bits, &rice, residual, width)?;
            if mode != 0 {
                first_order(residual, width);
            }
            predict(
                residual,
                &mut self.mix[stream][..frames],
                &mut coefs,
                width,
                den_shift,
            );
        }
        let mut shifted = bits.at(shift_at);
        for value in &mut self.shifts[..frames * streams] {
            *value = shifted.read(header.shift) as u16;
        }
        self.mix_down(frames, streams, mix_bits, mix_res, header.shift);
        Ok(frames)
    }

    fn mix_down(&mut self, frames: usize, streams: usize, mix_bits: u32, mix_res: i32, shift: u32) {
        let [u, v] = &mut self.mix;
        for index in 0..frames {
            if streams == 2 && mix_res != 0 {
                let right = v[index];
                let left = u[index]
                    .wrapping_add(right)
                    .wrapping_sub(mix_res.wrapping_mul(right) >> mix_bits.min(31));
                u[index] = left;
                v[index] = left.wrapping_sub(right);
            }
            if shift != 0 {
                for (stream, values) in [&mut *u, &mut *v].into_iter().take(streams).enumerate() {
                    values[index] = (values[index].wrapping_shl(shift))
                        | i32::from(self.shifts[index * streams + stream]);
                }
            }
        }
    }

    fn store(
        &mut self,
        channel: usize,
        streams: usize,
        frames: usize,
        expected: usize,
    ) -> Result<(), CodecError> {
        if frames != expected {
            return Err(damaged(
                "the elements of an ALAC packet hold different sample counts",
            ));
        }
        let channels = usize::from(self.config.channels);
        let order = OUTPUT_ORDER[channels - 1];
        for (stream, values) in self.mix.iter().take(streams).enumerate() {
            let slot = order[channel + stream];
            for (index, value) in values[..frames].iter().enumerate() {
                self.samples[index * channels + slot] = *value;
            }
        }
        Ok(())
    }
}
