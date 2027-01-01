const MAX_PREFIX: u32 = 9;

struct Bits<'a> {
    data: &'a [u8],
    at: usize,
}

impl Bits<'_> {
    fn bit(&mut self) -> u32 {
        let byte = self.data.get(self.at / 8).copied().unwrap_or(0);
        let bit = (byte >> (7 - self.at % 8)) & 1;
        self.at += 1;
        u32::from(bit)
    }

    fn read(&mut self, count: u32) -> u32 {
        (0..count).fold(0, |value, _| (value << 1) | self.bit())
    }

    fn peek(&mut self, count: u32) -> u32 {
        let saved = self.at;
        let value = self.read(count);
        self.at = saved;
        value
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cookie {
    pub frame_length: u32,
    pub bit_depth: u32,
    pub channels: usize,
    pub max_frame_bytes: u32,
    pub average_bit_rate: u32,
    pub sample_rate: u32,
    pub pb: u32,
    pub mb: u32,
    pub kb: u32,
    pub max_run: u32,
}

impl Cookie {
    pub fn parse(bytes: &[u8]) -> Self {
        let be32 = |at: usize| u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap());
        Self {
            frame_length: be32(0),
            bit_depth: u32::from(bytes[5]),
            pb: u32::from(bytes[6]),
            mb: u32::from(bytes[7]),
            kb: u32::from(bytes[8]),
            channels: usize::from(bytes[9]),
            max_run: u32::from(u16::from_be_bytes([bytes[10], bytes[11]])),
            max_frame_bytes: be32(12),
            average_bit_rate: be32(16),
            sample_rate: be32(20),
        }
    }
}

fn sext(value: i32, bits: u32) -> i32 {
    (value << (32 - bits)) >> (32 - bits)
}

fn sign(value: i32) -> i32 {
    value.signum()
}

fn lead(value: u32) -> u32 {
    value.leading_zeros()
}

fn prefix(bits: &mut Bits) -> u32 {
    let mut count = 0;
    while count < MAX_PREFIX && bits.peek(1) == 1 {
        bits.bit();
        count += 1;
    }
    count
}

fn get_sample(bits: &mut Bits, m: u32, k: u32, max_bits: u32) -> u32 {
    let pre = prefix(bits);
    if pre >= MAX_PREFIX {
        return bits.read(max_bits);
    }
    bits.bit();
    if k == 1 {
        return pre;
    }
    let v = bits.peek(k);
    if v >= 2 {
        bits.read(k);
        pre * m + v - 1
    } else {
        bits.read(k - 1);
        pre * m
    }
}

fn get_run(bits: &mut Bits, m: u32, k: u32) -> u32 {
    let pre = prefix(bits);
    if pre >= MAX_PREFIX {
        return bits.read(16);
    }
    bits.bit();
    let v = bits.read(k);
    if v < 2 {
        bits.at -= 1;
        pre * m
    } else {
        pre * m + v - 1
    }
}

fn dyn_decomp(
    bits: &mut Bits,
    cookie: &Cookie,
    pb: i64,
    samples: usize,
    max_bits: u32,
) -> Vec<i32> {
    let mut out = Vec::with_capacity(samples);
    let wb = (1_u32 << cookie.kb) - 1;
    let mut mb = i64::from(cookie.mb);
    let mut zmode = 0_i64;
    while out.len() < samples {
        let m0 = (mb >> 9) as u32;
        let k = (31 - lead(m0 + 3)).min(cookie.kb);
        let m = (1_u32 << k) - 1;
        let n = i64::from(get_sample(bits, m, k, max_bits));
        let decoded = n + zmode;
        let multiplier = if decoded & 1 == 1 { -1 } else { 1 };
        out.push((((decoded + 1) >> 1) * multiplier) as i32);
        mb = pb * (n + zmode) + mb - ((pb * mb) >> 9);
        if n > 0xFFFF {
            mb = 0xFFFF;
        }
        zmode = 0;
        if (mb << 2) < 512 && out.len() < samples {
            zmode = 1;
            let mb32 = mb as u32;
            let k = lead(mb32) + ((mb32 + 16) >> 6) - 24;
            let mz = ((1_u32 << k) - 1) & wb;
            let run = get_run(bits, mz, k) as usize;
            assert!(out.len() + run <= samples, "zero run overflows the frame");
            out.resize(out.len() + run, 0);
            if run >= 65_535 {
                zmode = 0;
            }
            mb = 0;
        }
    }
    out
}

