use orc_rust::proto::column_encoding::Kind as EncodingKind;
use orc_rust::proto::stream::Kind;
use orc_rust::reader::ChunkReader;
use orc_rust::schema::{DataType, RootDataType};
use orc_rust::stripe::StripeMetadata;
use std::collections::HashMap;
use std::io::Read;
use std::path::Path;

use super::admission::{read_stream, StripeLimits};
use super::chunks::GuardedFile;
use super::errors::undecodable;
use super::list_elements::stripe_footer;
use super::stream_sets::present_is_all_zero;
use crate::IqlebError;

#[derive(Clone, Copy)]
pub(super) enum Shape {
    Fixed,
    DirectOnly,
    Text,
}

pub(super) fn column_shapes(root: &RootDataType) -> HashMap<u32, Shape> {
    let mut shapes = HashMap::new();
    for child in root.children() {
        collect(child.data_type(), &mut shapes);
    }
    shapes
}

fn collect(data_type: &DataType, shapes: &mut HashMap<u32, Shape>) {
    let column = u32::try_from(data_type.column_index()).unwrap_or(u32::MAX);
    match data_type {
        DataType::String { .. }
        | DataType::Varchar { .. }
        | DataType::Char { .. }
        | DataType::Binary { .. } => {
            shapes.insert(column, Shape::Text);
        }
        DataType::List { child, .. } => collect(child, shapes),
        DataType::Map { key, value, .. } => {
            collect(key, shapes);
            collect(value, shapes);
        }
        DataType::Struct { children, .. } => {
            for child in children {
                collect(child.data_type(), shapes);
            }
        }
        DataType::Union { variants, .. } => {
            for variant in variants {
                collect(variant, shapes);
            }
        }
        DataType::Boolean { .. }
        | DataType::Byte { .. }
        | DataType::Float { .. }
        | DataType::Double { .. } => {
            shapes.insert(column, Shape::DirectOnly);
        }
        _ => {
            shapes.insert(column, Shape::Fixed);
        }
    }
}

#[derive(Default)]
struct Streams {
    present: Option<(u64, u64)>,
    data: Option<u64>,
    dictionary: u64,
    length: bool,
}

pub(super) fn check_stream_layout(
    reader: &GuardedFile,
    path: &Path,
    info: &StripeMetadata,
    compression: u64,
    shapes: &HashMap<u32, Shape>,
    limits: &StripeLimits,
) -> Result<(), IqlebError> {
    let Some((footer, _held)) = stripe_footer(reader, path, info, compression, limits)? else {
        return Ok(());
    };
    for (column, encoding) in footer.columns.iter().enumerate() {
        let direct_only = u32::try_from(column)
            .is_ok_and(|column| matches!(shapes.get(&column), Some(Shape::DirectOnly)));
        if direct_only && encoding.kind() != EncodingKind::Direct {
            return Err(undecodable(path));
        }
    }
    let mut at = info.offset();
    let mut columns: HashMap<u32, Streams> = HashMap::new();
    for stream in &footer.streams {
        if stream.column.is_none() {
            return Err(undecodable(path));
        }
        let (kind, length) = (stream.kind(), stream.length());
        if compression != 0
            && !matches!(kind, Kind::EncryptedIndex | Kind::EncryptedData)
            && !chunks_tile(reader, at, length)
        {
            return Err(undecodable(path));
        }
        let seen = columns.entry(stream.column()).or_default();
        match kind {
            Kind::Present => seen.present = Some((at, length)),
            Kind::Data => seen.data = Some(length),
            Kind::DictionaryData => seen.dictionary = length,
            Kind::Length => seen.length = true,
            _ => {}
        }
        at = at.saturating_add(length);
    }
    for (column, seen) in &columns {
        let consistent = match shapes.get(column) {
            Some(Shape::Text) => {
                seen.length || (seen.data.unwrap_or(0) == 0 && seen.dictionary == 0)
            }
            Some(Shape::Fixed | Shape::DirectOnly) if seen.data.is_none() => match seen.present {
                Some(at) => read_stream(reader, path, compression, limits.ceiling, limits, at)?
                    .is_some_and(|(plain, _held)| present_is_all_zero(&plain)),
                None => true,
            },
            _ => true,
        };
        if !consistent {
            return Err(undecodable(path));
        }
    }
    Ok(())
}

fn chunks_tile(reader: &GuardedFile, offset: u64, length: u64) -> bool {
    let Ok(mut file) = reader.get_read(offset) else {
        return false;
    };
    let mut at = 0u64;
    while at < length {
        let mut header = [0u8; 3];
        if length - at < 3 || file.read_exact(&mut header).is_err() {
            return false;
        }
        let body = u64::from(u32::from_le_bytes([header[0], header[1], header[2], 0]) >> 1);
        at += 3 + body;
        if at > length || file.seek_relative(body as i64).is_err() {
            return false;
        }
    }
    true
}
