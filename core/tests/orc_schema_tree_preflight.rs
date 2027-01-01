use crate::common::options::options_for;
use crate::orc_support_files::{orc_of, rewrite_footer};
use arrow::array::{ArrayRef, Int64Array, RecordBatch};
use iqleb_core::{convert, IqlebError, OutputFormat};
use orc_rust::proto::{self, r#type::Kind};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::Duration;

const LADDER_BOUND: Duration = Duration::from_secs(5);

fn with_types(dir: &Path, types: Vec<proto::Type>) -> PathBuf {
    with_footer(dir, |footer| footer.types = types)
}

fn with_footer(dir: &Path, edit: impl FnOnce(&mut proto::Footer)) -> PathBuf {
    let ids: ArrayRef = Arc::new(Int64Array::from_iter_values(0..8));
    let batch = RecordBatch::try_from_iter([("id", ids)]).expect("valid ORC test batch");
    let damaged = dir.join("damaged.orc");
    std::fs::write(&damaged, rewrite_footer(&orc_of(&batch), edit)).expect("write ORC fixture");
    damaged
}

fn node(kind: Kind, subtypes: &[u32], names: &[&str]) -> proto::Type {
    proto::Type {
        kind: Some(kind as i32),
        subtypes: subtypes.to_vec(),
        field_names: names.iter().map(|name| name.to_string()).collect(),
        ..Default::default()
    }
}

fn leaf() -> proto::Type {
    node(Kind::Long, &[], &[])
}

fn ladder(rungs: u32) -> Vec<proto::Type> {
    let mut types = vec![node(Kind::Struct, &[1, 2], &["a", "b"])];
    for rung in 0..rungs {
        let next = 3 + 2 * rung;
        types.push(node(Kind::Union, &[next, next + 1], &[]));
        types.push(node(Kind::Union, &[next, next + 1], &[]));
    }
    types.push(leaf());
    types.push(leaf());
    types
}

fn refusals_within_bound(path: PathBuf) -> [IqlebError; 2] {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let output = path.with_extension("csv");
        let options = options_for(OutputFormat::Csv);
        let converted = convert(&path, &output, &options, |_| {}).unwrap_err();
        let inspected = iqleb_core::inspect(&path, None).unwrap_err();
        let _ = sender.send([converted, inspected]);
    });
    receiver
        .recv_timeout(LADDER_BOUND)
        .expect("convert and inspect did not refuse the file within the bound")
}

fn assert_damaged(name: &str, error: &IqlebError) {
    assert_eq!(error.kind(), "invalid-data", "{name}: {error}");
    assert!(
        error
            .fields()
            .contains(&("detailTag", "orc-undecodable".to_string())),
        "{name}: {:?}",
        error.fields()
    );
    assert!(
        error
            .to_string()
            .ends_with("the ORC reader could not decode this file; it is probably damaged"),
        "{name}: {error}"
    );
}

fn assert_refused_as_damaged(name: &str, types: Vec<proto::Type>) {
    let dir = tempfile::tempdir().unwrap();
    let path = with_types(dir.path(), types);
    let output = dir.path().join("damaged.csv");
    let options = options_for(OutputFormat::Csv);
    assert_damaged(
        name,
        &convert(&path, &output, &options, |_| {}).unwrap_err(),
    );
    assert!(!output.exists(), "{name}");
    assert_damaged(name, &iqleb_core::inspect(&path, None).unwrap_err());
}

#[test]
fn a_ladder_of_shared_children_is_refused_within_a_few_seconds() {
    let dir = tempfile::tempdir().unwrap();
    let path = with_types(dir.path(), ladder(29));
    for error in refusals_within_bound(path) {
        assert_damaged("ladder", &error);
    }
}

