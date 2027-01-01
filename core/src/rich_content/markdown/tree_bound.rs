use super::*;

pub(super) fn check_tree_node_bytes(markdown: &str) -> Result<(), MarkdownReadError> {
    let mut counted = 0usize;
    let mut fence: Option<(u8, usize)> = None;
    let mut trust_fences = !markdown.starts_with("---") && !markdown.starts_with("+++");
    let mut in_html = false;
    for line in markdown.split('\n') {
        if let Some((marker, length)) = fence {
            if closes_fence(marker, length, line) {
                fence = None;
                charge(&mut counted, 1)?;
            }
            continue;
        }
        let rest = line.trim_start_matches(' ');
        if rest.trim_end_matches([' ', '\t']).is_empty() {
            in_html = false;
            continue;
        }
        let indent = line.len() - rest.len();
        if indent <= 3 {
            if let Some(opened) = fence_opening(rest) {
                if trust_fences && indent == 0 {
                    fence = Some(opened);
                    charge(&mut counted, 1)?;
                    continue;
                }
                trust_fences = false;
            }
        }
        let html_start = starts_html_block(line);
        trust_fences &= !html_start;
        in_html |= html_start;
        charge(&mut counted, line_nodes(line, in_html))?;
    }
    Ok(())
}

fn charge(counted: &mut usize, amount: usize) -> Result<(), MarkdownReadError> {
    *counted = counted.saturating_add(amount);
    if *counted > MAX_TREE_NODE_BYTES {
        return Err(MarkdownReadError::LimitExceeded {
            resource: "parser event (start, text or end token) count",
            limit: MAX_EVENTS,
        });
    }
    Ok(())
}

fn line_nodes(line: &str, in_html: bool) -> usize {
    let bytes = line.as_bytes();
    let blank = |byte: Option<&u8>| byte.is_none_or(|byte| matches!(byte, b' ' | b'\t'));
    let (mut nodes, mut at, mut in_prefix) = (1, 0, true);
    while at < bytes.len() {
        let byte = bytes[at];
        let run = bytes[at..].iter().take_while(|next| **next == byte).count();
        let (before, after) = (
            at.checked_sub(1).map(|index| &bytes[index]),
            bytes.get(at + run),
        );
        in_prefix &= matches!(
            byte,
            b' ' | b'\t' | b'>' | b'-' | b'+' | b'*' | b'.' | b')' | b'0'..=b'9'
        );
        nodes += match byte {
            b'\\' | b'[' | b']' | b'$' | b'|' => run,
            b'<' => run - 1 + tag_weight(line, at + run - 1, in_html),
            b'>' if in_prefix => run,
            b'*' | b'_' if !(blank(before) && blank(after)) => run,
            b'`' => 1,
            b'~' if run <= 2 => run,
            b'!' => usize::from(after == Some(&b'[')),
            b'&' => {
                usize::from(after.is_some_and(|next| next.is_ascii_alphanumeric() || *next == b'#'))
            }
            b'-' | b'+' => usize::from(blank(after)),
            b'.' | b')' => usize::from(before.is_some_and(u8::is_ascii_digit)),
            _ => 0,
        };
        at += run;
    }
    nodes
}

fn tag_weight(line: &str, at: usize, in_html: bool) -> usize {
    if in_html && super::html_text::is_block_tag(&line[at..]) {
        BLOCK_TAG_WEIGHT
    } else {
        1
    }
}

fn starts_html_block(line: &str) -> bool {
    let mut rest = line.trim_start_matches([' ', '\t', '>']);
    while let Some(after) = container_marker(rest) {
        rest = after.trim_start_matches([' ', '\t', '>']);
    }
    rest.starts_with('<')
}

fn container_marker(rest: &str) -> Option<&str> {
    let bytes = rest.as_bytes();
    let marker_length = match bytes.first()? {
        b'-' | b'+' | b'*' => 1,
        b'0'..=b'9' => {
            let digits = bytes
                .iter()
                .take_while(|byte| byte.is_ascii_digit())
                .count();
            if !matches!(bytes.get(digits), Some(b'.' | b')')) {
                return None;
            }
            digits + 1
        }
        b'[' => {
            let end = rest.find(']')?;
            let inner = &rest[1..end];
            if !(inner.starts_with('^') || matches!(inner, " " | "x" | "X")) {
                return None;
            }
            end + 1 + usize::from(rest[end + 1..].starts_with(':'))
        }
        _ => return None,
    };
    let after = &rest[marker_length..];
    after
        .starts_with([' ', '\t'])
        .then(|| after.trim_start_matches([' ', '\t']))
}

fn fence_opening(rest: &str) -> Option<(u8, usize)> {
    let marker = *rest
        .as_bytes()
        .first()
        .filter(|byte| matches!(byte, b'`' | b'~'))?;
    let length = rest.bytes().take_while(|byte| *byte == marker).count();
    (length >= 3 && !(marker == b'`' && rest[length..].contains('`'))).then_some((marker, length))
}

fn closes_fence(marker: u8, length: usize, line: &str) -> bool {
    let rest = line.trim_start_matches(' ');
    let run = rest.bytes().take_while(|byte| *byte == marker).count();
    line.len() - rest.len() <= 3
        && run >= length
        && rest[run..].trim_matches([' ', '\t']).is_empty()
}
