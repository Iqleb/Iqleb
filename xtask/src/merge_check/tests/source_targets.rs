use super::support::*;
use super::test_plan::plan_for;
use super::*;
use crate::merge_check::select::{empty_note, SOURCE_TARGETS};

const CORE_TESTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../core/tests");

fn manifest() -> String {
    std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../core/Cargo.toml")).unwrap()
}

fn core_manifest() -> Vec<String> {
    test_targets(&manifest())
}

fn repo_with_manifest() -> Repo {
    let repo = Repo::new();
    commit_file(repo.path(), "core/Cargo.toml", &manifest());
    repo
}

#[test]
fn every_source_table_entry_names_a_test_of_core() {
    let targets = core_manifest();
    let registries: String = std::fs::read_dir(CORE_TESTS)
        .unwrap()
        .map(|entry| entry.unwrap())
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("integration")
        })
        .map(|entry| std::fs::read_to_string(entry.path()).unwrap())
        .collect();
    for source in SOURCE_TARGETS {
        assert!(!source.targets.is_empty(), "{}", source.prefix);
        for name in source.targets {
            assert!(targets.iter().any(|t| t == name), "{name}");
        }
        for filter in source.filters {
            let module = format!("mod {};\n", filter.trim_end_matches("::"));
            assert!(registries.contains(&module), "{filter}");
        }
    }
}

#[test]
fn a_changed_writer_selects_the_roundtrip_target() {
    let picked = select(
        &paths(&["core/src/write/ods.rs"]),
        &core_manifest(),
        &[],
        &[],
    );

    assert!(picked.targets.contains("roundtrip_props"));
    assert_eq!(picked.targets.len(), SOURCE_TARGETS[0].targets.len());
    assert_eq!(picked.len(), picked.targets.len());
}

#[test]
fn a_changed_reader_selects_the_reader_targets_only() {
    let picked = select(
        &paths(&["core/src/read/csv/scan.rs"]),
        &core_manifest(),
        &[],
        &[],
    );

    assert!(picked.targets.contains("csv_column_types"));
    assert!(!picked.targets.contains("ods_write_memory"));
    assert_eq!(picked.targets.len(), 10);
    assert!(picked.modules.contains("text_parallel_e2e_delimited::"));
}

#[test]
fn shared_targets_count_once_when_both_prefixes_change() {
    let picked = select(
        &paths(&["core/src/write/csv.rs", "core/src/read/csv.rs"]),
        &core_manifest(),
        &[],
        &[],
    );

    assert_eq!(picked.len(), 21);
}

#[test]
fn a_target_missing_from_the_manifest_is_not_selected() {
    let picked = select(&paths(&["core/src/write/ods.rs"]), &[], &[], &[]);

    assert_eq!(picked, Selection::default());
}

#[test]
fn a_prefix_must_match_a_whole_directory() {
    let picked = select(
        &paths(&["core/src/writer.rs", "cli/src/write/x.rs"]),
        &core_manifest(),
        &[],
        &[],
    );

    assert_eq!(picked, Selection::default());
}

#[test]
fn test_plan_counts_selected_source_targets_toward_the_limit() {
    let repo = repo_with_manifest();
    let plan = plan_for(&repo, warm_target().path(), &["core/src/write/ods.rs"]);

    assert!(plan.complete);
    assert_eq!(plan.note, "tests: 6 modules selected");
}

#[test]
fn an_unmapped_core_source_change_prints_the_explicit_note() {
    let repo = repo_with_manifest();
    let plan = plan_for(&repo, warm_target().path(), &["core/src/detail.rs"]);

    assert!(plan.complete);
    assert!(plan.steps.is_empty());
    assert_eq!(
        plan.note,
        "tests: 0 selected (source change under core/src/ without a mapped target)"
    );
}

#[test]
fn a_non_source_change_keeps_the_bare_note() {
    assert_eq!(
        empty_note(&paths(&["core/src/notes.md", "cli/src/a.rs"])),
        "tests: 0 selected"
    );
}
