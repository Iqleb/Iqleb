use super::closure::Closure;
use super::facts::words;
use super::index::Site;
use super::items::Kind;
use super::names::{Form, Name};
use super::tokens::{Token, TokenKind};

pub(super) const DECLARING: [&str; 9] = [
    "type",
    "trait",
    "fn",
    "static",
    "const",
    "struct",
    "enum",
    "mod",
    "macro_rules",
];

impl Closure {
    pub(super) fn follow_definition(&mut self, call: Site) {
        let name = &call.item().name;
        for definition in call.index().mentions(name) {
            if definition.item().kind != Kind::Macro || definition.item().name != *name {
                continue;
            }
            self.run(definition.key());
            if !call.path().contains("/tests/") {
                self.name_generated_items(definition, call);
            }
        }
    }

    fn name_generated_items(&mut self, definition: Site, call: Site) {
        let words: Vec<&str> = words(definition.tokens()).collect();
        let (mut owner, mut depth, mut owner_depth) = ("", 0, 0);
        for (at, word) in words.iter().enumerate() {
            let declared = &words[at + 1..];
            match (*word, declared) {
                ("impl", _) => {
                    let header = declared.iter().take_while(|word| **word != "{");
                    owner = header.last().copied().unwrap_or_default();
                    owner_depth = depth;
                }
                ("{", _) => depth += 1,
                ("}", _) => {
                    depth -= 1;
                    if depth == owner_depth {
                        owner = "";
                    }
                }
                (_, ["$", ..]) if DECLARING.contains(word) => self.name_arguments(call),
                ("const", ["fn", name, ..]) => self.name_member(name, owner, true, false, None),
                ("const", [name, ..]) if !owner.is_empty() => {
                    self.name_member(name, owner, false, false, None);
                }
                ("fn", _) => {}
                (_, [name, ..]) if DECLARING.contains(word) => {
                    self.name(Name::new(Form::Any, name));
                }
                _ => {}
            }
        }
    }

    fn name_arguments(&mut self, call: Site) {
        let is_bang = |token: &&Token| token.text == "!";
        let arguments = call.tokens().iter().skip_while(|token| !is_bang(token));
        let mut depth = 0;
        for token in arguments {
            match token.text {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth -= 1,
                _ if depth == 1 && token.kind == TokenKind::Word => {
                    self.name(Name::new(Form::Any, token.plain()));
                }
                _ => {}
            }
        }
    }
}
