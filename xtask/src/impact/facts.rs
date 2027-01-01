use std::collections::{BTreeMap, BTreeSet};

use super::index::{Index, Site};
use super::items::{after_attributes, Item, Kind};
use super::tokens::{Token, TokenKind};

const INTERIOR_MUTABILITY: [&str; 7] = [
    "Atomic", "Mutex", "RwLock", "Once", "Lazy", "Cell", "Condvar",
];

pub(super) enum Home<'a> {
    Module,
    Trait,
    Impl {
        trait_name: Option<&'a str>,
        type_name: Option<&'a str>,
    },
}

pub(super) fn words<'t, 'a>(tokens: &'t [Token<'a>]) -> impl Iterator<Item = &'a str> + 't {
    tokens
        .iter()
        .filter(|token| token.kind != TokenKind::Doc)
        .map(|token| token.text)
}

impl<'i, 'a> Site<'i, 'a> {
    pub(super) fn home(self) -> Home<'a> {
        let containers = std::iter::successors(self.parent(), |site| site.parent());
        for container in containers {
            match container.item().kind {
                Kind::Impl => return container.impl_header(),
                Kind::Trait => return Home::Trait,
                _ => {}
            }
        }
        Home::Module
    }

    pub(super) fn self_type(self) -> Option<&'a str> {
        match self.home() {
            Home::Impl { type_name, .. } => type_name,
            _ => None,
        }
    }

    pub(super) fn impl_header(self) -> Home<'a> {
        let head: Vec<&str> = words(self.head()).collect();
        let start = head.iter().position(|word| *word == "impl").unwrap_or(0) + 1;
        let outside_brackets = words_outside_brackets(head.get(start..).unwrap_or_default());
        let named = |words: &[&'a str]| {
            words.iter().copied().rfind(|word| {
                word.starts_with(char::is_alphabetic)
                    && !matches!(*word, "dyn" | "mut" | "const" | "impl" | "unsafe")
            })
        };
        let split = outside_brackets.iter().rposition(|word| *word == "for");
        Home::Impl {
            trait_name: split.and_then(|at| named(&outside_brackets[..at])),
            type_name: named(&outside_brackets[split.map_or(0, |at| at + 1)..]),
        }
    }

    pub(super) fn private_path(self) -> Option<&'a str> {
        if !self.item().is_thread_local() {
            return (!self.item().public).then(|| self.path());
        }
        let words: Vec<&str> = words(self.tokens()).collect();
        let is_public = |after: &[&str]| after[0] == "pub" && after[1..] != ["(", "super", ")"];
        if !words.contains(&"pub") {
            Some(self.path())
        } else if words.windows(4).any(is_public) {
            None
        } else {
            self.index().parent_of(self.path())
        }
    }

    pub(super) fn scope(self) -> Option<&'a str> {
        if self.item().kind == Kind::Macro || self.is_of_trait() {
            return None;
        }
        let head = self.head();
        let words: Vec<&str> = words(&head[after_attributes(head, 0..head.len())..]).collect();
        let named = match words.as_slice() {
            ["pub", "(", "in", path @ ..] => path,
            ["pub", "(", path @ ..] => path,
            ["pub", ..] => return None,
            _ => return Some(self.path()),
        };
        let named = named.iter().take_while(|word| **word != ")");
        let mut steps = named.filter(|word| **word != ":");
        let mut path = match steps.next() {
            Some(&"crate") => self.index().crate_root(self.path())?,
            Some(&"super") => self.index().parent_of(self.path())?,
            Some(&"self") => self.path(),
            _ => return None,
        };
        for step in steps {
            path = match *step {
                "super" => self.index().parent_of(path)?,
                module => self.index().child_of(path, module)?,
            };
        }
        Some(path)
    }

    pub(super) fn is_of_trait(self) -> bool {
        match self.home() {
            Home::Impl { trait_name, .. } => trait_name.is_some(),
            Home::Trait => true,
            Home::Module => false,
        }
    }

    pub(super) fn is_test(self) -> bool {
        let head: Vec<&str> = words(self.head()).collect();
        head.windows(4)
            .any(|words| words == ["#", "[", "test", "]"])
    }

    pub(super) fn takes_self(self) -> bool {
        let mut words = words(self.head());
        words.any(|word| word == "fn") && words.any(|word| word == "self")
    }

    pub(super) fn signature(self) -> impl Iterator<Item = &'a str> + 'i {
        let head = self.head();
        words(&head[after_attributes(head, 0..head.len())..]).filter(|word| *word != "pub")
    }

    pub(super) fn field_types(self) -> BTreeMap<String, String> {
        let words: Vec<&str> = words(self.tokens()).collect();
        let mut fields = positional_fields(&words);
        let mut at = 0;
        while at + 2 < words.len() {
            if words[at + 1] != ":" || words[at + 2] == ":" || at > 0 && words[at - 1] == ":" {
                at += 1;
                continue;
            }
            let end = field_end(&words, at + 2);
            fields.insert(words[at].to_string(), words[at + 2..end].concat());
            at = end;
        }
        fields
    }
}

