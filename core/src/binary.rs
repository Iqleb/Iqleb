use arrow::array::{
    Array, ArrayRef, BinaryArray, BinaryViewArray, FixedSizeBinaryArray, LargeBinaryArray,
    RecordBatch, StringBuilder,
};
use arrow::datatypes::{DataType, Schema, SchemaRef};
use std::path::Path;
use std::sync::Arc;

use crate::read::BatchSource;
use crate::{Detail, IqlebError};

pub(crate) const BASE64_PREFIX: &str = "base64:";
pub(crate) const TEXT_ESCAPE_PREFIX: &str = "text:";

const MAX_PREALLOCATED_BYTES: usize = 1 << 20;

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub(crate) fn encode(bytes: &[u8]) -> String {
    let encoded_len = bytes.len() / 3 * 4 + usize::from(!bytes.len().is_multiple_of(3)) * 4;
    let mut out =
        String::with_capacity((BASE64_PREFIX.len() + encoded_len).min(MAX_PREALLOCATED_BYTES));
    out.push_str(BASE64_PREFIX);

    let (chunks, remainder) = bytes.as_chunks::<3>();
    for chunk in chunks {
        let bits = u32::from(chunk[0]) << 16 | u32::from(chunk[1]) << 8 | u32::from(chunk[2]);
        out.push(BASE64[((bits >> 18) & 0x3f) as usize] as char);
        out.push(BASE64[((bits >> 12) & 0x3f) as usize] as char);
        out.push(BASE64[((bits >> 6) & 0x3f) as usize] as char);
        out.push(BASE64[(bits & 0x3f) as usize] as char);
    }

    match remainder {
        [] => {}
        [a] => {
            let bits = u32::from(*a) << 16;
            out.push(BASE64[((bits >> 18) & 0x3f) as usize] as char);
            out.push(BASE64[((bits >> 12) & 0x3f) as usize] as char);
            out.push('=');
            out.push('=');
        }
        [a, b] => {
            let bits = u32::from(*a) << 16 | u32::from(*b) << 8;
            out.push(BASE64[((bits >> 18) & 0x3f) as usize] as char);
            out.push(BASE64[((bits >> 12) & 0x3f) as usize] as char);
            out.push(BASE64[((bits >> 6) & 0x3f) as usize] as char);
            out.push('=');
        }
        _ => unreachable!("as_chunks::<3>() leaves at most two bytes"),
    }
    out
}

pub(crate) fn escape_mixed_text(text: &str) -> String {
    if text.starts_with(BASE64_PREFIX) || text.starts_with(TEXT_ESCAPE_PREFIX) {
        format!("{TEXT_ESCAPE_PREFIX}{text}")
    } else {
        text.to_string()
    }
}

pub(crate) fn is_binary(dt: &DataType) -> bool {
    matches!(
        dt,
        DataType::Binary
            | DataType::LargeBinary
            | DataType::BinaryView
            | DataType::FixedSizeBinary(_)
    )
}

pub(crate) fn decode(text: &str) -> Option<Vec<u8>> {
    let bytes = text.as_bytes();
    if !bytes.len().is_multiple_of(4) {
        return None;
    }
    let padding = bytes.iter().rev().take_while(|&&b| b == b'=').count();
    if padding > 2 {
        return None;
    }
    let (data, _) = bytes.split_at(bytes.len() - padding);
    let mut out = Vec::with_capacity((bytes.len() / 4 * 3).min(MAX_PREALLOCATED_BYTES));
    let mut bits = 0u32;
    let mut count = 0u32;
    for &byte in data {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        bits = bits << 6 | u32::from(value);
        count += 1;
        if count == 4 {
            out.extend_from_slice(&bits.to_be_bytes()[1..]);
            bits = 0;
            count = 0;
        }
    }
    match count {
        0 => {}
        2 if bits & 0xf == 0 => out.push((bits >> 4) as u8),
        3 if bits & 0x3 == 0 => out.extend_from_slice(&[(bits >> 10) as u8, (bits >> 2) as u8]),
        _ => return None,
    }
    Some(out)
}

pub(crate) fn encoded_value(array: &dyn Array, row: usize) -> Option<String> {
    if array.is_null(row) {
        return None;
    }
    Some(encode(value(array, row)))
}

pub(crate) fn value(array: &dyn Array, row: usize) -> &[u8] {
    match array.data_type() {
        DataType::Binary => array
            .as_any()
            .downcast_ref::<BinaryArray>()
            .expect("binary array")
            .value(row),
        DataType::LargeBinary => array
            .as_any()
            .downcast_ref::<LargeBinaryArray>()
            .expect("large binary array")
            .value(row),
        DataType::BinaryView => array
            .as_any()
            .downcast_ref::<BinaryViewArray>()
            .expect("binary view array")
            .value(row),
        DataType::FixedSizeBinary(_) => array
            .as_any()
            .downcast_ref::<FixedSizeBinaryArray>()
            .expect("fixed-size binary array")
            .value(row),
        other => panic!("binary value requested for non-binary type {other}"),
    }
}

fn text_schema(schema: &SchemaRef) -> SchemaRef {
    Arc::new(Schema::new_with_metadata(
        schema
            .fields()
            .iter()
            .map(|field| {
                if is_binary(field.data_type()) {
                    field.as_ref().clone().with_data_type(DataType::Utf8)
                } else {
                    field.as_ref().clone()
                }
            })
            .collect::<Vec<_>>(),
        schema.metadata().clone(),
    ))
}

fn text_batch(
    path: &Path,
    schema: &SchemaRef,
    batch: RecordBatch,
) -> Result<RecordBatch, IqlebError> {
    let columns: Vec<ArrayRef> = batch
        .columns()
        .iter()
        .map(|array| {
            if is_binary(array.data_type()) {
                let mut strings = StringBuilder::new();
                for row in 0..array.len() {
                    strings.append_option(encoded_value(array.as_ref(), row));
                }
                Arc::new(strings.finish()) as ArrayRef
            } else {
                array.clone()
            }
        })
        .collect();
    RecordBatch::try_new(schema.clone(), columns).map_err(|e| IqlebError::ReadFailed {
        path: path.display().to_string(),
        detail: Detail::foreign(e),
    })
}

pub(crate) fn prepare_text(source: BatchSource, path: &Path) -> BatchSource {
    if !source
        .schema
        .fields()
        .iter()
        .any(|f| is_binary(f.data_type()))
    {
        return source;
    }
    let schema = text_schema(&source.schema);
    let batch_schema = schema.clone();
    let path_for_iter = path.to_path_buf();
    let batches = source
        .batches
        .map(move |batch| batch.and_then(|batch| text_batch(&path_for_iter, &batch_schema, batch)));
    BatchSource {
        schema,
        batches: Box::new(batches),
        ..source
    }
}

#[cfg(test)]
mod tests;
