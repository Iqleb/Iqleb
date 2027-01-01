const MULAW_BIAS: i32 = 0x84;

pub(super) fn mulaw_decode(code: u8) -> i16 {
    let code = !code;
    let magnitude = ((i32::from(code & 0x0F) << 3) + MULAW_BIAS) << ((code & 0x70) >> 4);
    let level = magnitude - MULAW_BIAS;
    (if code & 0x80 != 0 { -level } else { level }) as i16
}

pub(super) fn mulaw_encode(sample: i16) -> u8 {
    let mut level = i32::from(sample) >> 2;
    let mask = if level < 0 {
        level = -level;
        0x7F
    } else {
        0xFF
    };
    level = level.min(8159) + 0x21;
    let segment = (32 - level.leading_zeros() as i32 - 6).max(0);
    if segment >= 8 {
        return 0x7F ^ mask;
    }
    (((segment << 4) | ((level >> (segment + 1)) & 0x0F)) as u8) ^ mask
}

pub(super) fn alaw_decode(code: u8) -> i16 {
    let code = code ^ 0x55;
    let mut level = i32::from(code & 0x0F) << 4;
    let segment = (code & 0x70) >> 4;
    level += if segment == 0 { 8 } else { 0x108 };
    if segment > 1 {
        level <<= segment - 1;
    }
    (if code & 0x80 != 0 { level } else { -level }) as i16
}

pub(super) fn alaw_encode(sample: i16) -> u8 {
    let mut level = i32::from(sample) >> 3;
    let mask = if level >= 0 {
        0xD5
    } else {
        level = -level - 1;
        0x55
    };
    let segment = (32 - level.leading_zeros() as i32 - 5).max(0);
    let shift = segment.max(1);
    (((segment << 4) | ((level >> shift) & 0x0F)) as u8) ^ mask
}
