//! Bridge test: the committed sample corpus must stay valid engine input.

use iqleb_core::{Inspection, OutputFormat};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::common;
use common::{convert_to, inspect};

fn corpus_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/test_datasets/sample")
}

fn expected_shapes() -> HashMap<String, (u64, usize)> {
    let manifest = corpus_root().join("manifest.json");
    let text = fs::read_to_string(&manifest)
        .unwrap_or_else(|e| panic!("read {}: {e}", manifest.display()));
    let payload: Value = serde_json::from_str(&text).expect("manifest.json must be valid JSON");
    let entries = payload
        .get("entries")
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("manifest.json must have an entries array"));
    assert!(
        !entries.is_empty(),
        "manifest must describe at least one file"
    );

    let mut shapes = HashMap::new();
    for entry in entries {
        let path = entry
            .get("path")
            .and_then(Value::as_str)
            .unwrap_or_else(|| panic!("entry without a path: {entry}"))
            .to_string();
        let rows = entry
            .get("rows")
            .and_then(Value::as_u64)
            .unwrap_or_else(|| panic!("entry without rows: {entry}"));
        let columns = entry
            .get("columns")
            .and_then(Value::as_u64)
            .unwrap_or_else(|| panic!("entry without columns: {entry}"))
            as usize;
        shapes.insert(path, (rows, columns));
    }
    shapes
}

fn names_of(info: &Inspection) -> Vec<String> {
    info.columns
        .iter()
        .map(|column| column.name.clone())
        .collect()
}

#[test]
fn every_manifest_entry_names_a_real_file() {
    let root = corpus_root();
    let shapes = expected_shapes();
    for relative in shapes.keys() {
        let file = root.join(relative);
        assert!(
            file.is_file(),
            "manifest advertises {} but the checkout does not contain it",
            file.display()
        );
    }
}

#[test]
fn every_corpus_file_converts_to_two_other_formats() {
    let dir = tempfile::tempdir().unwrap();
    let shapes = expected_shapes();

    for (relative, &(rows, columns)) in &shapes {
        let source = corpus_root().join(relative);
        let work = dir.path().join(relative);
        fs::create_dir_all(work.parent().unwrap()).unwrap();
        fs::copy(&source, &work).unwrap_or_else(|e| panic!("copy {}: {e}", source.display()));

        let source_info = inspect(&work);
        let source_names = names_of(&source_info);
        assert_eq!(
            source_info.row_count,
            Some(rows),
            "{relative}: the committed file itself disagrees with its manifest"
        );

        let extension = work.extension().and_then(|e| e.to_str());
        let targets = match extension {
            Some("parquet") => vec![OutputFormat::Csv, OutputFormat::Jsonl],
            Some("jsonl") => vec![OutputFormat::Parquet, OutputFormat::Csv],
            _ => vec![OutputFormat::Parquet, OutputFormat::Jsonl],
        };
        assert_eq!(
            targets.len(),
            2,
            "{relative}: expected two conversion targets"
        );

        for target in targets {
            let output = convert_to(&work, target);
            let info = inspect(&output);
            assert_eq!(
                info.row_count,
                Some(rows),
                "{relative} -> {:?}: row count changed through conversion",
                target
            );
            assert_eq!(
                info.columns.len(),
                columns,
                "{relative} -> {:?}: column count changed through conversion",
                target
            );
            assert_eq!(
                names_of(&info),
                source_names,
                "{relative} -> {:?}: column names changed through conversion",
                target
            );
        }
    }
}
