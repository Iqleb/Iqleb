pub(crate) fn recursion_limit_exceeded(e: &serde_json::Error) -> bool {
    e.to_string().starts_with("recursion limit exceeded")
}

pub(crate) fn non_finite_token(
    bytes: &[u8],
    e: &serde_json::Error,
) -> Option<(&'static str, usize)> {
    let text = e.to_string();
    if !(text.starts_with("expected value") || text.starts_with("invalid number")) {
        return None;
    }
    let line_start = line_start(bytes, e.line())?;
    let at = line_start + e.column().checked_sub(1)?;
    [at.checked_sub(1), Some(at)]
        .into_iter()
        .flatten()
        .find_map(|start| {
            let rest = bytes.get(start..)?;
            ["-Infinity", "Infinity", "NaN"]
                .into_iter()
                .find_map(|token| {
                    let boundary = rest
                        .get(token.len())
                        .is_none_or(|&b| !(b.is_ascii_alphanumeric() || b == b'_'));
                    (rest.starts_with(token.as_bytes()) && boundary)
                        .then(|| (token, start - line_start + 1))
                })
        })
}

fn serde_position(bytes: &[u8], e: &serde_json::Error) -> (usize, usize) {
    let text = e.to_string();
    let raw_line_feed = e.column() == 0
        && (text.starts_with("control character") || text.starts_with("invalid escape"));
    let located = raw_line_feed
        .then(|| {
            let previous = line_start(bytes, e.line().checked_sub(1)?)?;
            let col = line_start(bytes, e.line())? - previous;
            Some((
                e.line() - 1,
                col - usize::from(text.starts_with("invalid escape")),
            ))
        })
        .flatten();
    located.unwrap_or((e.line(), e.column()))
}

pub(super) fn line_start(bytes: &[u8], line: usize) -> Option<usize> {
    match line {
        0 | 1 => Some(0),
        line => bytes
            .iter()
            .enumerate()
            .filter(|&(_, &b)| b == b'\n')
            .nth(line - 2)
            .map(|(at, _)| at + 1),
    }
}

fn escape_unit(line: &[u8], at: usize) -> Option<u32> {
    let escape = line.get(at..at + 6)?;
    let digits = std::str::from_utf8(&escape[2..]).ok()?;
    (escape.starts_with(b"\\u") && digits.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| u32::from_str_radix(digits, 16).ok())?
}

pub(crate) fn unpaired_surrogate(bytes: &[u8], e: &serde_json::Error) -> Option<(String, usize)> {
    let text = e.to_string();
    if !(text.starts_with("unexpected end of hex escape")
        || text.starts_with("lone leading surrogate"))
    {
        return None;
    }
    let start = line_start(bytes, e.line())?;
    let line = bytes[start..].split(|&b| b == b'\n').next()?;
    let mut at = 0;
    while at < line.len() {
        if line[at] != b'\\' {
            at += 1;
            continue;
        }
        match escape_unit(line, at) {
            Some(unit @ 0xD800..=0xDFFF) => {
                let paired = (0xD800..0xDC00).contains(&unit)
                    && matches!(escape_unit(line, at + 6), Some(0xDC00..=0xDFFF));
                if !paired {
                    return Some((
                        String::from_utf8_lossy(&line[at..at + 6]).into_owned(),
                        at + 1,
                    ));
                }
                at += 12;
            }
            Some(_) => at += 6,
            None => at += 2,
        }
    }
    None
}

pub(crate) fn unpaired_surrogate_message(escape: &str) -> String {
    format!(
        "remove or replace the unpaired UTF-16 surrogate escape `{escape}`, which can't be stored as UTF-8,"
    )
}

const NON_FINITE_FIX: &str = "write null instead, or pass allow_nan=False to Python's json.dumps";

pub(crate) fn non_finite_message(token: &str) -> String {
    format!("`{token}` isn't a JSON value; {NON_FINITE_FIX}")
}

pub(super) fn rebase(
    serde_line: usize,
    col_in_line: usize,
    elem_line: usize,
    elem_col: usize,
) -> (usize, usize) {
    if serde_line <= 1 {
        (elem_line, elem_col + col_in_line.saturating_sub(1))
    } else {
        (elem_line + serde_line - 1, col_in_line)
    }
}

pub(crate) fn comment_token(bytes: &[u8], e: &serde_json::Error) -> Option<bool> {
    let at = line_start(bytes, e.line())? + e.column().checked_sub(1)?;
    match bytes.get(at..at + 2)? {
        b"//" => Some(false),
        b"/*" => Some(true),
        _ => None,
    }
}

pub(super) fn rebase_serde_position(
    e: &serde_json::Error,
    bytes: &[u8],
    elem_line: usize,
    elem_col: usize,
) -> Result<(usize, usize), String> {
    let token = non_finite_token(bytes, e);
    let surrogate = unpaired_surrogate(bytes, e);
    let (serde_line, serde_col) = serde_position(bytes, e);
    let col_in_line = token
        .map(|(_, col)| col)
        .or_else(|| surrogate.as_ref().map(|(_, col)| *col))
        .unwrap_or(serde_col);
    let (line, col) = rebase(serde_line, col_in_line, elem_line, elem_col);
    if let Some((token, _)) = token {
        return Err(format!(
            "`{token}` at line {line}, col {col} isn't a JSON value; {NON_FINITE_FIX}"
        ));
    }
    if let Some((escape, _)) = surrogate {
        return Err(format!(
            "{} at line {line}, col {col}",
            unpaired_surrogate_message(&escape)
        ));
    }
    let text = e.to_string();
    if e.classify() == serde_json::error::Category::Data && !text.starts_with("invalid type") {
        let head = text
            .rfind(" at line ")
            .map_or(text.as_str(), |i| &text[..i]);
        return Err(format!("{head} at line {line}, col {col}"));
    }
    Ok((line, col))
}
