use super::*;

fn package(name: &str, dependencies: &[(&str, Kind)]) -> Package {
    Package {
        name: name.to_string(),
        dir: PathBuf::from(name),
        dependencies: dependencies
            .iter()
            .map(|(name, kind)| (name.to_string(), name.replace('-', "_"), *kind))
            .collect(),
    }
}

fn source(package: &str, path: &str, text: &str) -> Source {
    Source::new(Path::new(package), path, text)
}

fn dependency_findings(text: &str) -> usize {
    let packages = [package("app", &[("some-dep", Kind::Normal)])];
    unused_dependencies(&packages, &[source("app", "src/lib.rs", text)], &[]).len()
}

fn pub_findings(files: &[(&str, &str, &str)]) -> Vec<String> {
    let packages = [package("app", &[]), package("library", &[])];
    let sources: Vec<Source> = files
        .iter()
        .map(|(package, path, text)| source(package, path, text))
        .collect();
    unused_pub(&packages, &sources, &["app"])
}

#[test]
fn a_dependency_is_used_when_a_path_starts_with_it() {
    for used in [
        "use some_dep::Thing;",
        "use some_dep;",
        "extern crate some_dep;",
        "fn f() { ::some_dep::run() }",
        "impl ::some_dep::Thing for X {}",
        "fn f() { some_dep::run() }",
        "#[some_dep::main] fn f() {}",
    ] {
        assert_eq!(dependency_findings(used), 0, "{used}");
    }
}

#[test]
fn a_dependency_is_unused_when_only_text_or_another_name_mentions_it() {
    for unused in [
        "",
        "// some_dep::run()",
        "const TEXT: &str = \"some_dep::run()\";",
        "fn f() { let some_dep = 1; }",
        "fn f() { crate::some_dep::run() }",
        "fn f() { some_dep_two::run() }",
    ] {
        assert_eq!(dependency_findings(unused), 1, "{unused}");
    }
}

#[test]
fn each_dependency_kind_is_looked_for_in_its_own_files() {
    let found = |kind, path| {
        let packages = [package("app", &[("dep", kind)])];
        unused_dependencies(&packages, &[source("app", path, "use dep::X;")], &[]).len()
    };
    for (kind, path, expected) in [
        (Kind::Normal, "src/lib.rs", 0),
        (Kind::Normal, "tests/a.rs", 1),
        (Kind::Normal, "build.rs", 1),
        (Kind::Dev, "src/tests.rs", 0),
        (Kind::Dev, "tests/a.rs", 0),
        (Kind::Dev, "build.rs", 1),
        (Kind::Build, "build.rs", 0),
        (Kind::Build, "src/lib.rs", 1),
    ] {
        assert_eq!(found(kind, path), expected, "{path}");
    }
}

#[test]
fn another_member_naming_the_dependency_does_not_count() {
    let packages = [package("app", &[("dep", Kind::Normal)])];
    let sources = [source("library", "src/lib.rs", "use dep::X;")];
    let found = unused_dependencies(&packages, &sources, &[]);
    assert_eq!(found.len(), 1);
    assert!(
        found[0].starts_with("app: dependency dep is not named"),
        "{found:?}"
    );
}

#[test]
fn a_kept_dependency_passes_until_its_entry_is_stale() {
    let packages = [package("app", &[("dep", Kind::Normal)])];
    let kept = [("app", "dep")];
    let findings =
        |text| unused_dependencies(&packages, &[source("app", "src/lib.rs", text)], &kept);
    assert_eq!(findings(""), Vec::<String>::new());
    let stale = "app: KEPT_DEPENDENCIES lists dep, which is used or no longer declared";
    assert_eq!(findings("use dep::X;"), [stale]);
    assert_eq!(
        unused_dependencies(&[package("app", &[])], &[], &kept),
        [stale]
    );
}

#[test]
fn a_renamed_dependency_is_looked_for_by_its_new_name() {
    let metadata = serde_json::json!({ "packages": [{
        "name": "app",
        "manifest_path": "/w/app/Cargo.toml",
        "dependencies": [
            { "name": "long-name", "rename": "short-name", "kind": null },
            { "name": "helper", "rename": null, "kind": "dev" },
            { "name": "builder", "rename": null, "kind": "build" },
        ],
    }] });
    let packages = packages(&metadata).unwrap();
    assert_eq!(packages[0].dir, Path::new("/w/app"));
    let expected = [
        ("builder", "builder", Kind::Build),
        ("helper", "helper", Kind::Dev),
        ("long-name", "short_name", Kind::Normal),
    ]
    .map(|(name, ident, kind)| (name.to_string(), ident.to_string(), kind));
    assert!(packages[0].dependencies.iter().eq(expected.iter()));
}

#[test]
fn a_pub_item_named_nowhere_else_is_reported_with_its_file() {
    for item in [
        "pub fn lonely() {}",
        "pub async fn lonely() {}",
        "pub const unsafe extern \"C\" fn lonely() {}",
        "pub struct lonely;",
        "pub enum lonely {}",
        "pub union lonely { a: u8 }",
        "pub trait lonely {}",
        "pub type lonely = u8;",
        "pub const lonely: u8 = 1;",
        "pub static mut lonely: u8 = 1;",
        "pub mod lonely {}",
    ] {
        assert_eq!(
            pub_findings(&[("app", "src/a.rs", item)]),
            ["app: src/a.rs: pub item lonely is named nowhere else; remove it or make it pub(crate)"],
            "{item}"
        );
    }
}

#[test]
fn restricted_items_fields_and_other_packages_are_left_alone() {
    for (package, path, text) in [
        ("app", "src/a.rs", "pub(crate) fn lonely() {}"),
        ("app", "src/a.rs", "struct S { pub lonely: u8 }"),
        ("app", "tests/a.rs", "pub fn lonely() {}"),
        ("library", "src/a.rs", "pub fn lonely() {}"),
    ] {
        assert_eq!(
            pub_findings(&[(package, path, text)]),
            Vec::<String>::new(),
            "{text}"
        );
    }
}

#[test]
fn a_use_in_any_file_counts_but_a_reexport_or_a_second_definition_does_not() {
    let item = ("app", "src/a.rs", "pub fn lonely() {}");
    for (package, path, text, expected) in [
        ("library", "tests/b.rs", "fn f() { lonely() }", 0),
        (
            "app",
            "src/b.rs",
            "pub use a::lonely; fn f() { lonely() }",
            0,
        ),
        ("app", "src/b.rs", "pub use a::{other, lonely};", 1),
        ("app", "src/b.rs", "// lonely", 1),
        ("app", "src/b.rs", "pub fn lonely() {}", 2),
    ] {
        assert_eq!(
            pub_findings(&[item, (package, path, text)]).len(),
            expected,
            "{text}"
        );
    }
}

#[test]
fn the_repository_has_no_unused_dependency() {
    assert_eq!(run_deps(&[]), Ok(()));
}

#[test]
fn the_repository_has_no_unused_pub_item() {
    assert_eq!(run_pub(&[]), Ok(()));
}

#[test]
fn every_finding_fails_the_command() {
    let found = |_: &[Package], _: &[Source]| vec!["first".to_string(), "second".to_string()];
    assert_eq!(
        report("unused-deps", &[], found),
        Err("first\nsecond".to_string())
    );
}

#[test]
fn an_argument_is_refused() {
    for run in [run_deps, run_pub] {
        let refused = run(&["--check".to_string()]).unwrap_err();
        assert!(
            refused.starts_with("unexpected argument \"--check\""),
            "{refused}"
        );
    }
}
