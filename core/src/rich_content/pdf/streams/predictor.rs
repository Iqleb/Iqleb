use super::*;

const MAX_PREALLOCATED_BYTES: usize = 1 << 20;

pub(super) struct Predictor {
    png: bool,
    bytes_per_pixel: usize,
    width: usize,
    row: Vec<u8>,
    previous: Vec<u8>,
}

pub(super) fn predictor_parameter(
    dictionary: &[u8],
    key: &[u8],
    default: i64,
    control: &WorkControl,
) -> Result<i64, SafetyError> {
    let Some(value) = dictionary_value(dictionary, key, control)? else {
        return Ok(default);
    };
    std::str::from_utf8(value)
        .ok()
        .and_then(|value| value.trim().parse().ok())
        .ok_or_else(|| {
            unsupported_content(format!(
                "Flate content stream {} is not an integer",
                String::from_utf8_lossy(key)
            ))
        })
}

impl Predictor {
    pub(super) fn new(
        dictionary: Option<&[u8]>,
        control: &WorkControl,
    ) -> Result<Option<Self>, SafetyError> {
        let Some(dictionary) = dictionary else {
            return Ok(None);
        };
        let predictor = predictor_parameter(dictionary, b"/Predictor", 1, control)?;
        let png = match predictor {
            1 => return Ok(None),
            2 => false,
            10..=15 => true,
            other => {
                return Err(unsupported_content(format!(
                    "Flate content stream /Predictor {other} is not supported; only 1, 2 and 10-15 are read"
                )));
            }
        };
        let positive = |key: &[u8], default| -> Result<u64, SafetyError> {
            u64::try_from(predictor_parameter(dictionary, key, default, control)?)
                .ok()
                .filter(|value| *value > 0)
                .ok_or_else(|| {
                    unsupported_content(format!(
                        "Flate content stream {} must be at least 1",
                        String::from_utf8_lossy(key)
                    ))
                })
        };
        let columns = positive(b"/Columns", 1)?;
        let colors = positive(b"/Colors", 1)?;
        let bits = positive(b"/BitsPerComponent", 8)?;
        if !matches!(bits, 1 | 2 | 4 | 8 | 16) || (!png && bits != 8) {
            return Err(unsupported_content(format!(
                "Flate content stream /BitsPerComponent {bits} is not supported with /Predictor {predictor}"
            )));
        }
        let row = columns
            .saturating_mul(colors)
            .saturating_mul(bits)
            .div_ceil(8);
        if row > MAX_PREDICTOR_ROW_BYTES {
            return Err(SafetyError::limit(
                "pdf-budget",
                "predictor row bytes",
                row,
                MAX_PREDICTOR_ROW_BYTES,
            ));
        }
        let row = row as usize;
        Ok(Some(Self {
            png,
            bytes_per_pixel: if png {
                (colors * bits).div_ceil(8) as usize
            } else {
                colors as usize
            },
            width: row + usize::from(png),
            row: Vec::with_capacity((row + 1).min(MAX_PREALLOCATED_BYTES)),
            previous: vec![0; row],
        }))
    }

    pub(super) fn feed(
        &mut self,
        mut bytes: &[u8],
        sink: &mut StreamSink<'_, '_>,
    ) -> Result<(), SafetyError> {
        while !bytes.is_empty() {
            let take = (self.width - self.row.len()).min(bytes.len());
            self.row.extend_from_slice(&bytes[..take]);
            bytes = &bytes[take..];
            if self.row.len() == self.width {
                self.emit(sink)?;
            }
        }
        Ok(())
    }

    fn emit(&mut self, sink: &mut StreamSink<'_, '_>) -> Result<(), SafetyError> {
        let (tag, data) = if self.png {
            let (tag, data) = self.row.split_first_mut().expect("row has a tag");
            (*tag, data)
        } else {
            (1, &mut self.row[..])
        };
        if tag > 4 {
            return Err(unsupported_content(format!(
                "Flate content stream /Predictor row has invalid PNG filter type {tag}; check /Columns, /Colors and /BitsPerComponent"
            )));
        }
        let step = self.bytes_per_pixel;
        for index in 0..data.len() {
            let (left, upper_left) = match index.checked_sub(step) {
                Some(before) => (data[before], self.previous[before]),
                None => (0, 0),
            };
            let up = self.previous[index];
            let predicted = match tag {
                0 => 0,
                1 => left,
                2 => up,
                3 => ((u16::from(left) + u16::from(up)) / 2) as u8,
                _ => paeth(left, up, upper_left),
            };
            data[index] = data[index].wrapping_add(predicted);
        }
        sink.extend(data)?;
        self.previous.copy_from_slice(data);
        self.row.clear();
        Ok(())
    }

    pub(super) fn finish(&self) -> Result<(), SafetyError> {
        if self.row.is_empty() {
            Ok(())
        } else {
            Err(unsupported_content(
                "Flate content stream ends inside a predictor row; check /Columns, /Colors and /BitsPerComponent",
            ))
        }
    }
}

pub(super) fn paeth(left: u8, up: u8, upper_left: u8) -> u8 {
    let estimate = i16::from(left) + i16::from(up) - i16::from(upper_left);
    let distance = |value: u8| (estimate - i16::from(value)).abs();
    if distance(left) <= distance(up) && distance(left) <= distance(upper_left) {
        left
    } else if distance(up) <= distance(upper_left) {
        up
    } else {
        upper_left
    }
}
