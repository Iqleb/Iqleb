// Copyright (c) 2011 Apple Inc. All rights reserved.
// Licensed under the Apache License, Version 2.0 (public/licenses/ALAC-Apache-2.0.txt).
// Modified by the Iqleb authors: ported from Apple's ALAC reference encoder to Rust.

use super::super::bytes::unsupported;
use super::super::error::CodecError;
use super::bits::BitWriter;
use super::golomb::{dyn_comp, KB0, MAX_RUN_DEFAULT, MB0, PB0};
use super::matrix::{mix_pair, split_mono, Layout};
use super::predictor::{init_coefs, pc_block, Coefs, DENSHIFT, MAX_COEFS};

pub const FRAME_FRAMES: usize = 4096;
pub const MAX_ALAC_CHANNELS: u16 = 8;
pub const ALAC_BIT_DEPTHS: [u8; 4] = [16, 20, 24, 32];

const ID_SCE: u32 = 0;
const ID_CPE: u32 = 1;
const ID_END: u32 = 7;
const MIX_BITS: u32 = 2;
const MAX_RES: i32 = 4;
const PB_FACTOR: u32 = 4;
const SEARCH_START: u32 = 1 << 31;
const CHANNEL_MAPS: [u32; 8] = [
    ID_SCE,
    ID_CPE,
    (ID_CPE << 3) | ID_SCE,
    (ID_SCE << 9) | (ID_CPE << 3) | ID_SCE,
    (ID_CPE << 9) | (ID_CPE << 3) | ID_SCE,
    (ID_SCE << 15) | (ID_CPE << 9) | (ID_CPE << 3) | ID_SCE,
    (ID_SCE << 18) | (ID_SCE << 15) | (ID_CPE << 9) | (ID_CPE << 3) | ID_SCE,
    (ID_SCE << 21) | (ID_CPE << 15) | (ID_CPE << 9) | (ID_CPE << 3) | ID_SCE,
];
const CHANNEL_LAYOUT_TAGS: [u32; 8] = [
    (100 << 16) | 1,
    (101 << 16) | 2,
    (113 << 16) | 3,
    (116 << 16) | 4,
    (120 << 16) | 5,
    (124 << 16) | 6,
    (142 << 16) | 7,
    (127 << 16) | 8,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlacStreamConfig {
    pub sample_rate: u32,
    pub channels: u16,
    pub bit_depth: u8,
}

type SearchCoefs = [Coefs; MAX_COEFS];

pub struct AlacEncoder {
    config: AlacStreamConfig,
    mix_u: Vec<i32>,
    mix_v: Vec<i32>,
    pred_u: Vec<i32>,
    pred_v: Vec<i32>,
    shift_uv: Vec<u16>,
    coefs_u: [SearchCoefs; MAX_ALAC_CHANNELS as usize],
    coefs_v: [SearchCoefs; MAX_ALAC_CHANNELS as usize],
    last_mix_res: [i32; MAX_ALAC_CHANNELS as usize],
    total_bytes: u64,
    total_frames: u64,
    max_frame_bytes: u32,
}

fn element_header(out: &mut BitWriter, partial: bool, flags: u32, frames: usize) {
    out.write(0, 12);
    out.write((u32::from(partial) << 3) | flags, 4);
    if partial {
        out.write(frames as u32, 32);
    }
}

fn write_coefs(out: &mut BitWriter, coefs: &Coefs, active: usize) {
    out.write(DENSHIFT, 8);
    out.write((PB_FACTOR << 5) | active as u32, 8);
    for &coef in &coefs[..active] {
        out.write(u32::from(coef as u16), 16);
    }
}

impl AlacEncoder {
    pub fn new(config: AlacStreamConfig) -> Result<Self, CodecError> {
        if !(1..=MAX_ALAC_CHANNELS).contains(&config.channels) {
            return Err(unsupported(format!(
                "ALAC carries 1 to {MAX_ALAC_CHANNELS} channels, not {}",
                config.channels
            )));
        }
        if !ALAC_BIT_DEPTHS.contains(&config.bit_depth) {
            return Err(unsupported(format!(
                "ALAC carries 16, 20, 24 or 32-bit samples, not {}-bit",
                config.bit_depth
            )));
        }
        Ok(Self {
            config,
            mix_u: vec![0; FRAME_FRAMES],
            mix_v: vec![0; FRAME_FRAMES],
            pred_u: vec![0; FRAME_FRAMES],
            pred_v: vec![0; FRAME_FRAMES],
            shift_uv: vec![0; FRAME_FRAMES * 2],
            coefs_u: [[init_coefs(); MAX_COEFS]; MAX_ALAC_CHANNELS as usize],
            coefs_v: [[init_coefs(); MAX_COEFS]; MAX_ALAC_CHANNELS as usize],
            last_mix_res: [0; MAX_ALAC_CHANNELS as usize],
            total_bytes: 0,
            total_frames: 0,
            max_frame_bytes: 0,
        })
    }

    pub fn encode_packet(&mut self, samples: &[i32]) -> Result<Vec<u8>, CodecError> {
        let channels = usize::from(self.config.channels);
        let frames = samples.len() / channels;
        if !samples.len().is_multiple_of(channels) || frames == 0 || frames > FRAME_FRAMES {
            return Err(unsupported(format!(
                "an ALAC packet holds 1 to {FRAME_FRAMES} whole frames, not {} samples",
                samples.len()
            )));
        }
        let unused = 32 - u32::from(self.config.bit_depth);
        let input: Vec<i32> = samples.iter().map(|s| (s << unused) >> unused).collect();
        let mut out = BitWriter::new();
        self.encode_elements(&mut out, &input, frames);
        out.write(ID_END, 3);
        let packet = out.into_bytes();
        self.total_bytes += packet.len() as u64;
        self.total_frames += frames as u64;
        self.max_frame_bytes = self.max_frame_bytes.max(packet.len() as u32);
        Ok(packet)
    }

    fn encode_elements(&mut self, out: &mut BitWriter, input: &[i32], frames: usize) {
        let channels = usize::from(self.config.channels);
        let map = CHANNEL_MAPS[channels - 1];
        let (mut stereo_tag, mut mono_tag) = (0, 0);
        let mut index = 0;
        while index < channels {
            let tag = (map >> (index * 3)) & 0x7;
            out.write(tag, 3);
            match tag {
                ID_CPE => {
                    out.write(stereo_tag, 4);
                    self.encode_stereo(out, input, index, frames);
                    stereo_tag += 1;
                    index += 2;
                }
                _ => {
                    out.write(mono_tag, 4);
                    self.encode_mono(out, input, index, frames);
                    mono_tag += 1;
                    index += 1;
                }
            }
        }
    }

    fn bytes_shifted(&self) -> u32 {
        match self.config.bit_depth {
            32 => 2,
            24 => 1,
            _ => 0,
        }
    }

    fn encode_stereo(&mut self, out: &mut BitWriter, input: &[i32], index: usize, frames: usize) {
        let depth = u32::from(self.config.bit_depth);
        let stride = usize::from(self.config.channels);
        let bytes_shifted = self.bytes_shifted();
        let chan_bits = depth - bytes_shifted * 8 + 1;
        let partial = frames != FRAME_FRAMES;
        let start = out.position();
        let layout = |samples| Layout {
            offset: index,
            stride,
            samples,
            bytes_shifted,
        };
        let (mut num_u, mut num_v) = (8, 8);
        let mut min_bits1 = SEARCH_START;
        let mut best_res = self.last_mix_res[index];
        for mix_res in 0..=MAX_RES {
            mix_pair(
                input,
                &layout(frames / 8),
                &mut self.mix_u,
                &mut self.mix_v,
                &mut self.shift_uv,
                MIX_BITS,
                mix_res,
            );
            let mut work = BitWriter::new();
            let coefs_u = &mut self.coefs_u[index][num_u - 1];
            pc_block(
                &self.mix_u,
                &mut self.pred_u,
                frames / 8,
                coefs_u,
                num_u,
                chan_bits,
            );
            let coefs_v = &mut self.coefs_v[index][num_v - 1];
            pc_block(
                &self.mix_v,
                &mut self.pred_v,
                frames / 8,
                coefs_v,
                num_v,
                chan_bits,
            );
            let bits1 = dyn_comp(&self.pred_u, frames / 8, chan_bits, &mut work);
            let bits2 = dyn_comp(&self.pred_v, frames / 8, chan_bits, &mut work);
            if bits1 + bits2 < min_bits1 {
                min_bits1 = bits1 + bits2;
                best_res = mix_res;
            }
        }
        self.last_mix_res[index] = best_res;
        let mix_res = best_res;
        mix_pair(
            input,
            &layout(frames),
            &mut self.mix_u,
            &mut self.mix_v,
            &mut self.shift_uv,
            MIX_BITS,
            mix_res,
        );
        num_u = 4;
        num_v = 4;
        let (mut min_bits1, mut min_bits2) = (SEARCH_START, SEARCH_START);
        for num_uv in [4_usize, 8] {
            let filter_bits = 16 * num_uv as u32;
            let mut work = BitWriter::new();
            for _ in 0..8 {
                let coefs_u = &mut self.coefs_u[index][num_uv - 1];
                pc_block(
                    &self.mix_u,
                    &mut self.pred_u,
                    frames / 32,
                    coefs_u,
                    num_uv,
                    chan_bits,
                );
                let coefs_v = &mut self.coefs_v[index][num_uv - 1];
                pc_block(
                    &self.mix_v,
                    &mut self.pred_v,
                    frames / 32,
                    coefs_v,
                    num_uv,
                    chan_bits,
                );
            }
            let cost_u = dyn_comp(&self.pred_u, frames / 8, chan_bits, &mut work) * 8 + filter_bits;
            if cost_u < min_bits1 {
                min_bits1 = cost_u;
                num_u = num_uv;
            }
            let cost_v = dyn_comp(&self.pred_v, frames / 8, chan_bits, &mut work) * 8 + filter_bits;
            if cost_v < min_bits2 {
                min_bits2 = cost_v;
                num_v = num_uv;
            }
        }
        let side = if partial { 32 } else { 0 };
        let mut min_bits = min_bits1 + min_bits2 + 64 + side;
        if bytes_shifted != 0 {
            min_bits += frames as u32 * bytes_shifted * 8 * 2;
        }
        let escape_bits = frames as u32 * depth * 2 + side + 16;
        if min_bits < escape_bits {
            element_header(out, partial, bytes_shifted << 1, frames);
            out.write(MIX_BITS, 8);
            out.write(mix_res as u32, 8);
            write_coefs(out, &self.coefs_u[index][num_u - 1], num_u);
            write_coefs(out, &self.coefs_v[index][num_v - 1], num_v);
            if bytes_shifted != 0 {
                let bit_shift = bytes_shifted * 8;
                for pair in self.shift_uv[..frames * 2].as_chunks::<2>().0 {
                    out.write(
                        (u32::from(pair[0]) << bit_shift) | u32::from(pair[1]),
                        bit_shift * 2,
                    );
                }
            }
            let coefs_u = &mut self.coefs_u[index][num_u - 1];
            pc_block(
                &self.mix_u,
                &mut self.pred_u,
                frames,
                coefs_u,
                num_u,
                chan_bits,
            );
            dyn_comp(&self.pred_u, frames, chan_bits, out);
            let coefs_v = &mut self.coefs_v[index][num_v - 1];
            pc_block(
                &self.mix_v,
                &mut self.pred_v,
                frames,
                coefs_v,
                num_v,
                chan_bits,
            );
            dyn_comp(&self.pred_v, frames, chan_bits, out);
            if (out.position() - start) as u32 >= escape_bits {
                out.truncate(start);
            } else {
                return;
            }
        }
        element_header(out, partial, 1, frames);
        for frame in 0..frames {
            let at = index + frame * stride;
            out.write(input[at] as u32, depth);
            out.write(input[at + 1] as u32, depth);
        }
    }

    fn encode_mono(&mut self, out: &mut BitWriter, input: &[i32], index: usize, frames: usize) {
        let depth = u32::from(self.config.bit_depth);
        let stride = usize::from(self.config.channels);
        let bytes_shifted = self.bytes_shifted();
        let shift = bytes_shifted * 8;
        let chan_bits = depth - shift;
        let partial = frames != FRAME_FRAMES;
        let start = out.position();
        let layout = Layout {
            offset: index,
            stride,
            samples: frames,
            bytes_shifted,
        };
        split_mono(input, &layout, &mut self.mix_u, &mut self.shift_uv);
        let mut min_bits = SEARCH_START;
        let mut best_u = 4;
        for num_u in [4_usize, 8] {
            let mut work = BitWriter::new();
            let coefs = &mut self.coefs_u[index][num_u - 1];
            for _ in 0..7 {
                pc_block(
                    &self.mix_u,
                    &mut self.pred_u,
                    frames / 32,
                    coefs,
                    num_u,
                    chan_bits,
                );
            }
            pc_block(
                &self.mix_u,
                &mut self.pred_u,
                frames / 8,
                coefs,
                num_u,
                chan_bits,
            );
            let bits = dyn_comp(&self.pred_u, frames / 8, chan_bits, &mut work);
            let total = 8 * bits + 16 * (num_u as u32);
            if total < min_bits {
                best_u = num_u;
                min_bits = total;
            }
        }
        let side = if partial { 32 } else { 0 };
        min_bits += 32 + side;
        if bytes_shifted != 0 {
            min_bits += frames as u32 * shift;
        }
        let escape_bits = frames as u32 * depth + side + 16;
        if min_bits < escape_bits {
            element_header(out, partial, bytes_shifted << 1, frames);
            out.write(0, 16);
            write_coefs(out, &self.coefs_u[index][best_u - 1], best_u);
            if bytes_shifted != 0 {
                for &value in &self.shift_uv[..frames] {
                    out.write(u32::from(value), shift);
                }
            }
            let coefs = &mut self.coefs_u[index][best_u - 1];
            pc_block(
                &self.mix_u,
                &mut self.pred_u,
                frames,
                coefs,
                best_u,
                chan_bits,
            );
            dyn_comp(&self.pred_u, frames, chan_bits, out);
            if (out.position() - start) as u32 >= escape_bits {
                out.truncate(start);
            } else {
                return;
            }
        }
        element_header(out, partial, 1, frames);
        for frame in 0..frames {
            out.write(input[index + frame * stride] as u32, depth);
        }
    }

    pub fn cookie(&self) -> Vec<u8> {
        let config = self.config;
        let mut cookie = Vec::with_capacity(48);
        cookie.extend(&(FRAME_FRAMES as u32).to_be_bytes());
        cookie.extend([
            0,
            config.bit_depth,
            PB0 as u8,
            MB0 as u8,
            KB0 as u8,
            config.channels as u8,
        ]);
        cookie.extend(&(MAX_RUN_DEFAULT as u16).to_be_bytes());
        cookie.extend(&self.max_frame_bytes.to_be_bytes());
        let seconds = self.total_frames as f64 / f64::from(config.sample_rate);
        let average = if seconds > 0.0 {
            (self.total_bytes as f64 * 8.0 / seconds) as u32
        } else {
            0
        };
        cookie.extend(&average.to_be_bytes());
        cookie.extend(&config.sample_rate.to_be_bytes());
        if config.channels > 2 {
            cookie.extend([0, 0, 0, 24, b'c', b'h', b'a', b'n', 0, 0, 0, 0]);
            cookie.extend(&CHANNEL_LAYOUT_TAGS[usize::from(config.channels) - 1].to_be_bytes());
            cookie.extend([0; 8]);
        }
        cookie
    }
}
