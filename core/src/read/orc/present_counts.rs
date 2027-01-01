use orc_rust::proto::column_encoding::Kind as EncodingKind;
use orc_rust::proto::stream::Kind;
use orc_rust::proto::StripeFooter;
use orc_rust::schema::{DataType, RootDataType};
use orc_rust::stripe::StripeMetadata;
use std::collections::HashMap;
use std::path::Path;

use super::admission::{read_stream, StripeLimits};
use super::chunks::GuardedFile;
use super::errors::{column_undecodable, undecodable};
use super::length_runs::each_length;
use super::list_elements::stripe_footer;
use crate::read::guard::Charge;
use crate::IqlebError;

struct Walk<'a> {
    reader: &'a GuardedFile,
    path: &'a Path,
    compression: u64,
    limits: &'a StripeLimits,
    footer: StripeFooter,
    streams: HashMap<(u32, Kind), (u64, u64)>,
}

pub(super) fn check_present_streams(
    reader: &GuardedFile,
    path: &Path,
    info: &StripeMetadata,
    compression: u64,
    root: &RootDataType,
    limits: &StripeLimits,
) -> Result<(), IqlebError> {
    let Some((footer, _held)) = stripe_footer(reader, path, info, compression, limits)? else {
        return Ok(());
    };
    let mut at = info.offset();
    let mut streams = HashMap::new();
    for stream in &footer.streams {
        streams
            .entry((stream.column(), stream.kind()))
            .or_insert((at, stream.length()));
        at = at.saturating_add(stream.length());
    }
    let walk = Walk {
        reader,
        path,
        compression,
        limits,
        footer,
        streams,
    };
    let rows = match walk.present(0, info.number_of_rows())? {
        Present::Rows(rows) => rows,
        Present::Unread => return Ok(()),
        Present::Short => return Err(undecodable(path)),
    };
    for child in root.children() {
        walk.column(child.data_type(), rows, child.name().to_owned())?;
    }
    Ok(())
}

enum Present {
    Rows(u64),
    Unread,
    Short,
}

impl Walk<'_> {
    fn column(&self, data_type: &DataType, rows: u64, name: String) -> Result<(), IqlebError> {
        let column = u32::try_from(data_type.column_index()).unwrap_or(u32::MAX);
        let rows = match self.present(column, rows)? {
            Present::Rows(rows) => rows,
            Present::Unread => return Ok(()),
            Present::Short => return Err(column_undecodable(self.path, name)),
        };
        match data_type {
            DataType::Struct { children, .. } => {
                for child in children {
                    self.column(child.data_type(), rows, format!("{name}.{}", child.name()))?;
                }
            }
            DataType::List { child, .. } => {
                if let Some(items) = self.items(column, rows)? {
                    self.column(child, items, name)?;
                }
            }
            DataType::Map { key, value, .. } => {
                if let Some(items) = self.items(column, rows)? {
                    self.column(key, items, name.clone())?;
                    self.column(value, items, name)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn present(&self, column: u32, rows: u64) -> Result<Present, IqlebError> {
        let Some((plain, _held)) = self.stream(column, Kind::Present)? else {
            return Ok(if self.streams.contains_key(&(column, Kind::Present)) {
                Present::Unread
            } else {
                Present::Rows(rows)
            });
        };
        Ok(present_rows(&plain, rows).map_or(Present::Short, Present::Rows))
    }

    fn items(&self, column: u32, rows: u64) -> Result<Option<u64>, IqlebError> {
        let Some(encoding) = self.footer.columns.get(column as usize) else {
            return Ok(None);
        };
        let wide = matches!(
            encoding.kind(),
            EncodingKind::DirectV2 | EncodingKind::DictionaryV2
        );
        let Some((plain, _held)) = self.stream(column, Kind::Length)? else {
            return Ok(None);
        };
        let (mut seen, mut items) = (0u64, 0u64);
        each_length(&plain, wide, |length| {
            seen += 1;
            items = items.saturating_add(length);
            seen < rows
        });
        Ok((seen == rows).then_some(items))
    }

    fn stream(&self, column: u32, kind: Kind) -> Result<Option<(Vec<u8>, Charge)>, IqlebError> {
        let Some(&at) = self.streams.get(&(column, kind)) else {
            return Ok(None);
        };
        let limits = self.limits;
        read_stream(
            self.reader,
            self.path,
            self.compression,
            limits.ceiling,
            limits,
            at,
        )
    }
}

struct Bits {
    rows: u64,
    seen: u64,
    set: u64,
}

impl Bits {
    fn take(&mut self, byte: u8, count: u64) {
        let whole = count.min((self.rows - self.seen) / 8);
        self.set += u64::from(byte.count_ones()) * whole;
        self.seen += 8 * whole;
        let part = self.rows - self.seen;
        if whole < count && part > 0 {
            self.set += u64::from((byte >> (8 - part)).count_ones());
            self.seen += part;
        }
    }
}

pub(super) fn present_rows(plain: &[u8], rows: u64) -> Option<u64> {
    let mut bits = Bits {
        rows,
        seen: 0,
        set: 0,
    };
    let mut at = 0usize;
    while bits.seen < rows {
        let control = *plain.get(at)? as i8;
        at += 1;
        if control >= 0 {
            bits.take(*plain.get(at)?, u64::from(control as u8) + 3);
            at += 1;
        } else {
            let length = usize::from(control.unsigned_abs());
            for byte in plain.get(at..at + length)? {
                bits.take(*byte, 1);
            }
            at += length;
        }
    }
    Some(bits.set)
}
