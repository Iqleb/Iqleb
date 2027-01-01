use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

mod changes;
mod choose;
mod closure;
mod coverage;
mod facts;
mod index;
mod items;
mod lookup;
mod macros;
mod manifests;
mod map;
mod modules;
mod names;
mod programs;
mod record;
mod run;
mod select;
mod sources;
mod store;
mod strace;
#[cfg(test)]
mod tests;
mod tokens;

use choose::{choose, Choice, Selected};
use closure::Closure;
use index::Index;
use items::Kind;
pub(crate) use select::Selection;

use crate::preflight::{
    default_build_jobs, BUILD_JOBS_ENV, FULL_TEST_ARGS, INCREMENTAL_ENV, XTASK_TEST_ARGS,
};

pub(crate) type Key = (String, String);

#[derive(Default)]
pub(crate) struct Affected {
    pub(crate) functions: BTreeSet<Key>,
    pub(crate) pairs: BTreeMap<(String, String), Pair>,
    pub(crate) everything: Vec<String>,
    pub(crate) whole_programs: BTreeSet<String>,
    pub(crate) moved_files: BTreeSet<String>,
    pub(crate) rebound: BTreeMap<Key, BTreeSet<String>>,
    pub(crate) moved: BTreeSet<Key>,
}

pub(crate) struct Pair {
    pub(crate) mentioning_method: BTreeSet<Key>,
    pub(crate) touching_owner: Arc<BTreeSet<Key>>,
}

pub(crate) fn affected(
    old: &Index,
    new: &Index,
    changed: &[String],
    known: &dyn Fn(&Key) -> bool,
) -> Affected {
    let mut closure = Closure::default();
    for path in changed.iter().filter(|path| path.ends_with(".rs")) {
        if !["core/fuzz/", "xtask/"]
            .iter()
            .any(|own| path.starts_with(own))
        {
            closure.compare_file(path, old, new);
        }
    }
    let file_names: Vec<&str> = changed
        .iter()
        .filter_map(|path| path.rsplit('/').next())
        .collect();
    closure.change_included_files(new, &file_names);
    let rebound = closure.rebound(new);
    closure.finish(new, known);
    let mut touching = BTreeMap::new();
    let mut pairs = BTreeMap::new();
    for ((owner, method), mentioning_method) in closure.mentioning {
        let touching_owner = touching
            .entry(owner.clone())
            .or_insert_with(|| Arc::new(functions_mentioning(new, &owner)));
        let touching_owner = Arc::clone(touching_owner);
        pairs.insert(
            (owner, method),
            Pair {
                mentioning_method,
                touching_owner,
            },
        );
    }
    Affected {
        functions: closure.functions,
        pairs,
        everything: closure.everything,
        whole_programs: closure.whole_programs,
        moved_files: closure.moved_files,
        rebound,
        moved: closure.moved,
    }
}

struct Leading {
    calls: BTreeSet<(Key, String)>,
    items: BTreeSet<Key>,
}

fn leading_to(index: &Index, changed: &Affected) -> Leading {
    let mut closure = Closure::default();
    closure.follows_all = true;
    for ((_, method), pair) in &changed.pairs {
        for key in &pair.mentioning_method {
            closure.mentioned.insert((key.clone(), method.clone()));
            closure.run(key.clone());
        }
    }
    for key in &changed.functions {
        closure.run(key.clone());
    }
    closure.finish(index, &|_| false);
    let mut items = closure.functions;
    items.extend(closure.mentioned.iter().map(|(key, _)| key.clone()));
    Leading {
        calls: closure.mentioned,
        items,
    }
}

fn functions_mentioning(index: &Index, word: &str) -> BTreeSet<Key> {
    index
        .mentions(word)
        .into_iter()
        .filter(|site| matches!(site.item().kind, Kind::Fn | Kind::ConstFn))
        .map(|site| site.key())
        .collect()
}

const USAGE: &str = "usage: cargo xtask test-map record [--from-scratch] | \
                     list [--base <ref>] [--head <ref>] [--wide] | \
                     run [--base <ref>] [--wide]";

fn git_line(root: &Path, args: &[&str]) -> Result<String, String> {
    let output = sources::git(root, args, "")?;
    Ok(String::from_utf8_lossy(&output).trim().to_string())
}

