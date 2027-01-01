use std::borrow::Cow;
use std::cell::OnceCell;
use std::f64::consts::PI;
use std::io::SeekFrom;

use super::super::bytes::{damaged, unsupported};
use super::super::error::CodecError;
use super::super::md5::Md5;
use super::super::metadata::{AudioTags, TagContainer};
use super::super::options::{EncoderCaps, Quality, QualitySupport, SampleRates};
use super::super::pcm::{ChannelLayout, PcmChunk, PcmSpec, SampleFormat, CHUNK_SAMPLES};
use super::super::pipeline::{OutputSink, PcmEncoder};
use super::super::stream::CodecInfo;
use super::bits::{crc16, crc8, BitWriter};
use super::{CHANNEL_MASK_KEY, FIXED};

pub const MAX_FLAC_RATE: u32 = 655_350;
const VENDOR: &str = "Iqleb";
const MAX_BLOCK_BYTES: usize = 0xFF_FFFF;
const MAX_PARAMETER: u32 = 30;
const MAX_PARTITION_ORDER: u32 = 15;
const MAX_LPC_ORDER: usize = 12;
const LPC_BLOCK: usize = 4096;
const MAX_LPC_TAPER: usize = LPC_BLOCK / 4;
const MAX_ENCODE_BLOCK: usize = 65_535;
const MAX_ENCODE_CHANNELS: usize = 8;
const LPC_ORDERS: [usize; 9] = [0, 0, 0, 6, 8, 8, 8, 12, 12];
const PARTITION_ORDERS: [u32; 9] = [3, 3, 4, 4, 5, 5, 6, 6, 6];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlacLevel(u8);

impl FlacLevel {
    pub const MAX: u8 = 8;

    pub fn new(level: u8) -> Option<Self> {
        (level <= Self::MAX).then_some(Self(level))
    }

    pub fn get(self) -> u8 {
        self.0
    }
}

impl Default for FlacLevel {
    fn default() -> Self {
        Self(5)
    }
}

struct Settings {
    block: usize,
    lpc_order: usize,
    partition_order: u32,
    stereo_search: bool,
}

impl Settings {
    fn new(level: FlacLevel) -> Self {
        let level = usize::from(level.get());
        Self {
            block: if level < 3 { 1152 } else { LPC_BLOCK },
            lpc_order: LPC_ORDERS[level],
            partition_order: PARTITION_ORDERS[level],
            stereo_search: level >= 1,
        }
    }
}

pub struct FlacEncoder {
    caps: EncoderCaps,
    settings: Settings,
    spec: Option<PcmSpec>,
    channels: Vec<Vec<i32>>,
    md5: Md5,
    digest_input: Vec<u8>,
    total: u64,
    frame_number: u64,
    info_at: u64,
    min_frame: usize,
    max_frame: usize,
}

impl FlacEncoder {
    pub fn new(level: FlacLevel) -> Self {
        Self {
            caps: EncoderCaps {
                codec: CodecInfo {
                    name: "FLAC",
                    lossy: false,
                },
                sample_rates: SampleRates::Between(1_000, MAX_FLAC_RATE),
                max_channels: 8,
                formats: &[
                    SampleFormat::U8,
                    SampleFormat::S16,
                    SampleFormat::S24,
                    SampleFormat::S32,
                ],
                quality: QualitySupport::NONE,
                tags: TagContainer::VorbisComment,
            },
            settings: Settings::new(level),
            spec: None,
            channels: Vec::new(),
            md5: Md5::new(),
            digest_input: Vec::new(),
            total: 0,
            frame_number: 0,
            info_at: 0,
            min_frame: usize::MAX,
            max_frame: 0,
        }
    }
}

impl Default for FlacEncoder {
    fn default() -> Self {
        Self::new(FlacLevel::default())
    }
}

