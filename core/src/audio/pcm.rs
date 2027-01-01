use std::fmt;
use std::num::NonZeroU16;

pub const CHUNK_SAMPLES: usize = 65_536;
pub const MIN_SAMPLE_RATE: u32 = 1_000;
pub const MAX_SAMPLE_RATE: u32 = 768_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SampleFormat {
    U8,
    S16,
    S24,
    S32,
    F32,
    F64,
}

impl SampleFormat {
    pub const fn bytes(self) -> usize {
        match self {
            Self::U8 => 1,
            Self::S16 => 2,
            Self::S24 => 3,
            Self::S32 | Self::F32 => 4,
            Self::F64 => 8,
        }
    }

    pub const fn bits(self) -> u16 {
        self.bytes() as u16 * 8
    }

    pub const fn precision(self) -> u16 {
        match self {
            Self::F32 => 24,
            Self::F64 => 53,
            other => other.bits(),
        }
    }
}

impl fmt::Display for SampleFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::F32 => f.write_str("32-bit float"),
            Self::F64 => f.write_str("64-bit float"),
            other => write!(f, "{}-bit", other.bits()),
        }
    }
}

pub(crate) const CENTRE_FOUR_MASK: u32 = 0x107;
pub(super) const SIX_ONE_SIDE_MASK: u32 = 0x70F;
pub(super) const SIX_ONE_BACK_MASK: u32 = 0x13F;
const SEVEN_ONE_FRONT_MASK: u32 = 0xFF;
const FRONT_LEFT_MASK: u32 = 0x1;

pub(super) const fn default_mask(channels: u16) -> u32 {
    match channels {
        1 => 0x4,
        2 => 0x3,
        3 => 0x7,
        4 => 0x33,
        5 => 0x37,
        6 => 0x3F,
        7 => SIX_ONE_BACK_MASK,
        8 => 0x63F,
        _ => 0,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Speakers {
    Usual,
    CentreFour,
    SixOneSide,
    SevenOneFront,
    Other(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ChannelLayout {
    channels: NonZeroU16,
    speakers: Speakers,
}

impl ChannelLayout {
    pub const MONO: Self = Self::plain(NonZeroU16::MIN);
    pub const STEREO: Self = Self::plain(NonZeroU16::new(2).unwrap());
    pub const CENTRE_FOUR: Self = Self {
        channels: NonZeroU16::new(4).unwrap(),
        speakers: Speakers::CentreFour,
    };
    pub const SIX_ONE_SIDE: Self = Self {
        channels: NonZeroU16::new(7).unwrap(),
        speakers: Speakers::SixOneSide,
    };
    pub const SEVEN_ONE_FRONT: Self = Self {
        channels: NonZeroU16::new(8).unwrap(),
        speakers: Speakers::SevenOneFront,
    };

    const fn plain(channels: NonZeroU16) -> Self {
        Self {
            channels,
            speakers: Speakers::Usual,
        }
    }

    pub fn new(channels: u16) -> Option<Self> {
        NonZeroU16::new(channels).map(Self::plain)
    }

    pub const fn channels(self) -> u16 {
        self.channels.get()
    }

    pub const fn is_centre_four(self) -> bool {
        matches!(self.speakers, Speakers::CentreFour)
    }

    pub(super) fn with_mask(channels: u16, mask: u32) -> Option<Self> {
        match (channels, mask) {
            (4, CENTRE_FOUR_MASK) => Some(Self::CENTRE_FOUR),
            (7, SIX_ONE_SIDE_MASK) => Some(Self::SIX_ONE_SIDE),
            (8, SEVEN_ONE_FRONT_MASK) => Some(Self::SEVEN_ONE_FRONT),
            (1, FRONT_LEFT_MASK) => Self::new(channels),
            _ => Self::new(channels).map(|plain| {
                if mask != default_mask(channels) && mask.count_ones() == u32::from(channels) {
                    Self {
                        speakers: Speakers::Other(mask),
                        ..plain
                    }
                } else {
                    plain
                }
            }),
        }
    }

    pub(super) const fn other_seven_mask(self) -> Option<u32> {
        match self.speakers {
            Speakers::Other(mask) if self.channels() == 7 => Some(mask),
            _ => None,
        }
    }

    pub(super) const fn named_mask(self) -> Option<u32> {
        match self.speakers {
            Speakers::CentreFour => Some(CENTRE_FOUR_MASK),
            Speakers::SevenOneFront => Some(SEVEN_ONE_FRONT_MASK),
            Speakers::Other(mask) => Some(mask),
            Speakers::Usual | Speakers::SixOneSide => None,
        }
    }

    pub const fn is_six_one_side(self) -> bool {
        matches!(self.speakers, Speakers::SixOneSide)
    }

    pub const fn is_seven_one_front(self) -> bool {
        matches!(self.speakers, Speakers::SevenOneFront)
    }
}

impl fmt::Display for ChannelLayout {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.channels() {
            1 => f.write_str("mono"),
            2 => f.write_str("stereo"),
            6 => f.write_str("5.1"),
            8 => f.write_str("7.1"),
            n => write!(f, "{n} channels"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PcmSpec {
    pub sample_rate: u32,
    pub layout: ChannelLayout,
    pub format: SampleFormat,
}

impl PcmSpec {
    pub fn channels(&self) -> usize {
        usize::from(self.layout.channels())
    }

    pub fn frame_bytes(&self) -> usize {
        self.channels() * self.format.bytes()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PcmChunk {
    spec: PcmSpec,
    data: Vec<u8>,
}

impl PcmChunk {
    pub fn new(spec: PcmSpec, data: Vec<u8>) -> Option<Self> {
        data.len()
            .is_multiple_of(spec.frame_bytes())
            .then_some(Self { spec, data })
    }

    pub fn spec(&self) -> PcmSpec {
        self.spec
    }

    pub fn frames(&self) -> usize {
        self.data.len() / self.spec.frame_bytes()
    }

    pub fn bytes(&self) -> &[u8] {
        &self.data
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.data
    }
}
