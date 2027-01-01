use std::collections::HashMap;
use std::ops::Range;

use super::tokens::{tokens, Token, TokenKind};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Kind {
    Fn,
    ConstFn,
    Type,
    Alias,
    Value,
    Static,
    Macro,
    MacroCall,
    Use,
    Mod,
    Trait,
    Impl,
    Extern,
    InnerAttribute,
}

impl Kind {
    pub(super) fn is_container(self) -> bool {
        matches!(self, Kind::Impl | Kind::Trait | Kind::Mod)
    }
}

#[derive(Debug)]
pub(super) struct Item {
    pub(super) kind: Kind,
    pub(super) name: String,
    pub(super) key: String,
    pub(super) public: bool,
    pub(super) parent: Option<usize>,
    pub(super) lines: (u32, u32),
    start: usize,
    head_end: usize,
    end: usize,
}

impl Item {
    pub(super) fn head(&self) -> Range<usize> {
        self.start..self.head_end
    }

    pub(super) fn body(&self) -> Range<usize> {
        if self.kind.is_container() {
            self.head_end..self.head_end
        } else {
            self.head_end..self.end
        }
    }

    pub(super) fn is_thread_local(&self) -> bool {
        self.kind == Kind::MacroCall && self.name == "thread_local"
    }

    pub(super) fn own_tokens(&self) -> Range<usize> {
        self.start..self.body().end
    }
}

pub(super) struct File<'a> {
    pub(super) tokens: Vec<Token<'a>>,
    pub(super) items: Vec<Item>,
    pub(super) unparsed_line: Option<u32>,
}

pub(super) fn parse(text: &str) -> File<'_> {
    let mut parser = Parser {
        file: File {
            tokens: tokens(text),
            items: Vec::new(),
            unparsed_line: None,
        },
        key_uses: HashMap::new(),
    };
    parser.items(&Level {
        range: 0..parser.file.tokens.len(),
        parent: None,
        prefix: "",
    });
    parser.file
}

pub(super) fn after_attributes(tokens: &[Token], range: Range<usize>) -> usize {
    let mut at = range.start;
    while at < range.end {
        if tokens[at].kind == TokenKind::Doc {
            at += 1;
        } else if tokens[at].is_mark("#") && at + 1 < range.end && tokens[at + 1].is_mark("[") {
            at = group_end(tokens, at + 1..range.end);
        } else {
            break;
        }
    }
    at
}

fn group_end(tokens: &[Token], range: Range<usize>) -> usize {
    let mut depth = 0i32;
    for at in range.clone() {
        if tokens[at].kind != TokenKind::Mark {
            continue;
        }
        match tokens[at].text {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => {
                depth -= 1;
                if depth == 0 {
                    return at + 1;
                }
            }
            _ => {}
        }
    }
    range.end
}

fn find_outside_groups(tokens: &[Token], range: Range<usize>, marks: &[&str]) -> usize {
    let mut at = range.start;
    while at < range.end {
        let token = &tokens[at];
        if token.kind == TokenKind::Mark && marks.contains(&token.text) {
            return at;
        }
        if ["(", "[", "{"].iter().any(|open| token.is_mark(open)) {
            at = group_end(tokens, at..range.end);
        } else {
            at += 1;
        }
    }
    range.end
}

struct Level<'p> {
    range: Range<usize>,
    parent: Option<usize>,
    prefix: &'p str,
}

struct Draft {
    kind: Kind,
    name: String,
    public: bool,
    start: usize,
    head_end: usize,
    end: usize,
}

struct Parser<'a> {
    file: File<'a>,
    key_uses: HashMap<String, u32>,
}

