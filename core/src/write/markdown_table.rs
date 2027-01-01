use std::io::{self, Read, Write};

pub(crate) fn write(
    values: impl Read,
    out: &mut dyn Write,
    checkpoint: &mut dyn FnMut() -> io::Result<()>,
) -> io::Result<()> {
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .from_reader(values);
    let mut record = csv::StringRecord::new();
    let mut line = String::new();
    let mut header = true;
    while reader.read_record(&mut record)? {
        checkpoint()?;
        line.clear();
        line.push('|');
        for field in &record {
            line.push(' ');
            push_cell(&mut line, field);
            line.push_str(" |");
        }
        line.push('\n');
        if header {
            line.push('|');
            for _ in 0..record.len() {
                line.push_str(" --- |");
            }
            line.push('\n');
            header = false;
        }
        out.write_all(line.as_bytes())?;
    }
    Ok(())
}

fn push_cell(line: &mut String, field: &str) {
    if is_web_address(field) {
        line.push_str(field);
        return;
    }
    let text = field.trim_matches([' ', '\t']);
    let leading = field.len() - field.trim_start_matches([' ', '\t']).len();
    push_blanks(line, &field[..leading]);
    let mut previous = None;
    let mut characters = text.char_indices().peekable();
    while let Some((at, character)) = characters.next() {
        let next = characters.peek().map(|&(_, next)| next);
        match character {
            '\r' if next == Some('\n') => {}
            '\r' | '\n' => line.push_str("<br>"),
            _ => {
                if needs_escape(
                    character,
                    previous,
                    next,
                    &text[at + character.len_utf8()..],
                ) {
                    line.push('\\');
                }
                line.push(character);
            }
        }
        previous = Some(character);
    }
    if !text.is_empty() {
        push_blanks(line, &field[leading + text.len()..]);
    }
}

fn push_blanks(line: &mut String, blanks: &str) {
    for blank in blanks.chars() {
        line.push_str(if blank == '\t' { "&#9;" } else { "&#32;" });
    }
}

fn needs_escape(character: char, previous: Option<char>, next: Option<char>, rest: &str) -> bool {
    let word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    match character {
        '\\' | '|' | '`' | '*' | '[' | '~' => true,
        '_' => !(word(previous) && word(next)),
        '<' => {
            next.is_some_and(|c| c.is_ascii_alphabetic() || matches!(c, '/' | '!' | '?'))
                || starts_address(rest)
        }
        '&' => starts_reference(rest),
        _ => false,
    }
}

fn starts_reference(rest: &str) -> bool {
    let name = rest.strip_prefix('#').unwrap_or(rest);
    let length = name.bytes().take_while(u8::is_ascii_alphanumeric).count();
    length > 0 && name.as_bytes().get(length) == Some(&b';')
}

fn is_web_address(text: &str) -> bool {
    let Some(address) = ["http://", "https://"]
        .iter()
        .find_map(|scheme| text.strip_prefix(scheme))
    else {
        return false;
    };
    let host = address.split(['/', '?', '#']).next().unwrap_or_default();
    host.starts_with(|c: char| c.is_ascii_alphanumeric())
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b':'))
        && !text.contains(|c: char| c.is_whitespace() || matches!(c, '|' | '\\' | '`' | '<'))
        && !text
            .trim_end_matches(['?', '!', '.', ',', ':', '*', '_', '~', '\'', '"', ')'])
            .ends_with(';')
}

fn starts_address(rest: &str) -> bool {
    rest.split_once('>')
        .is_some_and(|(address, _)| address.contains('@') && !address.contains(char::is_whitespace))
}
