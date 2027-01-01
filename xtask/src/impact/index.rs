use std::collections::{BTreeSet, HashMap, HashSet};
use std::ops::Range;
use std::sync::{Arc, Mutex};

use super::facts::imports_of;
use super::items::{parse, File, Item, Kind};
use super::modules::{module_name, Mount};
use super::sources::Sources;
use super::tokens::{Token, TokenKind};
use super::Key;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub(super) struct Place {
    pub(super) file: usize,
    pub(super) item: usize,
}

pub(crate) struct Index<'a> {
    pub(super) paths: Vec<&'a str>,
    pub(super) files: Vec<File<'a>>,
    positions: HashMap<&'a str, usize>,
    pub(super) mentions: HashMap<&'a str, Vec<Place>>,
    occurrences: HashMap<&'a str, Vec<(usize, usize)>>,
    children: Vec<HashMap<usize, Vec<usize>>>,
    pub(super) glob_importers: HashMap<String, Vec<usize>>,
    pub(super) modules: HashMap<&'a str, Vec<usize>>,
    types: HashSet<String>,
    traits: HashSet<String>,
    pub(super) mounts: Vec<Mount>,
    pub(super) seeing: Mutex<HashMap<usize, Arc<HashSet<usize>>>>,
}

impl<'a> Index<'a> {
    pub(crate) fn new(sources: &'a Sources) -> Self {
        let mut index = Index {
            paths: Vec::new(),
            files: Vec::new(),
            positions: HashMap::new(),
            mentions: HashMap::new(),
            occurrences: HashMap::new(),
            children: Vec::new(),
            glob_importers: HashMap::new(),
            modules: HashMap::new(),
            types: HashSet::new(),
            traits: HashSet::new(),
            mounts: Vec::new(),
            seeing: Mutex::default(),
        };
        for (path, text) in sources {
            index.add(path, parse(text));
        }
        index.mounts = (0..index.files.len())
            .flat_map(|file| index.mounts_in(file))
            .collect();
        index
    }

    fn add(&mut self, path: &'a str, parsed: File<'a>) {
        let file = self.files.len();
        let mut children: HashMap<usize, Vec<usize>> = HashMap::new();
        for (at, token) in parsed.tokens.iter().enumerate() {
            for word in words_in(token) {
                self.occurrences.entry(word).or_default().push((file, at));
            }
        }
        for (position, item) in parsed.items.iter().enumerate() {
            if let Some(parent) = item.parent {
                children.entry(parent).or_default().push(position);
            }
            let place = Place {
                file,
                item: position,
            };
            let tokens = &parsed.tokens[item.own_tokens()];
            for word in tokens.iter().flat_map(words_in) {
                let places = self.mentions.entry(word).or_default();
                if places.last() != Some(&place) {
                    places.push(place);
                }
            }
            match item.kind {
                Kind::Type => {
                    self.types.insert(item.name.clone());
                }
                Kind::Trait => {
                    self.traits.insert(item.name.clone());
                }
                Kind::Use => {
                    for import in imports_of(tokens, item) {
                        if import.name == "*" {
                            let importers = self.glob_importers.entry(import.module().to_string());
                            importers.or_default().push(file);
                        }
                    }
                }
                _ => {}
            }
        }
        self.modules
            .entry(module_name(path))
            .or_default()
            .push(file);
        self.paths.push(path);
        self.positions.insert(path, file);
        self.children.push(children);
        self.files.push(parsed);
    }

    pub(super) fn file(&self, path: &str) -> Option<usize> {
        self.positions.get(path).copied()
    }

    pub(super) fn declares_type(&self, name: &str) -> bool {
        self.types.contains(name)
    }

    pub(super) fn declares_trait(&self, name: &str) -> bool {
        self.traits.contains(name)
    }

    pub(super) fn site(&self, place: Place) -> Site<'_, 'a> {
        Site { index: self, place }
    }

    pub(super) fn sites(&self, file: usize) -> impl Iterator<Item = Site<'_, 'a>> {
        (0..self.files[file].items.len()).map(move |item| self.site(Place { file, item }))
    }

    pub(super) fn all_sites(&self) -> impl Iterator<Item = Site<'_, 'a>> {
        (0..self.files.len()).flat_map(|file| self.sites(file))
    }

    pub(super) fn find(&self, (path, key): &Key) -> Option<Site<'_, 'a>> {
        self.sites(self.file(path)?)
            .find(|site| site.item().key == *key)
    }

