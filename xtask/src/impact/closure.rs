use std::collections::{BTreeMap, BTreeSet, HashSet};

use super::facts::{shared_statics, Home};
use super::index::{Index, Place, Site};
use super::items::Kind;
use super::macros::DECLARING;
use super::modules::module_name;
use super::names::{Form, Name};
use super::tokens::{Token, TokenKind};
use super::Key;

const DERIVED_CONSTRUCTORS: [&str; 6] = [
    "Deserialize",
    "Default",
    "Parser",
    "Args",
    "Subcommand",
    "ValueEnum",
];

#[derive(Default)]
pub(super) struct Closure {
    pub(super) functions: BTreeSet<Key>,
    pub(super) everything: Vec<String>,
    pub(super) whole_programs: BTreeSet<String>,
    pub(super) moved_files: BTreeSet<String>,
    pub(super) mentioning: BTreeMap<(String, String), BTreeSet<Key>>,
    pub(super) mentioned: BTreeSet<(Key, String)>,
    pub(super) follows_all: bool,
    pub(super) in_changed_scope: BTreeSet<Key>,
    pub(super) rebound: Vec<Name>,
    pub(super) moved: BTreeSet<Key>,
    unchecked: Vec<Key>,
    pending: Vec<Name>,
    named: HashSet<Name>,
}

impl Closure {
    pub(super) fn run(&mut self, key: Key) {
        if self.functions.insert(key.clone()) {
            self.unchecked.push(key);
        }
    }

    pub(super) fn name(&mut self, name: Name) {
        if !matches!(name.word.as_str(), "" | "_") && self.named.insert(name.clone()) {
            self.pending.push(name);
        }
    }

    pub(super) fn name_member(
        &mut self,
        word: &str,
        owner: &str,
        is_method: bool,
        through_alias: bool,
        scope: Option<&str>,
    ) {
        let member = |form| {
            Name::new(form, word)
                .of(owner)
                .private_to(scope)
                .through_alias(through_alias)
        };
        self.name(member(Form::Associated));
        if is_method {
            self.name(member(Form::Method));
        }
    }

    pub(super) fn name_declared(&mut self, site: Site, through_alias: bool) {
        let item = site.item();
        let is_reached_by_module = item.kind != Kind::Macro && matches!(site.home(), Home::Module);
        let owner = if is_reached_by_module {
            module_name(site.path())
        } else {
            ""
        };
        self.name(
            Name::new(Form::Bare, &item.name)
                .of(owner)
                .private_to(site.scope())
                .through_alias(through_alias),
        );
    }

    pub(super) fn implementation(
        &mut self,
        index: &Index,
        type_name: Option<&str>,
        trait_name: &str,
    ) {
        let name = type_name
            .filter(|name| index.declares_type(name))
            .unwrap_or(trait_name);
        self.name(Name::new(Form::Any, name));
    }

    pub(super) fn rebound(&self, index: &Index) -> BTreeMap<Key, BTreeSet<String>> {
        let mentioning = |through_alias: bool| {
            let mut closure = Closure {
                follows_all: true,
                ..Closure::default()
            };
            let names = self.rebound.iter();
            for name in names.filter(|name| name.through_alias == through_alias) {
                closure.name(name.clone().through_alias(false));
            }
            closure.finish(index, &|_| true);
            closure.mentioned
        };
        let mut rebound: BTreeMap<Key, BTreeSet<String>> = BTreeMap::new();
        for (key, word) in mentioning(false) {
            rebound.entry(key).or_default().insert(word);
        }
        let redirected = mentioning(true).into_iter().map(|(key, _)| key);
        for key in redirected.chain(self.in_changed_scope.iter().cloned()) {
            let words = index.words_of(&key).into_keys().map(String::from);
            rebound.entry(key).or_default().extend(words);
        }
        rebound
    }

    pub(super) fn naming(index: &Index, items: &BTreeSet<Key>) -> BTreeSet<Key> {
        let mut closure = Closure {
            follows_all: true,
            ..Closure::default()
        };
        for site in items.iter().filter_map(|key| index.find(key)) {
            match (site.item().kind, site.home()) {
                (
                    Kind::Fn | Kind::ConstFn,
                    Home::Trait
                    | Home::Impl {
                        trait_name: None, ..
                    },
                ) => {}
                (Kind::Fn, _) => closure.function_added_or_removed(site),
                (Kind::MacroCall | Kind::Extern, _) => closure.expand_opaque(site),
                (Kind::ConstFn | Kind::Value | Kind::Static | Kind::Macro, _) => {
                    closure.follow(site, false);
                }
                _ => {}
            }
        }
        closure.finish(index, &|_| true);
        closure.functions
    }

    pub(super) fn finish(&mut self, index: &Index, known: &dyn Fn(&Key) -> bool) {
        if !self.follows_all {
            self.name_shared_statics(index);
        }
        loop {
            self.name_unknown_functions(index, known);
            let Some(name) = self.pending.pop() else {
                return;
            };
            self.spread(index, &name);
        }
    }

    fn name_shared_statics(&mut self, index: &Index) {
        let changed: HashSet<Place> = self
            .functions
            .iter()
            .filter_map(|key| index.find(key))
            .map(|site| site.place)
            .collect();
        for shared in shared_statics(index) {
            let private_to = shared.site.private_path();
            let files = private_to.map(|path| index.files_seeing_private_items_of(path));
            let is_used = index.mentions(shared.name).iter().any(|site| {
                changed.contains(&site.place)
                    && files
                        .as_ref()
                        .is_none_or(|files| files.contains(&site.place.file))
            });
            if is_used {
                self.name(Name::new(Form::Any, shared.name).private_to(private_to));
            }
        }
    }

