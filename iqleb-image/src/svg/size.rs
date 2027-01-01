use std::fmt;

use crate::guard::MAX_IMAGE_DIMENSION;

pub const MIN_SVG_SCALE_MILLI: u32 = 125;
pub const MAX_SVG_SCALE_MILLI: u32 = 64_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SvgSize {
    Scale { milli: u32 },
    Width(u32),
    Height(u32),
}

pub(super) struct Resolved {
    pub factor: f64,
    pub width: f64,
    pub height: f64,
}

impl SvgSize {
    pub fn parse(raw: &str) -> Result<Self, String> {
        let invalid = || {
            format!(
                "a raster size is a scale such as 2x or 1.5x (0.125x to 64x), or a target width or height in pixels such as 800w or 600h (1 to {MAX_IMAGE_DIMENSION}); got '{raw}'"
            )
        };
        let text = raw.trim().to_ascii_lowercase();
        let unit = text.chars().last().ok_or_else(invalid)?;
        let number = &text[..text.len() - unit.len_utf8()];
        let digits = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
        match unit {
            'x' => {
                let (whole, fraction) = number.split_once('.').unwrap_or((number, ""));
                let valid = !whole.is_empty()
                    && digits(whole)
                    && digits(fraction)
                    && fraction.len() <= 3
                    && whole.len() <= 5;
                if !valid {
                    return Err(invalid());
                }
                let milli = whole.parse::<u32>().map_err(|_| invalid())? * 1000
                    + format!("{fraction:0<3}")
                        .parse::<u32>()
                        .map_err(|_| invalid())?;
                if !(MIN_SVG_SCALE_MILLI..=MAX_SVG_SCALE_MILLI).contains(&milli) {
                    return Err(invalid());
                }
                Ok(SvgSize::Scale { milli })
            }
            'w' | 'h' => {
                let pixels = number
                    .parse::<u32>()
                    .ok()
                    .filter(|pixels| digits(number) && (1..=MAX_IMAGE_DIMENSION).contains(pixels))
                    .ok_or_else(invalid)?;
                Ok(if unit == 'w' {
                    SvgSize::Width(pixels)
                } else {
                    SvgSize::Height(pixels)
                })
            }
            _ => Err(invalid()),
        }
    }

    pub(super) fn apply(self, base_width: f64, base_height: f64) -> Resolved {
        match self {
            SvgSize::Scale { milli } => Resolved {
                factor: f64::from(milli) / 1000.0,
                width: base_width * f64::from(milli) / 1000.0,
                height: base_height * f64::from(milli) / 1000.0,
            },
            SvgSize::Width(pixels) => {
                let factor = f64::from(pixels) / base_width;
                Resolved {
                    factor,
                    width: f64::from(pixels),
                    height: base_height * f64::from(pixels) / base_width,
                }
            }
            SvgSize::Height(pixels) => {
                let factor = f64::from(pixels) / base_height;
                Resolved {
                    factor,
                    width: base_width * f64::from(pixels) / base_height,
                    height: f64::from(pixels),
                }
            }
        }
    }
}

impl fmt::Display for SvgSize {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SvgSize::Scale { milli } => {
                let (whole, fraction) = (milli / 1000, milli % 1000);
                if fraction == 0 {
                    write!(f, "{whole}x")
                } else {
                    let fraction = format!("{fraction:03}");
                    write!(f, "{whole}.{}x", fraction.trim_end_matches('0'))
                }
            }
            SvgSize::Width(pixels) => write!(f, "{pixels}w"),
            SvgSize::Height(pixels) => write!(f, "{pixels}h"),
        }
    }
}