fn metadata_block(kind: u8, last: bool, body: &[u8]) -> Result<Vec<u8>, CodecError> {
    if body.len() > MAX_BLOCK_BYTES {
        return Err(unsupported(
            "a FLAC metadata block holds at most 16 MiB; the cover art or tags are larger",
        ));
    }
    let mut block = vec![kind | if last { 0x80 } else { 0 }];
    block.extend(&(body.len() as u32).to_be_bytes()[1..]);
    block.extend(body);
    Ok(block)
}

fn vorbis_comment(tags: &AudioTags, mask: Option<u32>) -> Vec<u8> {
    let mut entries = Vec::new();
    let mut add = |key: &str, value: &str| entries.push(format!("{key}={value}"));
    if let Some(value) = &tags.title {
        add("TITLE", value);
    }
    if let Some(value) = &tags.artist {
        add("ARTIST", value);
    }
    if let Some(value) = &tags.album {
        add("ALBUM", value);
    }
    if let Some(value) = &tags.album_artist {
        add("ALBUMARTIST", value);
    }
    if let Some(track) = &tags.track {
        add("TRACKNUMBER", &track.number.to_string());
        if let Some(total) = track.total {
            add("TRACKTOTAL", &total.to_string());
        }
    }
    if let Some(disc) = &tags.disc {
        add("DISCNUMBER", &disc.number.to_string());
        if let Some(total) = disc.total {
            add("DISCTOTAL", &total.to_string());
        }
    }
    if let Some(year) = tags.year {
        add("DATE", &year.to_string());
    }
    if let Some(value) = &tags.genre {
        add("GENRE", value);
    }
    if let Some(value) = &tags.comment {
        add("COMMENT", value);
    }
    if let Some(mask) = mask {
        add(CHANNEL_MASK_KEY, &format!("{mask:#x}"));
    }
    let mut body = (VENDOR.len() as u32).to_le_bytes().to_vec();
    body.extend(VENDOR.as_bytes());
    body.extend((entries.len() as u32).to_le_bytes());
    for entry in entries {
        body.extend((entry.len() as u32).to_le_bytes());
        body.extend(entry.as_bytes());
    }
    body
}

fn picture_block(tags: &AudioTags) -> Option<Vec<u8>> {
    let cover = tags.cover.as_ref()?;
    let mut body = 3_u32.to_be_bytes().to_vec();
    body.extend((cover.mime.len() as u32).to_be_bytes());
    body.extend(cover.mime.as_bytes());
    body.extend(0_u32.to_be_bytes());
    body.extend([0; 16]);
    body.extend((cover.data.len() as u32).to_be_bytes());
    body.extend(&cover.data);
    Some(body)
}

fn sample_at(format: SampleFormat, bytes: &[u8]) -> i32 {
    match format {
        SampleFormat::U8 => i32::from(bytes[0]) - 128,
        SampleFormat::S16 => i32::from(i16::from_le_bytes([bytes[0], bytes[1]])),
        SampleFormat::S24 => {
            i32::from(bytes[0]) | i32::from(bytes[1]) << 8 | i32::from(bytes[2] as i8) << 16
        }
        _ => i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
    }
}

enum Kind {
    Constant,
    Verbatim,
    Fixed(usize),
    Lpc {
        precision: u32,
        shift: u32,
        coefficients: Vec<i64>,
    },
}

struct Plan {
    kind: Kind,
    wasted: u32,
    residual: Vec<i64>,
    partition_order: u32,
    bits: u64,
}

fn zigzag(value: i64) -> u64 {
    ((value << 1) ^ (value >> 63)) as u64
}

fn estimated_parameter(count: u64, sum: u64) -> (u32, u64) {
    if count == 0 {
        return (0, 4);
    }
    let mean = sum / count;
    let base = if mean == 0 {
        0
    } else {
        63 - mean.leading_zeros()
    };
    (base.saturating_sub(1)..=base + 1)
        .map(|k| k.min(MAX_PARAMETER))
        .map(|k| (k, 4 + count * u64::from(k + 1) + (sum >> k)))
        .min_by_key(|(_, bits)| *bits)
        .expect("three candidates")
}

