use std::collections::{BTreeMap, BTreeSet};

use super::closure::Closure;
use super::facts::{imports, words, Home, Import};
use super::index::{Index, Site};
use super::items::{after_attributes, Kind};
use super::modules::module_name;
use super::names::{Form, Name};
use super::tokens::{Token, TokenKind};

const METHOD_TRAITS: [&str; 22] = [
    "Read",
    "Write",
    "Seek",
    "BufRead",
    "ReadBytesExt",
    "Digest",
    "Array",
    "Datelike",
    "Timelike",
    "FromStr",
    "Hash",
    "Hasher",
    "Borrow",
    "Deref",
    "DerefMut",
    "FileExt",
    "MetadataExt",
    "PermissionsExt",
    "OsStrExt",
    "OsStringExt",
    "CommandExt",
    "ExitStatusExt",
];

const HARMLESS_INNER_ATTRIBUTES: [&str; 6] = [
    "#![allow",
    "#![deny",
    "#![warn",
    "#![expect",
    "#![doc",
    "#![forbid",
];

impl Closure {
    pub(super) fn compare_file(&mut self, path: &str, old: &Index, new: &Index) {
        let (old_file, new_file) = (old.file(path), new.file(path));
        for (index, file, version) in [(old, old_file, "old"), (new, new_file, "new")] {
            if let Some(line) = file.and_then(|file| index.files[file].unparsed_line) {
                self.everything
                    .push(format!("{path}: {version} line {line} not parsed"));
                return;
            }
        }
        let (before, after) = (sites_by_key(old, old_file), sites_by_key(new, new_file));
        for (key, site) in &before {
            match after.get(key) {
                None => {
                    self.added_or_removed(*site);
                    if !matches!(site.item().kind, Kind::Fn) {
                        self.rebound.push(Name::new(Form::Any, &site.item().name));
                    }
                }
                Some(twin) => self.compare(*site, *twin),
            }
        }
        for (key, site) in &after {
            if !before.contains_key(key) {
                self.added_or_removed(*site);
            }
        }
        if let (Some(old_file), Some(new_file)) = (old_file, new_file) {
            self.compare_imports((old, old_file), (new, new_file));
        } else {
            self.whole_programs.remove(path);
        }
    }

    fn compare_imports(&mut self, (old, old_file): (&Index, usize), (new, file): (&Index, usize)) {
        let path = new.paths[file];
        let (before, after) = (imports(old, old_file), imports(new, file));
        for import in before.symmetric_difference(&after) {
            let name = import.name.as_str();
            if name == "*" {
                for file in new.files_sharing_imports(file) {
                    self.scope_changed(new, file);
                }
                if import.public {
                    let module = Name::new(Form::Any, module_name(path)).through_alias(true);
                    self.rebind(module);
                }
                continue;
            }
            let scope = (!import.public).then_some(path);
            let names = |imports: &BTreeSet<Import>| imports.iter().any(|i| i.name == name);
            let is_redirected = names(&before) && names(&after);
            self.rebind(
                Name::new(Form::Bare, name)
                    .private_to(scope)
                    .through_alias(is_redirected),
            );
            if name == "_" || METHOD_TRAITS.contains(&name) || new.declares_trait(name) {
                for file in new.files_sharing_imports(file) {
                    self.scope_changed(new, file);
                }
            }
        }
    }

    pub(super) fn change_included_files(&mut self, index: &Index, file_names: &[&str]) {
        let including: Vec<Site> = index
            .all_sites()
            .filter(|site| !site.item().kind.is_container())
            .filter(|site| site.tokens().iter().any(|t| t.text.starts_with("include")))
            .collect();
        for file_name in file_names {
            let names_file = |token: &Token| {
                token.kind == TokenKind::Text
                    && token.text.trim_end_matches(['"', '#']).ends_with(file_name)
            };
            for site in &including {
                if !site.tokens().iter().any(names_file) {
                    continue;
                }
                match site.item().kind {
                    Kind::Fn => self.run(site.key()),
                    Kind::MacroCall => self.expand_opaque(*site),
                    _ => self.follow(*site, false),
                }
            }
        }
    }

    fn rebind(&mut self, name: Name) {
        self.rebound.push(name.clone());
        self.name(name);
    }

    fn scope_changed(&mut self, index: &Index, file: usize) {
        self.run_whole_file(index, file);
        let functions = index.sites(file).map(Site::key);
        self.in_changed_scope.extend(functions);
    }

    pub(super) fn run_whole_file(&mut self, index: &Index, file: usize) {
        for site in index.sites(file) {
            if matches!(site.item().kind, Kind::Fn | Kind::ConstFn) {
                self.run(site.key());
            }
        }
    }

