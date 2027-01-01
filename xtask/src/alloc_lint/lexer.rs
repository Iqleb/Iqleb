pub(crate) struct Source {
    pub(crate) code: Vec<char>,
    pub(crate) mask: Vec<char>,
}

pub(super) fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn blank(c: char) -> char {
    if c == '\n' {
        '\n'
    } else {
        ' '
    }
}

pub(crate) fn lex(text: &str) -> Source {
    let chars: Vec<char> = text.chars().collect();
    let mut code = chars.clone();
    let mut mask = chars.clone();
    let n = chars.len();
    let mut i = 0;
    while i < n {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        if c == '/' && next == Some('/') {
            while i < n && chars[i] != '\n' {
                code[i] = ' ';
                mask[i] = ' ';
                i += 1;
            }
        } else if c == '/' && next == Some('*') {
            let mut depth = 0;
            while i < n {
                if chars[i] == '/' && chars.get(i + 1) == Some(&'*') {
                    depth += 1;
                    for k in i..i + 2 {
                        code[k] = ' ';
                        mask[k] = ' ';
                    }
                    i += 2;
                } else if chars[i] == '*' && chars.get(i + 1) == Some(&'/') {
                    depth -= 1;
                    for k in i..i + 2 {
                        code[k] = ' ';
                        mask[k] = ' ';
                    }
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    code[i] = blank(chars[i]);
                    mask[i] = blank(chars[i]);
                    i += 1;
                }
            }
        } else if let Some((open_len, hashes)) = raw_string_start(&chars, i) {
            let body = i + open_len;
            let mut end = body;
            while end < n && !raw_string_closes(&chars, end, hashes) {
                end += 1;
            }
            for k in body..end.min(n) {
                mask[k] = blank(chars[k]);
            }
            i = (end + 1 + hashes).min(n);
        } else if c == '"' {
            i += 1;
            while i < n && chars[i] != '"' {
                if chars[i] == '\\' && i + 1 < n {
                    mask[i] = ' ';
                    i += 1;
                }
                mask[i] = blank(chars[i]);
                i += 1;
            }
            i += 1;
        } else if c == '\'' {
            if next == Some('\\') {
                i += 1;
                while i < n && chars[i] != '\'' {
                    if chars[i] == '\\' && i + 1 < n {
                        mask[i] = ' ';
                        i += 1;
                    }
                    mask[i] = ' ';
                    i += 1;
                }
                i += 1;
            } else if chars.get(i + 2) == Some(&'\'') {
                mask[i + 1] = ' ';
                i += 3;
            } else {
                i += 1;
            }
        } else {
            i += 1;
        }
    }
    Source { code, mask }
}

fn raw_string_start(chars: &[char], i: usize) -> Option<(usize, usize)> {
    if i > 0 && is_ident(chars[i - 1]) {
        return None;
    }
    let mut j = i;
    if chars.get(j) == Some(&'b') {
        j += 1;
    }
    if chars.get(j) != Some(&'r') {
        return None;
    }
    j += 1;
    let mut hashes = 0;
    while chars.get(j) == Some(&'#') {
        hashes += 1;
        j += 1;
    }
    (chars.get(j) == Some(&'"')).then_some((j + 1 - i, hashes))
}

fn raw_string_closes(chars: &[char], at: usize, hashes: usize) -> bool {
    chars[at] == '"' && (1..=hashes).all(|k| chars.get(at + k) == Some(&'#'))
}
