use super::le32;
use crate::archive::entry::Timestamp;
use crate::archive::error::ReadError;
use crate::archive::zip::dos_time::days_from_civil;

pub(super) const SECTOR: u64 = 2048;
const FIXED_BYTES: usize = 33;
pub(super) const MIN_RECORD_BYTES: usize = 34;
const DIRECTORY: u8 = 0x02;
const ASSOCIATED: u8 = 0x04;
const MULTI_EXTENT: u8 = 0x80;

pub(super) fn damaged(reason: &str) -> ReadError {
    ReadError::Damaged(format!("it is not a valid ISO 9660 image: {reason}"))
}

pub(super) struct Record {
    attribute_blocks: u8,
    pub(super) lba: u32,
    pub(super) size: u32,
    pub(super) flags: u8,
    pub(super) interleaved: bool,
    pub(super) name: Vec<u8>,
    pub(super) system_use: Vec<u8>,
    pub(super) recorded: Option<Timestamp>,
}

impl Record {
    pub(super) fn parse(bytes: &[u8], susp_skip: usize) -> Result<Self, ReadError> {
        if bytes.len() < MIN_RECORD_BYTES {
            return Err(damaged(
                "a directory record is shorter than the format allows",
            ));
        }
        let name_len = usize::from(bytes[32]);
        let name_end = FIXED_BYTES + name_len;
        if name_end > bytes.len() {
            return Err(damaged("a directory record's name runs past the record"));
        }
        let start = (name_end + usize::from(name_len.is_multiple_of(2))).min(bytes.len());
        let system_use = bytes[start..].get(susp_skip..).unwrap_or_default().to_vec();
        Ok(Self {
            attribute_blocks: bytes[1],
            lba: le32(bytes, 2),
            size: le32(bytes, 10),
            flags: bytes[25],
            interleaved: bytes[26] != 0 || bytes[27] != 0,
            name: bytes[FIXED_BYTES..name_end].to_vec(),
            system_use,
            recorded: timestamp(&bytes[18..25]),
        })
    }

    pub(super) fn is_directory(&self) -> bool {
        self.flags & DIRECTORY != 0
    }

    pub(super) fn is_associated(&self) -> bool {
        self.flags & ASSOCIATED != 0
    }

    pub(super) fn continues(&self) -> bool {
        self.flags & MULTI_EXTENT != 0
    }

    pub(super) fn is_self_or_parent(&self) -> bool {
        matches!(self.name.as_slice(), [0] | [1])
    }

    pub(super) fn extent_bytes(&self) -> u64 {
        (u64::from(self.lba) + u64::from(self.attribute_blocks)) * SECTOR
    }
}

pub(super) fn timestamp(bytes: &[u8]) -> Option<Timestamp> {
    let [year, month, day, hour, minute, second, zone] = <[u8; 7]>::try_from(bytes).ok()?;
    if month == 0 || month > 12 || day == 0 || day > 31 || hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    let days = days_from_civil(1900 + i64::from(year), u32::from(month), u32::from(day));
    Some(Timestamp {
        seconds: days * 86_400
            + i64::from(hour) * 3600
            + i64::from(minute) * 60
            + i64::from(second)
            - i64::from(zone as i8) * 900,
        nanos: 0,
    })
}

pub(super) fn long_timestamp(bytes: &[u8]) -> Option<Timestamp> {
    let digits = |from: usize, len: usize| -> Option<i64> {
        std::str::from_utf8(bytes.get(from..from + len)?)
            .ok()?
            .parse()
            .ok()
    };
    let (year, month, day) = (digits(0, 4)?, digits(4, 2)?, digits(6, 2)?);
    let (hour, minute, second) = (digits(8, 2)?, digits(10, 2)?, digits(12, 2)?);
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 59
    {
        return None;
    }
    let zone = i64::from(*bytes.get(16)? as i8);
    Some(Timestamp {
        seconds: days_from_civil(year, month as u32, day as u32) * 86_400
            + hour * 3600
            + minute * 60
            + second
            - zone * 900,
        nanos: 0,
    })
}

pub(super) fn plain_name(name: &[u8]) -> (Vec<u8>, Option<u32>) {
    let (name, version) = split_version(name);
    let mut name = name.to_vec();
    if name.last() == Some(&b'.') && name[..name.len() - 1].iter().any(|byte| *byte != b'.') {
        name.pop();
    }
    (name, version)
}

pub(super) fn joliet_name(name: &[u8]) -> Result<(Vec<u8>, Option<u32>), ReadError> {
    if !name.len().is_multiple_of(2) {
        return Err(damaged("a Joliet name has an odd number of bytes"));
    }
    let units = name
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_be_bytes([pair[0], pair[1]]));
    let text = char::decode_utf16(units)
        .collect::<Result<String, _>>()
        .map_err(|_| damaged("a Joliet name is not valid UTF-16"))?;
    let (name, version) = split_version(text.as_bytes());
    Ok((name.to_vec(), version))
}

fn split_version(name: &[u8]) -> (&[u8], Option<u32>) {
    match name.iter().rposition(|byte| *byte == b';') {
        Some(at) if name[at + 1..].iter().all(u8::is_ascii_digit) && at + 1 < name.len() => {
            let digits = std::str::from_utf8(&name[at + 1..]).ok();
            (&name[..at], digits.and_then(|digits| digits.parse().ok()))
        }
        _ => (name, None),
    }
}