#[test]
fn a_type_list_that_is_not_a_tree_of_valid_nodes_is_refused_as_damaged() {
    let root = || node(Kind::Struct, &[1], &["a"]);
    let list = |item| node(Kind::List, &[item], &[]);
    let children: Vec<u32> = (2..130).collect();
    let mut wide_union = vec![root(), node(Kind::Union, &children, &[])];
    wide_union.extend((0..128).map(|_| leaf()));
    for (name, types) in [
        (
            "a subtype past the list",
            vec![node(Kind::Struct, &[5], &["a"])],
        ),
        ("a type that refers to itself", vec![root(), list(1)]),
        (
            "a root that refers to itself",
            vec![node(Kind::Struct, &[0], &["a"])],
        ),
        (
            "a type that refers to an earlier entry",
            vec![node(Kind::Struct, &[2], &["a"]), leaf(), list(1)],
        ),
        ("a cycle", vec![root(), list(2), list(1)]),
        (
            "a child shared by two parents",
            vec![
                node(Kind::Struct, &[1, 2], &["a", "b"]),
                list(3),
                list(3),
                leaf(),
            ],
        ),
        (
            "a struct with fewer names than subtypes",
            vec![node(Kind::Struct, &[1, 2], &["a"]), leaf(), leaf()],
        ),
        (
            "a struct with more names than subtypes",
            vec![node(Kind::Struct, &[1], &["a", "b"]), leaf()],
        ),
        (
            "a list without a child",
            vec![root(), node(Kind::List, &[], &[])],
        ),
        (
            "a list with two children",
            vec![root(), node(Kind::List, &[2, 3], &[]), leaf(), leaf()],
        ),
        (
            "a map with one child",
            vec![root(), node(Kind::Map, &[2], &[]), leaf()],
        ),
        (
            "a map with three children",
            vec![
                root(),
                node(Kind::Map, &[2, 3, 4], &[]),
                leaf(),
                leaf(),
                leaf(),
            ],
        ),
        ("a union over 127 children", wide_union),
    ] {
        assert_refused_as_damaged(name, types);
    }
}

#[test]
fn a_chain_deeper_than_any_real_schema_keeps_its_depth_refusal() {
    let depth = 40u32;
    let mut types = vec![node(Kind::Struct, &[1], &["a"])];
    types.extend((1..depth).map(|index| node(Kind::List, &[index + 1], &[])));
    types.push(leaf());
    let dir = tempfile::tempdir().unwrap();
    let path = with_types(dir.path(), types);
    let output = dir.path().join("deep.csv");
    let options = options_for(OutputFormat::Csv);
    let converted = convert(&path, &output, &options, |_| {}).unwrap_err();
    let inspected = iqleb_core::inspect(&path, None).unwrap_err();
    assert_eq!(converted.kind(), "schema-too-deep", "{converted}");
    assert_eq!(inspected.kind(), "schema-too-deep", "{inspected}");
}

#[test]
fn a_valid_type_list_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    let path = with_types(dir.path(), vec![node(Kind::Struct, &[1], &["id"]), leaf()]);
    let output = dir.path().join("valid.csv");
    let options = options_for(OutputFormat::Csv);
    convert(&path, &output, &options, |_| {}).expect("a valid type list converts");
    assert!(std::fs::read_to_string(output)
        .unwrap()
        .starts_with("id\n0\n1\n"));
    assert!(iqleb_core::inspect(&path, None).is_ok());
}

#[test]
fn many_encryption_variants_over_a_wide_root_are_refused_within_a_few_seconds() {
    let columns = 60_000u32;
    let names: Vec<String> = (0..columns).map(|index| format!("c{index}")).collect();
    let mut types = vec![proto::Type {
        kind: Some(Kind::Struct as i32),
        subtypes: (1..=columns).collect(),
        field_names: names,
        ..Default::default()
    }];
    types.extend((0..columns).map(|_| leaf()));
    let dir = tempfile::tempdir().unwrap();
    let path = with_footer(dir.path(), |footer| {
        footer.types = types;
        footer.encryption = Some(proto::Encryption {
            variants: vec![proto::EncryptionVariant::default(); 80_000],
            ..Default::default()
        });
    });
    for error in refusals_within_bound(path) {
        assert_eq!(error.kind(), "document-refused", "{error}");
        assert!(error.to_string().contains("encrypts"), "{error}");
    }
}
