// Copyright (c) 2011 Apple Inc. All rights reserved.
// Licensed under the Apache License, Version 2.0 (public/licenses/ALAC-Apache-2.0.txt).
// Modified by the Iqleb authors: ported from Apple's ALAC reference encoder to Rust.

pub(super) struct Layout {
    pub offset: usize,
    pub stride: usize,
    pub samples: usize,
    pub bytes_shifted: u32,
}

pub(super) fn mix_pair(
    input: &[i32],
    layout: &Layout,
    u: &mut [i32],
    v: &mut [i32],
    shift_uv: &mut [u16],
    mix_bits: u32,
    mix_res: i32,
) {
    let shift = layout.bytes_shifted * 8;
    let mask = (1_i32 << shift) - 1;
    let m2 = (1 << mix_bits) - mix_res;
    for j in 0..layout.samples {
        let at = layout.offset + j * layout.stride;
        let (mut l, mut r) = (input[at], input[at + 1]);
        if layout.bytes_shifted != 0 {
            shift_uv[2 * j] = (l & mask) as u16;
            shift_uv[2 * j + 1] = (r & mask) as u16;
            l >>= shift;
            r >>= shift;
        }
        if mix_res != 0 {
            u[j] = (mix_res * l + m2 * r) >> mix_bits;
            v[j] = l - r;
        } else {
            u[j] = l;
            v[j] = r;
        }
    }
}

pub(super) fn split_mono(input: &[i32], layout: &Layout, u: &mut [i32], shift_u: &mut [u16]) {
    let shift = layout.bytes_shifted * 8;
    let mask = (1_i32 << shift) - 1;
    for j in 0..layout.samples {
        let value = input[layout.offset + j * layout.stride];
        shift_u[j] = (value & mask) as u16;
        u[j] = value >> shift;
    }
}
