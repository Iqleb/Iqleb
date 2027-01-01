use std::path::Path;

use super::super::choose::{changes, choose, Choice};
use super::super::load as load_with_commit;
use super::super::map::{TestMap, Trace};
use super::super::store::save;
use super::support::git;

const RECORDED: &str = "pub fn top(x: u8) { if x == 1 { one() } }\n\
                        pub fn one() {}\n\
                        pub fn two() {}\n";
const MOVED_ON: &str = "pub fn top(x: u8) { if x == 1 { one() } else { two() } }\n\
                        pub fn one() {}\n\
                        pub fn two() {}\n";

fn commit(dir: &Path, files: &[(&str, &str)]) -> String {
    for (path, text) in files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "--quiet", "--allow-empty", "-m", "c"]);
    git(dir, &["rev-parse", "HEAD"])
}

fn repository() -> (tempfile::TempDir, TestMap) {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "--quiet"]);
    let tests = "#[test]\nfn a() { top(1) }\n#[test]\nfn b() { two() }\n";
    let recorded = commit(
        dir.path(),
        &[("core/src/lib.rs", RECORDED), ("core/tests/t.rs", tests)],
    );
    let functions = [
        ("core/src/lib.rs", "|fn top"),
        ("core/src/lib.rs", "|fn one"),
        ("core/src/lib.rs", "|fn two"),
        ("core/tests/t.rs", "|fn a"),
        ("core/tests/t.rs", "|fn b"),
    ];
    let trace = |test: &str, functions: &[u32]| Trace {
        binary: "core t".to_string(),
        test: test.to_string(),
        complete: true,
        reads: [].into(),
        functions: functions.iter().copied().collect(),
    };
    let map = TestMap {
        commit: recorded,
        functions: functions
            .map(|(path, key)| (path.to_string(), key.to_string()))
            .to_vec(),
        traces: vec![trace("a", &[0, 1, 3]), trace("b", &[2, 4])],
    };
    (dir, map)
}

#[track_caller]
fn selected(dir: &Path, map: &TestMap, base: &str) -> Vec<String> {
    match choose(dir, map, base, None, true).unwrap() {
        Choice::Selected(selected) => selected
            .selection
            .into_values()
            .flat_map(|chosen| chosen.tests)
            .collect(),
        Choice::Everything(reason) => panic!("{reason}"),
    }
}

#[test]
fn a_change_in_the_work_tree_selects_the_tests_that_execute_it() {
    let (dir, map) = repository();
    let library = dir.path().join("core/src/lib.rs");
    std::fs::write(&library, RECORDED.replace("two() {}", "two() { 2 }")).unwrap();
    assert_eq!(selected(dir.path(), &map, "HEAD"), ["b"]);
    std::fs::write(&library, RECORDED.replace("one() {}", "one() { 1 }")).unwrap();
    assert_eq!(selected(dir.path(), &map, "HEAD"), ["a"]);
}

#[test]
fn a_call_that_main_added_after_the_recording_is_followed() {
    let (dir, map) = repository();
    let base = commit(dir.path(), &[("core/src/lib.rs", MOVED_ON)]);
    let library = dir.path().join("core/src/lib.rs");
    std::fs::write(&library, MOVED_ON.replace("two() {}", "two() { 2 }")).unwrap();
    assert_eq!(selected(dir.path(), &map, &base), ["a", "b"]);
    std::fs::write(&library, MOVED_ON.replace("one() {}", "one() { 1 }")).unwrap();
    assert_eq!(selected(dir.path(), &map, &base), ["a"]);
}

#[test]
fn without_a_wide_choice_only_the_tests_that_executed_the_change_are_selected() {
    let (dir, map) = repository();
    let renamed = MOVED_ON.replace("one()", "first()");
    let base = commit(dir.path(), &[("core/src/lib.rs", &renamed)]);
    let library = dir.path().join("core/src/lib.rs");
    for (own, changed, expected) in [
        ("two() {}", "two() { 2 }", "b"),
        ("first() {}", "first() { 1 }", "a"),
    ] {
        std::fs::write(&library, renamed.replace(own, changed)).unwrap();
        let choice = choose(dir.path(), &map, &base, None, false).unwrap();
        let Choice::Selected(chosen) = choice else {
            panic!("everything");
        };
        let tests: Vec<String> = chosen
            .selection
            .into_values()
            .flat_map(|chosen| chosen.tests)
            .collect();
        assert_eq!(tests, [expected], "{own}");
    }
}

