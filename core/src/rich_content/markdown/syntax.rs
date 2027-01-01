use super::*;

const MAX_PREALLOCATED_BYTES: usize = 1 << 20;

pub(super) fn metadata_is_empty(metadata: &super::Metadata) -> bool {
    metadata.title.is_none()
        && metadata.subject.is_none()
        && metadata.authors.is_empty()
        && metadata.keywords.is_empty()
        && metadata.language.is_none()
        && metadata.description.is_none()
}

pub(super) fn header_footer_set_is_empty(set: &super::HeaderFooterSet) -> bool {
    set.default.is_none() && set.first_page.is_none() && set.even_page.is_none()
}

pub(super) fn is_space_or_tab(character: char) -> bool {
    matches!(character, ' ' | '\t')
}

pub(super) fn atx_heading_tail(raw: &str) -> Option<bool> {
    let line = raw.trim_end_matches(['\r', '\n']);
    let body = line.trim_start_matches(' ').trim_start_matches('#');
    let trimmed = body.trim_end_matches(is_space_or_tab);
    let without_hashes = trimmed.trim_end_matches('#');
    let closing =
        without_hashes.len() != trimmed.len() && without_hashes.ends_with(is_space_or_tab);
    let spaced = body.trim_end_matches(' ');
    let opened = spaced.trim_end_matches('#');
    let parser_removed = opened.len() != spaced.len() && opened.ends_with(' ');
    (closing || trimmed.len() != body.len()).then_some(closing && !parser_removed)
}

pub(super) fn heading_marker(heading: HeadingLevel) -> &'static str {
    match heading {
        HeadingLevel::Level1 => "#",
        HeadingLevel::Level2 => "##",
        HeadingLevel::Level3 => "###",
        HeadingLevel::Level4 => "####",
        HeadingLevel::Level5 => "#####",
        HeadingLevel::Level6 => "######",
    }
}

pub(super) fn is_br_tag(html: &str) -> bool {
    html.trim()
        .strip_prefix('<')
        .and_then(|rest| rest.strip_suffix('>'))
        .is_some_and(|name| {
            name.trim_end_matches('/')
                .trim_end()
                .eq_ignore_ascii_case("br")
        })
}

pub(crate) fn safe_link_target(target: &str) -> bool {
    if target.is_empty()
        || target.len() > MAX_LINK_TARGET_BYTES
        || target
            .chars()
            .any(|character| character.is_whitespace() || character.is_control())
        || target.contains(['<', '>', '\\', '|', '"'])
    {
        return false;
    }
    let valid_http = ["https://", "http://"].iter().any(|prefix| {
        strip_link_scheme(target, prefix).is_some_and(|rest| {
            let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
            !authority.is_empty() && !authority.contains('@')
        })
    });
    let valid_mailto = strip_link_scheme(target, "mailto:").is_some_and(|address| {
        address.matches('@').count() == 1
            && !address.starts_with('@')
            && !address.ends_with('@')
            && !address.contains(['/', '?', '#'])
    });
    valid_http || valid_mailto || is_same_document_fragment(target)
}

pub(super) fn markdown_link(text: &str, link: &Link, in_table: bool) -> String {
    let destination = format!("<{}>", link.target.replace('&', "\\&"));
    let Some(title) = link.title.as_deref().filter(|title| !title.is_empty()) else {
        return format!("[{text}]({destination})");
    };
    let mut title = title.replace('\\', "\\\\").replace('"', "\\\"");
    if in_table {
        title = title
            .replace('|', "\\|")
            .replace('\r', "&#13;")
            .replace('\n', "&#10;");
    }
    format!("[{text}]({destination} \"{title}\")")
}

pub(super) fn escape_text(text: &str, in_table: bool) -> String {
    let mut escaped = String::with_capacity(text.len().min(MAX_PREALLOCATED_BYTES));
    for character in text.chars() {
        match character {
            '\\' | '&' | '*' | '_' | '[' | ']' | '`' | '<' | '>' | '!' | '#' | '+' | '-' | '~'
            | '$' => {
                escaped.push('\\');
                escaped.push(character);
            }
            '|' if in_table => escaped.push_str("\\|"),
            '\n' => {
                if in_table {
                    escaped.push(' ');
                } else {
                    escaped.push_str("\\\n");
                }
            }
            other => escaped.push(other),
        }
    }
    escaped
}

