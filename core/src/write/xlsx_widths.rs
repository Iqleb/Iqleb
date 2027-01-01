use arrow::array::{Array, RecordBatch, StringArray};
use arrow::datatypes::{DataType, Schema};

const SAMPLE_ROWS: usize = 1024;
const MIN_WIDTH: f64 = 8.43;
const MAX_WIDTH: usize = 60;
const PADDING: usize = 2;
const DATE_CHARS: usize = 10;
const TIMESTAMP_CHARS: usize = 19;
const NUMBER_CHARS: usize = 20;
const BOOLEAN_CHARS: usize = 5;

pub(super) fn column_widths(schema: &Schema, first: Option<&RecordBatch>) -> Vec<f64> {
    schema
        .fields()
        .iter()
        .enumerate()
        .map(|(col, field)| {
            let body = match field.data_type() {
                DataType::Date32 => DATE_CHARS,
                DataType::Timestamp(..) => TIMESTAMP_CHARS,
                DataType::Int64 | DataType::UInt64 | DataType::Float64 => NUMBER_CHARS,
                DataType::Boolean => BOOLEAN_CHARS,
                _ => first.map_or(0, |batch| sampled_text_width(batch, col)),
            };
            let chars = (text_width(field.name()).max(body) + PADDING).min(MAX_WIDTH);
            (chars as f64).max(MIN_WIDTH)
        })
        .collect()
}

fn sampled_text_width(batch: &RecordBatch, col: usize) -> usize {
    let Some(array) = batch.column(col).as_any().downcast_ref::<StringArray>() else {
        return 0;
    };
    (0..array.len().min(SAMPLE_ROWS))
        .filter(|row| !array.is_null(*row))
        .map(|row| text_width(array.value(row)))
        .max()
        .unwrap_or(0)
}

fn text_width(text: &str) -> usize {
    let mut width = 0;
    for c in text.chars() {
        width += char_width(c);
        if width >= MAX_WIDTH {
            break;
        }
    }
    width
}

fn char_width(c: char) -> usize {
    match c as u32 {
        0..=0x1F
        | 0x7F..=0x9F
        | 0x300..=0x36F
        | 0x483..=0x489
        | 0x591..=0x5BD
        | 0x610..=0x61A
        | 0x64B..=0x65F
        | 0x670
        | 0x6D6..=0x6DC
        | 0x1AB0..=0x1AFF
        | 0x1DC0..=0x1DFF
        | 0x200B..=0x200F
        | 0x20D0..=0x20FF
        | 0xFE00..=0xFE0F
        | 0xFE20..=0xFE2F => 0,
        0x1100..=0x115F
        | 0x2E80..=0xA4CF
        | 0xAC00..=0xD7A3
        | 0xF900..=0xFAFF
        | 0xFE30..=0xFE6F
        | 0xFF00..=0xFF60
        | 0xFFE0..=0xFFE6
        | 0x1F300..=0x1F64F
        | 0x1F680..=0x1F6FF
        | 0x1F900..=0x1FAFF
        | 0x20000..=0x3FFFD => 2,
        _ => 1,
    }
}