#[test]
fn a_test_that_is_newer_than_the_recording_runs_if_it_calls_the_change() {
    let (dir, map) = repository();
    let library = format!("{RECORDED}pub fn added() {{}}\n");
    let newer = "#[test]\nfn c() { added() }\n";
    let files = [
        ("core/src/lib.rs", library.as_str()),
        ("core/tests/t/c.rs", newer),
    ];
    let base = commit(dir.path(), &files);
    for (own, changed, runs) in [
        ("added() {}", "added() { 2 }", true),
        ("two() {}", "two() { 2 }", !cfg!(target_os = "linux")),
    ] {
        let path = dir.path().join("core/src/lib.rs");
        std::fs::write(&path, library.replace(own, changed)).unwrap();
        let choice = choose(dir.path(), &map, &base, None, false).unwrap();
        let Choice::Selected(chosen) = choice else {
            panic!("everything");
        };
        assert_eq!(chosen.unrecorded.contains("core/tests/t/c.rs"), runs);
    }
}

#[test]
fn only_a_wide_choice_runs_the_tests_that_always_run() {
    let (dir, mut map) = repository();
    map.traces[1].complete = false;
    let readme = "# Title\n";
    let base = commit(dir.path(), &[("README.md", readme)]);
    let one = RECORDED.replace("one() {}", "one() { 1 }");
    let example = format!("{one}/// ```\n/// ```\npub fn three() {{}}\n");
    for (path, text, wide, tests, doc_tests, xtask_tests) in [
        ("core/src/lib.rs", &one, false, 1, false, false),
        ("core/src/lib.rs", &one, true, 2, true, true),
        ("core/src/lib.rs", &example, false, 1, true, false),
        ("README.md", &one, false, 0, true, true),
        ("docs/ci.md", &one, false, 0, false, false),
    ] {
        git(dir.path(), &["checkout", "--quiet", "."]);
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        let choice = choose(dir.path(), &map, &base, None, wide).unwrap();
        let Choice::Selected(chosen) = choice else {
            panic!("everything");
        };
        let selected: usize = chosen.selection.values().map(|c| c.tests.len()).sum();
        assert_eq!(
            (selected, chosen.doc_tests, chosen.xtask_tests),
            (tests, doc_tests, xtask_tests),
            "{path:?} {wide}"
        );
    }
}

#[test]
fn a_call_that_main_added_through_a_new_function_is_followed() {
    let (dir, map) = repository();
    let library = RECORDED.replace("one() }", "one() } else { between() }");
    let library = format!("{library}pub fn between() {{ two() }}\n");
    let base = commit(dir.path(), &[("core/src/lib.rs", &library)]);
    let changed = library.replace("two() {}", "two() { 2 }");
    std::fs::write(dir.path().join("core/src/lib.rs"), changed).unwrap();
    assert_eq!(selected(dir.path(), &map, &base), ["a", "b"]);
}

fn selected_after(recorded: &str, on_main: (&str, &str), change: (&str, &str)) -> Vec<String> {
    let (dir, mut map) = repository();
    let recorded = format!("{RECORDED}{recorded}\n");
    map.commit = commit(dir.path(), &[("core/src/lib.rs", &recorded)]);
    if let Some((_, key)) = map.functions.iter_mut().find(|(_, key)| key == "|fn one") {
        *key = change.0.to_string();
    }
    let text = recorded.replace(on_main.0, on_main.1);
    let base = commit(dir.path(), &[("core/src/lib.rs", &text)]);
    let changed = text.replace(change.1, &change.1.replace("{}", "{ 1 }"));
    assert!(text != recorded && changed != text);
    std::fs::write(dir.path().join("core/src/lib.rs"), changed).unwrap();
    selected(dir.path(), &map, &base)
}

#[test]
fn every_kind_of_call_that_main_added_is_followed() {
    let one = ("|fn one", "one() {}");
    let gate = "pub fn gate(x: bool) { if x { one() } }";
    let gates = "pub fn outer(x: bool) { gate(x) } pub fn gate(x: bool) { if x { one() } }";
    let row =
        "pub struct Row; impl Row { pub fn grow(&self) { one() } } pub fn row() -> Row { Row }";
    let wide = "pub struct Row; impl Row { pub const fn wide(&self) {} } static ROW: Row = Row;";
    for (recorded, main, change) in [
        (gate, "gate(true)", one),
        (gates, "outer(true)", one),
        (row, "row().grow()", one),
        (wide, "ROW.wide()", (" impl Row/|fn wide", "wide(&self) {}")),
    ] {
        let added = format!("two() {{ {main} }}");
        let found = selected_after(recorded, ("two() {}", &added), change);
        assert_eq!(found, ["a", "b"], "{main}");
    }
}

