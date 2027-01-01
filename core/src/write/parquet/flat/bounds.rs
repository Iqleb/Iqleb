use parquet::data_type::ByteArray;
use parquet::file::statistics::{Statistics, ValueStatistics};

const LONGEST_BOUND: usize = 64;

fn next_text(text: &str) -> Option<Vec<u8>> {
    text.char_indices().rev().find_map(|(at, last)| {
        let next = char::from_u32(last as u32 + 1).filter(|c| c.len_utf8() == last.len_utf8())?;
        let mut bytes = text.as_bytes()[..at].to_vec();
        bytes.extend_from_slice(next.encode_utf8(&mut [0; 4]).as_bytes());
        Some(bytes)
    })
}

fn shortened(value: &[u8]) -> Option<&str> {
    if value.len() <= LONGEST_BOUND {
        return None;
    }
    let text = std::str::from_utf8(value).ok()?;
    (0..=LONGEST_BOUND).rev().find_map(|end| text.get(..end))
}

pub(super) fn lower(value: &[u8]) -> (Vec<u8>, bool) {
    match shortened(value) {
        Some(text) => (text.as_bytes().to_vec(), false),
        None => (value.to_vec(), true),
    }
}

pub(super) fn upper(value: &[u8]) -> (Vec<u8>, bool) {
    match shortened(value).and_then(next_text) {
        Some(bytes) => (bytes, false),
        None => (value.to_vec(), true),
    }
}

pub(super) fn bounded(statistics: Statistics) -> Statistics {
    let Statistics::ByteArray(texts) = &statistics else {
        return statistics;
    };
    let (Some(low), Some(high)) = (texts.min_bytes_opt(), texts.max_bytes_opt()) else {
        return statistics;
    };
    let ((low, exact_low), (high, exact_high)) = (lower(low), upper(high));
    Statistics::ByteArray(
        ValueStatistics::new(
            Some(ByteArray::from(low)),
            Some(ByteArray::from(high)),
            None,
            texts.null_count_opt(),
            false,
        )
        .with_min_is_exact(exact_low)
        .with_max_is_exact(exact_high),
    )
}
