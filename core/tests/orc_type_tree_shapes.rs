use crate::orc_hardening_support::{assert_damaged, convert_to_text};
use crate::orc_support_files::uncompressed_orc;
use iqleb_core::OutputFormat;
use orc_rust::proto::r#type::Kind;
use orc_rust::proto::{Footer, Type};
use std::path::Path;

fn node(kind: Kind, subtypes: &[u32], field_names: &[&str]) -> Type {
    Type {
        kind: Some(kind as i32),
        subtypes: subtypes.to_vec(),
        field_names: field_names.iter().map(|name| name.to_string()).collect(),
        ..Default::default()
    }
}

fn leaf() -> Type {
    node(Kind::Int, &[], &[])
}

fn structure(subtypes: &[u32]) -> Type {
    let names = vec!["c"; subtypes.len()];
    node(Kind::Struct, subtypes, &names)
}

fn list(item: u32) -> Type {
    node(Kind::List, &[item], &[])
}

fn chain(depth: usize) -> Vec<Type> {
    let mut types: Vec<_> = (0..depth).map(|i| structure(&[i as u32 + 1])).collect();
    types.push(leaf());
    types
}

pub(crate) fn write_orc(path: &Path, types: Vec<Type>) {
    let footer = Footer {
        header_length: Some(3),
        content_length: Some(0),
        types,
        number_of_rows: Some(0),
        ..Default::default()
    };
    std::fs::write(path, uncompressed_orc(b"ORC".to_vec(), &footer, None)).unwrap();
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Caught {
    ByIqlebFooterCheck,
    OnlyByTheFork,
}

const LIBRARY_TEXT: [&str; 9] = [
    "External error",
    "Protobuf",
    "Out of spec",
    "Arrow error",
    "Invalid argument error",
    "panicked",
    "stack overflow",
    "refers",
    "more than once",
];

const CAUGHT_BY_IQLEB: [&str; 18] = [
    "empty type list",
    "root is an int",
    "root is a list",
    "struct names itself",
    "child names the root",
    "second struct names itself",
    "cycle through two structs",
    "list names the root",
    "map names an earlier entry",
    "union names the root",
    "struct child past the list",
    "struct child two past",
    "struct child u32 max",
    "list item past the list",
    "map value past the list",
    "union variant past the list",
    "chain one level past the limit",
    "chain ten thousand levels deep",
];

fn assert_refused(name: &str, caught: Caught, types: Vec<Type>) {
    let dir = tempfile::tempdir().unwrap();
    let orc = dir.path().join("shape.orc");
    write_orc(&orc, types);
    let converted = convert_to_text(&orc, OutputFormat::Csv).expect_err(name);
    let inspected = iqleb_core::inspect(&orc, None).expect_err(name);
    assert_eq!(converted.to_string(), inspected.to_string(), "{name}");
    let text = converted.to_string();
    for banned in LIBRARY_TEXT {
        assert!(!text.contains(banned), "{name}: {text}");
    }
    if caught == Caught::OnlyByTheFork {
        assert_damaged(&converted, name);
        assert_damaged(&inspected, name);
    }
}

pub(crate) fn shapes() -> Vec<(&'static str, Caught, Vec<Type>)> {
    let mut shapes: Vec<(&'static str, Vec<Type>)> = vec![
        ("empty type list", vec![]),
        ("root is an int", vec![leaf()]),
        ("root is a list", vec![list(1), leaf()]),
        ("struct names itself", vec![structure(&[0])]),
        (
            "child names the root",
            vec![structure(&[1]), structure(&[0])],
        ),
        (
            "second struct names itself",
            vec![structure(&[1]), structure(&[1])],
        ),
        (
            "cycle through two structs",
            vec![structure(&[1]), structure(&[2]), structure(&[1])],
        ),
        ("list names the root", vec![structure(&[1]), list(0)]),
        (
            "map names an earlier entry",
            vec![structure(&[1]), node(Kind::Map, &[2, 1], &[]), leaf()],
        ),
        (
            "union names the root",
            vec![structure(&[1]), node(Kind::Union, &[2, 0], &[]), leaf()],
        ),
        ("struct child past the list", vec![structure(&[1])]),
        ("struct child two past", vec![structure(&[2]), leaf()]),
        ("struct child u32 max", vec![structure(&[u32::MAX])]),
        ("list item past the list", vec![structure(&[1]), list(2)]),
        (
            "map value past the list",
            vec![structure(&[1]), node(Kind::Map, &[2, 9], &[]), leaf()],
        ),
        (
            "union variant past the list",
            vec![structure(&[1]), node(Kind::Union, &[2, 3], &[]), leaf()],
        ),
        (
            "one child under two names",
            vec![structure(&[1, 1]), leaf()],
        ),
        (
            "two lists share an item",
            vec![structure(&[1, 2]), list(3), list(3), leaf()],
        ),
        (
            "map key and value are one entry",
            vec![structure(&[1]), node(Kind::Map, &[2, 2], &[]), leaf()],
        ),
        (
            "union variants are one entry",
            vec![structure(&[1]), node(Kind::Union, &[2, 2], &[]), leaf()],
        ),
        ("chain one level past the limit", chain(129)),
        ("chain ten thousand levels deep", chain(10_000)),
    ];
    let rungs = 18u32;
    let mut ladder = vec![structure(&[1])];
    for rung in 1..=rungs {
        ladder.push(structure(&[rung + 1, rung + 1]));
    }
    ladder.push(leaf());
    shapes.push(("shared subtrees double per rung", ladder));
    let mut fewer_names = vec![structure(&[1, 2]), leaf(), leaf()];
    fewer_names[0].field_names.pop();
    shapes.push(("a field name fewer than children", fewer_names));
    let mut extra_name = vec![structure(&[1]), leaf()];
    extra_name[0].field_names.push("extra".to_string());
    shapes.push(("a field name more than children", extra_name));
    let mut nameless = vec![structure(&[1]), structure(&[2]), leaf()];
    nameless[1].field_names.clear();
    shapes.push(("a nested struct without names", nameless));
    shapes.push((
        "list without an item",
        vec![structure(&[1]), node(Kind::List, &[], &[])],
    ));
    shapes.push((
        "list with two items",
        vec![
            structure(&[1]),
            node(Kind::List, &[2, 3], &[]),
            leaf(),
            leaf(),
        ],
    ));
    shapes.push((
        "map with one subtype",
        vec![structure(&[1]), node(Kind::Map, &[2], &[]), leaf()],
    ));
    shapes.push((
        "map with three subtypes",
        vec![
            structure(&[1]),
            node(Kind::Map, &[2, 3, 4], &[]),
            leaf(),
            leaf(),
            leaf(),
        ],
    ));
    let variants: Vec<u32> = (2..130).collect();
    let mut wide_union = vec![structure(&[1]), node(Kind::Union, &variants, &[])];
    wide_union.extend((0..128).map(|_| leaf()));
    shapes.push(("union of 128 variants", wide_union));
    shapes
        .into_iter()
        .map(|(name, types)| {
            let caught = if CAUGHT_BY_IQLEB.contains(&name) {
                Caught::ByIqlebFooterCheck
            } else {
                Caught::OnlyByTheFork
            };
            (name, caught, types)
        })
        .collect()
}

#[test]
fn every_malformed_type_tree_is_refused_by_convert_and_inspect_in_our_words() {
    let all = shapes();
    assert_eq!(all.len(), 31);
    let fork_only = all
        .iter()
        .filter(|(_, caught, _)| *caught == Caught::OnlyByTheFork)
        .count();
    assert_eq!(fork_only, 13);
    for (name, caught, types) in all {
        assert_refused(name, caught, types);
    }
}
