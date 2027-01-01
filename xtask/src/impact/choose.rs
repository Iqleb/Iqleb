use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;

use super::closure::Closure;
use super::index::Site;
use super::manifests::target_edits;
use super::map::TestMap;
use super::select::{build_input, Change, Selection, Selector, Traces};
use super::sources::{at_commit, git, in_work_tree};
use super::{affected, leading_to, Affected, Index, Key};

const NOT_FOR_XTASK_TESTS: [&str; 11] = [
    "addon-author/",
    "addon-runner/",
    "addons/",
    "bench/",
    "cli/",
    "core/",
    "core-formats/",
    "docs/",
    "iqleb-image/",
    "src/",
    "src-tauri/",
];

pub(crate) enum Choice {
    Everything(String),
    Selected(Selected),
}

pub(crate) struct Selected {
    pub(crate) selection: Selection,
    pub(crate) unrecorded: BTreeSet<String>,
    pub(crate) edited: Vec<String>,
    pub(crate) doc_tests: bool,
    pub(crate) xtask_tests: bool,
}

pub(crate) fn changes(root: &Path, args: &[&str]) -> Result<Vec<Change>, String> {
    let diff = ["diff", "--name-status", "--no-renames", "-z"];
    let output = git(root, &[&diff, args].concat(), "")?;
    let text = String::from_utf8_lossy(&output);
    let fields: Vec<&str> = text.split_terminator('\0').collect();
    Ok(fields
        .as_chunks::<2>()
        .0
        .iter()
        .map(|[status, path]| Change {
            path: path.to_string(),
            modified: *status == "M",
        })
        .collect())
}

fn paths(changes: &[Change]) -> Vec<String> {
    changes.iter().map(|change| change.path.clone()).collect()
}

pub(crate) fn choose(
    root: &Path,
    map: &TestMap,
    base: &str,
    head: Option<&str>,
    wide: bool,
) -> Result<Choice, String> {
    let ends: Vec<&str> = std::iter::once(base).chain(head).collect();
    let mut own = changes(root, &ends)?;
    if head.is_none() {
        own.extend(untracked(root)?);
    }
    let narrowed = target_edits(root, base, head, &own)?;
    let others = own
        .iter()
        .filter(|change| !narrowed.contains_key(&change.path));
    if let Some(path) = build_input(others) {
        return Ok(Choice::Everything(format!("{path} changed")));
    }
    let (drift, recorded) = if wide {
        let drift = changes(root, &[&map.commit, base])?;
        (drift, Some(at_commit(root, &map.commit)?))
    } else {
        (Vec::new(), None)
    };
    let before = at_commit(root, base)?;
    let sources = head.map_or_else(|| in_work_tree(root), |head| at_commit(root, head))?;
    let (recorded, before, after) = std::thread::scope(|scope| {
        let parsed = |files| scope.spawn(move || Index::new(files));
        let (recorded, before) = (recorded.as_ref().map(parsed), parsed(&before));
        let after = Index::new(&sources);
        let unread = |_| "a source file could not be read";
        let recorded = recorded.map(|recorded| recorded.join()).transpose();
        Ok::<_, &str>((
            recorded.map_err(unread)?,
            before.join().map_err(unread)?,
            after,
        ))
    })?;
    let selector = Selector::new(map);
    let known = |key: &Key| selector.knows(key);
    let (own_paths, drift_paths) = (paths(&own), paths(&drift));
    let (affected_now, affected_since) = std::thread::scope(|scope| {
        let since = recorded
            .as_ref()
            .map(|recorded| scope.spawn(|| affected(recorded, &before, &drift_paths, &known)));
        (
            affected(&before, &after, &own_paths, &known),
            since.map(|since| since.join()).transpose(),
        )
    });
    let affected_since = affected_since
        .map_err(|_| "the changes on main could not be compared")?
        .unwrap_or_default();
    let generated: BTreeSet<Key> = (affected_now.functions.iter())
        .chain(&affected_since.functions)
        .filter(|key| after.is_macro_call(key))
        .cloned()
        .collect();
    if let Some(reason) = affected_now.everything.first() {
        return Ok(Choice::Everything(reason.clone()));
    }
    if let Some(reason) = affected_since.everything.first() {
        return Ok(Choice::Everything(format!("since the test map: {reason}")));
    }
    let moved_files = &affected_now.moved_files | &affected_since.moved_files;
    let whole_programs = &affected_now.whole_programs | &affected_since.whole_programs;
    let mut reached = selector.reach(&affected_now, &own, wide);
    let packages = narrowed.values().map(String::as_str).collect();
    reached.extend(selector.tests_of_packages(&packages));
    for path in &whole_programs {
        let root = selector.tests_of_root(path);
        match root.filter(|_| !before.mounts(path) && !after.mounts(path)) {
            Some(tests) => reached.extend(tests),
            None => {
                return Ok(Choice::Everything(format!(
                    "an attribute of {path} changed"
                )))
            }
        }
    }
    if let Some(recorded) = &recorded {
        reached.extend(newly_reaching(
            &selector,
            [recorded, &before],
            [&affected_since, &affected_now],
            &own,
        ));
    }
    let moved: Option<BTreeSet<&str>> = cfg!(target_os = "linux").then(|| {
        let all = own.iter().chain(&drift);
        all.map(|change| &change.path)
            .chain(&moved_files)
            .map(String::as_str)
            .collect()
    });
    let unrecorded: BTreeSet<String> = after
        .tests()
        .filter(|key| !selector.knows(key) || generated.contains(key))
        .filter(|key| {
            affected_now.functions.contains(key)
                || moved
                    .as_ref()
                    .is_none_or(|moved| moved.contains(key.0.as_str()))
        })
        .map(|(path, _)| path)
        .chain(whole_programs)
        .chain(narrowed.keys().cloned())
        .collect();
    let selection = selector.select(&reached, &own, &unrecorded, wide);
    let has_example = |path: &str| sources.get(path).is_some_and(|text| text.contains("```"));
    let doc_tests = own.iter().any(|change| {
        change.path.ends_with("README.md")
            || change.path.ends_with(".rs")
                && change.path.contains("/src/")
                && (wide || has_example(&change.path))
    });
    let is_elsewhere = |change: &Change| {
        NOT_FOR_XTASK_TESTS
            .iter()
            .any(|dir| change.path.starts_with(dir))
    };
    Ok(Choice::Selected(Selected {
        selection,
        unrecorded,
        edited: own_paths,
        doc_tests,
        xtask_tests: wide || !narrowed.is_empty() || !own.iter().all(is_elsewhere),
    }))
}

