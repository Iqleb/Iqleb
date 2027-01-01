use super::error::CaptionError;

const MAX_DECIMAL_DIGITS: usize = 18;

#[derive(Clone, Copy)]
pub(super) enum DropMode {
    None,
    Ntsc,
    Pal,
}

#[derive(Clone, Copy)]
pub(super) struct Smpte {
    pub(super) labels_per_second: f64,
    pub(super) frame_rate: f64,
    pub(super) drop_mode: DropMode,
}

impl Smpte {
    fn millis(self, hours: u64, minutes: u64, label_millis: u64, frames: f64) -> Option<u64> {
        let dropped = match self.drop_mode {
            DropMode::None => 0,
            DropMode::Ntsc => (hours * 54 + minutes - minutes / 10) * 2,
            DropMode::Pal => (hours * 27 + minutes / 2 - minutes / 20) * 4,
        };
        let counted = label_millis as f64 * self.labels_per_second / 1000.0 + frames;
        let millis = ((counted - dropped as f64) * 1000.0 / self.frame_rate).round();
        (0.0..u64::MAX as f64)
            .contains(&millis)
            .then_some(millis as u64)
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct Clock {
    pub(super) frame_rate: Option<f64>,
    pub(super) tick_rate: Option<f64>,
    pub(super) smpte: Option<Smpte>,
}

fn digits_only(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

fn decimal(text: &str, unit_millis: u128) -> Option<u64> {
    let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
    (digits_only(whole) && (fraction.is_empty() || digits_only(fraction))).then_some(())?;
    (whole.len() + fraction.len() <= MAX_DECIMAL_DIGITS).then_some(())?;
    let scale = 10u128.pow(fraction.len() as u32);
    let value: u128 = format!("{whole}{fraction}").parse().ok()?;
    u64::try_from((value * unit_millis + scale / 2) / scale).ok()
}

fn per_rate(text: &str, rate: Option<f64>) -> Option<u64> {
    let rate = rate?;
    decimal(text, 1)?;
    let count: f64 = text.parse().ok()?;
    let millis = (count * 1000.0 / rate).round();
    (millis < u64::MAX as f64).then_some(millis as u64)
}

impl Clock {
    fn offset(self, text: &str) -> Option<u64> {
        for (suffix, unit) in [("ms", 1), ("h", 3_600_000), ("m", 60_000), ("s", 1000)] {
            if let Some(number) = text.strip_suffix(suffix) {
                return decimal(number, unit);
            }
        }
        if let Some(number) = text.strip_suffix('f') {
            return per_rate(number, self.frame_rate);
        }
        per_rate(text.strip_suffix('t')?, self.tick_rate)
    }

    fn clock(self, parts: &[&str]) -> Option<u64> {
        let hours = parts[0];
        let minutes = parts[1];
        let (seconds, extra) = match parts.len() {
            4 => (parts[2], Some(parts[3])),
            _ => (parts[2], None),
        };
        let (seconds, fraction) = match extra {
            Some(_) => (seconds, None),
            None => seconds
                .split_once('.')
                .map_or((seconds, None), |(whole, fraction)| (whole, Some(fraction))),
        };
        let valid = digits_only(hours)
            && minutes.len() == 2
            && digits_only(minutes)
            && seconds.len() == 2
            && digits_only(seconds);
        valid.then_some(())?;
        let (hours, minutes, seconds): (u64, u64, u64) = (
            hours.parse().ok()?,
            minutes.parse().ok()?,
            seconds.parse().ok()?,
        );
        (minutes < 60 && seconds < 60 && hours < 1_000_000_000).then_some(())?;
        let whole = ((hours * 60 + minutes) * 60 + seconds) * 1000;
        let part = match (extra, fraction) {
            (Some(frames), _) => {
                let frames = frames.split_once('.').map_or(frames, |(frames, _)| frames);
                if let Some(smpte) = self.smpte {
                    return smpte.millis(hours, minutes, whole, decimal(frames, 1)? as f64);
                }
                per_rate(frames, self.frame_rate)?
            }
            (None, Some(fraction)) => decimal(&format!("0.{fraction}"), 1000)?,
            (None, None) => 0,
        };
        match self.smpte {
            Some(smpte) => smpte.millis(hours, minutes, whole + part, 0.0),
            None => whole.checked_add(part),
        }
    }

    pub(super) fn parse(self, text: &str) -> Result<u64, CaptionError> {
        let text = text.trim();
        let parts: Vec<&str> = text.split(':').collect();
        let parsed = match parts.len() {
            1 => self.offset(text),
            3 | 4 => self.clock(&parts),
            _ => None,
        };
        parsed.ok_or_else(|| CaptionError::BadTtmlTime {
            text: text.chars().take(40).collect(),
        })
    }
}
