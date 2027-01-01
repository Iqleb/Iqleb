use super::HELPERS;

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num,
    Ident(String),
    Punct(&'static str),
}

const PUNCT: &[&str] = &[
    "::", "<<", ">>", "->", "==", "!=", "<=", ">=", "&&", "||", "+", "-", "*", "/", "%", "&", "|",
    "^", "(", ")", "[", "]", "{", "}", ".", ",", "?", "!", "<", ">", ";", "=", ":", "#", "$", "@",
    "~", "'", "\\",
];

fn strip_turbofish(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == ':' && chars.get(i + 1) == Some(&':') && chars.get(i + 2) == Some(&'<') {
            let mut depth = 0;
            i += 2;
            while i < chars.len() {
                match chars[i] {
                    '<' => depth += 1,
                    '>' => depth -= 1,
                    _ => {}
                }
                i += 1;
                if depth == 0 {
                    break;
                }
            }
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

fn tokenize(text: &str) -> Vec<Tok> {
    let text = strip_turbofish(text);
    let chars: Vec<char> = text.chars().collect();
    let mut toks = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
        } else if c.is_ascii_digit() {
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            toks.push(Tok::Num);
        } else if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            toks.push(Tok::Ident(chars[start..i].iter().collect()));
        } else if c == '\'' && (chars.get(i + 2) == Some(&'\'') || chars.get(i + 1) == Some(&'\\'))
        {
            i += 1;
            while i < chars.len() && chars[i] != '\'' {
                i += usize::from(chars[i] == '\\') + 1;
            }
            i += 1;
            toks.push(Tok::Num);
        } else if c == '"' {
            i += 1;
            while i < chars.len() && chars[i] != '"' {
                i += 1;
            }
            i += 1;
            toks.push(Tok::Ident("\"\"".to_string()));
        } else if let Some(p) = PUNCT.iter().find(|p| {
            p.chars()
                .enumerate()
                .all(|(k, pc)| chars.get(i + k) == Some(&pc))
        }) {
            toks.push(Tok::Punct(p));
            i += p.len();
        } else {
            toks.push(Tok::Punct("\\"));
            i += 1;
        }
    }
    toks
}

fn is_const_name(name: &str) -> bool {
    name.chars().any(|c| c.is_ascii_uppercase())
        && name
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

struct Parser {
    toks: Vec<Tok>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }

    fn eat(&mut self, p: &'static str) -> bool {
        if self.peek() == Some(&Tok::Punct(p)) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn at_ident(&self, name: &str) -> bool {
        matches!(self.peek(), Some(Tok::Ident(n)) if n == name)
    }

    fn expr(&mut self) -> Option<bool> {
        let mut operands = vec![self.operand()?];
        let mut ops = Vec::new();
        loop {
            let op = match self.peek() {
                Some(Tok::Punct(p))
                    if matches!(
                        *p,
                        "+" | "-" | "*" | "/" | "%" | "&" | "|" | "^" | "<<" | ">>"
                    ) =>
                {
                    *p
                }
                _ => break,
            };
            self.pos += 1;
            ops.push(op);
            operands.push(self.operand()?);
        }
        if operands.iter().all(|&b| b) {
            return Some(true);
        }
        if let [op] = ops[..] {
            let (left, right) = (operands[0], operands[1]);
            return Some(match op {
                "%" => right,
                "&" => left || right,
                ">>" | "/" => left,
                _ => false,
            });
        }
        Some(false)
    }

    fn args(&mut self) -> Option<Vec<bool>> {
        let mut args = Vec::new();
        if self.eat(")") {
            return Some(args);
        }
        loop {
            args.push(self.expr()?);
            if self.eat(")") {
                return Some(args);
            }
            if !self.eat(",") {
                return None;
            }
            if self.eat(")") {
                return Some(args);
            }
        }
    }

    fn operand(&mut self) -> Option<bool> {
        loop {
            if self.eat("&") || self.eat("*") || self.eat("-") || self.eat("!") {
                continue;
            }
            if self.at_ident("mut") {
                self.pos += 1;
                continue;
            }
            break;
        }
        let mut bounded = self.atom()?;
        loop {
            if self.eat("?") {
                continue;
            }
            if self.at_ident("as") {
                self.pos += 1;
                while matches!(self.peek(), Some(Tok::Ident(_))) {
                    self.pos += 1;
                    if !self.eat("::") {
                        break;
                    }
                }
            } else if self.eat(".") {
                let Some(Tok::Ident(method)) = self.peek().cloned() else {
                    if matches!(self.peek(), Some(Tok::Num)) {
                        self.pos += 1;
                        bounded = false;
                        continue;
                    }
                    return None;
                };
                self.pos += 1;
                if self.eat("(") {
                    let args = self.args()?;
                    bounded = match method.as_str() {
                        "min" => bounded || args.iter().any(|&b| b),
                        "clamp" => args.get(1).copied().unwrap_or(false),
                        "len" => bounded,
                        "saturating_add" | "saturating_sub" | "saturating_mul" | "pow"
                        | "wrapping_add" | "wrapping_mul" | "next_power_of_two" => {
                            bounded && args.iter().all(|&b| b)
                        }
                        _ => false,
                    };
                } else {
                    bounded = false;
                }
            } else {
                return Some(bounded);
            }
        }
    }

    fn atom(&mut self) -> Option<bool> {
        match self.peek()?.clone() {
            Tok::Num => {
                self.pos += 1;
                Some(true)
            }
            Tok::Punct("(") => {
                self.pos += 1;
                let inner = self.expr()?;
                self.eat(")").then_some(inner)
            }
            Tok::Ident(_) => {
                let last = loop {
                    let Some(Tok::Ident(name)) = self.peek().cloned() else {
                        return None;
                    };
                    self.pos += 1;
                    if !self.eat("::") {
                        break name;
                    }
                };
                if self.eat("(") {
                    let args = self.args()?;
                    return Some(match last.as_str() {
                        "size_of" | "align_of" => true,
                        "min" => args.iter().any(|&b| b),
                        name => HELPERS.contains(&name),
                    });
                }
                Some(is_const_name(&last))
            }
            _ => None,
        }
    }
}

pub(super) fn is_bounded(arg: &str) -> bool {
    let mut parser = Parser {
        toks: tokenize(arg),
        pos: 0,
    };
    parser.expr().is_some_and(|bounded| bounded) && parser.pos == parser.toks.len()
}