fn partition_bounds(
    block: usize,
    order: usize,
    partition_order: u32,
    index: usize,
) -> (usize, usize) {
    let size = block >> partition_order;
    let start = if index == 0 { 0 } else { index * size - order };
    (start, (index + 1) * size - order)
}

fn largest_partition_order(block: usize, order: usize, wanted: u32) -> u32 {
    let mut found = 0;
    while found < wanted
        && block.is_multiple_of(1 << (found + 1))
        && (block >> (found + 1)) >= order
    {
        found += 1;
    }
    found
}

fn estimate(residual: &[i64], block: usize, order: usize, wanted: u32) -> (u32, u64) {
    let deepest = largest_partition_order(block, order, wanted);
    let mut sums: Vec<(u64, u64)> = (0..1_usize << deepest.min(MAX_PARTITION_ORDER))
        .map(|index| {
            let (start, end) = partition_bounds(block, order, deepest, index);
            let sum = residual[start..end].iter().map(|v| zigzag(*v)).sum();
            ((end - start) as u64, sum)
        })
        .collect();
    let mut best = (0, u64::MAX);
    for level in (0..=deepest).rev() {
        let bits = 6 + sums
            .iter()
            .map(|(count, sum)| estimated_parameter(*count, *sum).1)
            .sum::<u64>();
        if bits < best.1 {
            best = (level, bits);
        }
        sums = sums
            .chunks(2)
            .map(|pair| pair.iter().fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1)))
            .collect();
    }
    best
}

fn fits_residual(residual: &[i64]) -> bool {
    residual
        .iter()
        .all(|value| (i64::from(i32::MIN) + 1..=i64::from(i32::MAX)).contains(value))
}

fn residual_with_taps<const N: usize>(
    samples: &[i64],
    coefficients: &[i64],
    shift: u32,
) -> Vec<i64> {
    let coefficients: &[i64; N] = coefficients.try_into().expect("predictor order");
    samples
        .windows(N + 1)
        .map(|window| {
            let history = window.first_chunk::<N>().expect("predictor window");
            let sum: i64 = coefficients
                .iter()
                .zip(history.iter().rev())
                .map(|(coefficient, sample)| coefficient * sample)
                .sum();
            window[N] - (sum >> shift)
        })
        .collect()
}

fn predict_residual(samples: &[i64], coefficients: &[i64], shift: u32) -> Vec<i64> {
    let samples = &samples[..samples.len().min(MAX_ENCODE_BLOCK)];
    match coefficients.len() {
        0 => samples.to_vec(),
        1 => residual_with_taps::<1>(samples, coefficients, shift),
        2 => residual_with_taps::<2>(samples, coefficients, shift),
        3 => residual_with_taps::<3>(samples, coefficients, shift),
        4 => residual_with_taps::<4>(samples, coefficients, shift),
        6 => residual_with_taps::<6>(samples, coefficients, shift),
        8 => residual_with_taps::<8>(samples, coefficients, shift),
        _ => residual_with_taps::<12>(samples, coefficients, shift),
    }
}

fn lpc_taper(count: usize) -> Vec<f64> {
    let taper = count / 4;
    (0..MAX_LPC_TAPER)
        .take(taper)
        .map(|edge| 0.5 - 0.5 * (PI * edge as f64 / taper as f64).cos())
        .collect()
}

