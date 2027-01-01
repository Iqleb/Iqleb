use std::collections::BTreeSet;
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::Value;

use super::map::TestMap;
use super::select::{Chosen, Selection};

const FEATURE: &str = "ts-export";

pub(super) fn metadata(root: &Path) -> Result<Value, String> {
    let output = Command::new("cargo")
        .current_dir(root)
        .args(["metadata", "--no-deps", "--offline", "--format-version=1"])
        .stdin(Stdio::null())
        .stderr(Stdio::inherit())
        .output()
        .map_err(|error| format!("could not run cargo metadata: {error}"))?;
    serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("could not read cargo metadata: {error}"))
}

pub(super) fn drop_removed(selection: &mut Selection, metadata: &Value) {
    let present: BTreeSet<String> = list(&metadata["packages"])
        .iter()
        .flat_map(|package| {
            let name = package["name"].as_str().unwrap_or_default();
            let targets = list(&package["targets"]).iter();
            targets.map(move |target| key(name, target))
        })
        .collect();
    selection.retain(|program, _| present.contains(program));
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn key(package: &str, target: &Value) -> String {
    let name = target["name"].as_str().unwrap_or_default();
    format!("{package} {name}")
}

pub(super) fn add_unrecorded(
    selection: &mut Selection,
    metadata: &Value,
    root: &Path,
    map: &TestMap,
    unrecorded: &BTreeSet<String>,
    edited: &[String],
) {
    let recorded: BTreeSet<&str> = map.traces.iter().map(|t| t.binary.as_str()).collect();
    for package in list(&metadata["packages"]) {
        let name = package["name"].as_str().unwrap_or_default();
        let manifest = Path::new(package["manifest_path"].as_str().unwrap_or_default());
        let folder = manifest.parent().unwrap_or(root);
        let is_new = !recorded.iter().any(|program| {
            program
                .split_once(' ')
                .is_some_and(|(krate, _)| krate == name)
        });
        let edited = edited.iter().filter(|_| is_new);
        let holds_one = unrecorded
            .iter()
            .chain(edited)
            .any(|path| root.join(path).starts_with(folder));
        if name == "xtask" || !holds_one {
            continue;
        }
        for target in list(&package["targets"]) {
            let key = key(name, target);
            let is_built = list(&target["required-features"])
                .iter()
                .all(|feature| feature == FEATURE);
            if target["test"] == true && is_built && !recorded.contains(key.as_str()) {
                let unit = !list(&target["kind"]).iter().any(|kind| kind == "test");
                let tests = BTreeSet::new();
                selection.entry(key).or_insert(Chosen { tests, unit });
            }
        }
    }
}
