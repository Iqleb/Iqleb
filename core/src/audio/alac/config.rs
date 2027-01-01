// Copyright (c) 2011 Apple Inc. All rights reserved.
// Licensed under the Apache License, Version 2.0 (public/licenses/ALAC-Apache-2.0.txt).
// Modified by the Iqleb authors: ported from Apple's ALAC reference decoder to Rust.

use super::super::bytes::{damaged, unsupported, Bytes};
use super::super::error::CodecError;

pub(in super::super) const MAX_FRAME_LENGTH: u32 = 1 << 16;
const MAX_CHANNELS: u8 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in super::super) struct AlacConfig {
    pub frame_length: u32,
    pub bit_depth: u8,
    pub pb: u8,
    pub mb: u8,
    pub kb: u8,
    pub channels: u8,
    pub avg_bit_rate: u32,
    pub sample_rate: u32,
}

impl AlacConfig {
    pub fn parse(cookie: &[u8]) -> Result<Self, CodecError> {
        let mut cookie = cookie;
        for atom in [b"frma", b"alac"] {
            if cookie.get(4..8) == Some(atom.as_slice()) {
                cookie = cookie.get(12..).unwrap_or_default();
            }
        }
        let mut fields = Bytes::new(cookie);
        let frame_length = fields.u32_be()?;
        let [version, bit_depth, pb, mb, kb, channels] = fields.array()?;
        fields.u16_be()?;
        fields.u32_be()?;
        let avg_bit_rate = fields.u32_be()?;
        let sample_rate = fields.u32_be()?;
        if version != 0 {
            return Err(unsupported(format!("ALAC version {version}")));
        }
        if !matches!(bit_depth, 16 | 20 | 24 | 32) {
            return Err(unsupported(format!("{bit_depth}-bit ALAC")));
        }
        if channels == 0 || channels > MAX_CHANNELS {
            return Err(damaged(format!(
                "the ALAC configuration declares {channels} channels; ALAC holds 1 to 8"
            )));
        }
        if frame_length == 0 || frame_length > MAX_FRAME_LENGTH {
            return Err(damaged(format!(
                "the ALAC configuration declares {frame_length} samples per packet"
            )));
        }
        if kb == 0 || kb > 31 {
            return Err(damaged(
                "the ALAC configuration holds an impossible rice limit",
            ));
        }
        Ok(Self {
            frame_length,
            bit_depth,
            pb,
            mb,
            kb,
            channels,
            avg_bit_rate,
            sample_rate,
        })
    }
}
