pub(super) const HEADER_BYTES: usize = 4;
pub(super) const DECODER_DELAY: u32 = 529;

const MPEG1_KBPS: [u32; 15] = [
    0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
];
const MPEG2_KBPS: [u32; 15] = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];
const MPEG1_RATES: [u32; 3] = [44_100, 48_000, 32_000];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Version {
    Mpeg1,
    Mpeg2,
    Mpeg25,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Header {
    pub version: Version,
    pub layer: u8,
    pub kbps: u32,
    pub rate: u32,
    pub padding: bool,
    pub mono: bool,
}

impl Header {
    pub fn parse(word: u32) -> Option<Self> {
        if word >> 21 != 0x7FF || word & 3 == 2 {
            return None;
        }
        let version = match (word >> 19) & 3 {
            0 => Version::Mpeg25,
            2 => Version::Mpeg2,
            3 => Version::Mpeg1,
            _ => return None,
        };
        let layer = match (word >> 17) & 3 {
            1 => 3,
            2 => 2,
            3 => 1,
            _ => return None,
        };
        let bitrate = ((word >> 12) & 15) as usize;
        let rate = *MPEG1_RATES.get(((word >> 10) & 3) as usize)?;
        let table = if version == Version::Mpeg1 {
            &MPEG1_KBPS
        } else {
            &MPEG2_KBPS
        };
        Some(Self {
            version,
            layer,
            kbps: *table.get(bitrate)?,
            rate: match version {
                Version::Mpeg1 => rate,
                Version::Mpeg2 => rate / 2,
                Version::Mpeg25 => rate / 4,
            },
            padding: (word >> 9) & 1 == 1,
            mono: (word >> 6) & 3 == 3,
        })
    }

    pub fn decodable(&self) -> bool {
        self.layer == 3 && self.kbps != 0
    }

    pub fn len(&self) -> usize {
        let scale = if self.version == Version::Mpeg1 {
            144_000
        } else {
            72_000
        };
        (scale * self.kbps / self.rate) as usize + usize::from(self.padding)
    }

    pub fn samples(&self) -> u32 {
        if self.version == Version::Mpeg1 {
            1152
        } else {
            576
        }
    }

    pub fn channels(&self) -> usize {
        if self.mono {
            1
        } else {
            2
        }
    }

    pub fn matches(&self, other: &Self) -> bool {
        self.version == other.version
            && self.layer == other.layer
            && self.rate == other.rate
            && self.mono == other.mono
    }

    fn side_info(&self) -> usize {
        match (self.version == Version::Mpeg1, self.mono) {
            (true, true) => 17,
            (true, false) => 32,
            (false, true) => 9,
            (false, false) => 17,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Info {
    pub frames: Option<u32>,
    pub bytes: Option<u32>,
    pub delay: u32,
    pub padding: u32,
}

fn u32_at(frame: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(frame.get(at..at + 4)?.try_into().ok()?))
}

pub(super) fn info(frame: &[u8], header: &Header) -> Option<Info> {
    xing(frame, header).or_else(|| vbri(frame))
}

fn xing(frame: &[u8], header: &Header) -> Option<Info> {
    let mut at = HEADER_BYTES + header.side_info();
    if !matches!(frame.get(at..at + 4)?, b"Xing" | b"Info") {
        return None;
    }
    let flags = u32_at(frame, at + 4)?;
    at += 8;
    let mut field = |present: bool, width: usize| {
        let start = at;
        if present {
            at += width;
        }
        present.then(|| u32_at(frame, start)).flatten()
    };
    let frames = field(flags & 1 != 0, 4);
    let bytes = field(flags & 2 != 0, 4);
    field(flags & 4 != 0, 100);
    field(flags & 8 != 0, 4);
    let mut info = Info {
        frames,
        bytes,
        ..Info::default()
    };
    let encoder = frame.get(at..at + 4);
    if matches!(encoder, Some(b"LAME" | b"Lavf" | b"Lavc")) {
        if let Some(packed) = frame.get(at + 21..at + 24) {
            let delay = u32::from(packed[0]) << 4 | u32::from(packed[1]) >> 4;
            let padding = u32::from(packed[1] & 0x0F) << 8 | u32::from(packed[2]);
            info.delay = delay + DECODER_DELAY;
            info.padding = padding.saturating_sub(DECODER_DELAY);
        }
    }
    Some(info)
}

fn vbri(frame: &[u8]) -> Option<Info> {
    let at = HEADER_BYTES + 32;
    if frame.get(at..at + 4)? != b"VBRI" {
        return None;
    }
    Some(Info {
        bytes: u32_at(frame, at + 10),
        frames: u32_at(frame, at + 14),
        ..Info::default()
    })
}
