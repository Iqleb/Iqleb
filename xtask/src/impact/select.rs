use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use super::map::{Read, TestMap, Trace};
use super::{Affected, Key};

const BUILD_INPUTS: &[&str] = &["Cargo.toml", "Cargo.lock", "rust-toolchain.toml"];

pub(crate) const MOST_TESTS: usize = 1_000;
pub(crate) const PER_FUNCTION: usize = 100;
pub(crate) const PER_OTHER_FILE: usize = 1;
const SHARES: usize = 1_000;

pub(crate) struct Change {
    pub(crate) path: String,
    pub(crate) modified: bool,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Chosen {
    pub(crate) tests: BTreeSet<String>,
    pub(crate) unit: bool,
}

pub(crate) type Selection = BTreeMap<String, Chosen>;

pub(crate) type Traces = BTreeSet<usize>;

pub(crate) struct Selector<'a> {
    map: &'a TestMap,
    known: HashSet<&'a Key>,
    ids: HashMap<Key, Vec<u32>>,
    homes: BTreeMap<&'a str, BTreeSet<&'a str>>,
    units: HashSet<&'a str>,
    executing: Vec<Vec<usize>>,
}

pub(crate) fn build_input<'a>(changes: impl IntoIterator<Item = &'a Change>) -> Option<&'a str> {
    let mut paths = changes.into_iter().map(|change| change.path.as_str());
    paths.find(|path| {
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
        BUILD_INPUTS.contains(&name)
            || path.contains(".cargo/")
            || name == "build.rs" && !folder.split('/').any(|part| part == "src")
            || path.strip_prefix("src-tauri/").is_some_and(|path| {
                path.starts_with("capabilities/")
                    || path.starts_with("icons/")
                    || path == "tauri.conf.json"
                    || path == format!("tauri.{}.conf.json", std::env::consts::OS)
            })
    })
}

impl<'a> Selector<'a> {
    pub(crate) fn new(map: &'a TestMap) -> Self {
        let mut ids: HashMap<Key, Vec<u32>> = HashMap::new();
        for (key, id) in map.functions.iter().zip(0..) {
            ids.entry(unnumbered(key)).or_default().push(id);
        }
        let mut homes: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        let mut units = HashSet::new();
        let mut integration = HashSet::new();
        for trace in &map.traces {
            if let Some(path) = home(map, trace) {
                homes.entry(path).or_default().insert(&trace.binary);
                let mut folders = path.split('/');
                match folders.find(|part| matches!(*part, "src" | "tests")) {
                    Some("src") => units.insert(trace.binary.as_str()),
                    Some(_) => integration.insert(trace.binary.as_str()),
                    None => false,
                };
            }
        }
        units.retain(|binary| !integration.contains(binary));
        let mut executing = vec![Vec::new(); map.functions.len()];
        for (at, trace) in map.traces.iter().enumerate() {
            for id in &trace.functions {
                executing[*id as usize].push(at);
            }
        }
        Selector {
            map,
            known: map.functions.iter().collect(),
            ids,
            homes,
            units,
            executing,
        }
    }

    pub(crate) fn knows(&self, key: &Key) -> bool {
        self.known.contains(key)
    }

    pub(crate) fn reach(&self, affected: &Affected, changes: &[Change], wide: bool) -> Traces {
        let mut groups: Vec<(&str, usize, Traces)> = Vec::new();
        let mut elsewhere: BTreeMap<&str, BTreeSet<Key>> = BTreeMap::new();
        for function in &affected.functions {
            let path = function.0.as_str();
            if changes.iter().any(|change| change.path == path) {
                let executing = self.executing(&BTreeSet::from([function.clone()]));
                groups.push((path, PER_FUNCTION, executing));
            } else {
                elsewhere.entry(path).or_default().insert(function.clone());
            }
        }
        let mut touching: HashMap<&str, Traces> = HashMap::new();
        for ((owner, _), pair) in &affected.pairs {
            let touching = touching
                .entry(owner)
                .or_insert_with(|| self.executing(&pair.touching_owner));
            let mentioning = self.executing(&pair.mentioning_method);
            let both = mentioning.intersection(touching).copied().collect();
            groups.push(("", PER_FUNCTION, both));
        }
        let mut elsewhere: Vec<(&str, BTreeSet<Key>)> = elsewhere.into_iter().collect();
        elsewhere.sort_by_key(|(path, _)| Reverse(shared_length(path, changes)));
        for (path, functions) in elsewhere {
            groups.push((path, PER_OTHER_FILE, self.executing(&functions)));
        }
        let all = groups.iter().flat_map(|(_, _, group)| group);
        let all: Traces = all.copied().collect();
        if wide || all.len() <= MOST_TESTS {
            return all;
        }
        let mut within: HashMap<&str, Vec<usize>> = HashMap::new();
        let mut reached = Traces::new();
        for (path, limit, group) in groups {
            if limit == PER_OTHER_FILE && reached.len() >= MOST_TESTS {
                break;
            }
            let folder = path.rfind('/').map_or(path, |end| &path[..=end]);
            for place in [path, folder] {
                let within = within
                    .entry(place)
                    .or_insert_with(|| self.executed_within(place));
                let mut closest: Vec<usize> = group.iter().copied().collect();
                closest.sort_by_cached_key(|at| {
                    let size = self.map.traces[*at].functions.len();
                    (Reverse(within[*at] * SHARES / size.max(1)), size)
                });
                reached.extend(closest.into_iter().take(limit));
            }
        }
        reached
    }