pub(super) fn code_span(text: &str, in_table: bool) -> String {
    if text.is_empty() {
        return String::new();
    }
    let escaped;
    let text = if in_table {
        escaped = text.replace('|', "\\|");
        escaped.as_str()
    } else {
        text
    };
    let longest = text
        .split(|character| character != '`')
        .map(str::len)
        .max()
        .unwrap_or(0);
    let delimiter = "`".repeat(longest + 1);
    let all_spaces = text.chars().all(|character| character == ' ');
    let commonmark_would_trim = !all_spaces && text.starts_with(' ') && text.ends_with(' ');
    if text.starts_with('`') || text.ends_with('`') || commonmark_would_trim {
        return format!("{delimiter} {text} {delimiter}");
    }
    format!("{delimiter}{text}{delimiter}")
}

pub(super) fn fenced_code_block(runs: &[Run], tagged: Option<&str>) -> Option<String> {
    let is_code = |run: &Run| run.style.name.as_deref() == Some("code") && run.link.is_none();
    if !runs.iter().all(|run| run.text.is_empty() || is_code(run)) {
        return None;
    }
    let text: String = runs.iter().map(|run| run.text.as_str()).collect();
    if tagged.is_none() && !text.trim_end_matches(['\r', '\n']).contains(['\r', '\n']) {
        return None;
    }
    let text = normalize_line_endings(&text, false);
    let longest = text
        .split(|character| character != '`')
        .map(str::len)
        .max()
        .unwrap_or(0);
    let fence = "`".repeat((longest + 1).max(3));
    Some(format!("{fence}{}\n{text}\n{fence}", tagged.unwrap_or("")))
}

pub(super) fn normalize_line_endings(text: &str, as_spaces: bool) -> String {
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    if as_spaces {
        normalized.replace('\n', " ")
    } else {
        normalized
    }
}

pub(super) fn escape_block_prefixes(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len().min(MAX_PREALLOCATED_BYTES));
    for line in text.split_inclusive('\n') {
        let (content, newline) = line
            .strip_suffix('\n')
            .map_or((line, ""), |content| (content, "\n"));
        escaped.push_str(&escape_boundary_spaces(&escape_block_prefix(content)));
        escaped.push_str(newline);
    }
    escaped
}

pub(super) fn escape_boundary_spaces(text: &str) -> String {
    let (head, rest) = match text.as_bytes().first() {
        Some(b' ') => ("&#32;", &text[1..]),
        Some(b'\t') => ("&#9;", &text[1..]),
        _ => ("", text),
    };
    match rest.as_bytes().last() {
        Some(b' ') => format!("{head}{}&#32;", &rest[..rest.len() - 1]),
        Some(b'\t') => format!("{head}{}&#9;", &rest[..rest.len() - 1]),
        _ => format!("{head}{rest}"),
    }
}

pub(super) fn escape_block_prefix(text: &str) -> String {
    let bytes = text.as_bytes();
    let leading_spaces = bytes.iter().take_while(|byte| **byte == b' ').count();
    if bytes.first() == Some(&b'\t') || leading_spaces >= 4 {
        let mut escaped = String::with_capacity((text.len() + 4).min(MAX_PREALLOCATED_BYTES));
        if bytes.first() == Some(&b'\t') {
            escaped.push_str("&#9;");
            escaped.push_str(&text[1..]);
        } else {
            escaped.push_str("&#32;");
            escaped.push_str(&text[1..]);
        }
        return escaped;
    }

    let offset = leading_spaces;
    let underline = text[offset..].trim_end();
    if !underline.is_empty() && underline.bytes().all(|byte| byte == b'=') {
        return format!("{}\\{}", &text[..offset], &text[offset..]);
    }
    let mut delimiter = offset;
    while delimiter < bytes.len() && bytes[delimiter].is_ascii_digit() {
        delimiter += 1;
    }
    let digits = delimiter.saturating_sub(offset);
    let is_ordered_marker = (1..=9).contains(&digits)
        && matches!(bytes.get(delimiter), Some(b'.' | b')'))
        && bytes
            .get(delimiter + 1)
            .is_none_or(|byte| byte.is_ascii_whitespace());
    if !is_ordered_marker {
        return text.into();
    }

    let mut escaped = String::with_capacity((text.len() + 1).min(MAX_PREALLOCATED_BYTES));
    escaped.push_str(&text[..delimiter]);
    escaped.push('\\');
    escaped.push_str(&text[delimiter..]);
    escaped
}