fn newly_reaching(
    selector: &Selector,
    [recorded, before]: [&Index; 2],
    [affected_since, affected_now]: [&Affected; 2],
    own: &[Change],
) -> Traces {
    let rebound = &affected_since.rebound;
    let drifted: Drifted = (affected_since.functions.iter())
        .chain(rebound.keys())
        .map(|key| {
            let earlier = recorded.words_of(key);
            let rebound = rebound.get(key);
            let is_new = |(word, count): &(&str, usize)| {
                earlier.get(word).is_none_or(|earlier| earlier < count)
                    || rebound.is_some_and(|rebound| rebound.contains(*word))
            };
            let words = before.words_of(key).into_iter().filter(is_new);
            let new_words = words.map(|(word, _)| word).collect();
            (key.clone(), new_words)
        })
        .collect();
    let file_names: HashSet<&str> = own
        .iter()
        .filter_map(|change| change.path.rsplit('/').next())
        .collect();
    let naming = before.naming(&file_names);
    let newly_calling = drifted
        .iter()
        .filter(|(key, new_words)| {
            let mut words = new_words.iter();
            words.any(|word| naming.functions.contains(word))
                || before.names_a_file(key, &file_names, &naming.constants)
        })
        .map(|(key, _)| key.clone())
        .collect();
    let mut reached = selector.executing(&newly_calling);
    let leading = leading_to(before, affected_now);
    reached.extend(through_new_calls(selector, &leading.calls, &drifted));
    let moved = Closure::naming(before, &(&affected_since.moved & &leading.items));
    reached.extend(selector.executing(&moved));
    let calls = leading.calls.iter();
    let leading_names: BTreeSet<&str> = calls.map(|(_, name)| name.as_str()).collect();
    let removed = drifted.keys().filter(|key| before.find(key).is_none());
    let replaced = removed
        .filter_map(|key| recorded.find(key))
        .filter(|site| leading_names.contains(site.item().name.as_str()))
        .map(Site::key)
        .collect();
    reached.extend(selector.executing(&replaced));
    reached
}

type Drifted<'a> = BTreeMap<Key, BTreeSet<&'a str>>;

fn through_new_calls(
    selector: &Selector,
    leading: &BTreeSet<(Key, String)>,
    drifted: &Drifted,
) -> Traces {
    let newly_calling = leading
        .iter()
        .filter(|(key, called)| {
            let new_words = drifted.get(key);
            new_words.is_some_and(|words| words.contains(called.as_str()))
        })
        .map(|(key, _)| key.clone())
        .collect();
    selector.executing(&newly_calling)
}

fn untracked(root: &Path) -> Result<Vec<Change>, String> {
    let args = ["ls-files", "--others", "--exclude-standard", "-z"];
    let output = git(root, &args, "")?;
    Ok(String::from_utf8_lossy(&output)
        .split_terminator('\0')
        .map(|path| Change {
            path: path.to_string(),
            modified: false,
        })
        .collect())
}
