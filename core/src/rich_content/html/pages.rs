use std::cell::Cell;
use std::rc::Rc;

use html5ever::tendril::StrTendril;
use html5ever::tokenizer::{
    BufferQueue, ParseError, StartTag, TagToken, Token, TokenSink, TokenSinkResult, Tokenizer,
    TokenizerOpts,
};
use html5ever::tree_builder::{TreeBuilder, TreeBuilderOpts, TreeSink};
use html5ever::{local_name, ns, Attribute, LocalName, QualName, TokenizerResult};

use super::dom::{is_event_attribute, is_kept_attribute, Budget, Dom, NodeId, Sink};
use super::limits::{MAX_FORMATTING_STEPS, MAX_TAG_ATTRIBUTES};

const PIECE_BYTES: usize = 4 * 1024;

const SECTION: &[u8] = b"[CDATA[";

pub(super) const FOLDED: char = ' ';

struct Tokens {
    tree: TreeBuilder<NodeId, Sink>,
    seen: Cell<usize>,
    holders: Cell<usize>,
    steps: Cell<usize>,
    budget: Rc<Budget>,
}

impl TokenSink for Tokens {
    type Handle = NodeId;

    fn process_token(&self, mut token: Token, line: u64) -> TokenSinkResult<NodeId> {
        if !matches!(token, ParseError(_)) {
            self.seen.set(self.seen.get() + 1);
        }
        if let TagToken(tag) = &mut token {
            if is_formatting(&tag.name) {
                self.steps.set(self.steps.get() + self.holders.get());
                if self.steps.get() > MAX_FORMATTING_STEPS {
                    self.budget.trip("formatting steps", MAX_FORMATTING_STEPS);
                }
                if tag.kind == StartTag {
                    fold(&mut tag.attrs);
                }
            } else if tag.kind == StartTag
                && matches!(
                    tag.name,
                    local_name!("applet")
                        | local_name!("marquee")
                        | local_name!("object")
                        | local_name!("template")
                )
            {
                self.holders.set(self.holders.get() + 1);
            }
        }
        if self.budget.exceeded().is_some() {
            return TokenSinkResult::Continue;
        }
        self.tree.process_token(token, line)
    }

    fn end(&self) {
        self.tree.end();
    }

    fn adjusted_current_node_present_but_not_in_html_namespace(&self) -> bool {
        self.tree
            .adjusted_current_node_present_but_not_in_html_namespace()
    }
}

fn is_formatting(name: &LocalName) -> bool {
    matches!(
        *name,
        local_name!("a")
            | local_name!("b")
            | local_name!("big")
            | local_name!("code")
            | local_name!("em")
            | local_name!("font")
            | local_name!("i")
            | local_name!("nobr")
            | local_name!("s")
            | local_name!("small")
            | local_name!("strike")
            | local_name!("strong")
            | local_name!("tt")
            | local_name!("u")
    )
}

fn fold(attributes: &mut Vec<Attribute>) {
    let (kept, mut rest): (Vec<_>, Vec<_>) = attributes.drain(..).partition(|attribute| {
        let name = &attribute.name.local;
        is_kept_attribute(name)
            || matches!(
                *name,
                local_name!("color") | local_name!("face") | local_name!("size")
            )
    });
    *attributes = kept;
    if rest.is_empty() {
        return;
    }
    rest.sort();
    let events = rest
        .iter()
        .filter(|attribute| is_event_attribute(&attribute.name.local))
        .count();
    let mut value = StrTendril::new();
    for attribute in &rest {
        value.push_slice(&attribute.name.local);
        value.push_char('\0');
        value.push_tendril(&attribute.value);
        value.push_char('\0');
    }
    let name = LocalName::from(format!("{FOLDED}{events}"));
    attributes.push(Attribute {
        name: QualName::new(None, ns!(), name),
        value,
    });
}

#[derive(Clone, Copy)]
enum At {
    Open,
    Close,
    Declaration(usize),
    Section(usize),
    Silent,
    Name,
    BeforeAttribute,
    Attribute,
    AfterAttribute,
    BeforeValue,
    Value,
    Quoted(u8),
    Ended,
}

struct Markup {
    at: At,
    attributes: usize,
    foreign: bool,
}

impl Markup {
    fn read(&mut self, text: &str) {
        for byte in text.bytes() {
            self.step(byte);
        }
    }

