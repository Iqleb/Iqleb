use std::collections::{BTreeSet, HashSet};
use std::sync::{Arc, PoisonError};

use super::index::{Index, Site};
use super::items::Kind;

pub(super) struct Mount {
    parent: usize,
    child: usize,
    module: String,
}

impl<'t> Index<'t> {
    pub(super) fn mounts_in(&self, file: usize) -> Vec<Mount> {
        let path = self.paths[file];
        let folder = &path[..path.rfind('/').map_or(0, |slash| slash + 1)];
        let own_folder = child_folder(path);
        let mut mounts = Vec::new();
        for site in self.sites(file).filter(|s| s.item().kind == Kind::Mod) {
            let module = &site.item().name;
            let mut children = self.given_files(site);
            if children.is_empty() && own_folder != folder {
                children.extend(self.module_file(folder, module));
            }
            mounts.extend(children.into_iter().map(|child| Mount {
                parent: file,
                child,
                module: module.clone(),
            }));
        }
        mounts
    }

    fn module_file(&self, folder: &str, module: &str) -> Option<usize> {
        ["", "/mod"]
            .iter()
            .find_map(|end| self.file(&format!("{folder}{module}{end}.rs")))
    }

    fn given_files(&self, site: Site) -> Vec<usize> {
        let path = site.path();
        let folder = &path[..path.rfind('/').map_or(0, |slash| slash + 1)];
        let given = site.head().windows(3).filter_map(|tokens| {
            let is_path = tokens[0].text == "path" && tokens[1].text == "=";
            is_path.then(|| tokens[2].text.trim_matches('"'))
        });
        given
            .filter_map(|given| self.file(&resolved(&format!("{folder}{given}"))))
            .collect()
    }

    pub(super) fn files_of_module(&self, site: Site) -> BTreeSet<usize> {
        let path = site.path();
        let folder = &path[..path.rfind('/').map_or(0, |slash| slash + 1)];
        let named =
            [folder, &child_folder(path)].map(|folder| self.module_file(folder, &site.item().name));
        let found = named.into_iter().flatten().chain(self.given_files(site));
        found.flat_map(|file| self.files_below(file)).collect()
    }

    pub(super) fn files_reaching_module(
        &self,
        module: &str,
        word: &str,
    ) -> Option<Arc<HashSet<usize>>> {
        let mut reaching = HashSet::new();
        let mut waiting = vec![module];
        let mut done = HashSet::new();
        while let Some(module) = waiting.pop() {
            if module == "crate" {
                return None;
            }
            if !done.insert(module) {
                continue;
            }
            for place in self.mentions.get(module).into_iter().flatten() {
                let site = self.site(*place);
                reaching.insert(place.file);
                let is_macro_call = site.item().kind == Kind::MacroCall;
                if !is_macro_call && site.item().kind != Kind::Use {
                    continue;
                }
                let renamed = site.tokens().windows(3).filter_map(|tokens| {
                    let is_renamed = tokens[0].plain() == module && tokens[1].text == "as";
                    is_renamed.then(|| tokens[2].plain())
                });
                let mut exported: Vec<&str> = renamed.collect();
                if site.mentions(word, |_, _| true) {
                    exported.push(module_name(site.path()));
                }
                if is_macro_call || site.item().public {
                    waiting.extend(exported);
                } else if !exported.is_empty() {
                    reaching.extend(self.files_seeing_private_items_of(site.path()).iter());
                }
            }
            for file in self.modules.get(module).into_iter().flatten() {
                reaching.extend(self.files_seeing_private_items_of(self.paths[*file]).iter());
                let mounts = self.mounts.iter().filter(|mount| mount.child == *file);
                waiting.extend(mounts.map(|mount| mount.module.as_str()));
            }
            let importers = self.glob_importers.get(module).into_iter().flatten();
            waiting.extend(importers.map(|file| module_name(self.paths[*file])));
        }
        Some(Arc::new(reaching))
    }

