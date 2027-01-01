use std::collections::BTreeMap;
use std::path::Path;

use super::select::Change;
use super::sources::git;

const TARGET_TABLES: [(&str, &[&str]); 2] = [
    ("[[test]]", &["name", "path"]),
    ("[[bench]]", &["name", "path", "harness"]),
];

#[derive(Default)]
struct Manifest<'a> {
    rest: Vec<&'a str>,
    targets: Vec<Vec<&'a str>>,
}

impl<'a> Manifest<'a> {
    fn read(text: &'a str) -> Option<Self> {
        if text.contains("\"\"\"") || text.contains("'''") {
            return None;
        }
        let mut manifest = Manifest::default();
        let mut in_target = false;
        for line in text.lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if line.starts_with('[') {
                in_target = TARGET_TABLES.iter().any(|(header, _)| *header == line);
                if in_target {
                    manifest.targets.push(Vec::new());
                }
            }
            match manifest.targets.last_mut().filter(|_| in_target) {
                Some(target) => target.push(line),
                None => manifest.rest.push(line),
            }
        }
        manifest.targets.sort_unstable();
        Some(manifest)
    }

    fn package(&self) -> Option<&'a str> {
        let mut lines = self.rest.iter().skip_while(|line| **line != "[package]");
        lines.next()?;
        lines
            .take_while(|line| !line.starts_with('['))
            .filter_map(|line| line.split_once('='))
            .find(|(key, _)| key.trim() == "name")
            .and_then(|(_, value)| value.trim().strip_prefix('"')?.strip_suffix('"'))
            .filter(|name| !name.contains(['"', '\\']))
    }
}

fn is_plain_target(target: &[&str]) -> bool {
    let Some((header, lines)) = target.split_first() else {
        return false;
    };
    let allowed = TARGET_TABLES.iter().find(|(known, _)| known == header);
    allowed.is_some_and(|(_, keys)| {
        lines.iter().all(|line| {
            line.split_once('=')
                .is_some_and(|(key, _)| keys.contains(&key.trim()))
        })
    })
}

pub(super) fn package_of_target_edit(old: &str, new: &str) -> Option<String> {
    let (old, new) = (Manifest::read(old)?, Manifest::read(new)?);
    let only_in = |one: &Manifest, other: &Manifest| {
        let mut unmatched = other.targets.clone();
        one.targets.iter().all(
            |target| match unmatched.iter().position(|found| found == target) {
                Some(at) => {
                    unmatched.swap_remove(at);
                    true
                }
                None => is_plain_target(target),
            },
        )
    };
    let is_narrow = old.rest == new.rest && only_in(&old, &new) && only_in(&new, &old);
    new.package().filter(|_| is_narrow).map(str::to_string)
}

pub(super) fn target_edits(
    root: &Path,
    base: &str,
    head: Option<&str>,
    changes: &[Change],
) -> Result<BTreeMap<String, String>, String> {
    let mut edits = BTreeMap::new();
    let manifests = changes
        .iter()
        .filter(|change| change.modified && change.path.ends_with("/Cargo.toml"));
    for Change { path, .. } in manifests {
        let at = |commit: &str| {
            git(root, &["show", &format!("{commit}:{path}")], "")
                .map(|text| String::from_utf8_lossy(&text).into_owned())
        };
        let old = at(base)?;
        let new = match head {
            Some(head) => at(head)?,
            None => std::fs::read_to_string(root.join(path))
                .map_err(|error| format!("failed to read {path}: {error}"))?,
        };
        if let Some(package) = package_of_target_edit(&old, &new) {
            edits.insert(path.clone(), package);
        }
    }
    Ok(edits)
}
