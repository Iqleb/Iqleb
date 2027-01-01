use arrow::datatypes::DataType;
use std::cmp::Ordering;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Order {
    #[default]
    Natural,
    Decimal,
    Duration,
}

impl Order {
    pub(crate) fn of(source: &DataType) -> Self {
        match crate::read::decoded_type(source) {
            DataType::Decimal32(..)
            | DataType::Decimal64(..)
            | DataType::Decimal128(..)
            | DataType::Decimal256(..) => Order::Decimal,
            DataType::Duration(_) => Order::Duration,
            _ => Order::Natural,
        }
    }
}

fn split_decimal(text: &str) -> Option<(bool, &str, &str)> {
    let (negative, unsigned) = text
        .strip_prefix('-')
        .map_or((false, text), |rest| (true, rest));
    let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
    let digits = |part: &str| part.bytes().all(|b| b.is_ascii_digit());
    if (whole.is_empty() && fraction.is_empty()) || !digits(whole) || !digits(fraction) {
        return None;
    }
    let whole = whole.trim_start_matches('0');
    let fraction = fraction.trim_end_matches('0');
    let negative = negative && !(whole.is_empty() && fraction.is_empty());
    Some((negative, whole, fraction))
}

pub(super) fn compare_decimals(a: &str, b: &str) -> Option<Ordering> {
    let (a_negative, a_whole, a_fraction) = split_decimal(a)?;
    let (b_negative, b_whole, b_fraction) = split_decimal(b)?;
    if a_negative != b_negative {
        return Some(if a_negative {
            Ordering::Less
        } else {
            Ordering::Greater
        });
    }
    let magnitude = a_whole
        .len()
        .cmp(&b_whole.len())
        .then_with(|| a_whole.cmp(b_whole))
        .then_with(|| a_fraction.cmp(b_fraction));
    Some(if a_negative {
        magnitude.reverse()
    } else {
        magnitude
    })
}

pub(super) fn duration_nanos(text: &str) -> Option<i128> {
    let (sign, unsigned) = text.strip_prefix('-').map_or((1, text), |rest| (-1, rest));
    let mut rest = unsigned.strip_prefix("PT")?;
    let mut total = 0i128;
    while !rest.is_empty() {
        let end = rest.find(['H', 'M', 'S'])?;
        let unit: i128 = match rest.as_bytes()[end] {
            b'H' => 3_600_000_000_000,
            b'M' => 60_000_000_000,
            _ => 1_000_000_000,
        };
        let (whole, fraction) = rest[..end].split_once('.').unwrap_or((&rest[..end], ""));
        let fraction = format!("{fraction:0<9}");
        total += whole.parse::<i128>().ok()? * unit
            + fraction.get(..9)?.parse::<i128>().ok()? * unit / 1_000_000_000;
        rest = &rest[end + 1..];
    }
    Some(sign * total)
}