pub(crate) fn command(root: &Path, args: &[String]) -> Result<(), String> {
    let (action, options) = args.split_first().ok_or(USAGE)?;
    let has = |name: &str| options.iter().any(|option| option == name);
    let value = |name: &str| {
        let at = options.iter().position(|option| option == name)?;
        options.get(at + 1).map(String::as_str)
    };
    let base = || match value("--base") {
        Some(base) => Ok(base.to_string()),
        None => git_line(root, &["merge-base", "origin/main", "HEAD"]),
    };
    match action.as_str() {
        "record" => record_map(root, has("--from-scratch")),
        "list" => {
            let map = load(root)?;
            print_choice(&choose_programs(
                root,
                &map,
                &base()?,
                value("--head"),
                has("--wide"),
            )?);
            Ok(())
        }
        "run" => {
            std::env::set_var(INCREMENTAL_ENV, "1");
            if let (None, Some(jobs)) = (std::env::var_os(BUILD_JOBS_ENV), default_build_jobs()) {
                std::env::set_var(BUILD_JOBS_ENV, jobs.to_string());
            }
            println!(
                "{}",
                Plan::for_change(root, &base()?, has("--wide"))?.run(root, None)?
            );
            Ok(())
        }
        _ => Err(USAGE.to_string()),
    }
}

fn load(root: &Path) -> Result<map::TestMap, String> {
    let map = store::load(root)?;
    let object = format!("{}^{{commit}}", map.commit);
    if git_line(root, &["cat-file", "-e", &object]).is_err() {
        let is_shallow = git_line(root, &["rev-parse", "--is-shallow-repository"])? == "true";
        let depth: &[&str] = if is_shallow { &["--depth=1"] } else { &[] };
        let fetch = ["fetch", "--quiet", "--no-tags", "origin", &map.commit];
        git_line(root, &[&fetch, depth].concat())?;
    }
    Ok(map)
}

fn choose_programs(
    root: &Path,
    map: &map::TestMap,
    base: &str,
    head: Option<&str>,
    wide: bool,
) -> Result<Choice, String> {
    let mut choice = choose(root, map, base, head, wide)?;
    if let (Choice::Selected(selected), None) = (&mut choice, head) {
        let metadata = programs::metadata(root)?;
        let selection = &mut selected.selection;
        programs::drop_removed(selection, &metadata);
        programs::add_unrecorded(
            selection,
            &metadata,
            root,
            map,
            &selected.unrecorded,
            &selected.edited,
        );
    }
    Ok(choice)
}

fn record_map(root: &Path, from_scratch: bool) -> Result<(), String> {
    if !git_line(root, &["status", "--porcelain"])?.is_empty() {
        return Err("recording needs a clean work tree".to_string());
    }
    let commit = git_line(root, &["rev-parse", "HEAD"])?;
    let mut earlier = None;
    if !from_scratch {
        if let Ok(map) = load(root) {
            let last = map.commit.clone();
            if let Choice::Selected(selected) = choose(root, &map, &last, Some(&commit), true)? {
                earlier = Some((map, selected.selection));
            }
        }
    }
    let map = record::record(root, &commit, earlier)?;
    store::save(root, &map)?;
    println!("test map: {} tests recorded", map.traces.len());
    Ok(())
}

fn print_choice(choice: &Choice) {
    match choice {
        Choice::Everything(reason) => println!("everything: {reason}"),
        Choice::Selected(selected) => {
            for (binary, chosen) in &selected.selection {
                println!("{binary}: {} recorded tests", chosen.tests.len());
                for test in &chosen.tests {
                    println!("  {test}");
                }
            }
        }
    }
}

pub(crate) struct Plan {
    map: map::TestMap,
    selected: Selected,
}

impl Plan {
    pub(crate) fn for_change(root: &Path, base: &str, wide: bool) -> Result<Self, String> {
        let map = load(root)?;
        match choose_programs(root, &map, base, None, wide)? {
            Choice::Everything(reason) => Err(reason),
            Choice::Selected(selected) => Ok(Plan { map, selected }),
        }
    }

    pub(crate) fn run(&self, root: &Path, threads: Option<usize>) -> Result<String, String> {
        let summary = run::run(root, &self.map, &self.selected.selection, threads)?;
        if self.selected.doc_tests {
            run::cargo(root, FULL_TEST_ARGS, &["--doc"])?;
        }
        if self.selected.xtask_tests {
            run::cargo(root, XTASK_TEST_ARGS, &[])?;
        }
        Ok(summary)
    }
}
