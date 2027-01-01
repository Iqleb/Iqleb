use super::support::*;
use super::*;
use crate::merge_check::select::{READER_TARGETS, SOURCE_TARGETS};

fn core_manifest() -> Vec<String> {
    let manifest =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../core/Cargo.toml"))
            .unwrap();
    test_targets(&manifest)
}

fn picked(changed: &[&str]) -> Selection {
    select(&paths(changed), &core_manifest(), &[], &[])
}

fn floor_modules() -> Vec<&'static str> {
    vec![
        "cancellation::",
        "cross_format::",
        "declared_size_preflight::",
        "malformed_inputs::",
    ]
}

#[test]
fn a_parquet_only_change_selects_parquet_targets_and_the_floor() {
    let picked = picked(&["core/src/read/parquet/pages.rs"]);

    assert_eq!(
        picked.targets,
        set(&["parquet_streaming_memory", "roundtrip_props", "claim_sweep"])
    );
    let mut modules = floor_modules();
    modules.push("parquet_");
    assert_eq!(picked.modules, set(&modules));
    assert_eq!(picked.len(), 8);
}

#[test]
fn a_pdf_only_change_selects_pdf_modules_and_the_floor() {
    let picked = picked(&["core/src/rich_content/pdf/text.rs"]);

    assert_eq!(picked.targets, set(&["roundtrip_props", "claim_sweep"]));
    let mut modules = floor_modules();
    modules.push("pdf_");
    assert_eq!(picked.modules, set(&modules));
}

#[test]
fn a_sqlite_only_change_selects_the_sqlite_targets_and_the_floor() {
    let picked = picked(&["core/src/read/sqlite.rs"]);

    assert_eq!(
        picked.targets,
        set(&["sqlite_database_files", "roundtrip_props", "claim_sweep"])
    );
    assert!(!picked.modules.contains("excel_"));
    assert!(picked.modules.contains("sqlite_"));
}

#[test]
fn two_confined_readers_select_the_union() {
    let one = picked(&["core/src/read/avro.rs"]);
    let two = picked(&["core/src/read/avro.rs", "core/src/read/orc/footer.rs"]);

    assert!(one.modules.is_subset(&two.modules));
    assert!(two.modules.contains("avro_"));
    assert!(two.modules.contains("orc_"));
}

#[test]
fn an_unlisted_read_subpath_falls_back_to_the_whole_read_list() {
    let current = SOURCE_TARGETS
        .iter()
        .find(|source| source.prefix == "core/src/read/")
        .unwrap();
    let picked = picked(&["core/src/read/guard/budget.rs"]);

    assert_eq!(picked.targets, set(current.targets));
    assert_eq!(picked.modules, set(current.filters));
}

#[test]
fn an_unlisted_read_path_beside_a_listed_reader_falls_back_too() {
    let picked = picked(&["core/src/read/parquet.rs", "core/src/read/guard/budget.rs"]);

    assert!(picked.targets.contains("csv_column_types"));
    for name in [
        "excel_streaming_memory::",
        "sqlite_tables::",
        "json_duplicate_keys::",
        "text_parallel_e2e_delimited::",
        "parquet_parallel::",
    ] {
        assert!(picked.modules.contains(name), "{name}");
    }
    assert!(picked.modules.contains("parquet_"));
}

#[test]
fn every_reader_entry_names_manifest_targets_and_existing_test_files() {
    let targets = core_manifest();
    let tests = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/tests");
    let entries: Vec<String> = std::fs::read_dir(tests)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    for entry in READER_TARGETS {
        assert!(!entry.filters.is_empty(), "{}", entry.prefix);
        for name in entry.targets {
            assert!(targets.iter().any(|t| t == name), "{name}");
        }
        for filter in entry.filters {
            let stem = filter.trim_end_matches("::");
            assert!(entries.iter().any(|file| file.contains(stem)), "{filter}");
        }
    }
}

#[test]
fn a_reader_selection_stays_under_the_module_limit() {
    for entry in READER_TARGETS {
        let picked = picked(&[&format!("{}x.rs", entry.prefix)]);
        assert!(picked.len() <= MAX_MODULES, "{}", entry.prefix);
    }
}

#[test]
fn a_reader_target_missing_from_the_manifest_is_not_selected() {
    let manifest = vec![
        "roundtrip_props".to_string(),
        "parquet_streaming_memory".to_string(),
    ];
    let picked = select(&paths(&["core/src/read/parquet.rs"]), &manifest, &[], &[]);

    assert_eq!(
        picked.targets,
        set(&["roundtrip_props", "parquet_streaming_memory"])
    );
}

#[test]
fn each_reader_selects_exactly_its_own_filters() {
    let cases: &[(&str, &[&str])] = &[
        ("core/src/read/parquet.rs", &["parquet_"]),
        ("core/src/read/excel/ods.rs", &["excel_", "xls", "ods_"]),
        ("core/src/read/avro.rs", &["avro_"]),
        ("core/src/read/sqlite.rs", &["sqlite_"]),
        ("core/src/read/arrow_ipc.rs", &["arrow_ipc"]),
        ("core/src/read/orc.rs", &["orc_", "orc::"]),
        ("core/src/read/jsonl.rs", &["json_", "jsonl_", "json::"]),
        (
            "core/src/read/csv.rs",
            &["csv_", "text_parallel_e2e_delimited::"],
        ),
        ("core/src/rich_content/pdf.rs", &["pdf_"]),
    ];
    for (path, filters) in cases {
        let picked = picked(&[path]);
        let mut expected = floor_modules();
        expected.extend(*filters);
        assert_eq!(picked.modules, set(&expected), "{path}");
    }
}