impl Parser<'_> {
    fn items(&mut self, level: &Level) {
        let mut at = level.range.start;
        while at < level.range.end {
            match self.item(at, level) {
                Some(next) => at = next,
                None => return,
            }
        }
    }

    fn item(&mut self, start: usize, level: &Level) -> Option<usize> {
        let limit = level.range.end;
        let mut at = after_attributes(&self.file.tokens, start..limit);
        if self.text(at, limit) == "#" && self.text(at + 1, limit) == "!" {
            let end = group_end(&self.file.tokens, at + 2..limit);
            self.push(
                level,
                Draft {
                    kind: Kind::InnerAttribute,
                    name: String::new(),
                    public: true,
                    start,
                    head_end: end,
                    end,
                },
            );
            return Some(end);
        }
        if at >= limit || self.text(at, limit) == ";" {
            return Some(at + 1);
        }
        let public = self.text(at, limit) == "pub";
        if public {
            at += 1;
            if self.text(at, limit) == "(" {
                at = group_end(&self.file.tokens, at..limit);
            }
        }
        let (keyword, is_const) = self.after_qualifiers(at, limit);
        let Some((kind, name, head_end, end)) = self.declaration(keyword, is_const, limit) else {
            let line = self.file.tokens[keyword.min(limit - 1)].line;
            self.file.unparsed_line.get_or_insert(line);
            return None;
        };
        let index = self.push(
            level,
            Draft {
                kind,
                name,
                public,
                start,
                head_end,
                end,
            },
        );
        if kind.is_container() {
            let own_key = self.file.items[index].key.rsplit('|').next().unwrap_or("");
            let prefix = format!("{}{own_key}/", level.prefix);
            self.items(&Level {
                range: head_end + 1..end.saturating_sub(1),
                parent: Some(index),
                prefix: &prefix,
            });
        }
        Some(end)
    }

    fn after_qualifiers(&self, start: usize, limit: usize) -> (usize, bool) {
        let (mut at, mut is_const) = (start, false);
        loop {
            let next = self.text(at + 1, limit);
            at += match self.text(at, limit) {
                "default" | "async" | "unsafe" | "safe" if self.is_word(at + 1, limit) => 1,
                "const" if matches!(next, "fn" | "unsafe" | "async" | "extern") => {
                    is_const = true;
                    1
                }
                "extern" if next == "fn" => 1,
                "extern" if next.ends_with(['"', '#']) && self.text(at + 2, limit) == "fn" => 2,
                _ => return (at, is_const),
            };
        }
    }

    fn declaration(
        &self,
        keyword: usize,
        is_const: bool,
        limit: usize,
    ) -> Option<(Kind, String, usize, usize)> {
        let tokens = &self.file.tokens;
        let name = |at| self.text(at, limit).trim_start_matches("r#").to_string();
        let to_semicolon =
            || (find_outside_groups(tokens, keyword + 1..limit, &[";"]) + 1).min(limit);
        let to_block = |from: usize| {
            let head_end = find_outside_groups(tokens, from..limit, &["{", ";"]);
            let end = if self.text(head_end, limit) == "{" {
                group_end(tokens, head_end..limit)
            } else {
                (head_end + 1).min(limit)
            };
            (head_end, end)
        };
        let value_name = || name(keyword + 1 + usize::from(name(keyword + 1) == "mut"));
        let whole = |kind, name, end| Some((kind, name, end, end));
        match self.text(keyword, limit) {
            "fn" => {
                let (head_end, end) = to_block(keyword + 2);
                let kind = if is_const { Kind::ConstFn } else { Kind::Fn };
                Some((kind, name(keyword + 1), head_end, end))
            }
            "const" => whole(Kind::Value, value_name(), to_semicolon()),
            "static" => whole(Kind::Static, value_name(), to_semicolon()),
            "type" => whole(Kind::Alias, value_name(), to_semicolon()),
            "use" => whole(Kind::Use, String::new(), to_semicolon()),
            "struct" | "enum" | "union" if self.is_word(keyword + 1, limit) => {
                whole(Kind::Type, name(keyword + 1), to_block(keyword + 1).1)
            }
            "extern" => whole(Kind::Extern, String::new(), to_block(keyword + 1).1),
            "trait" | "mod" => {
                let (head_end, end) = to_block(keyword + 1);
                let is_trait = self.text(keyword, limit) == "trait";
                let kind = if is_trait { Kind::Trait } else { Kind::Mod };
                let is_inline = self.text(head_end, limit) == "{";
                let head_end = if is_inline { head_end } else { end };
                Some((kind, name(keyword + 1), head_end, end))
            }
            "impl" => {
                let (head_end, end) = to_block(keyword + 1);
                let head: Vec<&str> = tokens[keyword..head_end].iter().map(|t| t.text).collect();
                Some((Kind::Impl, head.join(" "), head_end, end))
            }
            _ => self.macro_call(keyword, limit),
        }
    }

    fn macro_call(&self, start: usize, limit: usize) -> Option<(Kind, String, usize, usize)> {
        let mut bang = start;
        while self.is_word(bang, limit) || self.text(bang, limit) == ":" {
            bang += 1;
        }
        if bang == start || self.text(bang, limit) != "!" {
            return None;
        }
        let (kind, name_at, open) = if self.text(start, limit) == "macro_rules" {
            (Kind::Macro, bang + 1, bang + 2)
        } else {
            (Kind::MacroCall, bang - 1, bang + 1)
        };
        let mut end = group_end(&self.file.tokens, open.min(limit)..limit);
        end += usize::from(self.text(end, limit) == ";");
        let name = self.text(name_at, limit).trim_start_matches("r#");
        Some((kind, name.to_string(), end, end))
    }

    fn text(&self, at: usize, limit: usize) -> &str {
        self.file.tokens[..limit].get(at).map_or("", |t| t.text)
    }

    fn is_word(&self, at: usize, limit: usize) -> bool {
        self.file.tokens[..limit]
            .get(at)
            .is_some_and(|t| t.kind == TokenKind::Word)
    }

    fn push(&mut self, level: &Level, draft: Draft) -> usize {
        let name = draft.name.as_str();
        let (class, label) = match draft.kind {
            Kind::Fn | Kind::ConstFn => ("fn", name),
            Kind::Mod => ("mod", name),
            Kind::Type | Kind::Alias | Kind::Trait => ("type", name),
            Kind::Value | Kind::Static => ("value", name),
            Kind::Macro => ("macro", name),
            Kind::Impl => ("", name),
            Kind::Use => ("", "Use"),
            Kind::Extern => ("", "Extern"),
            Kind::MacroCall => ("", "Call"),
            Kind::InnerAttribute => ("", "Inner"),
        };
        let mut key = format!("{}|{class} {label}", level.prefix);
        let uses = self.key_uses.entry(key.clone()).or_insert(0);
        *uses += 1;
        if *uses > 1 {
            key = format!("{key}#{uses}");
        }
        let container = level.parent.map(|parent| self.file.items[parent].kind);
        let first = self.file.tokens[draft.start].line;
        let last = self.file.tokens[draft.start..draft.end]
            .last()
            .map_or(first, |t| t.line + t.text.matches('\n').count() as u32);
        self.file.items.push(Item {
            kind: draft.kind,
            name: draft.name,
            key,
            public: draft.public || draft.kind == Kind::Macro || container == Some(Kind::Trait),
            parent: level.parent,
            lines: (first, last),
            start: draft.start,
            head_end: draft.head_end,
            end: draft.end,
        });
        self.file.items.len() - 1
    }
}
