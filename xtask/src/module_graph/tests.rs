use std::path::PathBuf;

use super::orphans;

fn orphans_of(files: &[(&str, &str)]) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let manifests = [
        ("Cargo.toml", "[workspace]\nmembers = [\n    \"a\",\n]\n"),
        ("a/Cargo.toml", "[package]\nname = \"a\"\n"),
    ];
    for (name, text) in manifests.iter().chain(files) {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    orphans(dir.path())
        .unwrap()
        .iter()
        .map(|path: &PathBuf| path.to_string_lossy().replace('\\', "/"))
        .collect()
}

#[test]
fn nested_module_directories_are_reached() {
    let found = orphans_of(&[
        ("a/src/lib.rs", "pub mod outer;\nmod folder;\n"),
        ("a/src/outer.rs", "mod inner;\n"),
        ("a/src/outer/inner.rs", "mod r#type;\n"),
        ("a/src/outer/inner/type.rs", ""),
        (
            "a/src/folder/mod.rs",
            "mod leaf;\nmod block { mod deep; }\n",
        ),
        ("a/src/folder/leaf.rs", ""),
        ("a/src/folder/block/deep.rs", ""),
    ]);

    assert_eq!(found, Vec::<String>::new());
}

#[test]
fn path_attributes_and_includes_are_followed() {
    let found = orphans_of(&[
        (
            "a/src/lib.rs",
            "mod host;\n#[cfg_attr(unix, path = \"unix.rs\")]\nmod os;\n",
        ),
        (
            "a/src/host.rs",
            "#[path = \"beside.rs\"]\nmod beside;\nmod block {\n    #[path = \"in_block.rs\"]\n    mod x;\n}\ninclude!(\"pasted.rs\");\n",
        ),
        ("a/src/unix.rs", ""),
        ("a/src/beside.rs", "mod sibling;\n"),
        ("a/src/sibling.rs", ""),
        ("a/src/host/block/in_block.rs", ""),
        ("a/src/pasted.rs", ""),
    ]);

    assert_eq!(found, Vec::<String>::new());
}

#[test]
fn every_kind_of_root_is_walked() {
    let found = orphans_of(&[
        (
            "a/Cargo.toml",
            "[package]\nname = \"a\"\n[[test]]\npath = \"tests/suite/mod.rs\"\n",
        ),
        ("a/build.rs", ""),
        ("a/src/main.rs", ""),
        ("a/src/bin/tool.rs", ""),
        ("a/src/bin/other/main.rs", ""),
        (
            "a/tests/top.rs",
            "#[path = \"common/mod.rs\"]\nmod common;\n",
        ),
        ("a/tests/common/mod.rs", ""),
        ("a/tests/suite/mod.rs", "mod case;\n"),
        ("a/tests/suite/case.rs", ""),
    ]);

    assert_eq!(found, Vec::<String>::new());
}

#[test]
fn orphan_files_are_listed() {
    let found = orphans_of(&[
        (
            "a/Cargo.toml",
            "[package]\nname = \"a\"\nautotests = false\n[[test]]\npath = \"tests/suite/mod.rs\"\n",
        ),
        (
            "a/src/lib.rs",
            "// mod commented;\nconst TEXT: &str = \"mod quoted;\";\n",
        ),
        ("a/src/commented.rs", ""),
        ("a/src/quoted.rs", ""),
        ("a/tests/unlisted.rs", ""),
        ("a/tests/suite/mod.rs", ""),
        ("a/tests/suite/unwired.rs", "#[test]\nfn never_runs() {}\n"),
    ]);

    assert_eq!(
        found,
        [
            "a/src/commented.rs",
            "a/src/quoted.rs",
            "a/tests/suite/unwired.rs",
            "a/tests/unlisted.rs",
        ]
    );
}
