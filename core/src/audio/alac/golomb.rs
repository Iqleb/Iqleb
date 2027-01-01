// Copyright (c) 2011 Apple Inc. All rights reserved.
// Licensed under the Apache License, Version 2.0 (public/licenses/ALAC-Apache-2.0.txt).
// Modified by the Iqleb authors: ported from Apple's ALAC reference encoder to Rust.

use super::bits::BitWriter;

const QBSHIFT: u32 = 9;
const QB: u32 = 1 << QBSHIFT;
const MMULSHIFT: u32 = 2;
const MDENSHIFT: u32 = QBSHIFT - MMULSHIFT - 1;
const MOFF: u32 = 1 << (MDENSHIFT - 2);
const BITOFF: u32 = 24;
const MAX_PREFIX: u32 = 9;
const MAX_DATATYPE_BITS: u32 = 16;
const MEAN_CLAMP: u32 = 0xFFFF;
const MAX_ZERO_RUN: u32 = 65_535;
const MAX_CODE_BITS: u32 = 25;

pub(super) const PB0: u32 = 40;
pub(super) const MB0: u32 = 10;
pub(super) const KB0: u32 = 14;
pub(super) const MAX_RUN_DEFAULT: u32 = 255;

fn lg3a(value: u32) -> u32 {
    31 - (value + 3).leading_zeros()
}

fn zero_run_code(m: u32, k: u32, n: u32) -> (u32, u32) {
    let div = n / m;
    let escape = (
        MAX_PREFIX + MAX_DATATYPE_BITS,
        (((1 << MAX_PREFIX) - 1) << MAX_DATATYPE_BITS) + n,
    );
    if div >= MAX_PREFIX {
        return escape;
    }
    let modulo = n % m;
    let de = u32::from(modulo == 0);
    let bits = div + k + 1 - de;
    if bits > MAX_PREFIX + MAX_DATATYPE_BITS {
        return escape;
    }
    (bits, (((1 << div) - 1) << (bits - div)) + modulo + 1 - de)
}

pub(super) fn dyn_comp(pc: &[i32], samples: usize, bit_size: u32, out: &mut BitWriter) -> u32 {
    let start = out.position();
    let mut mb = MB0;
    let mut zmode = 0;
    let mut position = 0;
    while position < samples {
        let mut k = lg3a(mb >> QBSHIFT).min(KB0);
        let m = (1 << k) - 1;
        let del = pc[position];
        position += 1;
        let n = ((del.wrapping_abs() << 1) - ((del >> 31) & 1)).wrapping_sub(zmode) as u32;
        let div = n / m;
        let modulo = n - m * div;
        let de = u32::from(modulo == 0);
        let bits = div + k + 1 - de;
        if div < MAX_PREFIX && bits <= MAX_CODE_BITS {
            out.write((((1 << div) - 1) << (bits - div)) + modulo + 1 - de, bits);
        } else {
            out.write((1 << MAX_PREFIX) - 1, MAX_PREFIX);
            out.write(n, bit_size);
        }
        mb = PB0
            .wrapping_mul(n.wrapping_add(zmode as u32))
            .wrapping_add(mb)
            .wrapping_sub(PB0.wrapping_mul(mb) >> QBSHIFT);
        if n > MEAN_CLAMP {
            mb = MEAN_CLAMP;
        }
        zmode = 0;
        if (mb << MMULSHIFT) < QB && position < samples {
            zmode = 1;
            let mut zeros = 0;
            while position < samples && pc[position] == 0 {
                position += 1;
                zeros += 1;
                if zeros >= MAX_ZERO_RUN {
                    zmode = 0;
                    break;
                }
            }
            k = mb.leading_zeros() + ((mb + MOFF) >> MDENSHIFT) - BITOFF;
            let mz = ((1 << k) - 1) & ((1 << KB0) - 1);
            let (bits, value) = zero_run_code(mz, k, zeros);
            out.write(value, bits);
            mb = 0;
        }
    }
    (out.position() - start) as u32
}
