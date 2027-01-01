use super::metadata::NumberOf;

pub(super) fn number_of(text: &str) -> Option<NumberOf> {
    let (number, total) = match text.split_once('/') {
        Some((number, total)) => (number, Some(total)),
        None => (text, None),
    };
    Some(NumberOf {
        number: number.trim().parse().ok()?,
        total: total.and_then(|total| total.trim().parse().ok()),
    })
}

pub(super) fn number_text(value: &NumberOf) -> String {
    match value.total {
        Some(total) => format!("{}/{total}", value.number),
        None => value.number.to_string(),
    }
}

pub(super) fn year(text: &str) -> Option<u16> {
    let digits: String = text.trim().chars().take(4).collect();
    if digits.len() == 4 && digits.bytes().all(|b| b.is_ascii_digit()) {
        digits.parse().ok()
    } else {
        None
    }
}
