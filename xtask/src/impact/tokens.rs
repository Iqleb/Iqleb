#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum TokenKind {
    Word,
    Text,
    Doc,
    Lifetime,
    Mark,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Token<'a> {
    pub(super) kind: TokenKind,
    pub(super) text: &'a str,
    pub(super) line: u32,
}

impl<'a> Token<'a> {
    pub(super) fn is_mark(&self, mark: &str) -> bool {
        self.kind == TokenKind::Mark && self.text == mark
    }

    pub(super) fn plain(&self) -> &'a str {
        self.text.trim_start_matches("r#")
    }
}

pub(super) fn tokens(text: &str) -> Vec<Token<'_>> {
    let mut found = Vec::new();
    let (mut at, mut line) = (0, 1);
    while at < text.len() {
        let (kind, end) = scan(text, at);
        let piece = &text[at..end];
        if let Some(kind) = kind {
            found.push(Token {
                kind,
                text: piece,
                line,
            });
        }
        line += piece.matches('\n').count() as u32;
        at = end;
    }
    found
}

fn scan(text: &str, at: usize) -> (Option<TokenKind>, usize) {
    let bytes = text.as_bytes();
    let text_until = |end| (Some(TokenKind::Text), end);
    match (bytes[at], bytes.get(at + 1)) {
        (byte, _) if byte.is_ascii_whitespace() => (None, at + 1),
        (b'/', Some(b'/')) => {
            let end = text[at..].find('\n').map_or(text.len(), |len| at + len);
            let comment = &text[at..end];
            let is_doc = comment.starts_with("///") && !comment.starts_with("////")
                || comment.starts_with("//!");
            (is_doc.then_some(TokenKind::Doc), end)
        }
        (b'/', Some(b'*')) => {
            let end = block_comment_end(bytes, at);
            let comment = &text[at..end];
            let is_doc =
                comment.starts_with("/**") && !comment.starts_with("/***") && comment.len() > 4
                    || comment.starts_with("/*!");
            (is_doc.then_some(TokenKind::Doc), end)
        }
        (b'"', _) => text_until(quoted_end(bytes, at + 1, b'"')),
        (b'b' | b'c', Some(b'"')) => text_until(quoted_end(bytes, at + 2, b'"')),
        (b'b', Some(b'\'')) => text_until(quoted_end(bytes, at + 2, b'\'')),
        (b'\'', _) => char_or_lifetime(text, at),
        (byte, _) if is_word_byte(byte) => raw_string_end(bytes, at)
            .map_or_else(|| (Some(TokenKind::Word), word_end(bytes, at)), text_until),
        _ => (Some(TokenKind::Mark), at + 1),
    }
}

fn is_word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte >= 0x80
}

fn skip_while(bytes: &[u8], at: usize, accept: impl Fn(u8) -> bool) -> usize {
    at + bytes[at..].iter().take_while(|byte| accept(**byte)).count()
}

fn word_end(bytes: &[u8], at: usize) -> usize {
    let end = skip_while(bytes, at, is_word_byte);
    if &bytes[at..end] == b"r" && bytes.get(end) == Some(&b'#') {
        skip_while(bytes, end + 1, is_word_byte)
    } else {
        end
    }
}

fn block_comment_end(bytes: &[u8], start: usize) -> usize {
    let (mut at, mut depth) = (start, 0);
    while at < bytes.len() {
        let rest = &bytes[at..];
        if rest.starts_with(b"/*") {
            depth += 1;
            at += 2;
        } else if rest.starts_with(b"*/") {
            depth -= 1;
            at += 2;
            if depth == 0 {
                return at;
            }
        } else {
            at += 1;
        }
    }
    bytes.len()
}

fn quoted_end(bytes: &[u8], start: usize, quote: u8) -> usize {
    let mut at = start;
    while at < bytes.len() && bytes[at] != quote {
        at += if bytes[at] == b'\\' { 2 } else { 1 };
    }
    (at + 1).min(bytes.len())
}

fn raw_string_end(bytes: &[u8], start: usize) -> Option<usize> {
    let prefix = usize::from(matches!(bytes[start], b'b' | b'c'));
    if bytes.get(start + prefix) != Some(&b'r') {
        return None;
    }
    let first_hash = start + prefix + 1;
    let quote = skip_while(bytes, first_hash, |byte| byte == b'#');
    if bytes.get(quote) != Some(&b'"') {
        return None;
    }
    let closing = [b"\"".as_slice(), &bytes[first_hash..quote]].concat();
    let found = bytes[quote + 1..]
        .windows(closing.len())
        .position(|window| window == closing);
    Some(found.map_or(bytes.len(), |len| quote + 1 + len + closing.len()))
}

fn char_or_lifetime(text: &str, at: usize) -> (Option<TokenKind>, usize) {
    let bytes = text.as_bytes();
    let first = text[at + 1..].chars().next();
    if first == Some('\\') {
        return (Some(TokenKind::Text), quoted_end(bytes, at + 1, b'\''));
    }
    let after = at + 1 + first.map_or(0, char::len_utf8);
    if bytes.get(after) == Some(&b'\'') {
        return (Some(TokenKind::Text), after + 1);
    }
    let end = skip_while(bytes, at + 1, is_word_byte);
    (Some(TokenKind::Lifetime), end)
}