#[test]
fn an_unchanged_call_that_main_led_to_another_function_is_followed() {
    let own = "pub fn go() {}\npub struct Row;\nimpl Row {\n    pub fn grow() {}\n}\n";
    let library = format!("{RECORDED}mod p;\nmod q;\nmod m;\nmod c;\n");
    let (go, grow) = (("|fn go", "go() {}"), (" impl Row/|fn grow", "grow() {}"));
    let bare = "pub fn call() { go() }\n";
    let (row, short) = (
        "pub fn call() { Row::grow() }\n",
        "pub fn call() { k::go() }\n",
    );
    let hook = "pub fn call() { HOOK() }\n";
    let act = "pub fn call() { act!() }\n";
    let twice = "pub fn call() { crate::p::go();";
    let c = "core/src/c.rs";
    let m = "core/src/m.rs";
    for (file, before, after, call, (key, body)) in [
        (c, "use crate::p::go;\n", "use crate::q::go;\n", bare, go),
        (c, "use crate::p::*;\n", "use crate::q::*;\n", bare, go),
        (c, "fn go() {}\n", "use crate::q::go;\n", bare, go),
        (c, "use crate::p::Row;\n", "use crate::q::Row;\n", row, grow),
        (
            c,
            "type Row = crate::p::Row;\n",
            "type Row = crate::q::Row;\n",
            row,
            grow,
        ),
        (c, "use crate::p as k;\n", "use crate::q as k;\n", short, go),
        (
            m,
            "pub use crate::p::*;\n",
            "pub use crate::q::*;\n",
            "pub fn call() { crate::m::go() }\n",
            go,
        ),
        (
            c,
            "const HOOK: fn() = crate::p::go;\n",
            "const HOOK: fn() = crate::q::go;\n",
            hook,
            go,
        ),
        (
            c,
            "macro_rules! act { () => { crate::p::go() } }\n",
            "macro_rules! act { () => { crate::q::go() } }\n",
            act,
            go,
        ),
        (
            c,
            twice,
            "pub fn call() { crate::p::go(); crate::q::go();",
            "}\n",
            go,
        ),
    ] {
        let (dir, mut map) = repository();
        let text = |path: &str, moving: &str| {
            let moving = if path == file { moving } else { "" };
            format!("{moving}{}", if path == c { call } else { "" })
        };
        let files = [
            ("core/src/lib.rs", library.as_str()),
            ("core/src/p.rs", own),
            ("core/src/q.rs", own),
            (m, &text(m, before)),
            (c, &text(c, before)),
        ];
        map.commit = commit(dir.path(), &files);
        map.functions[0] = (c.to_string(), "|fn call".to_string());
        map.functions[1] = (c.to_string(), "|fn go".to_string());
        map.functions[2] = ("core/src/q.rs".to_string(), key.to_string());
        let base = commit(dir.path(), &[(file, &text(file, after))]);
        let changed = own.replace(body, &body.replace("{}", "{ 1 }"));
        std::fs::write(dir.path().join("core/src/q.rs"), changed).unwrap();
        assert_eq!(selected(dir.path(), &map, &base), ["a", "b"], "{after}");
    }
}