fn lpc_candidates(
    samples: &[i64],
    max_order: usize,
    block: usize,
    taper: &[f64],
) -> Vec<(u32, u32, Vec<i64>)> {
    let count = samples.len();
    let windowed: Vec<f64> = samples
        .iter()
        .enumerate()
        .map(|(index, sample)| {
            let edge = index.min(count - 1 - index);
            *sample as f64 * taper.get(edge).copied().unwrap_or(1.0)
        })
        .collect();
    let autocorrelation: Vec<f64> = (0..=max_order.min(MAX_LPC_ORDER))
        .map(|lag| {
            windowed[lag..]
                .iter()
                .zip(&windowed)
                .map(|(a, b)| a * b)
                .sum()
        })
        .collect();
    if autocorrelation[0] <= 0.0 {
        return Vec::new();
    }
    let precision = match block {
        0..=192 => 7,
        193..=384 => 8,
        385..=576 => 9,
        577..=1152 => 10,
        1153..=2304 => 11,
        2305..=4608 => 12,
        _ => 13,
    };
    let mut found = Vec::new();
    let mut taps = vec![0.0; max_order.min(MAX_LPC_ORDER) + 1];
    let mut error = autocorrelation[0];
    for order in 1..=max_order {
        let mut acc = autocorrelation[order];
        for lag in 1..order {
            acc -= taps[lag] * autocorrelation[order - lag];
        }
        let reflection = acc / error;
        let previous = taps.clone();
        taps[order] = reflection;
        for lag in 1..order {
            taps[lag] = previous[lag] - reflection * previous[order - lag];
        }
        error *= 1.0 - reflection * reflection;
        if error <= 0.0 || !error.is_finite() {
            break;
        }
        if order == max_order || order == max_order / 2 {
            if let Some((shift, quantized)) = quantize(&taps[1..=order], precision) {
                found.push((precision, shift, quantized));
            }
        }
    }
    found
}

fn quantize(taps: &[f64], precision: u32) -> Option<(u32, Vec<i64>)> {
    let largest = taps.iter().fold(0.0_f64, |a, b| a.max(b.abs()));
    if largest <= 0.0 || !largest.is_finite() {
        return None;
    }
    let magnitude = largest.log2().floor() as i32 + 1;
    let shift = (precision as i32 - 1 - magnitude).clamp(0, 15);
    let scale = f64::from(1_u32 << shift);
    let limit = 1_i64 << (precision - 1);
    let mut carry = 0.0;
    let quantized = taps
        .iter()
        .map(|tap| {
            let wanted = tap * scale + carry;
            let value = (wanted.round() as i64).clamp(-limit, limit - 1);
            carry = wanted - value as f64;
            value
        })
        .collect();
    Some((shift as u32, quantized))
}

fn plan_subframe(
    samples: &[i64],
    bps: u32,
    settings: &Settings,
    taper: &OnceCell<Vec<f64>>,
) -> Plan {
    let count = samples.len();
    if samples.iter().all(|sample| *sample == samples[0]) {
        return Plan {
            kind: Kind::Constant,
            wasted: 0,
            residual: Vec::new(),
            partition_order: 0,
            bits: u64::from(8 + bps),
        };
    }
    let combined = samples.iter().fold(0_i64, |a, b| a | b);
    let wasted = combined.trailing_zeros().min(bps - 1);
    let shifted: Cow<[i64]> = if wasted > 0 {
        Cow::Owned(samples.iter().map(|sample| sample >> wasted).collect())
    } else {
        Cow::Borrowed(samples)
    };
    let width = bps - wasted;
    let overhead = u64::from(8 + wasted);
    let mut best = Plan {
        kind: Kind::Verbatim,
        wasted,
        residual: Vec::new(),
        partition_order: 0,
        bits: overhead + count as u64 * u64::from(width),
    };
    let mut consider = |kind: Kind, order: usize, residual: Vec<i64>, extra: u64| {
        if !fits_residual(&residual) {
            return;
        }
        let (partition_order, coded) = estimate(&residual, count, order, settings.partition_order);
        let bits = overhead + extra + order as u64 * u64::from(width) + coded;
        if bits < best.bits {
            best = Plan {
                kind,
                wasted,
                residual,
                partition_order,
                bits,
            };
        }
    };
    for (order, taps) in FIXED
        .iter()
        .enumerate()
        .take(4.min(count.saturating_sub(1)) + 1)
    {
        let residual = predict_residual(&shifted, taps, 0);
        consider(Kind::Fixed(order), order, residual, 0);
    }
    if settings.lpc_order > 0 && count > 2 * settings.lpc_order {
        let taper = taper.get_or_init(|| lpc_taper(count));
        for (precision, shift, coefficients) in
            lpc_candidates(&shifted, settings.lpc_order, count, taper)
        {
            let order = coefficients.len();
            let residual = predict_residual(&shifted, &coefficients, shift);
            let extra = 9 + order as u64 * u64::from(precision);
            consider(
                Kind::Lpc {
                    precision,
                    shift,
                    coefficients,
                },
                order,
                residual,
                extra,
            );
        }
    }
    best
}