    fn name_unknown_functions(&mut self, index: &Index, known: &dyn Fn(&Key) -> bool) {
        let mut unchecked = std::mem::take(&mut self.unchecked);
        unchecked.sort_unstable();
        for key in unchecked.iter().filter(|key| !known(key)) {
            let Some(site) = index.find(key) else {
                continue;
            };
            let name = &site.item().name;
            if self.follows_all && site.is_of_trait() {
                self.name_member(name, "", true, false, None);
            }
            if site.item().kind != Kind::Fn || site.is_test() {
                continue;
            }
            match site.home() {
                Home::Module => self.name_declared(site, false),
                Home::Impl {
                    trait_name: Some(trait_name),
                    type_name,
                } => self.implementation(index, type_name, trait_name),
                _ => self.name_member(
                    name,
                    site.self_type().unwrap_or_default(),
                    true,
                    false,
                    site.scope(),
                ),
            }
        }
    }

    fn spread(&mut self, index: &Index, name: &Name) {
        let files = match &name.private_to {
            Some(path) => Some(index.files_seeing_private_items_of(path)),
            None if name.form == Form::Bare && !name.owner.is_empty() => {
                index.files_reaching_module(&name.owner, &name.word)
            }
            None => None,
        };
        if name.form == Form::Associated && !name.owner.is_empty() {
            for owner in index.aliases_of(&name.owner) {
                self.name(Name {
                    owner,
                    ..name.clone()
                });
            }
        }
        for site in index.mentions(&name.word) {
            let is_reached = files
                .as_ref()
                .is_none_or(|files| files.contains(&site.place.file))
                || site.item().kind == Kind::Macro;
            let fits = |tokens: &[Token], at| name.fits(tokens, at, || site.self_type());
            if is_reached && site.mentions(&name.word, fits) {
                if self.follows_all {
                    self.mentioned.insert((site.key(), name.word.clone()));
                }
                self.reach(site, name);
            }
        }
    }

    pub(super) fn name_types_around(&mut self, site: Site) {
        for around in site.index().mentions(&site.item().name) {
            if around.item().kind == Kind::Type && around.item().name != site.item().name {
                self.name_declared(around, false);
            }
        }
    }

    fn reach(&mut self, site: Site, name: &Name) {
        let item = site.item();
        let is_owned = name.form == Form::Method && !name.owner.is_empty();
        if is_owned && item.kind != Kind::Macro {
            let key = site.key();
            if self.follows_all {
                self.run(key);
            } else if !self.functions.contains(&key) {
                let pair = (name.owner.clone(), name.word.clone());
                self.mentioning.entry(pair).or_default().insert(key);
            }
            return;
        }
        match item.kind {
            Kind::Fn | Kind::ConstFn => {
                self.run(site.key());
                let is_alias_in_signature =
                    name.through_alias && site.head().iter().any(|t| t.text == name.word);
                if item.kind == Kind::ConstFn || is_alias_in_signature {
                    self.follow(site, name.through_alias);
                }
            }
            Kind::Value | Kind::Static | Kind::Macro | Kind::Alias => {
                self.follow(site, name.through_alias || item.kind == Kind::Alias);
            }
            Kind::Type => {
                let is_constructed_unseen = site
                    .tokens()
                    .iter()
                    .any(|t| DERIVED_CONSTRUCTORS.contains(&t.text));
                let is_constant = name
                    .word
                    .chars()
                    .all(|c| c.is_uppercase() || c == '_' || c.is_ascii_digit());
                if item.name != name.word
                    && (is_constructed_unseen || is_constant || name.through_alias)
                {
                    self.follow(site, name.through_alias);
                }
            }
            Kind::Use => {
                for words in site.tokens().windows(3) {
                    if words[0].plain() == name.word && words[1].text == "as" {
                        self.name(
                            Name::new(Form::Bare, words[2].plain())
                                .private_to(site.private_path())
                                .through_alias(name.through_alias),
                        );
                    }
                }
            }
            Kind::MacroCall => self.expand_opaque(site),
            _ => {}
        }
    }

    pub(super) fn expand_opaque(&mut self, site: Site) {
        if site.item().name == "fuzz_target" {
            return;
        }
        let is_thread_local = site.item().is_thread_local();
        let private_to = site.private_path().filter(|_| is_thread_local);
        let tokens = site.tokens();
        for (at, token) in tokens.iter().enumerate() {
            if !DECLARING.contains(&token.text) {
                continue;
            }
            let declared = tokens[at + 1..]
                .iter()
                .take_while(|t| t.text != "{")
                .find(|t| t.kind == TokenKind::Word && t.text != "mut");
            if let Some(declared) = declared {
                self.name(Name::new(Form::Any, declared.plain()).private_to(private_to));
            }
        }
        if !is_thread_local {
            if site.item().kind == Kind::MacroCall {
                self.run(site.key());
                self.follow_definition(site);
            }
            self.run_whole_file(site.index(), site.place.file);
        }
    }

    pub(super) fn follow(&mut self, site: Site, through_alias: bool) {
        let item = site.item();
        let is_function = matches!(item.kind, Kind::Fn | Kind::ConstFn);
        match site.home() {
            Home::Impl {
                trait_name: Some(trait_name),
                type_name,
            } if !is_function => {
                self.implementation(site.index(), type_name, trait_name);
            }
            Home::Impl { type_name, .. } => {
                let owner = type_name.unwrap_or_default();
                self.name_member(&item.name, owner, is_function, through_alias, site.scope());
            }
            Home::Trait if is_function => {
                self.name_member(&item.name, "", true, through_alias, None);
            }
            _ => self.name_declared(site, through_alias),
        }
    }
}
