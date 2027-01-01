use std::collections::BTreeSet;
use std::path::Path;

use super::super::choose::{choose, Choice, Selected};
use super::super::manifests::package_of_target_edit;
use super::super::map::{TestMap, Trace};
use super::support::git;

const ROOT: &str = "[workspace]\nmembers = [\"core\", \"cli\"]\n\
                    [profile.dev]\ndebug = 0\n";
const CORE: &str = "[package]\nname = \"iqleb-core\"\nversion = \"0.1.0\"\n\
                    [features]\nfuzzing = []\n\
                    [dependencies]\nserde = \"1\"\n\
                    [[test]]\nname = \"a\"\npath = \"tests/a.rs\"\n\
                    [target.'cfg(windows)'.dependencies]\nwinapi-util = \"0.1\"\n";
const LOCK: &str = "[[package]]\nname = \"serde\"\nversion = \"1.0.0\"\n";
const ADDED: &str = "[[test]]\nname = \"b\"\npath = \"tests/b.rs\"\n";

fn edited(old: &str, new: &str) -> String {
    assert!(CORE.contains(old), "{old}");
    CORE.replace(old, new)
}

fn package(new: &str) -> Option<String> {
    package_of_target_edit(CORE, new)
}

#[test]
fn an_added_removed_or_renamed_test_or_bench_stays_in_its_crate() {
    for new in [
        format!("{CORE}{ADDED}"),
        format!("{CORE}[[bench]]\nname = \"b\"\nharness = false\n"),
        format!("{CORE}\n# a comment\n"),
        edited("[[test]]\nname = \"a\"\npath = \"tests/a.rs\"\n", ""),
        edited("\"tests/a.rs\"", "\"tests/c.rs\""),
    ] {
        assert_eq!(package(&new).as_deref(), Some("iqleb-core"), "{new}");
    }
}

#[test]
fn any_other_difference_is_not_judged() {
    for new in [
        edited("fuzzing = []", "fuzzing = [\"serde/rc\"]"),
        edited("serde = \"1\"", "serde = \"2\""),
        edited(
            "serde = \"1\"",
            "serde = { version = \"1\", features = [\"rc\"] }",
        ),
        edited("version = \"0.1.0\"", "version = \"0.2.0\""),
        edited("winapi-util = \"0.1\"", "winapi-util = \"0.2\""),
        edited("[dependencies]", "[dev-dependencies]"),
        edited(
            "name = \"a\"\n",
            "name = \"a\"\nrequired-features = [\"fuzzing\"]\n",
        ),
        edited("name = \"a\"\n", "name = \"a\"\nharness = false\n"),
        edited("\"tests/a.rs\"\n", "\"tests/a.rs\"\nlog = \"0.4\"\n"),
        format!("{CORE}[profile.dev]\nopt-level = 1\n"),
        format!("{CORE}[[bin]]\nname = \"b\"\n"),
        format!("{CORE}[[example]]\nname = \"b\"\n"),
        format!("{CORE}[lib]\nproc-macro = true\n"),
        format!("{CORE}{ADDED}# x\n[lints]\n"),
        format!("{CORE}[package.metadata]\nx = \"\"\"\n[[test]]\n\"\"\"\n"),
    ] {
        assert_eq!(package(&new), None, "{new}");
    }
    for name in ["\"iqleb-core\" # core", "'iqleb-core'"] {
        let old = edited("\"iqleb-core\"", name);
        let new = format!("{old}{ADDED}");
        assert_eq!(package_of_target_edit(&old, &new), None, "{new}");
    }
}

fn write(dir: &Path, path: &str, text: &str) {
    let path = dir.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn repository() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "--quiet"]);
    for (path, text) in [
        ("Cargo.toml", ROOT),
        ("Cargo.lock", LOCK),
        ("core/Cargo.toml", CORE),
        ("cli/Cargo.toml", "[package]\nname = \"iqleb-cli\"\n"),
        ("rust-toolchain.toml", "[toolchain]\nchannel = \"1.0.0\"\n"),
    ] {
        write(dir.path(), path, text);
    }
    git(dir.path(), &["add", "-A"]);
    git(dir.path(), &["commit", "--quiet", "-m", "c"]);
    dir
}

fn map() -> TestMap {
    let trace = |binary: &str, test: &str, complete| Trace {
        binary: binary.to_string(),
        test: test.to_string(),
        complete,
        reads: BTreeSet::new(),
        functions: Default::default(),
    };
    TestMap {
        commit: String::new(),
        functions: Vec::new(),
        traces: vec![
            trace("iqleb-core a", "core_test", true),
            trace("iqleb-cli integration", "cli_test", true),
            trace("iqleb-cli integration", "runs_cargo", false),
        ],
    }
}

fn chosen(path: &str, text: &str) -> Choice {
    let dir = repository();
    write(dir.path(), path, text);
    choose(dir.path(), &map(), "HEAD", None, false).unwrap()
}

fn selected(path: &str, text: &str) -> Selected {
    match chosen(path, text) {
        Choice::Selected(selected) => selected,
        Choice::Everything(reason) => panic!("{reason}"),
    }
}

#[test]
fn a_new_test_target_selects_its_crate_and_the_tests_of_xtask() {
    let selected = selected("core/Cargo.toml", &format!("{CORE}{ADDED}"));
    let tests: Vec<&String> = selected
        .selection
        .values()
        .flat_map(|chosen| &chosen.tests)
        .collect();
    assert_eq!(tests, ["runs_cargo", "core_test"]);
    assert!(selected.xtask_tests);
    assert!(selected.unrecorded.contains("core/Cargo.toml"));
}

#[test]
fn a_change_that_can_reach_other_crates_selects_everything() {
    let feature = edited("fuzzing = []", "fuzzing = [\"serde/rc\"]");
    let bump = LOCK.replace("1.0.0", "1.0.1");
    let profile = ROOT.replace("debug = 0", "debug = 1");
    for (path, text) in [
        ("core/Cargo.toml", feature.as_str()),
        ("Cargo.lock", &bump),
        ("Cargo.toml", &profile),
        ("rust-toolchain.toml", "[toolchain]\nchannel = \"1.0.1\"\n"),
        ("addons/Cargo.toml", "[package]\nname = \"iqleb-addons\"\n"),
        ("core/fuzz/Cargo.lock", &bump),
    ] {
        match chosen(path, text) {
            Choice::Everything(reason) => assert_eq!(reason, format!("{path} changed")),
            Choice::Selected(_) => panic!("{path} was narrowed"),
        }
    }
}

#[test]
fn a_target_edit_beside_a_lock_change_selects_everything() {
    let dir = repository();
    write(dir.path(), "core/Cargo.toml", &format!("{CORE}{ADDED}"));
    write(dir.path(), "Cargo.lock", &LOCK.replace("1.0.0", "1.0.1"));
    let choice = choose(dir.path(), &map(), "HEAD", None, false).unwrap();
    assert!(matches!(choice, Choice::Everything(reason) if reason == "Cargo.lock changed"));
}
