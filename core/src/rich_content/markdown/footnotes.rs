use super::*;

pub(super) fn looks_like_footnote_definition(line: &str) -> bool {
    let line = line.as_bytes();
    let indent = line.iter().take_while(|byte| **byte == b' ').count();
    let Some(rest) = line
        .get(indent..)
        .filter(|_| indent <= 3)
        .and_then(|rest| rest.strip_prefix(b"[^"))
    else {
        return false;
    };
    let label = rest
        .iter()
        .take_while(|byte| **byte != b']' && !byte.is_ascii_whitespace())
        .count();
    label > 0 && rest[label..].starts_with(b"]:")
}

pub(super) fn follows_blank_line(bytes: &[u8], start: usize) -> bool {
    let end = match start {
        0 => return true,
        1 => 0,
        _ if bytes[start - 2..start] == *b"\r\n" => start - 2,
        _ => start - 1,
    };
    bytes[..end]
        .iter()
        .rfind(|byte| !matches!(byte, b' ' | b'\t' | b'>'))
        .is_none_or(|byte| matches!(byte, b'\n' | b'\r'))
}

pub(super) fn line_end(bytes: &[u8], start: usize) -> usize {
    match bytes[start..]
        .iter()
        .position(|byte| matches!(byte, b'\n' | b'\r'))
    {
        None => bytes.len(),
        Some(at) if bytes[start + at..].starts_with(b"\r\n") => start + at + 2,
        Some(at) => start + at + 1,
    }
}

pub(super) fn charge_scan(
    scanned: &mut usize,
    amount: usize,
    limit: usize,
    resource: &'static str,
) -> Result<(), MarkdownReadError> {
    *scanned = scanned.saturating_add(amount);
    if *scanned > limit {
        return Err(MarkdownReadError::LimitExceeded { resource, limit });
    }
    Ok(())
}

pub(super) fn charge_label_scan(
    scanned: &mut usize,
    amount: usize,
) -> Result<(), MarkdownReadError> {
    charge_scan(
        scanned,
        amount,
        MAX_FOOTNOTE_LABEL_SCAN_BYTES,
        "bytes after lines that start with `[^` and follow a non-blank line",
    )
}

#[derive(Default)]
pub(super) struct DefinitionRun {
    lines: usize,
    starts: usize,
    end: usize,
}

pub(super) fn check_footnote_definition_lines(markdown: &str) -> Result<(), MarkdownReadError> {
    let bytes = markdown.as_bytes();
    let mut definitions = 0usize;
    let mut scanned = 0usize;
    let mut in_run = 0usize;
    let mut run = DefinitionRun::default();
    let mut flush = |run: &mut DefinitionRun, scanned: &mut usize| {
        charge_label_scan(scanned, run.lines.saturating_mul(bytes.len() - run.end))?;
        charge_scan(
            &mut in_run,
            run.lines.saturating_mul(run.end).saturating_sub(run.starts),
            MAX_FOOTNOTE_DEFINITION_RUN_SCAN_BYTES,
            "bytes from each footnote definition line to the end of its run of consecutive definitions",
        )?;
        *run = DefinitionRun::default();
        Ok(())
    };
    for (at, _) in markdown.match_indices("[^") {
        let prefix = bytes[..at]
            .iter()
            .rev()
            .take_while(|byte| matches!(byte, b' ' | b'\t' | b'>'))
            .count();
        let start = at - prefix;
        if start != 0 && !matches!(bytes[start - 1], b'\n' | b'\r') {
            continue;
        }
        if looks_like_footnote_definition(&markdown[start..]) {
            definitions += 1;
            if definitions > MAX_FOOTNOTE_DEFINITION_LINES {
                return Err(MarkdownReadError::LimitExceeded {
                    resource: "footnote definition count",
                    limit: MAX_FOOTNOTE_DEFINITION_LINES,
                });
            }
            if !follows_blank_line(bytes, start) {
                if start != run.end {
                    flush(&mut run, &mut scanned)?;
                }
                run.lines += 1;
                run.starts += start;
                run.end = line_end(bytes, start);
            }
        } else if !follows_blank_line(bytes, start) {
            charge_label_scan(&mut scanned, bytes.len() - at)?;
        }
    }
    flush(&mut run, &mut scanned)
}
