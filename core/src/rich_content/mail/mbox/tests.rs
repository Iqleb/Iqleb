use super::*;
use crate::test_support::Xorshift;

type Found = Vec<(Range<usize>, bool)>;

fn listed(bytes: &[u8]) -> (u64, Found) {
    STEPS.with(|steps| steps.set(0));
    let segments = split(bytes, &Control::new(&|| false)).unwrap();
    let steps = STEPS.with(|steps| steps.get());
    let found = segments
        .into_iter()
        .map(|segment| (segment.range, segment.framed))
        .collect();
    (steps, found)
}

fn direct_framed_end(bytes: &[u8], start: usize) -> Option<(usize, usize)> {
    let (headers, body) = header::parse(&bytes[start..], false).ok()?;
    let length: usize = std::str::from_utf8(headers.raw("content-length")?)
        .ok()?
        .trim()
        .parse()
        .ok()?;
    let separator = next_separator(bytes, start);
    if start + body > separator {
        return None;
    }
    let end = start.checked_add(body)?.checked_add(length)?;
    if end <= start || end > bytes.len() {
        return None;
    }
    let next = skip_blank_lines(bytes, end);
    (next == bytes.len() || bytes[next..].starts_with(SEPARATOR)).then_some((end, next))
}

fn direct(bytes: &[u8]) -> Found {
    let mut found = Vec::new();
    let mut at = skip_blank_lines(bytes, 0);
    while at < bytes.len() {
        let start = if bytes[at..].starts_with(SEPARATOR) {
            line_end(bytes, at)
        } else {
            at
        };
        let (end, framed, next) = match direct_framed_end(bytes, start) {
            Some((end, next)) => (end, true, next),
            None => {
                let end = next_separator(bytes, start);
                (end, false, end)
            }
        };
        found.push((start..end, framed));
        at = skip_blank_lines(bytes, next);
    }
    found
}

fn mbox_reader_family(seed: usize, n: usize) -> Vec<u8> {
    let blank = "\n".repeat(n * 8);
    let mut out = String::new();
    for at in 0..n {
        let rest = (n - at) * 40 + at % 7 * seed;
        let (field, gap) = match seed {
            0 | 1 => (format!("Content-Length: {rest:08}"), "\n\n"),
            2 => (format!("Content-Length: {:08}", 1), "\n\nx"),
            _ => (format!("Subject: {rest:08}"), "\n\r\r\n"),
        };
        out.push_str(&format!("From a\n{field}{gap}"));
    }
    out.push_str(&blank);
    out.push_str(&"x".repeat(n * 8));
    out.into_bytes()
}

#[test]
fn split_steps_are_linear_in_the_count() {
    for seed in 0..4 {
        let (small, found) = listed(&mbox_reader_family(seed, 100));
        assert_eq!(found.len(), 100, "seed {seed}");
        let (large, found) = listed(&mbox_reader_family(seed, 800));
        assert_eq!(found.len(), 800, "seed {seed}");
        assert!(large <= 8 * small + 4096, "seed {seed}: {small} -> {large}");
    }
}

#[test]
fn split_agrees_with_reading_every_message_directly() {
    let mut random = Xorshift(0x9E37_79B9);
    let mut framed = 0;
    for _ in 0..80_000 {
        let mut text = String::new();
        for _ in 0..random.index(16) + 1 {
            match random.index(11) {
                0..=2 => text.push_str("From a\n"),
                3 => text.push_str(&format!("Content-Length: {}\n", random.index(60))),
                4 => text.push_str("Subject: a\r\n"),
                5 => text.push_str("\r\n"),
                6 => text.push_str("body\n"),
                7 => text.push_str("From b"),
                8 => text.push('\r'),
                9 => text.push_str("\r\r\n"),
                _ => text.push('\n'),
            }
        }
        let expected = direct(text.as_bytes());
        if expected.is_empty() {
            continue;
        }
        framed += expected.iter().filter(|(_, framed)| *framed).count();
        assert_eq!(listed(text.as_bytes()).1, expected, "{text:?}");
    }
    assert!(framed > 1000, "{framed}");
}

#[test]
fn the_reader_family_agrees_at_every_position() {
    let bytes = b"ab\n\r\n\n\nFrom x\n\rFrom y\n\n";
    let mut blanks = BlankRuns::default();
    STEPS.with(|steps| steps.set(0));
    for at in [5, 2, 6, 3] {
        assert_eq!(blanks.separator_after(bytes, at), Some(7));
    }
    assert_eq!(STEPS.with(|steps| steps.get()), 5);
    assert_eq!(blanks.separator_after(bytes, 7), Some(7));
    assert_eq!(blanks.separator_after(bytes, 0), None);
    assert_eq!(blanks.separator_after(bytes, 13), None);
    assert_eq!(blanks.separator_after(bytes, 21), Some(bytes.len()));
    assert_eq!(
        blanks.separator_after(bytes, bytes.len()),
        Some(bytes.len())
    );
}

#[test]
fn messages_with_odd_line_ends_stay_apart() {
    for length in ["0", "10"] {
        let text = format!("From a\nContent-Length: {length}\n\r\r\nFrom b\nx\n\nFrom c\n");
        let found = listed(text.as_bytes()).1;
        assert_eq!(found, direct(text.as_bytes()));
        assert_eq!(found.len(), 3);
        assert!(found.iter().all(|(_, framed)| !framed));
    }
}
