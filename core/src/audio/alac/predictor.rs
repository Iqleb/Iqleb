// Copyright (c) 2011 Apple Inc. All rights reserved.
// Licensed under the Apache License, Version 2.0 (public/licenses/ALAC-Apache-2.0.txt).
// Modified by the Iqleb authors: ported from Apple's ALAC reference decoder and encoder to Rust.

use super::super::bytes::damaged;
use super::super::error::CodecError;
use super::bits::Bits;

const QB_SHIFT: u32 = 9;
const QB: u32 = 1 << QB_SHIFT;
const MAX_PREFIX: u32 = 9;
const RUN_ESCAPE_BITS: u32 = 16;
const MEAN_CLAMP: u32 = 0xFFFF;
const FIRST_ORDER: usize = 31;

pub(super) struct Rice {
    pub mb: u32,
    pub pb: u32,
    pub kb: u32,
}

fn sign_extend(value: i32, bits: u32) -> i32 {
    let shift = 32 - bits;
    value.wrapping_shl(shift) >> shift
}

fn golomb(bits: &mut Bits<'_>, m: u32, k: u32, escape: u32) -> u32 {
    let prefix = bits.leading_ones(MAX_PREFIX);
    if prefix >= MAX_PREFIX {
        bits.skip(MAX_PREFIX as usize);
        return bits.read(escape);
    }
    bits.skip(prefix as usize + 1);
    let value = bits.peek(k);
    if value >= 2 {
        bits.skip(k as usize);
        prefix.wrapping_mul(m).wrapping_add(value - 1)
    } else {
        bits.skip(k as usize - 1);
        prefix.wrapping_mul(m)
    }
}

pub(super) fn residuals(
    bits: &mut Bits<'_>,
    rice: &Rice,
    out: &mut [i32],
    max_bits: u32,
) -> Result<(), CodecError> {
    let wb = (1_u32 << rice.kb) - 1;
    let mut mb = rice.mb;
    let mut zmode = 0_u32;
    let mut count = 0;
    while count < out.len() {
        if bits.position() >= bits.len() {
            return Err(damaged("an ALAC packet ends inside its residuals"));
        }
        let k = (31 - ((mb >> QB_SHIFT) + 3).leading_zeros()).min(rice.kb);
        let n = golomb(bits, (1 << k) - 1, k, max_bits);
        let coded = n.wrapping_add(zmode);
        let magnitude = (coded.wrapping_add(1) >> 1) as i32;
        out[count] = if coded & 1 == 1 {
            magnitude.wrapping_neg()
        } else {
            magnitude
        };
        count += 1;
        mb = rice
            .pb
            .wrapping_mul(coded)
            .wrapping_add(mb)
            .wrapping_sub(rice.pb.wrapping_mul(mb) >> QB_SHIFT);
        if n > MEAN_CLAMP {
            mb = MEAN_CLAMP;
        }
        zmode = 0;
        if mb.wrapping_shl(2) < QB && count < out.len() {
            zmode = 1;
            let k = (i64::from(mb.leading_zeros()) - 24 + ((i64::from(mb) + 16) >> 6)).clamp(1, 31)
                as u32;
            let run = golomb(bits, ((1 << k) - 1) & wb, k, RUN_ESCAPE_BITS) as usize;
            if run > out.len() - count {
                return Err(damaged("an ALAC zero run passes the end of its packet"));
            }
            out[count..count + run].fill(0);
            count += run;
            if run >= 65_535 {
                zmode = 0;
            }
            mb = 0;
        }
    }
    if bits.overrun() {
        return Err(damaged("an ALAC packet ends inside its residuals"));
    }
    Ok(())
}

pub(super) fn first_order(samples: &mut [i32], bits: u32) {
    for index in 1..samples.len() {
        samples[index] = sign_extend(samples[index].wrapping_add(samples[index - 1]), bits);
    }
}