#[test]
fn an_item_that_main_added_or_changed_on_the_way_is_followed() {
    let q = "pub fn go() {}\n";
    let base =
        "pub trait Act { const HOOK: fn() = crate::q::go; fn act(&self) {} }\npub struct A;\n";
    let glob = "use crate::p::*;\n";
    let maker = "macro_rules! make { ($to:path) => { const HOOK: fn() = $to; }; }\n";
    for (before, after, call) in [
        (
            "impl Act for A {}\n",
            "impl Act for A { fn act(&self) { crate::q::go() } }\n",
            "A.act()",
        ),
        (
            "impl Act for A { const HOOK: fn() = idle; }\n",
            "impl Act for A {}\n",
            "A::HOOK()",
        ),
        (
            glob,
            "use crate::p::*;\nfn go() { crate::q::go() }\n",
            "go()",
        ),
        (
            glob,
            "use crate::p::*;\nconst HOOK: fn() = crate::q::go;\n",
            "HOOK()",
        ),
        ("make!(idle);\n", "make!(crate::q::go);\n", "HOOK()"),
        (
            "thread_local! { static HOOK: () = idle(); }\n",
            "thread_local! { static HOOK: () = crate::q::go(); }\n",
            "HOOK.with(|x| *x)",
        ),
        (
            "#[path = \"p.rs\"]\nmod k;\n",
            "#[path = \"q.rs\"]\nmod k;\n",
            "k::go()",
        ),
        (
            "use crate::p::Row;\n",
            "type Row = crate::q::Row;\n",
            "Row::go()",
        ),
    ] {
        let (dir, mut map) = repository();
        let library = format!("{RECORDED}mod p;\nmod q;\nmod c;\n");
        let q = if call.starts_with("Row") {
            "pub struct Row;\nimpl Row { pub fn go() {} }\n"
        } else {
            q
        };
        let shared = format!("{maker}{base}fn idle() {{}}\npub fn call() {{ {call} }}\n");
        let text = |moving: &str| format!("{shared}{moving}");
        let p = format!("{q}pub const HOOK: fn() = go;\n");
        let files = [
            ("core/src/lib.rs", library.as_str()),
            ("core/src/p.rs", &p),
            ("core/src/q.rs", q),
            ("core/src/c.rs", &text(before)),
        ];
        map.commit = commit(dir.path(), &files);
        map.functions[0] = ("core/src/c.rs".to_string(), "|fn call".to_string());
        map.functions[1] = ("core/src/c.rs".to_string(), "type Act/|fn act".to_string());
        let key = if q.contains("Row") {
            " impl Row/|fn go"
        } else {
            "|fn go"
        };
        map.functions[2] = ("core/src/q.rs".to_string(), key.to_string());
        let base = commit(dir.path(), &[("core/src/c.rs", &text(after))]);
        let changed = q.replace("go() {}", "go() { 1 }");
        std::fs::write(dir.path().join("core/src/q.rs"), changed).unwrap();
        assert_eq!(selected(dir.path(), &map, &base), ["a", "b"], "{after}");
    }
}

#[test]
fn a_call_that_main_added_through_a_reexport_is_followed() {
    for (export, call) in [
        ("pub use inner::three;", "core::three()"),
        ("pub use inner::*;", "core::three()"),
        ("pub use inner as other;", "core::other::three()"),
        ("unstable_use!(inner::three);", "core::three()"),
        ("unstable_use!(inner::{four, three});", "core::three()"),
        ("unstable_use!(inner as other);", "core::other::three()"),
    ] {
        let (dir, mut map) = repository();
        let library = format!("{RECORDED}mod inner;\n{export}\n");
        let inner = "pub fn three() {}\npub fn four() {}\n";
        let files = [
            ("core/src/lib.rs", library.as_str()),
            ("core/src/inner.rs", inner),
        ];
        map.commit = commit(dir.path(), &files);
        map.functions[0] = ("core/src/inner.rs".to_string(), "|fn three".to_string());
        let tests = std::fs::read_to_string(dir.path().join("core/tests/t.rs")).unwrap();
        let tests = tests.replace("two()", &format!("two(); {call}"));
        let base = commit(dir.path(), &[("core/tests/t.rs", &tests)]);
        let changed = inner.replace("three() {}", "three() { 3 }");
        std::fs::write(dir.path().join("core/src/inner.rs"), changed).unwrap();
        assert_eq!(selected(dir.path(), &map, &base), ["a", "b"], "{export}");
    }
}

#[test]
fn a_call_that_was_there_at_the_recording_adds_nothing() {
    let two = "two() { if idle() { one() } }";
    let (dir, map) = repository();
    let library = RECORDED.replace("two() {}", two);
    let recorded = commit(dir.path(), &[("core/src/lib.rs", &library)]);
    let map = TestMap {
        commit: recorded,
        ..map
    };
    let library = library.replace("two() {", "two() { more();");
    let base = commit(dir.path(), &[("core/src/lib.rs", &library)]);
    let changed = library.replace("one() {}", "one() { 1 }");
    std::fs::write(dir.path().join("core/src/lib.rs"), changed).unwrap();
    assert_eq!(selected(dir.path(), &map, &base), ["a"]);
}