fn write_residual(writer: &mut BitWriter, plan: &Plan, block: usize, order: usize) {
    let values: Vec<u64> = plan.residual.iter().map(|value| zigzag(*value)).collect();
    let partitions = 1_usize << plan.partition_order;
    let parameters: Vec<u32> = (0..partitions.min(1 << MAX_PARTITION_ORDER))
        .map(|index| {
            let (start, end) = partition_bounds(block, order, plan.partition_order, index);
            let part = &values[start..end];
            let sum: u64 = part.iter().sum();
            let (guess, _) = estimated_parameter(part.len() as u64, sum);
            (guess.saturating_sub(1)..=(guess + 1).min(MAX_PARAMETER))
                .min_by_key(|k| {
                    part.iter().map(|value| value >> k).sum::<u64>()
                        + part.len() as u64 * u64::from(*k)
                })
                .expect("candidates")
        })
        .collect();
    let method = u64::from(parameters.iter().any(|k| *k > 14));
    writer.write(method, 2);
    writer.write(u64::from(plan.partition_order), 4);
    for (index, parameter) in parameters.iter().enumerate() {
        let (start, end) = partition_bounds(block, order, plan.partition_order, index);
        writer.write(u64::from(*parameter), 4 + method as u32);
        for value in &values[start..end] {
            writer.unary(value >> parameter);
            writer.write(*value, *parameter);
        }
    }
}

fn write_subframe(writer: &mut BitWriter, plan: &Plan, samples: &[i64], bps: u32) {
    let width = bps - plan.wasted;
    let (code, order) = match &plan.kind {
        Kind::Constant => (0, 0),
        Kind::Verbatim => (1, 0),
        Kind::Fixed(order) => (8 + *order as u64, *order),
        Kind::Lpc { coefficients, .. } => (31 + coefficients.len() as u64, coefficients.len()),
    };
    writer.write(0, 1);
    writer.write(code, 6);
    if plan.wasted > 0 {
        writer.write(1, 1);
        writer.unary(u64::from(plan.wasted) - 1);
    } else {
        writer.write(0, 1);
    }
    let shifted = |index: usize| samples[index] >> plan.wasted;
    match &plan.kind {
        Kind::Constant => writer.write_signed(samples[0], width),
        Kind::Verbatim => (0..samples.len()).for_each(|i| writer.write_signed(shifted(i), width)),
        Kind::Fixed(_) | Kind::Lpc { .. } => {
            (0..order).for_each(|i| writer.write_signed(shifted(i), width));
            if let Kind::Lpc {
                precision,
                shift,
                coefficients,
            } = &plan.kind
            {
                writer.write(u64::from(precision - 1), 4);
                writer.write_signed(i64::from(*shift), 5);
                coefficients
                    .iter()
                    .for_each(|c| writer.write_signed(*c, *precision));
            }
            write_residual(writer, plan, samples.len(), order);
        }
    }
}

fn utf8_number(value: u64) -> Vec<u8> {
    if value < 0x80 {
        return vec![value as u8];
    }
    let length = (2..=7)
        .find(|k| value < 1 << (5 * k + 1))
        .expect("below 2^36");
    let mut bytes = vec![(0xFF00_u16 >> length) as u8 | (value >> (6 * (length - 1))) as u8];
    for index in 1..length {
        bytes.push(0x80 | ((value >> (6 * (length - 1 - index))) & 0x3F) as u8);
    }
    bytes
}