fn unpc(pc: &[i32], coefs: &mut [i16], active: usize, chan_bits: u32, den_shift: u32) -> Vec<i32> {
    let denhalf = 1_i32 << (den_shift - 1);
    let mut out = vec![0_i32; pc.len()];
    out[0] = pc[0];
    for j in 1..=active.min(pc.len() - 1) {
        out[j] = sext(pc[j].wrapping_add(out[j - 1]), chan_bits);
    }
    let lim = active + 1;
    for j in lim..pc.len() {
        let top = out[j - lim];
        let mut sum = 0_i32;
        for k in 0..active {
            sum = sum
                .wrapping_sub(i32::from(coefs[k]).wrapping_mul(top.wrapping_sub(out[j - 1 - k])));
        }
        let predicted = sum.wrapping_add(denhalf) >> den_shift;
        let del = pc[j];
        out[j] = sext(del.wrapping_add(top).wrapping_add(predicted), chan_bits);
        let sg = sign(del);
        if sg == 0 {
            continue;
        }
        let mut remaining = del;
        for k in (0..active).rev() {
            let dd = top.wrapping_sub(out[j - 1 - k]);
            let sgn = sign(dd);
            coefs[k] = coefs[k].wrapping_sub((sgn * sg) as i16);
            remaining -= (active - k) as i32 * ((sg * sgn * dd) >> den_shift);
            if remaining * sg <= 0 {
                break;
            }
        }
    }
    out
}

struct Params {
    mode: u32,
    den_shift: u32,
    pb_factor: i64,
    coefs: Vec<i16>,
}

fn read_params(bits: &mut Bits) -> Params {
    let first = bits.read(8);
    let second = bits.read(8);
    let active = (second & 0x1F) as usize;
    Params {
        mode: first >> 4,
        den_shift: first & 0xF,
        pb_factor: i64::from(second >> 5),
        coefs: (0..active).map(|_| bits.read(16) as u16 as i16).collect(),
    }
}

fn run_channel(
    bits: &mut Bits,
    cookie: &Cookie,
    params: &mut Params,
    samples: usize,
    chan_bits: u32,
) -> Vec<i32> {
    assert_eq!(params.mode, 0);
    let pb = i64::from(cookie.pb) * params.pb_factor / 4;
    let pc = dyn_decomp(bits, cookie, pb, samples, chan_bits);
    let active = params.coefs.len();
    unpc(&pc, &mut params.coefs, active, chan_bits, params.den_shift)
}

fn element(bits: &mut Bits, cookie: &Cookie, pair: bool, frames: usize) -> Vec<Vec<i32>> {
    bits.read(4);
    assert_eq!(bits.read(12), 0, "reserved header bits");
    let header = bits.read(4);
    let partial = header >> 3 == 1;
    let shifted = (header >> 1) & 3;
    let escape = header & 1 == 1;
    let samples = if partial {
        bits.read(32) as usize
    } else {
        frames
    };
    let depth = cookie.bit_depth;
    let shift = shifted * 8;
    let channels = if pair { 2 } else { 1 };
    if escape {
        let mut out = vec![Vec::with_capacity(samples); channels];
        for _ in 0..samples {
            for channel in out.iter_mut() {
                channel.push(sext(bits.read(depth) as i32, depth));
            }
        }
        return out;
    }
    let chan_bits = depth - shift + u32::from(pair);
    let mix_bits = bits.read(8);
    let mix_res = bits.read(8) as u8 as i8 as i32;
    let mut u_params = read_params(bits);
    let mut v_params = pair.then(|| read_params(bits));
    let shift_at = bits.at;
    bits.at += (shift as usize) * channels * samples;
    let u = run_channel(bits, cookie, &mut u_params, samples, chan_bits);
    let v = v_params
        .as_mut()
        .map(|params| run_channel(bits, cookie, params, samples, chan_bits));
    let after = bits.at;
    bits.at = shift_at;
    let mut shift_bits = Vec::new();
    if shift != 0 {
        for _ in 0..samples * channels {
            shift_bits.push(bits.read(shift) as i32);
        }
    }
    bits.at = after;
    let join = |value: i32, index: usize| {
        if shift == 0 {
            value
        } else {
            value.wrapping_shl(shift) | shift_bits[index]
        }
    };
    match v {
        Some(v) => {
            let (mut left, mut right) = (Vec::new(), Vec::new());
            for j in 0..samples {
                let (l, r) = if mix_res != 0 {
                    let l = u[j] + v[j] - ((mix_res * v[j]) >> mix_bits);
                    (l, l - v[j])
                } else {
                    (u[j], v[j])
                };
                left.push(join(l, 2 * j));
                right.push(join(r, 2 * j + 1));
            }
            vec![left, right]
        }
        None => vec![(0..samples).map(|j| join(u[j], j)).collect()],
    }
}

pub fn decode_packets(cookie: &[u8], packets: &[Vec<u8>]) -> Vec<i32> {
    let cookie = Cookie::parse(cookie);
    let mut out = Vec::new();
    for packet in packets {
        let mut bits = Bits {
            data: packet,
            at: 0,
        };
        let mut channels: Vec<Vec<i32>> = Vec::new();
        loop {
            match bits.read(3) {
                0 | 3 => channels.extend(element(
                    &mut bits,
                    &cookie,
                    false,
                    cookie.frame_length as usize,
                )),
                1 => channels.extend(element(
                    &mut bits,
                    &cookie,
                    true,
                    cookie.frame_length as usize,
                )),
                7 => break,
                tag => panic!("unexpected element tag {tag}"),
            }
        }
        assert_eq!(channels.len(), cookie.channels);
        for frame in 0..channels[0].len() {
            for channel in &channels {
                out.push(channel[frame]);
            }
        }
        let used = bits.at.div_ceil(8);
        assert_eq!(used, packet.len(), "packet carries trailing bytes");
    }
    out
}