#[test]
fn a_call_that_main_added_inside_a_macro_call_is_followed() {
    let recorded =
        "macro_rules! make { ($n:ident $b:block) => { pub fn $n() $b }; }\nmake!(made {});";
    let (dir, mut map) = repository();
    let text = format!("{RECORDED}{recorded}\n");
    map.commit = commit(dir.path(), &[("core/src/lib.rs", &text)]);
    map.functions[2].1 = "| Call".to_string();
    let text = text.replace("made {}", "made { one() }");
    let base = commit(dir.path(), &[("core/src/lib.rs", &text)]);
    let changed = text.replace("one() {}", "one() { 1 }");
    std::fs::write(dir.path().join("core/src/lib.rs"), changed).unwrap();
    assert_eq!(selected(dir.path(), &map, &base), ["a", "b"]);
}

#[test]
fn an_added_test_marks_its_file_as_unrecorded() {
    let (dir, map) = repository();
    let file = dir.path().join("core/tests/t.rs");
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, format!("{text}#[test]\nfn c() {{}}\n")).unwrap();
    let Choice::Selected(chosen) = choose(dir.path(), &map, "HEAD", None, true).unwrap() else {
        panic!("everything is selected");
    };
    assert_eq!(chosen.unrecorded, ["core/tests/t.rs".to_string()].into());
}

#[test]
fn a_file_that_main_made_a_test_read_after_the_recording_is_followed() {
    let (dir, map) = repository();
    for read in [
        "fn b() { two(open(\"data/x.csv\")) }",
        "fn b() { two(open(FILE)) }\nconst FILE: &str = \"data/x.csv\";",
        "fn b() { two(open(ALL[0])) }\nconst ALL: &[&str] = &[FILE];\nconst FILE: &str = \"data/x.csv\";",
        "fn b() { two(open(file!())) }\nmacro_rules! file { () => { \"data/x.csv\" } }",
        "fn b() { two(open(file())) }\nfn file() -> &'static str { \"data/x.csv\" }",
    ] {
        let tests = format!("#[test]\nfn a() {{ top(1) }}\n#[test]\n{read}\n");
        let files = [("core/tests/t.rs", tests.as_str()), ("data/x.csv", "1")];
        let base = commit(dir.path(), &files);
        std::fs::write(dir.path().join("data/x.csv"), "2").unwrap();
        assert_eq!(selected(dir.path(), &map, &base), ["b"], "{read}");
    }
}

#[test]
fn a_function_that_main_numbered_anew_keeps_its_tests() {
    let (dir, mut map) = repository();
    map.functions[2].1 = " impl Report/|fn two".to_string();
    let block = "pub struct Report; impl Report { pub fn two() {} }";
    let base = commit(
        dir.path(),
        &[(
            "core/src/lib.rs",
            &format!("impl Report {{ fn new() {{}} }} {block}"),
        )],
    );
    let changed = block.replace("two() {}", "two() { 2 }");
    std::fs::write(
        dir.path().join("core/src/lib.rs"),
        format!("impl Report {{ fn new() {{}} }} {changed}"),
    )
    .unwrap();
    assert_eq!(selected(dir.path(), &map, &base), ["b"]);
}

#[test]
fn a_test_added_through_a_macro_call_builds_its_program() {
    let (dir, mut map) = repository();
    map.functions[2] = ("core/tests/t.rs".to_string(), "| Call".to_string());
    let one = "#[test] fn b() { two() }";
    let two = "#[test] fn c() { one() }";
    let tests = dir.path().join("core/tests/t.rs");
    let block = |tests: &str| format!("proptest! {{ {tests} }}");
    let more = |tests: &str| format!("macro_rules! more {{ () => {{ {tests} }} }} more!();");
    for (old, text) in [
        (block(one), format!("{} {}", block(one), block(two))),
        (block(one), block(&format!("{one} {two}"))),
        (more(one), more(&format!("{one} {two}"))),
    ] {
        let base = commit(dir.path(), &[("core/tests/t.rs", &old)]);
        std::fs::write(&tests, &text).unwrap();
        let Choice::Selected(selected) = choose(dir.path(), &map, &base, None, true).unwrap()
        else {
            panic!("{text}");
        };
        assert!(selected.selection.contains_key("core t"), "{text}");
    }
}