fn words_outside_brackets<'a>(words: &[&'a str]) -> Vec<&'a str> {
    let mut depth = 0;
    let mut outside = Vec::new();
    let mut previous = "";
    for word in words {
        match *word {
            "<" | "(" | "[" => depth += 1,
            ">" if previous == "-" => {}
            ">" | ")" | "]" => depth -= 1,
            "where" if depth == 0 => break,
            _ if depth == 0 => outside.push(*word),
            _ => {}
        }
        previous = word;
    }
    outside
}

fn positional_fields(words: &[&str]) -> BTreeMap<String, String> {
    let mut fields = BTreeMap::new();
    let declared = words.iter().skip_while(|word| **word != "struct");
    let opening = declared.clone().find(|word| matches!(**word, "(" | "{"));
    if opening != Some(&"(") {
        return fields;
    }
    let mut at = words.len() - declared.count();
    at += words[at..].iter().take_while(|word| **word != "(").count() + 1;
    loop {
        let end = field_end(words, at);
        fields.insert(fields.len().to_string(), words[at..end].concat());
        if words.get(end) != Some(&",") {
            return fields;
        }
        at = end + 1;
    }
}

fn field_end(words: &[&str], start: usize) -> usize {
    let mut depth = 0;
    for (at, word) in words.iter().enumerate().skip(start) {
        match *word {
            "<" | "(" | "[" | "{" => depth += 1,
            ">" if words[at - 1] == "-" => {}
            ">" | ")" | "]" | "}" if depth > 0 => depth -= 1,
            "," | ")" | "}" if depth == 0 => return at,
            _ => {}
        }
    }
    words.len()
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Import {
    path: String,
    pub(super) name: String,
    pub(super) public: bool,
}

impl Import {
    pub(super) fn module(&self) -> &str {
        let module = self.path.strip_suffix(&self.name).unwrap_or(&self.path);
        module
            .trim_end_matches(':')
            .rsplit(':')
            .next()
            .unwrap_or("")
    }
}

pub(super) fn imports(index: &Index, file: usize) -> BTreeSet<Import> {
    index
        .sites(file)
        .filter(|site| site.item().kind == Kind::Use)
        .flat_map(|site| imports_of(site.head(), site.item()))
        .collect()
}

pub(super) fn imports_of(head: &[Token], item: &Item) -> Vec<Import> {
    let mut words = words(head);
    let attributes: String = words.by_ref().take_while(|word| *word != "use").collect();
    let mut found = Vec::new();
    let mut outer_paths = Vec::new();
    let mut path = format!("{attributes}:");
    let mut name = "";
    for word in words {
        match word {
            "{" => {
                outer_paths.push(path.clone());
                name = "";
            }
            "}" | "," | ";" => {
                if !name.is_empty() {
                    let group = path.trim_end_matches("self").trim_end_matches(':');
                    let name = if name == "self" {
                        group.rsplit(':').next().unwrap_or("")
                    } else {
                        name
                    };
                    found.push(Import {
                        path: path.clone(),
                        name: name.to_string(),
                        public: item.public,
                    });
                }
                name = "";
                if word == "}" {
                    path = outer_paths.pop().unwrap_or_default();
                } else {
                    path = outer_paths.last().cloned().unwrap_or_default();
                }
            }
            ":" => path.push(':'),
            _ => {
                path.push_str(word);
                name = word.trim_start_matches("r#");
            }
        }
    }
    found
}

pub(super) struct SharedStatic<'i, 'a> {
    pub(super) name: &'a str,
    pub(super) site: Site<'i, 'a>,
}

pub(super) fn shared_statics<'i, 'a>(index: &'i Index<'a>) -> Vec<SharedStatic<'i, 'a>> {
    let mut found = Vec::new();
    for site in index.all_sites() {
        let item = site.item();
        let tokens = site.tokens();
        let is_thread_local = item.is_thread_local();
        let is_mutable = |token: &Token| {
            token.text == "mut"
                || INTERIOR_MUTABILITY
                    .iter()
                    .any(|name| token.text.starts_with(name))
        };
        if is_thread_local || item.kind == Kind::Static && tokens.iter().any(is_mutable) {
            let limit = if is_thread_local { usize::MAX } else { 1 };
            let declared = (0..tokens.len()).filter(|at| tokens[*at].text == "static");
            for at in declared.take(limit) {
                let name = tokens[at + 1..].iter().find(|token| token.text != "mut");
                found.extend(name.map(|name| SharedStatic {
                    name: name.plain(),
                    site,
                }));
            }
        }
    }
    found
}
