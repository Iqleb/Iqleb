use std::collections::{BTreeMap, HashSet};

use super::facts::words;
use super::index::{Index, Site};
use super::items::Kind;
use super::modules::module_name;
use super::tokens::TokenKind;
use super::Key;

#[derive(Default)]
pub(super) struct Naming<'a> {
    pub(super) constants: HashSet<&'a str>,
    pub(super) functions: HashSet<&'a str>,
}

impl Index<'_> {
    pub(super) fn function_at(&self, path: &str, line: u32) -> Option<Key> {
        self.sites(self.file(path)?)
            .filter(|site| !site.item().kind.is_container())
            .filter(|site| (site.item().lines.0..=site.item().lines.1).contains(&line))
            .min_by_key(|site| site.item().lines.1 - site.item().lines.0)
            .map(|site| site.key())
    }

    pub(super) fn words_of(&self, key: &Key) -> BTreeMap<&str, usize> {
        let Some(site) = self.find(key) else {
            return BTreeMap::new();
        };
        let is_macro_call = site.item().kind == Kind::MacroCall;
        let mut counts = BTreeMap::new();
        for word in words(if is_macro_call {
            site.tokens()
        } else {
            site.body()
        }) {
            *counts.entry(word).or_default() += 1;
        }
        counts
    }

    pub(super) fn declares_trait_method(&self, name: &str) -> bool {
        self.mentions(name).into_iter().any(|site| {
            let is_in_trait = |parent: Site| parent.item().kind == Kind::Trait;
            site.item().name == name && site.parent().is_some_and(is_in_trait)
        })
    }

    pub(super) fn naming(&self, file_names: &HashSet<&str>) -> Naming<'_> {
        let is_constant = |site: &Site| matches!(site.item().kind, Kind::Value | Kind::Static);
        let is_function =
            |site: &Site| matches!(site.item().kind, Kind::Fn | Kind::ConstFn | Kind::Macro);
        let mut waiting: Vec<Site> = self
            .all_sites()
            .filter(|site| is_constant(site) || is_function(site))
            .filter(|site| site.names_one_of(file_names))
            .collect();
        let mut naming = Naming::default();
        while let Some(site) = waiting.pop() {
            let name = site.item().name.as_str();
            if is_function(&site) {
                naming.functions.insert(name);
            } else if naming.constants.insert(name) {
                let users = self.mentions(name).into_iter();
                waiting.extend(users.filter(|site| is_constant(site) || is_function(site)));
            }
        }
        naming
    }

    pub(super) fn names_a_file(
        &self,
        key: &Key,
        file_names: &HashSet<&str>,
        constants: &HashSet<&str>,
    ) -> bool {
        self.find(key).is_some_and(|site| {
            site.names_one_of(file_names) || words(site.body()).any(|word| constants.contains(word))
        })
    }

    pub(super) fn mounts(&self, path: &str) -> bool {
        let file_name = path.rsplit('/').next().unwrap_or(path);
        let module = module_name(path);
        self.all_sites()
            .filter(|site| site.item().kind == Kind::Mod)
            .any(|site| {
                module == site.item().name || site.names_one_of(&HashSet::from([file_name]))
            })
    }

    pub(super) fn is_macro_call(&self, key: &Key) -> bool {
        let found = self.find(key);
        found.is_some_and(|site| site.item().kind == Kind::MacroCall)
    }

    pub(super) fn tests(&self) -> impl Iterator<Item = Key> + '_ {
        self.all_sites()
            .filter(|site| site.item().kind == Kind::MacroCall || site.is_test())
            .map(|site| site.key())
    }
}

impl Site<'_, '_> {
    fn names_one_of(self, file_names: &HashSet<&str>) -> bool {
        let texts = self.tokens().iter().filter(|t| t.kind == TokenKind::Text);
        texts.into_iter().any(|token| {
            let mut parts = token.text.split(['/', '\\', '"', ' ']);
            parts.any(|part| file_names.contains(part))
        })
    }
}