#[test]
fn an_attribute_of_a_test_program_selects_all_its_tests() {
    let (dir, map) = repository();
    let file = dir.path().join("core/tests/t.rs");
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, format!("#![cfg(unix)]\n{text}")).unwrap();
    assert_eq!(selected(dir.path(), &map, "HEAD"), ["a", "b"]);
    std::fs::create_dir_all(dir.path().join("cli/tests")).unwrap();
    for mount in ["#[path = \"../../core/tests/t.rs\"] mod x;\n", "mod t;\n"] {
        std::fs::write(dir.path().join("cli/tests/u.rs"), mount).unwrap();
        assert_eq!(selected(dir.path(), &map, "HEAD"), ["a", "b"], "{mount}");
    }
}

#[test]
fn tests_of_a_module_that_an_attribute_turns_on_are_unrecorded() {
    let (dir, map) = repository();
    let library = |attribute| format!("{RECORDED}{attribute}mod other;\n");
    let files = [
        ("core/src/lib.rs", library("#[cfg(windows)] ")),
        ("core/src/other.rs", "#[test]\nfn c() {}\n".to_string()),
    ];
    let files = files.each_ref().map(|(path, text)| (*path, text.as_str()));
    let base = commit(dir.path(), &files);
    std::fs::write(dir.path().join("core/src/lib.rs"), library("")).unwrap();
    let map = TestMap {
        commit: base.clone(),
        ..map
    };
    let Choice::Selected(chosen) = choose(dir.path(), &map, &base, None, true).unwrap() else {
        panic!("everything is selected");
    };
    assert_eq!(chosen.unrecorded, ["core/src/other.rs".to_string()].into());
}

#[test]
fn a_changed_test_of_xtask_selects_nothing() {
    let (dir, map) = repository();
    let base = commit(dir.path(), &[("xtask/src/a/tests.rs", "fn one() {}")]);
    let text = "#![cfg(unix)]\nfn one() { 1 }";
    std::fs::write(dir.path().join("xtask/src/a/tests.rs"), text).unwrap();
    assert_eq!(selected(dir.path(), &map, &base), [""; 0]);
}

#[test]
fn a_changed_manifest_selects_everything() {
    let (dir, map) = repository();
    let base = commit(dir.path(), &[("core/Cargo.toml", "[package]\n")]);
    assert_eq!(selected(dir.path(), &map, &base), [""; 0]);
    std::fs::write(dir.path().join("core/Cargo.toml"), "[lib]\n").unwrap();
    let choice = choose(dir.path(), &map, &base, None, true).unwrap();
    assert!(matches!(choice, Choice::Everything(reason) if reason.contains("core/Cargo.toml")));
}

#[test]
fn a_clone_without_the_recorded_commit_fetches_it_and_keeps_its_depth() {
    let (dir, map) = repository();
    let origin = dir.path().display().to_string();
    git(
        dir.path(),
        &["config", "uploadpack.allowAnySHA1InWant", "true"],
    );
    git(dir.path(), &["checkout", "--quiet", "--orphan", "apart"]);
    commit(dir.path(), &[("apart.txt", "1")]);
    commit(dir.path(), &[("apart.txt", "2")]);
    for (depth, is_shallow) in [("--depth=1", "true"), ("--depth=9", "false")] {
        let clones = tempfile::tempdir().unwrap();
        let address = format!("file://{origin}");
        let clone = ["clone", "--quiet", "--single-branch", depth, &address, "c"];
        git(clones.path(), &clone);
        let clone = clones.path().join("c");
        std::fs::create_dir(clone.join("xtask")).unwrap();
        save(&clone, &map).unwrap();
        assert_eq!(load_with_commit(&clone).unwrap(), map);
        git(&clone, &["cat-file", "-e", &map.commit]);
        let shallow = git(&clone, &["rev-parse", "--is-shallow-repository"]);
        assert_eq!(shallow, is_shallow, "{depth}");
    }
}

#[test]
fn an_added_or_removed_file_is_told_from_a_modified_one() {
    let (dir, _) = repository();
    let base = git(dir.path(), &["rev-parse", "HEAD"]);
    git(dir.path(), &["rm", "--quiet", "core/tests/t.rs"]);
    let head = commit(
        dir.path(),
        &[("core/src/lib.rs", "fn new() {}"), ("notes.txt", "")],
    );
    let found = changes(dir.path(), &[&base, &head]).unwrap();
    let found: Vec<_> = found
        .iter()
        .map(|c| (c.path.as_str(), c.modified))
        .collect();
    assert_eq!(
        found,
        [
            ("core/src/lib.rs", true),
            ("core/tests/t.rs", false),
            ("notes.txt", false)
        ]
    );
}
