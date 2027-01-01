use std::path::Path;

use super::bmff::BmffDemuxer;
use super::error::{Refusal, VideoError};
use super::limits::VideoLimits;
use super::pipeline::{read_failure, Demuxer};
use super::stream::{Codec, ContainerInfo};
use crate::{cancel, ConversionCancellation, IqlebError};

pub(super) const POSITION_CAPTIONS: &str = "3GPP timed text with recording positions";

const LABELS: [&str; 6] = [
    "gps",
    "latitude",
    "longitude",
    "longtitude",
    "gpslatitude",
    "gpslongitude",
];
const SHORT_LABELS: [&str; 4] = ["lat", "lon", "lng", "long"];
const BETWEEN: [&str; 7] = ["n", "s", "e", "w", "position", "location", "coordinates"];
const NMEA: [&str; 6] = ["$gpgga", "$gprmc", "$gpgll", "$gngga", "$gnrmc", "$gngll"];
const PAIR_GAP: usize = 8;

pub(super) fn set_aside(
    input: &Path,
    info: &mut ContainerInfo,
    limits: &VideoLimits,
    cancellation: &ConversionCancellation,
) -> Result<(), VideoError> {
    let captions =
        |info: &ContainerInfo, stream: usize| info.streams[stream].codec == Codec::TimedText;
    let mut unread = (0..info.streams.len())
        .filter(|stream| captions(info, *stream))
        .count();
    if unread == 0 {
        return Ok(());
    }
    let input_bytes = std::fs::metadata(input)
        .map_err(|error| IqlebError::io(input, error))?
        .len();
    let failure = |error| read_failure(input, error);
    let mut demuxer = BmffDemuxer::open(input, limits).map_err(failure)?;
    for stream in 0..info.streams.len() {
        if !captions(info, stream) {
            demuxer.skip(stream);
        }
    }
    let mut read = 0_u64;
    while read <= input_bytes && unread > 0 {
        cancellation.checkpoint(input, cancel::DECODE)?;
        if !demuxer.holds_packet() {
            if demuxer.load_fragment().map_err(failure)? {
                if demuxer.fragment_samples() > limits.max_packets {
                    return Err(VideoError::Refused(Refusal::Packets {
                        path: input.display().to_string(),
                        limit: limits.max_packets,
                    }));
                }
                continue;
            }
            break;
        }
        let Some(packet) = demuxer.next_packet().map_err(failure)? else {
            break;
        };
        read += packet.data.len() as u64;
        if holds_position(&caption_text(&packet.data)) {
            if let Some(stream) = info.streams.get_mut(packet.stream) {
                stream.codec = Codec::Other(POSITION_CAPTIONS.to_string());
            }
            demuxer.skip(packet.stream);
            unread -= 1;
        }
    }
    Ok(())
}

fn caption_text(sample: &[u8]) -> String {
    let Some((length, rest)) = sample.split_first_chunk::<2>() else {
        return String::new();
    };
    let text = &rest[..rest.len().min(usize::from(u16::from_be_bytes(*length)))];
    let wide = |decode: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = text[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| decode(*pair))
            .collect();
        String::from_utf16_lossy(&units)
    };
    match text {
        [0xFE, 0xFF, ..] => wide(u16::from_be_bytes),
        [0xFF, 0xFE, ..] => wide(u16::from_le_bytes),
        _ => String::from_utf8_lossy(text).into_owned(),
    }
}

struct Number<'a> {
    before: &'a str,
    value: f64,
    decimals: usize,
}

fn numbers(text: &str) -> (Vec<Number<'_>>, &str) {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find(|c: char| c.is_ascii_digit()) {
        let digits = &rest[start..];
        let whole = digits
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(digits.len());
        let decimals = digits[whole..].strip_prefix('.').map_or(0, |fraction| {
            fraction
                .find(|c: char| !c.is_ascii_digit())
                .unwrap_or(fraction.len())
        });
        let end = whole + if decimals > 0 { decimals + 1 } else { 0 };
        found.push(Number {
            before: &rest[..start],
            value: digits[..end].parse().unwrap_or(f64::MAX),
            decimals,
        });
        rest = &digits[end..];
    }
    (found, rest)
}

pub(super) fn holds_position(text: &str) -> bool {
    let text = text.to_lowercase();
    if NMEA.iter().any(|sentence| text.contains(sentence)) {
        return true;
    }
    let (numbers, tail) = numbers(&text);
    numbers.iter().enumerate().any(|(index, number)| {
        let next = numbers.get(index + 1);
        let after = numbers.get(index + 2).map_or(tail, |later| later.before);
        is_labelled(number)
            || next.is_some_and(|next| is_pair(number, next) || is_degrees(next, after))
    })
}

fn is_labelled(number: &Number<'_>) -> bool {
    let label = number
        .before
        .rsplit(|c: char| !c.is_alphanumeric())
        .find(|word| !word.is_empty() && !BETWEEN.contains(word))
        .unwrap_or_default();
    let decimals = if LABELS.contains(&label) {
        2
    } else if SHORT_LABELS.contains(&label) {
        4
    } else {
        return false;
    };
    number.decimals >= decimals && number.value <= 180.0
}

fn is_pair(first: &Number<'_>, second: &Number<'_>) -> bool {
    [first, second]
        .iter()
        .all(|number| number.decimals >= 4 && number.value <= 180.0)
        && second.before.chars().count() <= PAIR_GAP
        && second
            .before
            .chars()
            .all(|c| !c.is_alphanumeric() || matches!(c, 'n' | 's' | 'e' | 'w' | 'x' | 'y'))
}

fn is_degrees(minutes: &Number<'_>, after: &str) -> bool {
    minutes.before.trim() == "\u{b0}"
        && minutes.value < 60.0
        && after
            .trim_start()
            .starts_with(['\'', '\u{2032}', '\u{2019}'])
}

#[cfg(test)]
mod tests;
