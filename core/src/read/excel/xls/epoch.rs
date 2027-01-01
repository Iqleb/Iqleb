use std::collections::HashMap;

use calamine::{Data, Range};

use super::guard::walk;
use super::index::Index;
use super::{is_formula, u16_at, u32_at, Path, Stream, FORMAT, XF};
use crate::read::excel::styles::date_only_format;
use crate::IqlebError;

const DATEMODE: u16 = 0x0022;
const NUMBER: u16 = 0x0203;
const RK: u16 = 0x027E;
const MULRK: u16 = 0x00BD;
const LONGEST_FORMAT: usize = 1024;
const EPOCH_DATE: &str = "1904-01-01";

#[derive(Default)]
pub(super) struct Styles {
    pub(super) date1904: bool,
    formats: HashMap<u16, bool>,
    xfs: Vec<u16>,
}

impl Styles {
    fn date_only(&self, xf: u16) -> bool {
        self.xfs.get(usize::from(xf)).is_some_and(|format| {
            self.formats
                .get(format)
                .copied()
                .unwrap_or_else(|| date_only_format(u32::from(*format), None))
        })
    }
}

fn format_text(body: &[u8], biff8: bool) -> Option<String> {
    if !biff8 {
        let count = usize::from(*body.get(2)?);
        return Some(
            body.get(3..)?
                .iter()
                .take(count)
                .map(|b| char::from(*b))
                .collect(),
        );
    }
    let count = usize::from(u16_at(body, 2)?);
    let text = body.get(5..)?;
    if *body.get(4)? & 1 == 1 {
        let units: Vec<u16> = text
            .as_chunks::<2>()
            .0
            .iter()
            .take(count)
            .filter_map(|pair| u16_at(pair, 0))
            .collect();
        Some(String::from_utf16_lossy(&units))
    } else {
        Some(text.iter().take(count).map(|b| char::from(*b)).collect())
    }
}

pub(super) fn read_styles(stream: &mut Stream<'_>, biff8: bool) -> Styles {
    let mut styles = Styles::default();
    walk(stream, 0, |stream, kind, length| {
        match kind {
            DATEMODE if length >= 2 => {
                let mut mode = [0; 2];
                stream.read(&mut mode)?;
                styles.date1904 = u16_at(&mode, 0)? == 1;
            }
            FORMAT if length >= 5 => {
                let mut body = vec![0; length.min(LONGEST_FORMAT)];
                stream.read(&mut body)?;
                let index = u16_at(&body, 0)?;
                let date_only = date_only_format(0, Some(&format_text(&body, biff8)?));
                styles.formats.insert(index, date_only);
            }
            XF if length >= 4 => {
                let mut head = [0; 4];
                stream.read(&mut head)?;
                styles.xfs.push(u16_at(&head, 2)?);
            }
            _ => {}
        }
        Some(())
    });
    styles
}

fn zero_rk(rk: Option<u32>) -> bool {
    rk.is_some_and(|rk| rk & !3 == 0)
}

fn zero_dates(stream: &mut Stream<'_>, start: u64, styles: &Styles) -> Vec<(u32, u32)> {
    let mut found = Vec::new();
    walk(stream, start, |stream, kind, length| {
        if !(matches!(kind, NUMBER | RK | MULRK) || is_formula(kind)) || length < 10 {
            return Some(());
        }
        if kind == MULRK {
            let mut body = vec![0; length.min(u16::MAX as usize)];
            stream.read(&mut body)?;
            let (row, first) = (u32::from(u16_at(&body, 0)?), u32::from(u16_at(&body, 2)?));
            let cells = body[4..length - 2].as_chunks::<6>().0;
            for (offset, cell) in (0..).zip(cells) {
                if zero_rk(u32_at(cell, 2)) && styles.date_only(u16_at(cell, 0)?) {
                    found.push((row, first + offset));
                }
            }
            return Some(());
        }
        let mut cell = [0; 14];
        stream.read(&mut cell[..length.min(14)])?;
        let zero = if kind == RK {
            zero_rk(u32_at(&cell, 6))
        } else {
            length >= 14 && f64::from_le_bytes(cell[6..].try_into().ok()?) == 0.0
        };
        if zero && styles.date_only(u16_at(&cell, 4)?) {
            found.push((u32::from(u16_at(&cell, 0)?), u32::from(u16_at(&cell, 2)?)));
        }
        Some(())
    });
    found
}

fn collect(path: &Path, sheet: &str, index: Option<&Index>) -> Result<Vec<(u32, u32)>, IqlebError> {
    let Some(index) = index.filter(|index| index.styles.date1904) else {
        return Ok(Vec::new());
    };
    let found = index.in_sheet(path, sheet, |stream, start| {
        Some(zero_dates(stream, start, &index.styles))
    })?;
    Ok(found.unwrap_or_default())
}

pub(in crate::read::excel) fn restore(
    path: &Path,
    sheet: &str,
    index: Option<&Index>,
    range: &mut Range<Data>,
) -> Result<(), IqlebError> {
    for position in collect(path, sheet, index)? {
        if matches!(range.get_value(position), Some(Data::DateTime(edt)) if edt.is_datetime() && edt.as_f64() == 0.0)
        {
            range.set_value(position, Data::DateTimeIso(EPOCH_DATE.to_string()));
        }
    }
    Ok(())
}