    pub(super) fn mentions(&self, word: &str) -> Vec<Site<'_, 'a>> {
        let mut places = Vec::new();
        for place in self.mentions.get(word).into_iter().flatten() {
            self.add_leaves(*place, &mut places);
        }
        places.sort_unstable();
        places.dedup();
        places.into_iter().map(|place| self.site(place)).collect()
    }

    fn add_leaves(&self, place: Place, leaves: &mut Vec<Place>) {
        if !self.site(place).item().kind.is_container() {
            leaves.push(place);
            return;
        }
        let children = self.children[place.file].get(&place.item);
        for item in children.into_iter().flatten().copied() {
            let file = place.file;
            self.add_leaves(Place { file, item }, leaves);
        }
    }

    pub(super) fn aliases_of(&self, name: &str) -> BTreeSet<String> {
        let mut aliases = BTreeSet::new();
        for site in self.mentions(name) {
            match site.item().kind {
                Kind::Alias => {
                    aliases.insert(site.item().name.clone());
                }
                Kind::Use => {
                    for tokens in site.tokens().windows(3) {
                        if tokens[0].plain() == name && tokens[1].text == "as" {
                            aliases.insert(tokens[2].plain().to_string());
                        }
                    }
                }
                _ => {}
            }
        }
        aliases
    }
}

#[derive(Clone, Copy)]
pub(super) struct Site<'i, 'a> {
    index: &'i Index<'a>,
    pub(super) place: Place,
}

impl<'i, 'a> Site<'i, 'a> {
    pub(super) fn index(self) -> &'i Index<'a> {
        self.index
    }

    pub(super) fn path(self) -> &'a str {
        self.index.paths[self.place.file]
    }

    pub(super) fn file(self) -> &'i File<'a> {
        &self.index.files[self.place.file]
    }

    pub(super) fn item(self) -> &'i Item {
        &self.file().items[self.place.item]
    }

    pub(super) fn key(self) -> Key {
        (self.path().to_string(), self.item().key.clone())
    }

    pub(super) fn head(self) -> &'i [Token<'a>] {
        &self.file().tokens[self.item().head()]
    }

    pub(super) fn body(self) -> &'i [Token<'a>] {
        &self.file().tokens[self.item().body()]
    }

    pub(super) fn tokens(self) -> &'i [Token<'a>] {
        &self.file().tokens[self.item().own_tokens()]
    }

    pub(super) fn parent(self) -> Option<Self> {
        let place = Place {
            file: self.place.file,
            item: self.item().parent?,
        };
        Some(self.index.site(place))
    }

    pub(super) fn mentions(self, word: &str, accept: impl Fn(&[Token], usize) -> bool) -> bool {
        let tokens = &self.file().tokens;
        let is_hit = |at: usize| match tokens[at].kind {
            TokenKind::Word => tokens[at].plain() == word && accept(tokens, at),
            _ => words_in(&tokens[at]).any(|found| found == word),
        };
        let found = self.index.occurrences.get(word);
        let found = found.map_or(&[][..], Vec::as_slice);
        let any_in = |range: Range<usize>| {
            let file = self.place.file;
            let first = found.partition_point(|at| *at < (file, range.start));
            let inside = found[first..]
                .iter()
                .take_while(|at| **at < (file, range.end));
            inside.into_iter().any(|(_, at)| is_hit(*at))
        };
        any_in(self.item().own_tokens())
            || std::iter::successors(self.parent(), |site| site.parent())
                .any(|site| any_in(site.item().head()))
    }
}

fn words_in<'a>(token: &Token<'a>) -> impl Iterator<Item = &'a str> {
    let word = (token.kind == TokenKind::Word).then(|| token.plain());
    let text = if token.kind == TokenKind::Text {
        token.text
    } else {
        ""
    };
    word.into_iter().chain(format_arguments(text))
}

fn format_arguments(text: &str) -> impl Iterator<Item = &str> {
    text.split('{').skip(1).flat_map(|rest| {
        let placeholder = rest.split('}').next().unwrap_or("");
        let is_name_end = |c: char| !(c.is_alphanumeric() || c == '_');
        let first = placeholder.split(is_name_end).next();
        let sizes = placeholder.split('$').rev().skip(1);
        let sizes = sizes.filter_map(move |size| size.rsplit(is_name_end).next());
        first
            .into_iter()
            .chain(sizes)
            .filter(|name| !name.is_empty())
    })
}