pub(super) fn predict(
    residual: &[i32],
    out: &mut [i32],
    coefs: &mut [i16],
    bits: u32,
    den_shift: u32,
) {
    let Some(&first) = residual.first() else {
        return;
    };
    out[0] = first;
    let order = coefs.len();
    if order == 0 {
        out.copy_from_slice(residual);
        return;
    }
    if order == FIRST_ORDER {
        out.copy_from_slice(residual);
        first_order(out, bits);
        return;
    }
    let warm = order.min(residual.len() - 1);
    for index in 1..=warm {
        out[index] = sign_extend(residual[index].wrapping_add(out[index - 1]), bits);
    }
    let half = if den_shift == 0 {
        0
    } else {
        1 << (den_shift - 1)
    };
    let span = order + 1;
    for index in span..residual.len() {
        let top = out[index - span];
        let history = &out[index - order..index];
        let sum = coefs.iter().enumerate().fold(0_i32, |sum, (k, coef)| {
            sum.wrapping_add(
                i32::from(*coef).wrapping_mul(history[order - 1 - k].wrapping_sub(top)),
            )
        });
        let mut delta = residual[index];
        let sign = delta.signum();
        let predicted = delta
            .wrapping_add(top)
            .wrapping_add(sum.wrapping_add(half) >> den_shift);
        let value = sign_extend(predicted, bits);
        for k in (0..order).rev().filter(|_| sign != 0) {
            let difference = top.wrapping_sub(history[order - 1 - k]);
            let step = difference.signum() * sign;
            coefs[k] = coefs[k].wrapping_sub(step as i16);
            let weight = (order - k) as i32;
            delta =
                delta.wrapping_sub(weight.wrapping_mul(step.wrapping_mul(difference) >> den_shift));
            if (sign > 0 && delta <= 0) || (sign < 0 && delta >= 0) {
                break;
            }
        }
        out[index] = value;
    }
}

pub(super) const DENSHIFT: u32 = 9;
pub(super) const MAX_COEFS: usize = 16;
const AINIT: i32 = 38;
const BINIT: i32 = -29;
const CINIT: i32 = -2;

pub(super) type Coefs = [i16; MAX_COEFS];

pub(super) fn init_coefs() -> Coefs {
    let den = 1 << DENSHIFT;
    let mut coefs = [0; MAX_COEFS];
    coefs[0] = ((AINIT * den) >> 4) as i16;
    coefs[1] = ((BINIT * den) >> 4) as i16;
    coefs[2] = ((CINIT * den) >> 4) as i16;
    coefs
}

pub(super) fn pc_block(
    input: &[i32],
    pc: &mut [i32],
    num: usize,
    coefs: &mut Coefs,
    active: usize,
    chan_bits: u32,
) {
    let chan_shift = 32 - chan_bits;
    let denhalf = 1 << (DENSHIFT - 1);
    pc[0] = input[0];
    for j in 1..=active {
        pc[j] = (input[j].wrapping_sub(input[j - 1]) << chan_shift) >> chan_shift;
    }
    let lim = active + 1;
    for j in lim..num {
        let top = input[j - lim];
        let mut sum = 0_i32;
        for k in 0..active {
            sum = sum
                .wrapping_sub(i32::from(coefs[k]).wrapping_mul(top.wrapping_sub(input[j - 1 - k])));
        }
        let del = (input[j]
            .wrapping_sub(top)
            .wrapping_sub(sum.wrapping_add(denhalf) >> DENSHIFT)
            << chan_shift)
            >> chan_shift;
        pc[j] = del;
        let sg = del.signum();
        if sg == 0 {
            continue;
        }
        let mut remaining = del;
        for k in (0..active).rev() {
            let dd = top.wrapping_sub(input[j - 1 - k]);
            let sgn = dd.signum();
            coefs[k] = coefs[k].wrapping_sub((sgn * sg) as i16);
            remaining = remaining.wrapping_sub((active - k) as i32 * ((sg * sgn * dd) >> DENSHIFT));
            if remaining * sg <= 0 {
                break;
            }
        }
    }
}