    fn executed_within(&self, place: &str) -> Vec<usize> {
        let mut counts = vec![0; self.map.traces.len()];
        for ((path, _), executing) in self.map.functions.iter().zip(&self.executing) {
            if path.starts_with(place) {
                for at in executing {
                    counts[*at] += 1;
                }
            }
        }
        counts
    }

    pub(crate) fn tests_of_root(&self, path: &str) -> Option<Traces> {
        let (_, file) = path.split_once("/tests/")?;
        let stem = file.strip_suffix(".rs")?;
        let traces = self.map.traces.iter().enumerate();
        let found: Traces = traces
            .filter(|(_, trace)| trace.binary.split_once(' ').is_some_and(|(_, n)| n == stem))
            .map(|(at, _)| at)
            .collect();
        (!found.is_empty()).then_some(found)
    }

    pub(crate) fn tests_of_packages(&self, packages: &BTreeSet<&str>) -> Traces {
        if packages.is_empty() {
            return Traces::new();
        }
        let traces = self.map.traces.iter().enumerate();
        traces
            .filter(|(_, trace)| {
                let package = trace.binary.split_once(' ').map(|(package, _)| package);
                !trace.complete || package.is_some_and(|package| packages.contains(package))
            })
            .map(|(at, _)| at)
            .collect()
    }

    pub(crate) fn executing(&self, functions: &BTreeSet<Key>) -> Traces {
        let known = functions
            .iter()
            .filter_map(|key| self.ids.get(&unnumbered(key)));
        known
            .flatten()
            .flat_map(|id| self.executing[*id as usize].iter().copied())
            .collect()
    }

    pub(crate) fn select(
        &self,
        reached: &Traces,
        changes: &[Change],
        unrecorded: &BTreeSet<String>,
        wide: bool,
    ) -> Selection {
        let mut selection = Selection::new();
        for (at, trace) in self.map.traces.iter().enumerate() {
            if reached.contains(&at)
                || wide && !trace.complete
                || (wide || trace.complete) && reads(trace, changes)
            {
                self.chosen(&mut selection, &trace.binary)
                    .tests
                    .insert(trace.test.clone());
            }
        }
        for path in unrecorded {
            for binary in self.binaries_of(path) {
                self.chosen(&mut selection, binary);
            }
        }
        selection
    }

    fn chosen<'s>(&self, selection: &'s mut Selection, binary: &str) -> &'s mut Chosen {
        selection
            .entry(binary.to_string())
            .or_insert_with(|| Chosen {
                tests: BTreeSet::new(),
                unit: self.units.contains(binary),
            })
    }

    fn binaries_of(&self, path: &str) -> BTreeSet<&'a str> {
        let mut folder = path;
        loop {
            let found: BTreeSet<&str> = self
                .homes
                .range(folder..)
                .take_while(|(home, _)| home.starts_with(folder))
                .flat_map(|(_, binaries)| binaries.iter().copied())
                .collect();
            if !found.is_empty() {
                return found;
            }
            match folder.trim_end_matches('/').rfind('/') {
                Some(end) => folder = &folder[..=end],
                None => return BTreeSet::new(),
            }
        }
    }
}

fn shared_length(path: &str, changes: &[Change]) -> usize {
    let shared = changes.iter().map(|change| {
        let pairs = path.bytes().zip(change.path.bytes());
        pairs.take_while(|(one, other)| one == other).count()
    });
    shared.max().unwrap_or(0)
}

fn unnumbered((path, key): &Key) -> Key {
    let mut parts = key.split('#');
    let first = parts.next().unwrap_or("").to_string();
    let rest = parts.map(|part| part.trim_start_matches(|c: char| c.is_ascii_digit()));
    (path.clone(), rest.fold(first, |key, part| key + part))
}

pub(super) fn name((_, key): &Key) -> &str {
    let last = key.rsplit(' ').next().unwrap_or(key);
    last.split('#').next().unwrap_or(last)
}

fn home<'a>(map: &'a TestMap, trace: &Trace) -> Option<&'a str> {
    let test = trace.test.rsplit("::").next()?;
    let own = trace
        .functions
        .iter()
        .map(|id| &map.functions[*id as usize]);
    own.filter(|key| name(key) == test)
        .map(|(path, _)| path.as_str())
        .next()
}

fn reads(trace: &Trace, changes: &[Change]) -> bool {
    changes.iter().any(|change| {
        let path = change.path.as_str();
        trace.reads.contains(&Read::File(path.to_string()))
            || !change.modified
                && (trace.reads.contains(&Read::Missing(path.to_string()))
                    || trace.reads.iter().any(|read| {
                        matches!(read, Read::Listing(folder)
                            if path.strip_prefix(folder.as_str())
                                .is_some_and(|rest| rest.starts_with('/')))
                    }))
    })
}