    pub(super) fn files_sharing_imports(&self, file: usize) -> BTreeSet<usize> {
        let path = self.paths[file];
        let importers_of = |module| {
            self.glob_importers
                .get(module)
                .into_iter()
                .flatten()
                .copied()
        };
        let children = self.files_seeing_private_items_of(path);
        importers_of("super")
            .filter(|importer| children.contains(importer))
            .chain(importers_of(module_name(path)))
            .chain([file])
            .collect()
    }

    pub(super) fn crate_root(&self, path: &str) -> Option<&'t str> {
        let end = path.find("/src/")?;
        let roots =
            ["lib.rs", "main.rs"].map(|name| self.file(&format!("{}/src/{name}", &path[..end])));
        let root = roots.into_iter().flatten().next()?;
        let below = self.files_seeing_private_items_of(self.paths[root]);
        let file = self.file(path)?;
        let is_mounted_outside = self.mounts.iter().any(|mount| {
            !below.contains(&mount.parent)
                && self
                    .files_seeing_private_items_of(self.paths[mount.child])
                    .contains(&file)
        });
        (below.contains(&file) && !is_mounted_outside).then(|| self.paths[root])
    }

    pub(super) fn parent_of(&self, path: &str) -> Option<&'t str> {
        let child = self.file(path)?;
        let own = path.strip_suffix("/mod.rs").or(path.strip_suffix(".rs"))?;
        let folder = &own[..own.rfind('/')?];
        let usual = [".rs", "/mod.rs", "/lib.rs", "/main.rs"];
        let usual = usual.map(|end| self.file(&format!("{folder}{end}")));
        let mounts = self.mounts.iter().filter(|mount| mount.child == child);
        let parents = mounts.map(|mount| mount.parent);
        let mut parents = parents.chain(usual.into_iter().flatten());
        let parent = parents.next()?;
        parents.next().is_none().then(|| self.paths[parent])
    }

    pub(super) fn child_of(&self, path: &str, module: &str) -> Option<&'t str> {
        let child = self.module_file(&child_folder(path), module)?;
        Some(self.paths[child])
    }

    pub(super) fn files_seeing_private_items_of(&self, path: &str) -> Arc<HashSet<usize>> {
        let Some(file) = self.file(path) else {
            return Arc::default();
        };
        let mut known = self.seeing.lock().unwrap_or_else(PoisonError::into_inner);
        let seeing = known
            .entry(file)
            .or_insert_with(|| Arc::new(self.files_below(file)));
        Arc::clone(seeing)
    }

    pub(super) fn files_below(&self, file: usize) -> HashSet<usize> {
        let mut seeing = HashSet::new();
        let mut waiting = vec![file];
        while let Some(file) = waiting.pop() {
            if !seeing.insert(file) {
                continue;
            }
            let folder = child_folder(self.paths[file]);
            let first = self.paths.partition_point(|other| **other < *folder);
            let children = self.paths[first..].iter();
            let count = children
                .take_while(|other| other.starts_with(&folder))
                .count();
            waiting.extend(first..first + count);
            let mounts = self.mounts.iter().filter(|mount| mount.parent == file);
            waiting.extend(mounts.map(|mount| mount.child));
        }
        seeing
    }
}

fn resolved(path: &str) -> String {
    let mut segments = Vec::new();
    for segment in path.split('/') {
        match segment {
            "." => {}
            ".." => {
                segments.pop();
            }
            _ => segments.push(segment),
        }
    }
    segments.join("/")
}

pub(super) fn module_name(path: &str) -> &str {
    let stem = path.strip_suffix(".rs").unwrap_or(path);
    let mut segments = stem.rsplit('/');
    match segments.next().unwrap_or("") {
        "mod" => segments.next().unwrap_or(""),
        "lib" | "main" => "crate",
        name => name,
    }
}

fn child_folder(path: &str) -> String {
    let stem = path.strip_suffix(".rs").unwrap_or(path);
    let name = stem.rsplit('/').next().unwrap_or(stem);
    if matches!(name, "mod" | "lib" | "main") || name.starts_with("integration") {
        stem[..stem.len() - name.len()].to_string()
    } else {
        format!("{stem}/")
    }
}
