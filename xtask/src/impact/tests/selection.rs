use std::collections::BTreeSet;

use super::super::map::{Read, TestMap, Trace};
use super::super::run::{build_args, calls, heavy_passes};
use super::super::select::{
    build_input, Change, Selector, Traces, MOST_TESTS, PER_FUNCTION, PER_OTHER_FILE,
};
use super::support::affected_by;
use crate::preflight::FULL_TEST_ARGS;

const FUNCTIONS: &[(&str, &str)] = &[
    ("core/src/a.rs", "|fn a"),
    ("core/src/a/tests.rs", "|fn unit"),
    ("core/tests/big/one.rs", "|fn one"),
    ("core/tests/small.rs", "|fn two"),
];

fn trace(binary: &str, test: &str, functions: &[u32]) -> Trace {
    Trace {
        binary: binary.to_string(),
        test: test.to_string(),
        complete: true,
        reads: BTreeSet::new(),
        functions: functions.iter().copied().collect(),
    }
}

fn map() -> TestMap {
    let functions = FUNCTIONS.iter();
    TestMap {
        commit: String::new(),
        functions: functions
            .map(|(path, key)| (path.to_string(), key.to_string()))
            .collect(),
        traces: vec![
            trace("core lib", "a::tests::unit", &[0, 1]),
            trace("core big", "one::one", &[2]),
            trace("core small", "two", &[0, 3]),
        ],
    }
}

fn change(path: &str, modified: bool) -> Change {
    Change {
        path: path.to_string(),
        modified,
    }
}

fn chosen(map: &TestMap, changes: &[Change], unrecorded: &[&str]) -> Vec<String> {
    let unrecorded = unrecorded.iter().map(|path| path.to_string()).collect();
    let selection = Selector::new(map).select(&Traces::new(), changes, &unrecorded, true);
    selection
        .iter()
        .map(|(binary, chosen)| {
            let tests: Vec<&str> = chosen.tests.iter().map(String::as_str).collect();
            format!("{binary}: {}", tests.join(" "))
        })
        .collect()
}

#[test]
fn tests_that_execute_a_changed_function_are_selected() {
    let map = map();
    let selector = Selector::new(&map);
    let affected = affected_by(&[], "core/src/a.rs", "fn a() {}", "fn a() { 1 }");
    let reach = selector.reach(&affected, &[], false);
    let selection = selector.select(&reach, &[], &BTreeSet::new(), true);
    let binaries: Vec<&String> = selection.keys().collect();
    assert_eq!(binaries, ["core lib", "core small"]);
    assert_eq!(
        build_args(&selection)[FULL_TEST_ARGS.len()..],
        ["--lib", "--bins", "--test", "small"]
    );
}

#[test]
fn an_integration_program_with_tests_under_src_is_not_taken_for_a_unit_program() {
    let paths = ["image/tests/a.rs", "image/src/fixtures/tests.rs"];
    for order in [[0, 1], [1, 0]] {
        let map = TestMap {
            commit: String::new(),
            functions: paths.map(|path| (path.into(), "|fn t".into())).into(),
            traces: order
                .map(|id| trace("image integration", "t", &[id]))
                .into(),
        };
        let all = Traces::from([0, 1]);
        let selection = Selector::new(&map).select(&all, &[], &BTreeSet::new(), true);
        assert_eq!(
            build_args(&selection)[FULL_TEST_ARGS.len()..],
            ["--test", "integration"]
        );
    }
}

#[test]
fn a_change_that_many_tests_execute_selects_a_sample() {
    let mut map = map();
    let traces = |count: usize| {
        let test = |at: usize| match at {
            0 => trace("core big", "large", &[0, 1, 2]),
            _ => trace("core lib", &format!("small_{at}"), &[0]),
        };
        (0..count).map(test).collect::<Vec<Trace>>()
    };
    let affected = affected_by(&[], "core/src/a.rs", "fn a() {}", "fn a() { 1 }");
    let edited = [change("core/src/a.rs", true)];
    for (count, changes, wide, chosen) in [
        (MOST_TESTS, &edited[..], false, 0..MOST_TESTS),
        (MOST_TESTS + 1, &edited[..], false, 1..PER_FUNCTION + 1),
        (MOST_TESTS + 1, &[], false, 1..PER_OTHER_FILE + 1),
        (MOST_TESTS + 1, &edited[..], true, 0..MOST_TESTS + 1),
    ] {
        map.traces = traces(count);
        let reached = Selector::new(&map).reach(&affected, changes, wide);
        assert_eq!(reached, chosen.collect(), "{count} {wide}");
    }
    map.functions.push(("core/src/a.rs".into(), "|fn b".into()));
    for (at, trace) in map.traces.iter_mut().enumerate() {
        trace.functions = [if at < MOST_TESTS / 2 { 0 } else { 4 }].into();
    }
    let after = "fn a() { 1 } fn b() { 1 }";
    let affected = affected_by(&[], "core/src/a.rs", "fn a() {} fn b() {}", after);
    let reached = Selector::new(&map).reach(&affected, &edited, false);
    assert_eq!(reached.len(), 2 * PER_FUNCTION);
}

