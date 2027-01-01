// Copyright (c) 2011 Apple Inc. All rights reserved.
// Licensed under the Apache License, Version 2.0 (public/licenses/ALAC-Apache-2.0.txt).
// Modified by the Iqleb authors: ported from Apple's ALAC reference decoder and encoder to Rust.

mod bits;
mod config;
mod decode;
mod encode;
mod golomb;
mod matrix;
mod pack;
mod predictor;

pub(super) use config::AlacConfig;
pub(super) use decode::{AlacFrames, OUTPUT_ORDER};
pub use encode::{AlacEncoder, AlacStreamConfig, ALAC_BIT_DEPTHS, FRAME_FRAMES, MAX_ALAC_CHANNELS};
pub(super) use pack::{alac_layout, format_of, pack_samples};