fn encode_frame(
    settings: &Settings,
    spec: &PcmSpec,
    number: u64,
    channels: &[Vec<i32>],
    count: usize,
) -> Vec<u8> {
    let taper = OnceCell::new();
    let bps = spec.format.bits() as u32;
    let wide: Vec<Vec<i64>> = channels
        .iter()
        .map(|channel| channel[..count].iter().map(|v| i64::from(*v)).collect())
        .collect();
    let (subframes, assignment): (Vec<(Plan, Vec<i64>, u32)>, u64) =
        if wide.len() == 2 && settings.stereo_search {
            let mid: Vec<i64> = wide[0]
                .iter()
                .zip(&wide[1])
                .map(|(l, r)| (l + r) >> 1)
                .collect();
            let side: Vec<i64> = wide[0].iter().zip(&wide[1]).map(|(l, r)| l - r).collect();
            let left = plan_subframe(&wide[0], bps, settings, &taper);
            let right = plan_subframe(&wide[1], bps, settings, &taper);
            let mid_plan = plan_subframe(&mid, bps + 1, settings, &taper);
            let side_plan = plan_subframe(&side, bps + 1, settings, &taper);
            let costs = [
                left.bits + right.bits,
                left.bits + side_plan.bits,
                side_plan.bits + right.bits,
                mid_plan.bits + side_plan.bits,
            ];
            let best = (0..4).min_by_key(|i| costs[*i]).expect("four options");
            let [left_samples, right_samples] = [wide[0].clone(), wide[1].clone()];
            match best {
                0 => (
                    vec![(left, left_samples, bps), (right, right_samples, bps)],
                    1,
                ),
                1 => (
                    vec![(left, left_samples, bps), (side_plan, side, bps + 1)],
                    8,
                ),
                2 => (
                    vec![(side_plan, side, bps + 1), (right, right_samples, bps)],
                    9,
                ),
                _ => (vec![(mid_plan, mid, bps), (side_plan, side, bps + 1)], 10),
            }
        } else {
            let code = wide.len() as u64 - 1;
            let planned = wide
                .into_iter()
                .map(|channel| (plan_subframe(&channel, bps, settings, &taper), channel, bps))
                .collect();
            (planned, code)
        };

    let mut writer = BitWriter::default();
    writer.write(0x3FFE, 14);
    writer.write(0, 2);
    let (block_code, extra) = match count {
        LPC_BLOCK => (12, None),
        1152 => (3, None),
        1..=256 => (6, Some((count as u64 - 1, 8))),
        _ => (7, Some((count as u64 - 1, 16))),
    };
    let size_code = match bps {
        8 => 1,
        16 => 4,
        24 => 6,
        _ => 7,
    };
    writer.write(block_code, 4);
    writer.write(0, 4);
    writer.write(assignment, 4);
    writer.write(size_code, 3);
    writer.write(0, 1);
    for byte in utf8_number(number) {
        writer.write(u64::from(byte), 8);
    }
    if let Some((value, width)) = extra {
        writer.write(value, width);
    }
    let header_crc = crc8(writer.bytes());
    writer.write(u64::from(header_crc), 8);
    for (plan, samples, width) in &subframes {
        write_subframe(&mut writer, plan, samples, *width);
    }
    writer.align();
    let mut bytes = writer.into_bytes();
    let footer = crc16(&bytes);
    bytes.extend(footer.to_be_bytes());
    bytes
}

impl FlacEncoder {
    fn emit(&mut self, sink: &mut dyn OutputSink, count: usize) -> Result<(), CodecError> {
        let spec = self
            .spec
            .ok_or_else(|| damaged("the encoder was not started"))?;
        let bytes = encode_frame(
            &self.settings,
            &spec,
            self.frame_number,
            &self.channels,
            count,
        );
        sink.write_all(&bytes)?;
        self.frame_number += 1;
        self.min_frame = self.min_frame.min(bytes.len());
        self.max_frame = self.max_frame.max(bytes.len());
        for channel in &mut self.channels {
            channel.drain(..count);
        }
        Ok(())
    }
}

