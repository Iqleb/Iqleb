use super::bits::BitReader;
use super::frames::Probe;

pub(super) const AAC_RATES: [u32; 13] = [
    96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct AdtsInfo {
    pub header: usize,
    pub profile: u8,
    pub rate_index: u8,
    pub channel_config: u8,
    pub blocks: u8,
}

pub(super) fn adts(data: &[u8]) -> Probe<AdtsInfo> {
    if data.len() < 7 {
        return if data.iter().take(2).enumerate().all(|(i, b)| match i {
            0 => *b == 0xFF,
            _ => b & 0xF6 == 0xF0,
        }) {
            Probe::Incomplete
        } else {
            Probe::Invalid
        };
    }
    if data[0] != 0xFF || data[1] & 0xF6 != 0xF0 {
        return Probe::Invalid;
    }
    let rate_index = (data[2] >> 2) & 0xF;
    if usize::from(rate_index) >= AAC_RATES.len() {
        return Probe::Invalid;
    }
    let header = if data[1] & 1 == 1 { 7 } else { 9 };
    let length =
        (usize::from(data[3] & 3) << 11) | (usize::from(data[4]) << 3) | usize::from(data[5] >> 5);
    if length < header {
        return Probe::Invalid;
    }
    Probe::Frame {
        length,
        info: AdtsInfo {
            header,
            profile: data[2] >> 6,
            rate_index,
            channel_config: ((data[2] & 1) << 2) | (data[3] >> 6),
            blocks: data[6] & 3,
        },
    }
}

pub(super) fn channels_for(config: u8) -> Option<u16> {
    match config {
        1..=6 => Some(u16::from(config)),
        7 => Some(8),
        _ => None,
    }
}

pub(super) fn asc_from_adts(info: &AdtsInfo) -> Vec<u8> {
    let value = (u16::from(info.profile + 1) << 11)
        | (u16::from(info.rate_index) << 7)
        | (u16::from(info.channel_config) << 3);
    value.to_be_bytes().to_vec()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Asc {
    pub bytes: Vec<u8>,
    pub rate: u32,
    pub channels: u16,
}

fn audio_object(reader: &mut BitReader) -> Option<u32> {
    let kind = reader.bits(5)?;
    if kind == 31 {
        Some(32 + reader.bits(6)?)
    } else {
        Some(kind)
    }
}

fn sampling_rate(reader: &mut BitReader) -> Option<u32> {
    let index = reader.bits(4)? as usize;
    if index == 15 {
        reader.bits(24).filter(|rate| *rate > 0)
    } else {
        AAC_RATES.get(index).copied()
    }
}

pub(super) fn parse_asc<'a>(reader: &mut BitReader<'a>, data: &'a [u8]) -> Option<Asc> {
    let start = reader.position();
    let mut kind = audio_object(reader)?;
    let rate = sampling_rate(reader)?;
    let config = reader.bits(4)? as u8;
    let mut channels = channels_for(config)?;
    if kind == 5 || kind == 29 {
        if kind == 29 {
            channels = 2;
        }
        sampling_rate(reader)?;
        kind = audio_object(reader)?;
    }
    if !(1..=4).contains(&kind) {
        return None;
    }
    reader.skip(1)?;
    if reader.bit()? {
        reader.skip(14)?;
    }
    if reader.bit()? {
        return None;
    }
    if reader.remaining() >= 16 && peek(data, reader.position(), 11) == Some(0x2B7) {
        let mut ahead = BitReader::new(data);
        ahead.skip(reader.position())?;
        ahead.skip(11)?;
        if audio_object(&mut ahead)? == 5 && ahead.bit()? {
            sampling_rate(&mut ahead)?;
            *reader = ahead;
        }
    }
    let end = reader.position();
    let mut bytes = Vec::new();
    for bit in 0..end - start {
        if bit % 8 == 0 {
            bytes.push(0);
        }
        let position = start + bit;
        if (data[position / 8] >> (7 - position % 8)) & 1 == 1 {
            bytes[bit / 8] |= 0x80 >> (bit % 8);
        }
    }
    Some(Asc {
        bytes,
        rate,
        channels,
    })
}

fn peek(data: &[u8], position: usize, count: usize) -> Option<u32> {
    let mut reader = BitReader::new(data);
    reader.skip(position)?;
    reader.bits(count)
}

pub(super) fn loas(data: &[u8]) -> Probe<()> {
    if data.len() < 3 {
        return if data.first().is_none_or(|b| *b == 0x56)
            && data.get(1).is_none_or(|b| b & 0xE0 == 0xE0)
        {
            Probe::Incomplete
        } else {
            Probe::Invalid
        };
    }
    if data[0] != 0x56 || data[1] & 0xE0 != 0xE0 {
        return Probe::Invalid;
    }
    let length = (usize::from(data[1] & 0x1F) << 8) | usize::from(data[2]);
    if length == 0 {
        return Probe::Invalid;
    }
    Probe::Frame {
        length: length + 3,
        info: (),
    }
}

#[derive(Debug, Default)]
pub(super) struct Latm {
    pub config: Option<Asc>,
}

pub(super) enum LatmOutcome {
    Frame(Vec<u8>),
    Skip,
    Unsupported,
}

impl Latm {
    pub(super) fn frame(&mut self, loas_frame: &[u8]) -> LatmOutcome {
        let body = &loas_frame[3..];
        let mut reader = BitReader::new(body);
        let Some(same) = reader.bit() else {
            return LatmOutcome::Skip;
        };
        if !same {
            match self.stream_mux_config(&mut reader, body) {
                Some(config) => self.config = Some(config),
                None => return LatmOutcome::Unsupported,
            }
        }
        if self.config.is_none() {
            return LatmOutcome::Skip;
        }
        let mut length = 0_usize;
        loop {
            let Some(byte) = reader.bits(8) else {
                return LatmOutcome::Skip;
            };
            length += byte as usize;
            if byte != 255 {
                break;
            }
        }
        if length == 0 || reader.remaining() < length * 8 {
            return LatmOutcome::Skip;
        }
        let shift = reader.position() % 8;
        let first = reader.position() / 8;
        let mut payload = Vec::new();
        for index in 0..length {
            let high = body[first + index];
            let low = body.get(first + index + 1).copied().unwrap_or(0);
            payload.push(if shift == 0 {
                high
            } else {
                (high << shift) | (low >> (8 - shift))
            });
        }
        LatmOutcome::Frame(payload)
    }

    fn stream_mux_config<'a>(&self, reader: &mut BitReader<'a>, data: &'a [u8]) -> Option<Asc> {
        if reader.bit()? {
            return None;
        }
        reader.skip(1)?;
        reader.skip(6)?;
        if reader.bits(4)? != 0 || reader.bits(3)? != 0 {
            return None;
        }
        let asc = parse_asc(reader, data)?;
        if reader.bits(3)? != 0 {
            return None;
        }
        reader.skip(8)?;
        if reader.bit()? {
            return None;
        }
        if reader.bit()? {
            reader.skip(8)?;
        }
        Some(asc)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Ac3Info {
    pub enhanced: bool,
    pub rate: u32,
    pub channels: u16,
    pub samples: u32,
    pub substream: u8,
    pub dependent: bool,
    pub bsid: u8,
    pub bsmod: u8,
    pub acmod: u8,
    pub lfe: bool,
    pub bit_rate_code: u8,
    pub bit_rate_kbps: u32,
}

const AC3_WORDS_48: [usize; 19] = [
    64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384, 448, 512, 640, 768, 896, 1024, 1152, 1280,
];
const AC3_WORDS_44: [usize; 19] = [
    69, 87, 104, 121, 139, 174, 208, 243, 278, 348, 417, 487, 557, 696, 835, 975, 1114, 1253, 1393,
];
const AC3_WORDS_32: [usize; 19] = [
    96, 120, 144, 168, 192, 240, 288, 336, 384, 480, 576, 672, 768, 960, 1152, 1344, 1536, 1728,
    1920,
];
const AC3_KBPS: [u32; 19] = [
    32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384, 448, 512, 576, 640,
];
const AC3_CHANNELS: [u16; 8] = [2, 1, 2, 3, 3, 4, 4, 5];

pub(super) fn ac3(data: &[u8]) -> Probe<Ac3Info> {
    if data.len() < 8 {
        return if data.first().is_none_or(|b| *b == 0x0B) && data.get(1).is_none_or(|b| *b == 0x77)
        {
            Probe::Incomplete
        } else {
            Probe::Invalid
        };
    }
    if data[0] != 0x0B || data[1] != 0x77 {
        return Probe::Invalid;
    }
    let bsid = data[5] >> 3;
    if bsid <= 10 {
        let fscod = usize::from(data[4] >> 6);
        let frame_size_code = usize::from(data[4] & 0x3F);
        if fscod == 3 || frame_size_code >= 38 {
            return Probe::Invalid;
        }
        let pair = frame_size_code >> 1;
        let words = match fscod {
            0 => AC3_WORDS_48[pair],
            1 => AC3_WORDS_44[pair] + (frame_size_code & 1),
            _ => AC3_WORDS_32[pair],
        };
        let mut reader = BitReader::new(&data[6..]);
        let Some(acmod) = reader.bits(3) else {
            return Probe::Invalid;
        };
        let skip = (if acmod & 1 == 1 && acmod != 1 { 2 } else { 0 })
            + (if acmod & 4 != 0 { 2 } else { 0 })
            + (if acmod == 2 { 2 } else { 0 });
        let lfe = reader.skip(skip).and_then(|()| reader.bit());
        let Some(lfe) = lfe else {
            return Probe::Invalid;
        };
        return Probe::Frame {
            length: words * 2,
            info: Ac3Info {
                enhanced: false,
                rate: [48000, 44100, 32000][fscod],
                channels: AC3_CHANNELS[acmod as usize] + u16::from(lfe),
                samples: 1536,
                substream: 0,
                dependent: false,
                bsid,
                bsmod: data[5] & 7,
                acmod: acmod as u8,
                lfe,
                bit_rate_code: pair as u8,
                bit_rate_kbps: AC3_KBPS[pair],
            },
        };
    }
    if !(11..=16).contains(&bsid) {
        return Probe::Invalid;
    }
    let length = (((usize::from(data[2] & 7) << 8) | usize::from(data[3])) + 1) * 2;
    let fscod = data[4] >> 6;
    let (rate, blocks) = if fscod == 3 {
        let Some(rate) = [24000, 22050, 16000]
            .get(usize::from((data[4] >> 4) & 3))
            .copied()
        else {
            return Probe::Invalid;
        };
        (rate, 6)
    } else {
        (
            [48000, 44100, 32000][usize::from(fscod)],
            [1, 2, 3, 6][usize::from((data[4] >> 4) & 3)],
        )
    };
    let acmod = (data[4] >> 1) & 7;
    let lfe = data[4] & 1 == 1;
    Probe::Frame {
        length,
        info: Ac3Info {
            enhanced: true,
            rate,
            channels: AC3_CHANNELS[usize::from(acmod)] + u16::from(lfe),
            samples: blocks * 256,
            substream: (data[2] >> 3) & 7,
            dependent: data[2] >> 6 == 1,
            bsid,
            bsmod: 0,
            acmod,
            lfe,
            bit_rate_code: 0,
            bit_rate_kbps: (length as u64 * 8 * u64::from(rate) / (u64::from(blocks) * 256 * 1000))
                as u32,
        },
    }
}

pub(super) fn dac3(info: &Ac3Info, fscod: u8) -> Vec<u8> {
    let word = (u32::from(fscod) << 22)
        | (u32::from(info.bsid) << 17)
        | (u32::from(info.bsmod) << 14)
        | (u32::from(info.acmod) << 11)
        | (u32::from(info.lfe) << 10)
        | (u32::from(info.bit_rate_code) << 5);
    word.to_be_bytes()[1..].to_vec()
}

pub(super) fn dec3(info: &Ac3Info, fscod: u8) -> Vec<u8> {
    let first = (info.bit_rate_kbps.min(0x1FFF) << 3) as u16;
    let mut out = first.to_be_bytes().to_vec();
    out.push((fscod << 6) | (info.bsid << 1));
    out.push((info.bsmod << 4) | (info.acmod << 1) | u8::from(info.lfe));
    out.push(0);
    out
}

pub(super) fn ac3_rate_code(rate: u32) -> u8 {
    match rate {
        48000 | 24000 => 0,
        44100 | 22050 => 1,
        _ => 2,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct MpaInfo {
    pub layer: u8,
    pub rate: u32,
    pub channels: u16,
    pub samples: u32,
}

const MPA_RATES: [[u32; 3]; 4] = [
    [11025, 12000, 8000],
    [0, 0, 0],
    [22050, 24000, 16000],
    [44100, 48000, 32000],
];

const MPA_BITRATES: [[[u32; 14]; 3]; 2] = [
    [
        [
            32, 64, 96, 128, 160, 192, 224, 256, 288, 320, 352, 384, 416, 448,
        ],
        [
            32, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384,
        ],
        [
            32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
        ],
    ],
    [
        [
            32, 48, 56, 64, 80, 96, 112, 128, 144, 160, 176, 192, 224, 256,
        ],
        [8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160],
        [8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160],
    ],
];

pub(super) fn mpeg_audio(data: &[u8]) -> Probe<MpaInfo> {
    if data.len() < 4 {
        return if data.first().is_none_or(|b| *b == 0xFF)
            && data.get(1).is_none_or(|b| b & 0xE0 == 0xE0)
        {
            Probe::Incomplete
        } else {
            Probe::Invalid
        };
    }
    if data[0] != 0xFF || data[1] & 0xE0 != 0xE0 {
        return Probe::Invalid;
    }
    let version = (data[1] >> 3) & 3;
    let layer_code = (data[1] >> 1) & 3;
    let bitrate_index = usize::from(data[2] >> 4);
    let rate_index = usize::from((data[2] >> 2) & 3);
    if version == 1
        || layer_code == 0
        || bitrate_index == 0
        || bitrate_index == 15
        || rate_index == 3
    {
        return Probe::Invalid;
    }
    let layer = 4 - layer_code;
    let mpeg1 = version == 3;
    let bitrate =
        MPA_BITRATES[usize::from(!mpeg1)][usize::from(layer - 1)][bitrate_index - 1] * 1000;
    let rate = MPA_RATES[usize::from(version)][rate_index];
    let padding = u32::from((data[2] >> 1) & 1);
    let (length, samples) = match (layer, mpeg1) {
        (1, _) => ((12 * bitrate / rate + padding) * 4, 384),
        (2, _) => (144 * bitrate / rate + padding, 1152),
        (_, true) => (144 * bitrate / rate + padding, 1152),
        (_, false) => (72 * bitrate / rate + padding, 576),
    };
    Probe::Frame {
        length: length as usize,
        info: MpaInfo {
            layer,
            rate,
            channels: if data[3] >> 6 == 3 { 1 } else { 2 },
            samples,
        },
    }
}
