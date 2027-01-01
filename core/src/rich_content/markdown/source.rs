use super::*;

const MAX_PREALLOCATED_BYTES: usize = 1 << 20;

pub(super) fn carriage_returns_to_line_feeds(text: Cow<'_, str>) -> Cow<'_, str> {
    if !text.contains('\r') {
        return text;
    }
    let mut normalized = String::with_capacity(text.len().min(MAX_PREALLOCATED_BYTES));
    let mut copied = 0;
    for (at, _) in text.match_indices('\r') {
        normalized.push_str(&text[copied..at]);
        if !text[at + 1..].starts_with('\n') {
            normalized.push('\n');
        }
        copied = at + 1;
    }
    normalized.push_str(&text[copied..]);
    Cow::Owned(normalized)
}

pub(super) fn followed_by_digit(markdown: &str, range: &Range<usize>) -> bool {
    markdown
        .as_bytes()
        .get(range.end)
        .is_some_and(u8::is_ascii_digit)
}

pub(super) fn without_inserted_escapes<'a>(
    event: Event<'a>,
    markdown: &'a str,
    range: &Range<usize>,
    parsed_len: usize,
) -> Event<'a> {
    match event {
        Event::Code(_) => Event::Code(code_span_text(&markdown[range.clone()]).into()),
        Event::Text(text) if text.len() == parsed_len => {
            Event::Text(markdown[range.clone()].into())
        }
        Event::Start(Tag::Link {
            link_type: link_type @ (LinkType::Autolink | LinkType::Email),
            title,
            id,
            ..
        }) => Event::Start(Tag::Link {
            link_type,
            dest_url: markdown[range.start + 1..range.end - 1].into(),
            title,
            id,
        }),
        other => other,
    }
}

pub(super) fn code_span_text(raw: &str) -> String {
    let ticks = raw.bytes().take_while(|&byte| byte == b'`').count();
    let mut lines = raw[ticks..raw.len() - ticks].split('\n');
    let first = lines.next().unwrap_or_default();
    let inner = lines.fold(first.to_string(), |mut joined, line| {
        joined.push(' ');
        joined.push_str(line.trim_start_matches([' ', '\t', '>']));
        joined
    });
    match inner
        .strip_prefix(' ')
        .and_then(|rest| rest.strip_suffix(' '))
    {
        Some(trimmed) if !inner.trim_matches(' ').is_empty() => trimmed.to_string(),
        _ => inner,
    }
}

pub(super) fn original_offset(escapes: &[usize], at: usize) -> usize {
    at - escapes.partition_point(|&escape| escape < at)
}

pub(super) fn escape_rejected_pairs(
    markdown: &str,
    options: Options,
) -> Option<(String, Vec<usize>)> {
    if !markdown.contains('$') {
        return None;
    }
    let nested_options = options - Options::ENABLE_MATH;
    let (mut events, mut depth, mut rejected, mut dollars) = (0usize, 0usize, false, Vec::new());
    for (event, range) in Parser::new_ext(markdown, options).into_offset_iter() {
        events += 1;
        match event {
            Event::Start(_) => depth += 1,
            Event::End(_) => depth = depth.saturating_sub(1),
            Event::Text(text) if text.len() == range.len() => {
                dollars.extend(bare_dollars(markdown, &text, range.start));
            }
            Event::InlineMath(_) if followed_by_digit(markdown, &range) => {
                if let Some(found) = rejected_pair_dollars(
                    &markdown[range.clone()],
                    nested_options,
                    MAX_EVENTS.saturating_sub(events),
                    MAX_NESTING_DEPTH.saturating_sub(depth),
                ) {
                    rejected = true;
                    dollars.extend(found.into_iter().map(|at| range.start + at));
                }
            }
            _ => {}
        }
    }
    if !rejected {
        return None;
    }
    let mut escaped =
        String::with_capacity((markdown.len() + dollars.len()).min(MAX_PREALLOCATED_BYTES));
    let mut copied = 0;
    for &at in &dollars {
        escaped.push_str(&markdown[copied..at]);
        escaped.push('\\');
        copied = at;
    }
    escaped.push_str(&markdown[copied..]);
    let escapes = dollars
        .iter()
        .enumerate()
        .map(|(index, at)| at + index)
        .collect();
    Some((escaped, escapes))
}

