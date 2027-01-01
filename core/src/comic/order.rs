use std::cmp::Ordering;

pub(crate) fn natural_cmp(left: &[u8], right: &[u8]) -> Ordering {
    let (left_text, right_text) = (
        String::from_utf8_lossy(left),
        String::from_utf8_lossy(right),
    );
    let mut left_parts = left_text.split('/').filter(|part| !part.is_empty());
    let mut right_parts = right_text.split('/').filter(|part| !part.is_empty());
    loop {
        match (left_parts.next(), right_parts.next()) {
            (Some(a), Some(b)) => match component_cmp(a, b) {
                Ordering::Equal => {}
                other => return other,
            },
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (None, None) => return left.cmp(right),
        }
    }
}

fn component_cmp(left: &str, right: &str) -> Ordering {
    let (mut a, mut b) = (chunks(left), chunks(right));
    loop {
        match (a.next(), b.next()) {
            (Some(x), Some(y)) => match chunk_cmp(x, y) {
                Ordering::Equal => {}
                other => return other,
            },
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (None, None) => return Ordering::Equal,
        }
    }
}

fn chunks(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = text;
    std::iter::from_fn(move || {
        let first = rest.chars().next()?;
        let digits = first.is_ascii_digit();
        let end = rest
            .find(|c: char| c.is_ascii_digit() != digits)
            .unwrap_or(rest.len());
        let (chunk, tail) = rest.split_at(end);
        rest = tail;
        Some(chunk)
    })
}

fn chunk_cmp(left: &str, right: &str) -> Ordering {
    let digit = |text: &str| text.starts_with(|c: char| c.is_ascii_digit());
    match (digit(left), digit(right)) {
        (true, true) => {
            let (a, b) = (left.trim_start_matches('0'), right.trim_start_matches('0'));
            a.len()
                .cmp(&b.len())
                .then_with(|| a.cmp(b))
                .then_with(|| left.len().cmp(&right.len()))
        }
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        (false, false) => left.to_lowercase().cmp(&right.to_lowercase()),
    }
}