impl PcmEncoder for FlacEncoder {
    fn caps(&self) -> &EncoderCaps {
        &self.caps
    }

    fn held_layout(&self, wanted: ChannelLayout) -> ChannelLayout {
        if wanted.channels() == 7 && wanted.other_seven_mask().is_none() {
            ChannelLayout::SIX_ONE_SIDE
        } else {
            wanted
        }
    }

    fn holds_speakers(&self, _layout: ChannelLayout) -> bool {
        true
    }

    fn begin(
        &mut self,
        sink: &mut dyn OutputSink,
        spec: &PcmSpec,
        _quality: Option<Quality>,
        tags: &AudioTags,
    ) -> Result<(), CodecError> {
        let picture = picture_block(tags);
        let mut head = b"fLaC".to_vec();
        head.extend(metadata_block(0, false, &[0; 34])?);
        head.extend(metadata_block(
            4,
            picture.is_none(),
            &vorbis_comment(tags, spec.layout.named_mask()),
        )?);
        if let Some(picture) = picture {
            head.extend(metadata_block(6, true, &picture)?);
        }
        let start = sink.stream_position()?;
        sink.write_all(&head)?;
        self.info_at = start + 8;
        self.spec = Some(*spec);
        self.channels = vec![Vec::new(); spec.channels().min(MAX_ENCODE_CHANNELS)];
        Ok(())
    }

    fn write(&mut self, sink: &mut dyn OutputSink, chunk: &PcmChunk) -> Result<(), CodecError> {
        let spec = chunk.spec();
        let width = spec.format.bytes();
        let channels = spec.channels();
        if spec.format == SampleFormat::U8 {
            self.digest_input.clear();
            self.digest_input
                .extend(chunk.bytes().iter().map(|byte| byte ^ 0x80));
            self.md5.update(&self.digest_input);
        } else {
            self.md5.update(chunk.bytes());
        }
        for (index, sample) in chunk.bytes().chunks_exact(width).enumerate() {
            self.channels[index % channels].push(sample_at(spec.format, sample));
        }
        self.total += chunk.frames() as u64;
        while self.channels[0].len() >= self.settings.block {
            self.emit(sink, self.settings.block)?;
        }
        Ok(())
    }

    fn finish(&mut self, sink: &mut dyn OutputSink) -> Result<(), CodecError> {
        let spec = self
            .spec
            .ok_or_else(|| damaged("the encoder was not started"))?;
        let rest = self.channels[0].len();
        if rest > 0 {
            self.emit(sink, rest)?;
        }
        let block = if self.total < self.settings.block as u64 {
            self.total.max(16) as u16
        } else {
            self.settings.block as u16
        };
        let mut info = Vec::with_capacity(34);
        info.extend(block.to_be_bytes());
        info.extend(block.to_be_bytes());
        info.extend(&(self.min_frame as u32).to_be_bytes()[1..]);
        info.extend(&(self.max_frame as u32).to_be_bytes()[1..]);
        let packed = u64::from(spec.sample_rate) << 44
            | (spec.channels() as u64 - 1) << 41
            | (u64::from(spec.format.bits()) - 1) << 36
            | self.total.min((1 << 36) - 1);
        info.extend(packed.to_be_bytes());
        info.extend(std::mem::replace(&mut self.md5, Md5::new()).finish());
        sink.seek(SeekFrom::Start(self.info_at))?;
        sink.write_all(&info)?;
        sink.seek(SeekFrom::End(0))?;
        Ok(())
    }

    fn working_set_bytes(&self) -> usize {
        self.settings.block * 8 * 24 + (self.settings.block + CHUNK_SAMPLES) * 8 * 4
    }
}

#[cfg(test)]
mod tests;