pub(super) fn bare_dollars<'a>(
    source: &'a str,
    text: &'a str,
    start: usize,
) -> impl Iterator<Item = usize> + 'a {
    text.match_indices('$')
        .map(move |(at, _)| start + at)
        .filter(move |&at| {
            source.as_bytes()[..at]
                .iter()
                .rev()
                .take_while(|byte| **byte == b'\\')
                .count()
                % 2
                == 0
        })
}

pub(super) fn rejected_pair_dollars(
    source: &str,
    options: Options,
    max_events: usize,
    max_depth: usize,
) -> Option<Vec<usize>> {
    if source.len() > MAX_REJECTED_PAIR_BYTES {
        return None;
    }
    let (mut total, mut paragraphs, mut depth, mut ends_paragraph) =
        (0usize, 0usize, 0usize, false);
    let mut dollars = Vec::new();
    for (event, range) in Parser::new_ext(source, options).into_offset_iter() {
        let starts_paragraph = matches!(event, Event::Start(Tag::Paragraph));
        if total == 0 && !starts_paragraph {
            return None;
        }
        paragraphs += usize::from(starts_paragraph);
        match &event {
            Event::Start(_) => depth += 1,
            Event::End(_) => depth = depth.saturating_sub(1),
            Event::Text(text) if text.len() == range.len() => {
                dollars.extend(bare_dollars(source, text, range.start));
            }
            _ => {}
        }
        ends_paragraph = matches!(event, Event::End(TagEnd::Paragraph));
        total += 1;
        if paragraphs > 1 || total > max_events + 2 || depth > max_depth + 1 {
            return None;
        }
    }
    ends_paragraph.then_some(dollars)
}

pub(super) fn front_matter(markdown: &str) -> Option<(MetadataBlockKind, usize)> {
    let options = Options::ENABLE_YAML_STYLE_METADATA_BLOCKS
        | Options::ENABLE_PLUSES_DELIMITED_METADATA_BLOCKS;
    let mut parser = Parser::new_ext(markdown, options).into_offset_iter();
    match parser.next() {
        Some((Event::Start(Tag::MetadataBlock(kind)), range)) if range.start == 0 => parser
            .find_map(|(event, range)| {
                matches!(event, Event::End(TagEnd::MetadataBlock(_))).then_some((kind, range.end))
            }),
        _ => None,
    }
}

pub(super) fn invalid_utf8(bytes: &[u8], error: std::str::Utf8Error) -> MarkdownReadError {
    let offset = error.valid_up_to();
    let line = 1 + bytes[..offset]
        .iter()
        .filter(|byte| **byte == b'\n')
        .count();
    let byte = bytes[offset];
    match wide_encoding(bytes) {
        Some(encoding) => MarkdownReadError::WideText {
            encoding,
            offset,
            line,
            byte,
        },
        None => MarkdownReadError::InvalidUtf8 { offset, line, byte },
    }
}

pub(crate) fn wide_encoding(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0xff, 0xfe, 0, 0, ..] => return Some("UTF-32LE"),
        [0, 0, 0xfe, 0xff, ..] => return Some("UTF-32BE"),
        [0xff, 0xfe, ..] => return Some("UTF-16LE"),
        [0xfe, 0xff, ..] => return Some("UTF-16BE"),
        _ => {}
    }
    let head = &bytes[..bytes.len().min(4096)];
    let mostly_zero = |width: usize, positions: &[usize]| {
        let units = head.chunks_exact(width);
        let total = units.len();
        let zeroed = units
            .filter(|unit| positions.iter().all(|at| unit[*at] == 0))
            .count();
        zeroed > 1 && zeroed * 4 >= total * 3 && head.iter().any(|byte| *byte != 0)
    };
    [
        ("UTF-32LE", 4, &[2, 3][..]),
        ("UTF-32BE", 4, &[0, 1]),
        ("UTF-16LE", 2, &[1]),
        ("UTF-16BE", 2, &[0]),
    ]
    .into_iter()
    .find_map(|(name, width, positions)| mostly_zero(width, positions).then_some(name))
}
