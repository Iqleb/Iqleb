const LOW: u64 = 0x0101_0101_0101_0101;
const HIGH: u64 = 0x8080_8080_8080_8080;
const PATTERN_WORDS: usize = 4;
const PATTERN_BYTES: usize = PATTERN_WORDS * 8;
const LOOKAHEAD: usize = 4;
const MAX_MANTISSA_DIGITS: usize = 18;
const MAX_EXACT_MANTISSA: u64 = 1 << 53;
const POWERS_OF_TEN: [f64; 19] = [
    1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15, 1e16,
    1e17, 1e18,
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum PartEnd {
    More,
    Closed,
    Blank,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Number {
    Integer(i64),
    Decimal {
        mantissa: u64,
        scale: usize,
        negative: bool,
    },
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Flat<'a> {
    Null,
    Bool(bool),
    Number(&'a str, Number),
    Text(&'a str),
    Escaped(&'a str),
}

impl Number {
    pub(crate) fn to_f64(self, literal: &str) -> Option<f64> {
        match self {
            Number::Integer(value) if value.unsigned_abs() <= MAX_EXACT_MANTISSA => {
                Some(value as f64)
            }
            Number::Decimal {
                mantissa,
                scale,
                negative,
            } if mantissa <= MAX_EXACT_MANTISSA => {
                let value = mantissa as f64 / POWERS_OF_TEN[scale];
                Some(if negative { -value } else { value })
            }
            _ => literal.parse().ok().filter(|value: &f64| value.is_finite()),
        }
    }
}

struct Pattern {
    words: [u64; PATTERN_WORDS],
    masks: [u64; PATTERN_WORDS],
    len: usize,
}

impl Pattern {
    fn new(name: &str) -> Option<Self> {
        let member = [b"\"", name.as_bytes(), b"\":"].concat();
        if plain_len(name.as_bytes()) != name.len() || member.len() > PATTERN_BYTES {
            return None;
        }
        let (mut bytes, mut mask) = ([0; PATTERN_BYTES], [0; PATTERN_BYTES]);
        bytes[..member.len()].copy_from_slice(&member);
        mask[..member.len()].fill(0xFF);
        Some(Self {
            words: words(&bytes),
            masks: words(&mask),
            len: member.len(),
        })
    }

    #[inline]
    fn starts(&self, found: &[u64; PATTERN_WORDS]) -> bool {
        let differing = (0..PATTERN_WORDS).fold(0, |differing, at| {
            differing | ((found[at] ^ self.words[at]) & self.masks[at])
        });
        differing == 0
    }
}

#[inline]
fn words(bytes: &[u8; PATTERN_BYTES]) -> [u64; PATTERN_WORDS] {
    let mut words = [0; PATTERN_WORDS];
    for (word, chunk) in words.iter_mut().zip(bytes.as_chunks::<8>().0) {
        *word = u64::from_le_bytes(*chunk);
    }
    words
}

#[derive(Default)]
pub(crate) struct Names {
    patterns: Vec<Option<Pattern>>,
}

impl Names {
    pub(crate) fn push(&mut self, name: &str) {
        self.patterns.push(Pattern::new(name));
    }

    pub(crate) fn len(&self) -> usize {
        self.patterns.len()
    }

    #[inline]
    fn matching(&self, from: usize, bytes: &[u8]) -> Option<(usize, usize)> {
        let found = match bytes.first_chunk() {
            Some(window) => words(window),
            None => {
                let mut window = [0; PATTERN_BYTES];
                window[..bytes.len()].copy_from_slice(bytes);
                words(&window)
            }
        };
        let nearby = self.patterns.get(from..)?.iter().take(LOOKAHEAD);
        for (offset, pattern) in nearby.enumerate() {
            if let Some(pattern) = pattern.as_ref().filter(|pattern| pattern.starts(&found)) {
                return Some((from + offset, pattern.len));
            }
        }
        None
    }
}

pub(crate) trait Members {
    fn names(&self) -> &Names;
    fn column(&mut self, key: &str) -> Option<usize>;
    fn value(&mut self, column: usize, value: Flat) -> Option<()>;
}

pub(crate) struct Scanner<'a> {
    text: &'a str,
    bytes: &'a [u8],
    at: usize,
    crossed_line: bool,
}

impl<'a> Scanner<'a> {
    pub(crate) fn new(text: &'a str) -> Self {
        Self {
            text,
            bytes: text.as_bytes(),
            at: 0,
            crossed_line: false,
        }
    }

    pub(crate) fn at_end(&mut self) -> bool {
        self.peek().is_none()
    }

    pub(crate) fn position(&self) -> usize {
        self.at
    }

    pub(crate) fn move_to(&mut self, position: usize) {
        self.at = position;
    }

    pub(crate) fn ends_its_line(&mut self) -> bool {
        while let Some(b' ' | b'\r' | b'\t') = self.bytes.get(self.at) {
            self.at += 1;
        }
        !self.crossed_line && matches!(self.bytes.get(self.at), None | Some(b'\n'))
    }

    #[inline]
    fn peek(&mut self) -> Option<u8> {
        loop {
            match self.bytes.get(self.at) {
                Some(b'\n') => {
                    self.crossed_line = true;
                    self.at += 1;
                }
                Some(b' ' | b'\r' | b'\t') => self.at += 1,
                found => return found.copied(),
            }
        }
    }

    #[inline]
    fn take(&mut self, byte: u8) -> Option<()> {
        (self.peek()? == byte).then(|| self.at += 1)
    }

    pub(crate) fn array_part(
        &mut self,
        first: bool,
        mut record: impl FnMut(&mut Self) -> Option<()>,
    ) -> Option<PartEnd> {
        if first {
            self.take(b'[')?;
        } else if self.at_end() {
            return Some(PartEnd::Blank);
        }
        loop {
            record(self)?;
            if self.take(b',').is_none() {
                self.take(b']')?;
                return self.at_end().then_some(PartEnd::Closed);
            }
            if self.at_end() {
                return Some(PartEnd::More);
            }
        }
    }

    pub(crate) fn record(&mut self, members: &mut impl Members) -> Option<()> {
        self.take(b'{')?;
        self.crossed_line = false;
        if self.peek()? == b'}' {
            self.at += 1;
            return Some(());
        }
        let mut expected = 0;
        loop {
            self.peek()?;
            let column = match members.names().matching(expected, &self.bytes[self.at..]) {
                Some((column, len)) => {
                    self.at += len;
                    column
                }
                None => {
                    let Flat::Text(key) = self.string()? else {
                        return None;
                    };
                    let column = members.column(key)?;
                    self.take(b':')?;
                    column
                }
            };
            expected = column + 1;
            let value = self.scalar()?;
            members.value(column, value)?;
            match self.peek()? {
                b',' => self.at += 1,
                b'}' => {
                    self.at += 1;
                    return Some(());
                }
                _ => return None,
            }
        }
    }

    #[inline]
    fn scalar(&mut self) -> Option<Flat<'a>> {
        match self.peek()? {
            b'"' => self.string(),
            b'-' | b'0'..=b'9' => self.number(),
            b'n' => self.literal(b"null", Flat::Null),
            b't' => self.literal(b"true", Flat::Bool(true)),
            b'f' => self.literal(b"false", Flat::Bool(false)),
            _ => None,
        }
    }

    fn literal(&mut self, word: &[u8], value: Flat<'a>) -> Option<Flat<'a>> {
        self.bytes[self.at..].starts_with(word).then(|| {
            self.at += word.len();
            value
        })
    }

    #[inline]
    fn string(&mut self) -> Option<Flat<'a>> {
        if self.bytes[self.at] != b'"' {
            return None;
        }
        let start = self.at;
        let mut end = start + 1;
        let mut escaped = false;
        loop {
            end += plain_len(&self.bytes[end..]);
            match self.bytes.get(end)? {
                b'"' => break,
                b'\\' => {
                    escaped = true;
                    end += 2;
                    if end > self.bytes.len() {
                        return None;
                    }
                }
                _ => return None,
            }
        }
        self.at = end + 1;
        Some(if escaped {
            Flat::Escaped(self.text.get(start..=end)?)
        } else {
            Flat::Text(self.text.get(start + 1..end)?)
        })
    }

    fn digits(&mut self, mantissa: &mut u64) -> usize {
        let start = self.at;
        while let Some(digit) = self.bytes.get(self.at).filter(|b| b.is_ascii_digit()) {
            *mantissa = mantissa
                .wrapping_mul(10)
                .wrapping_add(u64::from(digit - b'0'));
            self.at += 1;
        }
        self.at - start
    }

    #[inline]
    fn number(&mut self) -> Option<Flat<'a>> {
        let start = self.at;
        let negative = self.bytes[start] == b'-';
        self.at += usize::from(negative);
        let leading_zero = self.bytes.get(self.at) == Some(&b'0');
        let mut mantissa = 0;
        let whole = self.digits(&mut mantissa);
        if whole == 0 || (leading_zero && whole > 1) {
            return None;
        }
        let mut scale = 0;
        let mut plain = true;
        if self.bytes.get(self.at) == Some(&b'.') {
            self.at += 1;
            scale = self.digits(&mut mantissa);
            if scale == 0 {
                return None;
            }
        }
        if let Some(b'e' | b'E') = self.bytes.get(self.at) {
            plain = false;
            self.at += 1;
            if let Some(b'+' | b'-') = self.bytes.get(self.at) {
                self.at += 1;
            }
            if self.digits(&mut 0) == 0 {
                return None;
            }
        }
        let literal = self.text.get(start..self.at)?;
        let number = if !plain || whole + scale > MAX_MANTISSA_DIGITS {
            Number::Other
        } else if scale > 0 {
            Number::Decimal {
                mantissa,
                scale,
                negative,
            }
        } else if negative && mantissa == 0 {
            Number::Other
        } else {
            let value = mantissa as i64;
            Number::Integer(if negative { -value } else { value })
        };
        Some(Flat::Number(literal, number))
    }
}

#[inline]
fn plain_len(bytes: &[u8]) -> usize {
    let mut at = 0;
    while let Some(chunk) = bytes.get(at..).and_then(|rest| rest.first_chunk::<8>()) {
        let word = u64::from_le_bytes(*chunk);
        let quote = word ^ (LOW * b'"' as u64);
        let backslash = word ^ (LOW * b'\\' as u64);
        let found = ((quote.wrapping_sub(LOW) & !quote)
            | (backslash.wrapping_sub(LOW) & !backslash)
            | (word.wrapping_sub(LOW * 0x20) & !word))
            & HIGH;
        if found != 0 {
            return at + found.trailing_zeros() as usize / 8;
        }
        at += 8;
    }
    bytes[at..]
        .iter()
        .position(|&byte| byte < 0x20 || byte == b'"' || byte == b'\\')
        .map_or(bytes.len(), |offset| at + offset)
}

#[cfg(test)]
mod tests;
