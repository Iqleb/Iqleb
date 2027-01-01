use super::error::CaptionError;

pub const MAX_SRT_MILLISECONDS: u64 = ((99 * 60 + 59) * 60 + 59) * 1000 + 999;

const MAX_HOUR_DIGITS: usize = 9;

const MAX_CLOCK_MILLISECONDS: u64 = 999_999_999 * 3_600_000 + 3_599_999;

const MAX_LRC_CENTISECONDS: u64 = (999 * 60 + 59) * 100 + 99;

fn digits(text: &str, min: usize, max: usize) -> Option<u64> {
    (min..=max).contains(&text.len()).then_some(())?;
    text.bytes()
        .all(|byte| byte.is_ascii_digit())
        .then(|| text.parse().ok())?
}

fn clock(hours: u64, minutes: &str, seconds: &str, millis: &str) -> Option<u64> {
    let minutes = digits(minutes, 2, 2).filter(|minutes| *minutes < 60)?;
    let seconds = digits(seconds, 2, 2).filter(|seconds| *seconds < 60)?;
    let millis = digits(millis, 3, 3)?;
    Some(((hours * 60 + minutes) * 60 + seconds) * 1000 + millis)
}

pub(super) fn parse_srt(text: &str) -> Option<u64> {
    let (time, millis) = text.split_once([',', '.'])?;
    let mut parts = time.split(':');
    let hours = digits(parts.next()?, 1, 2)?;
    let minutes = parts.next()?;
    let seconds = parts.next()?;
    parts.next().is_none().then_some(())?;
    clock(hours, minutes, seconds, millis)
}

pub(super) fn parse_vtt(text: &str) -> Option<u64> {
    let (time, millis) = text.split_once('.')?;
    let parts: Vec<&str> = time.split(':').collect();
    match parts.as_slice() {
        [minutes, seconds] => clock(0, minutes, seconds, millis),
        [hours, minutes, seconds] => {
            clock(digits(hours, 2, MAX_HOUR_DIGITS)?, minutes, seconds, millis)
        }
        _ => None,
    }
}

fn split(at: u64) -> (u64, u64, u64, u64) {
    (at / 3_600_000, at / 60_000 % 60, at / 1000 % 60, at % 1000)
}

pub(super) fn format_srt(at: u64) -> Option<String> {
    let (hours, minutes, seconds, millis) = split(at);
    (at <= MAX_SRT_MILLISECONDS)
        .then(|| format!("{hours:02}:{minutes:02}:{seconds:02},{millis:03}"))
}

pub fn format_vtt(at: u64) -> String {
    let (hours, minutes, seconds, millis) = split(at);
    format!("{hours:02}:{minutes:02}:{seconds:02}.{millis:03}")
}

pub(super) fn format_vtt_cue(at: u64) -> Option<String> {
    (at <= MAX_CLOCK_MILLISECONDS).then(|| format_vtt(at))
}

pub const MAX_ASS_CENTISECONDS: u64 = ((9 * 60 + 59) * 60 + 59) * 100 + 99;

pub(super) fn parse_ass(text: &str) -> Option<u64> {
    let (time, fraction) = text.split_once('.')?;
    let mut parts = time.split(':');
    let hours = digits(parts.next()?, 1, 2)?;
    let minutes = digits(parts.next()?, 1, 2).filter(|minutes| *minutes < 60)?;
    let seconds = digits(parts.next()?, 1, 2).filter(|seconds| *seconds < 60)?;
    parts.next().is_none().then_some(())?;
    let millis = digits(fraction, 1, 3)? * 10u64.pow(3 - fraction.len() as u32);
    Some(((hours * 60 + minutes) * 60 + seconds) * 1000 + millis)
}

pub(super) fn centiseconds(at: u64) -> u64 {
    at.saturating_add(5) / 10
}

pub(super) fn format_ass(at: u64) -> Option<String> {
    let centis = centiseconds(at);
    (centis <= MAX_ASS_CENTISECONDS).then(|| {
        format!(
            "{}:{:02}:{:02}.{:02}",
            centis / 360_000,
            centis / 6000 % 60,
            centis / 100 % 60,
            centis % 100
        )
    })
}

pub(super) fn parse_sbv(text: &str) -> Option<u64> {
    let (time, millis) = text.split_once('.')?;
    let mut parts = time.split(':');
    let hours = digits(parts.next()?, 1, MAX_HOUR_DIGITS)?;
    let minutes = parts.next()?;
    let seconds = parts.next()?;
    parts.next().is_none().then_some(())?;
    clock(hours, minutes, seconds, millis)
}

pub(super) fn format_sbv(at: u64) -> String {
    let (hours, minutes, seconds, millis) = split(at);
    format!("{hours}:{minutes:02}:{seconds:02}.{millis:03}")
}

pub(super) fn within_clock_range(
    cue: usize,
    at: u64,
    format: fn(u64) -> String,
) -> Result<String, CaptionError> {
    (at <= MAX_CLOCK_MILLISECONDS)
        .then(|| format(at))
        .ok_or_else(|| CaptionError::BeyondClockRange {
            cue,
            at: format(at),
        })
}

pub(super) fn frames_to_millis(frames: u64, rate: f64) -> u64 {
    (frames as f64 * 1000.0 / rate).round() as u64
}

pub(super) fn millis_to_frames(at: u64, rate: f64) -> u64 {
    (at as f64 * rate / 1000.0).round() as u64
}

pub(super) fn parse_lrc(text: &str) -> Option<u64> {
    let (clock, fraction) = text
        .split_once('.')
        .map_or((text, None), |(clock, fraction)| (clock, Some(fraction)));
    let (minutes, seconds) = clock.split_once(':')?;
    let minutes = digits(minutes, 1, 3)?;
    let seconds = digits(seconds, 1, 2).filter(|seconds| *seconds < 60)?;
    let millis = match fraction {
        None => 0,
        Some(fraction) => digits(fraction, 1, 3)? * 10u64.pow(3 - fraction.len() as u32),
    };
    Some((minutes * 60 + seconds) * 1000 + millis)
}

pub(super) fn format_lrc(at: u64) -> Option<String> {
    let centiseconds = at.checked_add(5)? / 10;
    (centiseconds <= MAX_LRC_CENTISECONDS).then(|| {
        format!(
            "{:02}:{:02}.{:02}",
            centiseconds / 6000,
            centiseconds / 100 % 60,
            centiseconds % 100
        )
    })
}