    fn step(&mut self, byte: u8) {
        let space = matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | b'\x0c');
        self.at = match (self.at, byte) {
            (At::Silent, _) => At::Silent,
            (At::Section(2), b'>') | (At::Close, b'>') => At::Ended,
            (At::Section(matched), b']') => At::Section((matched + 1).min(2)),
            (At::Section(_), _) => At::Section(0),
            (At::Declaration(matched), _) => match SECTION.get(matched) {
                Some(wanted) if *wanted != byte => At::Silent,
                _ if matched + 1 == SECTION.len() => At::Section(0),
                _ => At::Declaration(matched + 1),
            },
            (At::Open, b'!') if self.foreign => At::Declaration(0),
            (At::Open, b'/') => At::Close,
            (At::Open | At::Close, _) if byte.is_ascii_alphabetic() => At::Name,
            (At::Open | At::Close, _) => At::Silent,
            (At::Quoted(quote), _) if byte == quote => At::BeforeAttribute,
            (At::Quoted(quote), _) => At::Quoted(quote),
            (At::Ended, _) | (_, b'>') => At::Ended,
            (At::Value, _) if !space => At::Value,
            (At::BeforeValue, _) if space => At::BeforeValue,
            (At::BeforeValue, b'"' | b'\'') => At::Quoted(byte),
            (At::BeforeValue, _) => At::Value,
            (At::Attribute | At::AfterAttribute, b'=') => At::BeforeValue,
            (At::Attribute | At::AfterAttribute, _) if space => At::AfterAttribute,
            (_, b'/') => At::BeforeAttribute,
            _ if space => At::BeforeAttribute,
            (At::BeforeAttribute | At::AfterAttribute, _) => {
                self.attributes += 1;
                At::Attribute
            }
            (at @ (At::Attribute | At::Value), _) => at,
            (At::Name, _) => At::Name,
        };
    }
}

pub(super) struct Pages {
    tokenizer: Tokenizer<Tokens>,
    input: BufferQueue,
    budget: Rc<Budget>,
    markup: Option<(usize, Markup)>,
}

impl Pages {
    pub(super) fn new(budget: &Rc<Budget>) -> Self {
        let tree = TreeBuilderOpts {
            scripting_enabled: false,
            ..TreeBuilderOpts::default()
        };
        let options = TokenizerOpts {
            discard_bom: false,
            ..TokenizerOpts::default()
        };
        let tokens = Tokens {
            tree: TreeBuilder::new(Sink::new(Rc::clone(budget)), tree),
            seen: Cell::new(0),
            holders: Cell::new(0),
            steps: Cell::new(0),
            budget: Rc::clone(budget),
        };
        Self {
            tokenizer: Tokenizer::new(tokens, options),
            input: BufferQueue::default(),
            budget: Rc::clone(budget),
            markup: None,
        }
    }

    fn feed(&self, text: &str) {
        self.input.push_back(StrTendril::from_slice(text));
        while !matches!(self.tokenizer.feed(&self.input), TokenizerResult::Done) {}
    }

    fn drop_ended_markup(&mut self) {
        let seen = self.tokenizer.sink.seen.get();
        self.markup.take_if(|(since, markup)| match markup.at {
            At::Section(_) => false,
            At::Ended => true,
            _ => *since != seen,
        });
    }

    pub(super) fn read(&mut self, mut text: &str) {
        while !text.is_empty() {
            if let Some(rest) = text.strip_prefix('<') {
                self.feed("<");
                self.drop_ended_markup();
                if let Some((_, markup)) = &mut self.markup {
                    markup.step(b'<');
                } else {
                    let markup = Markup {
                        at: At::Open,
                        attributes: 0,
                        foreign: self
                            .tokenizer
                            .sink
                            .adjusted_current_node_present_but_not_in_html_namespace(),
                    };
                    self.markup = Some((self.tokenizer.sink.seen.get(), markup));
                }
                text = rest;
            }
            let mut end = text.find('<').unwrap_or(text.len()).min(PIECE_BYTES);
            while !text.is_char_boundary(end) {
                end += 1;
            }
            let (piece, rest) = text.split_at(end);
            if let Some((_, markup)) = &mut self.markup {
                markup.read(piece);
            }
            self.feed(piece);
            self.drop_ended_markup();
            if matches!(&self.markup, Some((_, markup)) if markup.attributes > MAX_TAG_ATTRIBUTES) {
                self.budget
                    .trip("attributes of one tag", MAX_TAG_ATTRIBUTES);
            }
            if self.budget.exceeded().is_some() {
                return;
            }
            text = rest;
        }
    }

    pub(super) fn finish(self) -> Dom {
        self.tokenizer.end();
        self.tokenizer.sink.tree.sink.finish()
    }
}

#[cfg(test)]
mod tests;