    fn added_or_removed(&mut self, site: Site) {
        let item = site.item();
        self.moved.insert(site.key());
        if item.kind == Kind::Alias {
            self.rebound
                .push(Name::new(Form::Any, &item.name).through_alias(true));
        }
        match item.kind {
            Kind::Fn | Kind::ConstFn => {
                self.run(site.key());
                self.function_added_or_removed(site);
            }
            Kind::Type | Kind::Alias | Kind::Value | Kind::Static | Kind::Trait | Kind::Macro => {
                match site.home() {
                    Home::Impl {
                        trait_name: Some(trait_name),
                        type_name,
                    } => self.implementation(site.index(), type_name, trait_name),
                    Home::Impl { type_name, .. } => self.name(
                        Name::new(Form::Associated, &item.name).of(type_name.unwrap_or_default()),
                    ),
                    _ => self.name_declared(site, item.kind == Kind::Alias),
                }
            }
            Kind::Impl => {
                if let Home::Impl {
                    trait_name: Some(trait_name),
                    type_name,
                } = site.impl_header()
                {
                    self.implementation(site.index(), type_name, trait_name);
                }
            }
            Kind::MacroCall | Kind::Extern => self.expand_opaque(site),
            Kind::InnerAttribute => {
                let attribute: String = words(site.head()).collect();
                if !HARMLESS_INNER_ATTRIBUTES
                    .iter()
                    .any(|harmless| attribute.starts_with(harmless))
                {
                    let path = site.path();
                    if site.index().mounts(path) {
                        self.files_moved(site.index(), site.index().files_below(site.place.file));
                    } else if path.contains("/tests/") && !path.contains("/src/") {
                        self.whole_programs.insert(path.to_string());
                    } else {
                        self.everything.push(format!("{path}: {attribute}"));
                    }
                }
            }
            Kind::Mod | Kind::Use => {}
        }
    }

    pub(super) fn function_added_or_removed(&mut self, site: Site) {
        let name = &site.item().name;
        match site.home() {
            Home::Module if site.is_test() => {}
            Home::Module => self.name_declared(site, false),
            Home::Trait => self.name(Name::new(Form::Method, name)),
            Home::Impl {
                trait_name: Some(trait_name),
                type_name,
            } => {
                let declarations: Vec<Site> = site
                    .index()
                    .mentions(name)
                    .into_iter()
                    .filter(|found| found.item().name == *name)
                    .filter(|found| {
                        found.parent().is_some_and(|parent| {
                            parent.item().kind == Kind::Trait && parent.item().name == trait_name
                        })
                    })
                    .collect();
                if declarations.is_empty() {
                    self.implementation(site.index(), type_name, trait_name);
                }
                for declaration in declarations {
                    self.run(declaration.key());
                }
            }
            Home::Impl { type_name, .. } => {
                if site.index().declares_trait_method(name) {
                    self.name(Name::new(Form::Method, name));
                }
                self.name_member(
                    name,
                    type_name.unwrap_or_default(),
                    site.takes_self(),
                    false,
                    site.scope(),
                );
            }
        }
    }

    fn module_moved(&mut self, module: Site) {
        let index = module.index();
        let is_inside = |site: &Site| {
            std::iter::successors(site.parent(), |site| site.parent())
                .any(|parent| parent.place == module.place)
        };
        let inside: Vec<Site> = index.sites(module.place.file).filter(is_inside).collect();
        let files = index.files_of_module(module);
        let reason = format!("{}: mod {}", module.path(), module.item().name);
        let mounts_more = |site: &Site| {
            site.item().kind == Kind::Mod && site.tokens().last().is_some_and(|t| t.text == ";")
        };
        let is_unseen = inside.is_empty() && files.is_empty() || inside.iter().any(mounts_more);
        if is_unseen && !self.everything.contains(&reason) {
            self.everything.push(reason);
        }
        for site in inside {
            self.added_or_removed(site);
        }
        self.files_moved(index, files);
    }

    fn files_moved(&mut self, index: &Index, files: impl IntoIterator<Item = usize>) {
        for file in files {
            self.moved_files.insert(index.paths[file].to_string());
            for import in imports(index, file).iter().filter(|import| import.public) {
                let name = match import.name.as_str() {
                    "*" => module_name(index.paths[file]),
                    name => name,
                };
                self.name(Name::new(Form::Any, name));
            }
            let items = index.sites(file);
            for site in items.filter(|site| site.item().kind != Kind::InnerAttribute) {
                self.added_or_removed(site);
            }
        }
    }