#[test]
fn the_sample_takes_other_files_from_near_to_far_up_to_the_limit() {
    let mut map = map();
    let count = MOST_TESTS + 10;
    let path = |at: usize| match at {
        at if at < 10 => format!("a/far_{at}.rs"),
        _ => format!("core/src/near_{at}.rs"),
    };
    map.functions = (0..count).map(|at| (path(at), "|fn f".into())).collect();
    let one = |at: usize| trace("core lib", &format!("t{at}"), &[at as u32]);
    map.traces = (0..count).map(one).collect();
    let mut affected = affected_by(&[], "core/src/a.rs", "", "");
    affected.functions = map.functions.iter().cloned().collect();
    let edited = [change("core/src/a.rs", true)];
    let reached = Selector::new(&map).reach(&affected, &edited, false);
    assert_eq!(reached, (10..count).collect());
}

#[test]
fn the_tests_that_execute_most_of_the_changed_file_and_of_its_folder_come_first() {
    let mut map = map();
    let paths = ["src/a/b.rs", "src/a/b.rs", "src/a/c.rs", "src/d.rs"];
    let functions = paths.iter().zip(["|fn b", "|fn b2", "|fn c", "|fn d"]);
    map.functions = functions
        .map(|(path, key)| (path.to_string(), key.to_string()))
        .collect();
    let other = |at: usize| trace("core lib", &format!("other_{at}"), &[0, 3]);
    map.traces = (0..MOST_TESTS).map(other).collect();
    map.traces.push(trace("core lib", "file", &[0, 1, 3]));
    map.traces.push(trace("core lib", "folder", &[0, 2, 3]));
    let affected = affected_by(&[], "src/a/b.rs", "fn b() {}", "fn b() { 1 }");
    let edited = [change("src/a/b.rs", true)];
    let reached = Selector::new(&map).reach(&affected, &edited, false);
    assert!(reached.contains(&MOST_TESTS) && reached.contains(&(MOST_TESTS + 1)));
    assert_eq!(reached.len(), PER_FUNCTION + 1);
}

#[test]
fn tests_that_read_or_miss_or_list_a_changed_file_are_selected() {
    let mut map = map();
    map.traces[0].reads = [Read::File("data/a.csv".to_string())].into();
    map.traces[1].reads = [Read::Listing("data".to_string())].into();
    map.traces[2].reads = [Read::Missing("data/b.csv".to_string())].into();
    let on = |path, modified| chosen(&map, &[change(path, modified)], &[]);
    assert_eq!(on("data/a.csv", true), ["core lib: a::tests::unit"]);
    assert_eq!(
        on("data/b.csv", false),
        ["core big: one::one", "core small: two"]
    );
    assert!(on("database/b.csv", false).is_empty());
    assert!(on("data/c.csv", true).is_empty());
}

#[test]
fn only_the_root_file_of_a_recorded_program_leads_to_all_its_tests() {
    let map = map();
    let of = |path| Selector::new(&map).tests_of_root(path);
    assert_eq!(of("core/tests/small.rs"), Some([2].into()));
    assert_eq!(of("core/tests/big/small.rs"), None);
    assert_eq!(of("core/tests/other.rs"), None);
    assert_eq!(of("core/src/small.rs"), None);
}

#[test]
fn a_test_without_a_complete_trace_always_runs() {
    let mut map = map();
    map.traces[1].complete = false;
    assert_eq!(chosen(&map, &[], &[]), ["core big: one::one"]);
}

#[test]
fn a_file_with_an_unrecorded_test_builds_the_programs_around_it() {
    let map = map();
    for (path, expected) in [
        ("core/tests/big/new.rs", &["core big: "][..]),
        ("core/tests/small.rs", &["core small: "]),
        ("core/tests/new.rs", &["core big: ", "core small: "]),
        ("core/src/a/new.rs", &["core lib: "]),
        ("xtask/src/new.rs", &[]),
    ] {
        assert_eq!(chosen(&map, &[], &[path]), expected, "{path}");
    }
}

#[test]
fn a_manifest_lock_file_or_build_script_is_a_build_input() {
    for path in [
        "Cargo.lock",
        "core/Cargo.toml",
        ".cargo/config.toml",
        "src-tauri/build.rs",
        "src-tauri/tauri.conf.json",
    ] {
        assert_eq!(build_input(&[change(path, true)]), Some(path));
    }
    for path in [
        "notes/Cargo.toml.md",
        ".codex/config.toml",
        "core/src/html/build.rs",
        "src-tauri/tests/data/a.json",
    ] {
        assert_eq!(build_input(&[change(path, true)]), None);
    }
}

#[test]
fn many_test_names_are_split_over_several_calls() {
    let names: Vec<String> = (0..2000).map(|at| format!("module::a_test_{at}")).collect();
    let calls = calls(&names);
    assert!(calls.len() > 1);
    assert_eq!(calls.concat(), names);
    let length = |call: &Vec<String>| call.iter().map(|name| name.len() + 1).sum::<usize>();
    assert!(calls.iter().all(|call| length(call) <= 24_100));
}

#[test]
fn large_test_programs_are_built_in_the_same_stages_as_in_the_full_run() {
    let args = [
        "--test",
        "integration_archives",
        "--test",
        "integration_markup",
        "--test",
        "t",
    ];
    let args = args.map(str::to_string);
    assert_eq!(
        heavy_passes(&args),
        [
            ["--test", "integration_archives"],
            ["--test", "integration_markup"]
        ]
    );
    assert!(heavy_passes(&args[4..]).is_empty());
}