    fn compare(&mut self, old: Site, new: Site) {
        let (was, is) = (old.item(), new.item());
        let head_changed = was.kind != is.kind
            || if documentation_matters(was.kind) {
                !old.head()
                    .iter()
                    .map(|t| t.text)
                    .eq(new.head().iter().map(|t| t.text))
            } else {
                !words(old.head()).eq(words(new.head()))
            };
        if !head_changed && words(old.body()).eq(words(new.body())) {
            return;
        }
        let private_to = old.scope().filter(|scope| new.scope() == Some(scope));
        if was.kind != Kind::Fn {
            self.moved.insert(new.key());
        }
        match was.kind {
            Kind::Fn | Kind::ConstFn => {
                self.run(old.key());
                self.compare_functions(old, new, private_to);
            }
            Kind::Type => {
                let (derived, derives) = (derives(old), derives(new));
                let is_built_unseen = derives.contains(&"Default");
                if is_built_unseen {
                    self.name_types_around(new);
                }
                let is_reshaped = derived != derives || is_built_unseen && members_moved(old, new);
                self.name(
                    Name::new(Form::Any, &was.name)
                        .private_to(private_to)
                        .through_alias(is_reshaped),
                );
                let new_types = new.field_types();
                for (field, old_type) in old.field_types() {
                    if new_types.get(&field).is_some_and(|new| *new != old_type) {
                        self.name(
                            Name::new(Form::Method, &field)
                                .of(&was.name)
                                .private_to(private_to),
                        );
                    }
                }
            }
            Kind::Alias | Kind::Value | Kind::Static | Kind::Macro => match old.home() {
                Home::Impl {
                    trait_name: Some(trait_name),
                    type_name,
                } => {
                    self.rebound.push(Name::new(Form::Any, &was.name));
                    self.implementation(new.index(), type_name, trait_name);
                }
                _ => self.rebind(
                    Name::new(Form::Any, &was.name)
                        .private_to(private_to)
                        .through_alias(was.kind == Kind::Alias),
                ),
            },
            Kind::Trait => self.name(Name::new(Form::Any, &was.name).private_to(private_to)),
            Kind::Mod => {
                if module_head(old) != module_head(new) {
                    self.module_moved(old);
                    self.module_moved(new);
                }
            }
            Kind::MacroCall | Kind::Extern => {
                self.expand_opaque(old);
                self.expand_opaque(new);
            }
            Kind::InnerAttribute => {
                self.added_or_removed(old);
                self.added_or_removed(new);
            }
            Kind::Impl => {
                self.added_or_removed(new);
                for member in new.index().sites(new.place.file) {
                    if member.item().parent == Some(new.place.item) {
                        self.added_or_removed(member);
                    }
                }
            }
            Kind::Use => {}
        }
    }

    fn compare_functions(&mut self, old: Site, new: Site, private_to: Option<&str>) {
        let was = old.item();
        let mut bodies = old.body().iter().chain(new.body());
        if bodies.any(|token| token.text == "impl")
            && new.body().iter().any(|token| token.text == "Drop")
        {
            self.everything
                .push(format!("{}: impl inside {}", old.path(), was.name));
        }
        if was.kind != Kind::ConstFn && old.signature().eq(new.signature()) {
            return;
        }
        match old.home() {
            Home::Module => self.name(
                Name::new(Form::Bare, &was.name)
                    .of(module_name(old.path()))
                    .private_to(private_to),
            ),
            _ => self.name_member(
                &was.name,
                old.self_type().unwrap_or_default(),
                old.takes_self() || new.takes_self(),
                false,
                private_to,
            ),
        }
    }
}

fn sites_by_key<'i, 'a>(
    index: &'i Index<'a>,
    file: Option<usize>,
) -> BTreeMap<&'i str, Site<'i, 'a>> {
    file.into_iter()
        .flat_map(|file| index.sites(file))
        .filter(|site| site.item().kind != Kind::Use)
        .map(|site| (site.item().key.as_str(), site))
        .collect()
}

fn derives<'a>(site: Site<'_, 'a>) -> Vec<&'a str> {
    let mut words = words(site.tokens());
    let mut derives = Vec::new();
    while words.any(|word| word == "derive") {
        derives.extend(words.by_ref().take_while(|word| *word != ")"));
    }
    derives
}

fn members_moved(old: Site, new: Site) -> bool {
    let members = |site: Site| -> Vec<String> {
        let own = words(site.tokens()).collect::<Vec<_>>().join(" ");
        let is_member = |line: &&str| !line.trim().is_empty();
        let body = own.split_once('{').map_or("", |(_, body)| body);
        body.split(',')
            .filter(is_member)
            .map(|line| line.trim().to_string())
            .collect()
    };
    let (before, after) = (members(old), members(new));
    let shared = |of: &[String], other: &[String]| -> Vec<String> {
        of.iter()
            .filter(|line| other.contains(line))
            .cloned()
            .collect()
    };
    let is_default = |line: &&String| line.contains("# [ default ]");
    shared(&before, &after) != shared(&after, &before)
        || before.iter().find(is_default) != after.iter().find(is_default)
}

fn module_head<'i>(site: Site<'i, 'i>) -> Vec<&'i str> {
    let head = site.head();
    let attributes = after_attributes(head, 0..head.len());
    words(&head[..attributes]).collect()
}

fn documentation_matters(kind: Kind) -> bool {
    !matches!(
        kind,
        Kind::Fn | Kind::ConstFn | Kind::Impl | Kind::Mod | Kind::Value | Kind::Static
    )
}
