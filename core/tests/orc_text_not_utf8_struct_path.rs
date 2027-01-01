use crate::common;
use crate::common::options::options_for;
use crate::orc_support_files::uncompressed_orc;
use crate::orc_text_not_utf8::{assert_every_command_refuses, assert_refused, spoiled};

use iqleb_core::OutputFormat;

use orc_rust::proto::{self, r#type::Kind, stream::Kind as StreamKind};
use prost::Message;

const MARKER: &str = "QQQQQQQQ";

enum Tree {
    Text(Vec<Option<String>>),
    Group(Option<Vec<bool>>, Vec<(&'static str, Tree)>),
    List(Vec<usize>, Box<Tree>),
}

#[derive(Default)]
struct Parts {
    types: Vec<proto::Type>,
    streams: Vec<proto::Stream>,
    data: Vec<u8>,
}

impl Parts {
    fn stream(&mut self, column: u32, kind: StreamKind, bytes: Vec<u8>) {
        self.streams.push(proto::Stream {
            kind: Some(kind as i32),
            column: Some(column),
            length: Some(bytes.len() as u64),
        });
        self.data.extend(bytes);
    }

    fn add(&mut self, tree: &Tree) -> u32 {
        let id = self.types.len() as u32;
        self.types.push(proto::Type::default());
        let (kind, subtypes, names) = match tree {
            Tree::Text(values) => {
                if values.iter().any(Option::is_none) {
                    let bits: Vec<bool> = values.iter().map(Option::is_some).collect();
                    self.stream(id, StreamKind::Present, present(&bits));
                }
                let held: Vec<&String> = values.iter().flatten().collect();
                let sizes: Vec<usize> = held.iter().map(|value| value.len()).collect();
                let text: Vec<u8> = held.iter().flat_map(|value| value.bytes()).collect();
                self.stream(id, StreamKind::Data, text);
                self.stream(id, StreamKind::Length, lengths(&sizes));
                (Kind::String, vec![], vec![])
            }
            Tree::Group(bits, fields) => {
                if let Some(bits) = bits {
                    self.stream(id, StreamKind::Present, present(bits));
                }
                let subtypes = fields.iter().map(|(_, field)| self.add(field)).collect();
                let names = fields.iter().map(|(name, _)| name.to_string()).collect();
                (Kind::Struct, subtypes, names)
            }
            Tree::List(sizes, item) => {
                self.stream(id, StreamKind::Length, lengths(sizes));
                (Kind::List, vec![self.add(item)], vec![])
            }
        };
        self.types[id as usize] = proto::Type {
            kind: Some(kind as i32),
            subtypes,
            field_names: names,
            ..Default::default()
        };
        id
    }
}

fn literal_runs(bytes: &[u8]) -> Vec<u8> {
    bytes
        .chunks(128)
        .flat_map(|run| std::iter::once((256 - run.len()) as u8).chain(run.iter().copied()))
        .collect()
}

fn lengths(sizes: &[usize]) -> Vec<u8> {
    assert!(sizes.iter().all(|&size| size < 128));
    literal_runs(&sizes.iter().map(|&size| size as u8).collect::<Vec<u8>>())
}

fn byte_runs(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut literal = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let same = bytes[at..]
            .iter()
            .take(130)
            .take_while(|&&byte| byte == bytes[at])
            .count();
        if same >= 3 {
            out.extend(literal_runs(&literal));
            literal.clear();
            out.extend([(same - 3) as u8, bytes[at]]);
            at += same;
        } else {
            literal.push(bytes[at]);
            at += 1;
        }
    }
    out.extend(literal_runs(&literal));
    out
}

fn present(bits: &[bool]) -> Vec<u8> {
    let packed: Vec<u8> = bits
        .chunks(8)
        .map(|byte| {
            byte.iter()
                .enumerate()
                .fold(0, |acc, (at, &bit)| acc | (u8::from(bit) << (7 - at)))
        })
        .collect();
    byte_runs(&packed)
}

type Fields = Vec<(&'static str, Tree)>;

fn orc(rows: usize, root_present: Option<Vec<bool>>, fields: Fields) -> Vec<u8> {
    orc_of_stripes(vec![(rows, root_present, fields)])
}

fn orc_of_stripes(stripes: Vec<(usize, Option<Vec<bool>>, Fields)>) -> Vec<u8> {
    let mut bytes = b"ORC".to_vec();
    let mut types = Vec::new();
    let mut infos = Vec::new();
    for (rows, root_present, fields) in stripes {
        let mut parts = Parts::default();
        parts.add(&Tree::Group(root_present, fields));
        let stripe_footer = proto::StripeFooter {
            streams: parts.streams,
            columns: parts
                .types
                .iter()
                .map(|_| proto::ColumnEncoding {
                    kind: Some(proto::column_encoding::Kind::Direct as i32),
                    dictionary_size: None,
                    bloom_encoding: None,
                })
                .collect(),
            ..Default::default()
        }
        .encode_to_vec();
        infos.push(proto::StripeInformation {
            offset: Some(bytes.len() as u64),
            index_length: Some(0),
            data_length: Some(parts.data.len() as u64),
            footer_length: Some(stripe_footer.len() as u64),
            number_of_rows: Some(rows as u64),
            ..Default::default()
        });
        bytes.extend(parts.data);
        bytes.extend(stripe_footer);
        types = parts.types;
    }
    let footer = proto::Footer {
        header_length: Some(3),
        content_length: Some(bytes.len() as u64),
        number_of_rows: Some(infos.iter().filter_map(|info| info.number_of_rows).sum()),
        stripes: infos,
        types,
        ..Default::default()
    };
    uncompressed_orc(bytes, &footer, Some(6))
}

fn text(count: usize, marked: Option<usize>) -> Tree {
    Tree::Text(
        (0..count)
            .map(|at| {
                Some(if marked == Some(at) {
                    MARKER.to_string()
                } else {
                    format!("v{at}")
                })
            })
            .collect(),
    )
}

fn group(fields: Fields) -> Tree {
    Tree::Group(None, fields)
}

fn refuses(name: &str, bytes: Vec<u8>, column: &str) {
    refuses_in(name, bytes, column, " (stripe 0)");
}

fn refuses_in(name: &str, bytes: Vec<u8>, column: &str, place: &str) {
    let dir = tempfile::tempdir().unwrap();
    let path = common::write_file(dir.path(), name, spoiled(bytes));
    assert_every_command_refuses(&path, column, place);
}

fn converts(name: &str, bytes: Vec<u8>) {
    let dir = tempfile::tempdir().unwrap();
    let path = common::write_file(dir.path(), name, bytes);
    common::convert_to(&path, OutputFormat::Csv);
}

#[test]
fn a_bad_string_in_a_struct_field_is_named_by_its_path() {
    let fields = || {
        vec![
            ("key", text(6, None)),
            (
                "person",
                group(vec![("first", text(6, None)), ("name", text(6, Some(3)))]),
            ),
        ]
    };
    converts("field.orc", orc(6, None, fields()));
    refuses("field.orc", orc(6, None, fields()), "person.name");
}

#[test]
fn the_first_bad_field_of_a_struct_in_file_order_is_named() {
    let person = group(vec![
        ("a", text(6, None)),
        ("b", text(6, Some(5))),
        ("c", text(6, Some(0))),
    ]);
    let mut bytes = orc(6, None, vec![("person", person)]);
    bytes = spoiled(bytes);
    refuses("order.orc", bytes, "person.b");
}

#[test]
fn a_bad_string_two_structs_deep_is_named_by_every_level() {
    let inner = group(vec![("y", text(6, None)), ("c", text(6, Some(2)))]);
    let outer = group(vec![("x", text(6, None)), ("b", inner)]);
    refuses("deep.orc", orc(6, None, vec![("a", outer)]), "a.b.c");
}

#[test]
fn a_bad_string_under_null_structs_is_named() {
    let name = Tree::Text(vec![
        Some("v0".to_string()),
        None,
        Some("v2".to_string()),
        Some(MARKER.to_string()),
    ]);
    let person = Tree::Group(
        Some(vec![true, false, true, true, false, true]),
        vec![("first", text(4, None)), ("name", name)],
    );
    refuses(
        "nulls.orc",
        orc(6, None, vec![("person", person)]),
        "person.name",
    );
}

#[test]
fn a_bad_string_under_two_levels_of_null_structs_is_named() {
    let inner = Tree::Group(
        Some(vec![true, true, false, true]),
        vec![("name", text(3, Some(2)))],
    );
    let outer = Tree::Group(
        Some(vec![true, false, true, true, false, true]),
        vec![("inner", inner)],
    );
    refuses(
        "two-levels.orc",
        orc(6, None, vec![("outer", outer)]),
        "outer.inner.name",
    );
}

fn assert_convert_names_person_name(bytes: Vec<u8>) {
    let dir = tempfile::tempdir().unwrap();
    let path = common::write_file(dir.path(), "batches.orc", spoiled(bytes));
    let options = options_for(OutputFormat::Csv);
    let error = iqleb_core::convert(&path, &path.with_extension("csv"), &options, |_| {})
        .expect_err("the file is refused");
    assert_refused(&error, &path, "person.name", " (stripe 0)");
}

fn convert_names_the_last_string_under_null_structs(rows: usize) {
    let bits: Vec<bool> = (0..rows).map(|at| at % 3 != 1).collect();
    let held = bits.iter().filter(|&&bit| bit).count();
    let person = Tree::Group(Some(bits), vec![("name", text(held, Some(held - 1)))]);
    assert_convert_names_person_name(orc(rows, None, vec![("person", person)]));
}

#[test]
fn a_bad_last_string_of_one_full_batch_under_null_structs_is_named_by_convert() {
    convert_names_the_last_string_under_null_structs(8_192);
}

#[test]
fn a_bad_string_alone_in_a_second_batch_under_null_structs_is_named_by_convert() {
    convert_names_the_last_string_under_null_structs(8_193);
}

#[test]
fn a_bad_string_in_a_later_batch_under_null_structs_is_named_by_convert() {
    convert_names_the_last_string_under_null_structs(20_000);
}

#[test]
fn a_bad_string_in_a_list_inside_a_struct_is_named_by_the_list_field() {
    let tags = Tree::List(vec![2, 0, 1], Box::new(text(3, Some(2))));
    let person = group(vec![("first", text(3, None)), ("tags", tags)]);
    refuses(
        "list.orc",
        orc(3, None, vec![("person", person)]),
        "person.tags",
    );
}

#[test]
fn a_bad_string_in_a_struct_inside_a_list_is_named_by_the_list_column() {
    let item = group(vec![("name", text(3, Some(1)))]);
    let items = Tree::List(vec![2, 0, 1], Box::new(item));
    refuses("items.orc", orc(3, None, vec![("items", items)]), "items");
}

#[test]
fn a_struct_field_named_like_the_library_sentence_is_named() {
    let person = group(vec![("Invalid UTF8", text(6, Some(4)))]);
    refuses(
        "quoted.orc",
        orc(6, None, vec![("person", person)]),
        "person.Invalid UTF8",
    );
}

#[test]
fn a_bad_last_string_of_a_struct_in_a_file_with_null_rows_is_named_by_its_path() {
    let root = Some(vec![true, false, true, true, true, true]);
    let person = group(vec![("name", text(5, Some(4)))]);
    refuses(
        "null-rows.orc",
        orc(6, root, vec![("person", person)]),
        "person.name",
    );
}

fn convert_names_the_last_string_in_a_file_with_null_rows(rows: usize) {
    let bits: Vec<bool> = (0..rows)
        .map(|at| at >= 24 && (at % 3 != 1 || at >= rows / 2))
        .collect();
    let held = bits.iter().filter(|&&bit| bit).count();
    let person = group(vec![("name", text(held, Some(held - 1)))]);
    assert_convert_names_person_name(orc(rows, Some(bits), vec![("person", person)]));
}

#[test]
fn a_bad_last_string_of_one_full_batch_in_a_file_with_null_rows_is_named_by_convert() {
    convert_names_the_last_string_in_a_file_with_null_rows(8_192);
}

#[test]
fn a_bad_string_alone_in_a_second_batch_in_a_file_with_null_rows_is_named_by_convert() {
    convert_names_the_last_string_in_a_file_with_null_rows(8_193);
}

#[test]
fn a_bad_string_in_a_later_batch_in_a_file_with_null_rows_is_named_by_convert() {
    convert_names_the_last_string_in_a_file_with_null_rows(20_000);
}

#[test]
fn a_file_with_null_rows_and_valid_struct_strings_converts() {
    let root = Some(vec![false, true, true, false, true, true]);
    let person = || group(vec![("name", text(4, None))]);
    converts(
        "null-rows-valid.orc",
        orc(6, root.clone(), vec![("person", person())]),
    );
}

#[test]
fn a_field_named_like_an_iqleb_sentence_in_a_file_with_null_rows_is_named() {
    let root = Some(vec![true, false, true, true, true, true]);
    let field = "holds a string that isn't valid UTF-8 (stripe 0)";
    let person = group(vec![("name", text(5, None)), (field, text(5, Some(4)))]);
    refuses(
        "null-rows-sentence.orc",
        orc(6, root, vec![("person", person)]),
        &format!("person.{field}"),
    );
}

fn two_stripes(second_rows: usize, second: Tree) -> Vec<u8> {
    let first = group(vec![("first", text(6, None)), ("name", text(6, None))]);
    orc_of_stripes(vec![
        (6, None, vec![("key", text(6, None)), ("person", first)]),
        (
            second_rows,
            None,
            vec![("key", text(second_rows, None)), ("person", second)],
        ),
    ])
}

#[test]
fn a_bad_string_in_a_struct_of_a_later_stripe_is_named_by_its_path() {
    let second = || group(vec![("first", text(4, None)), ("name", text(4, Some(1)))]);
    converts("stripes.orc", two_stripes(4, second()));
    refuses_in(
        "stripes.orc",
        two_stripes(4, second()),
        "person.name",
        " (stripe 1)",
    );
}

#[test]
fn a_bad_string_under_null_structs_of_a_later_stripe_is_named_by_its_path() {
    let second = Tree::Group(
        Some(vec![false, true, false, true, true]),
        vec![("first", text(3, None)), ("name", text(3, Some(2)))],
    );
    refuses_in(
        "stripes-nulls.orc",
        two_stripes(5, second),
        "person.name",
        " (stripe 1)",
    );
}

#[test]
fn a_bad_last_string_of_a_struct_in_a_later_stripe_with_null_rows_is_named_by_its_path() {
    let first = group(vec![("name", text(6, None))]);
    let second = group(vec![("name", text(3, Some(2)))]);
    let bytes = orc_of_stripes(vec![
        (6, None, vec![("person", first)]),
        (
            5,
            Some(vec![true, false, true, false, true]),
            vec![("person", second)],
        ),
    ]);
    refuses_in("stripes-root.orc", bytes, "person.name", " (stripe 1)");
}

#[test]
fn a_bad_last_string_in_a_list_inside_a_struct_in_a_file_with_null_rows_is_named_by_the_list_field()
{
    let tags = Tree::List(vec![2, 0, 1, 1], Box::new(text(4, Some(3))));
    let person = group(vec![("first", text(4, None)), ("tags", tags)]);
    refuses(
        "null-rows-list.orc",
        orc(
            5,
            Some(vec![true, false, true, true, true]),
            vec![("person", person)],
        ),
        "person.tags",
    );
}

#[test]
fn a_bad_string_past_the_end_of_a_short_root_stream_is_refused_as_damaged() {
    let rows = 20_000;
    let bits: Vec<bool> = (0..8_192).map(|at| at % 3 != 1).collect();
    let held = bits.iter().filter(|&&bit| bit).count();
    let person = group(vec![
        ("first", text(rows, Some(held + 100))),
        ("name", text(held, Some(held - 1))),
    ]);
    let dir = tempfile::tempdir().unwrap();
    let bytes = spoiled(spoiled(orc(rows, Some(bits), vec![("person", person)])));
    let path = common::write_file(dir.path(), "short-root.orc", bytes);
    let options = options_for(OutputFormat::Csv);
    for error in [
        iqleb_core::convert(&path, &path.with_extension("csv"), &options, |_| {})
            .expect_err("the file is refused"),
        iqleb_core::inspect(&path, None).unwrap_err(),
    ] {
        assert!(
            error
                .to_string()
                .ends_with("the ORC reader could not decode this file; it is probably damaged"),
            "{error}"
        );
    }
}
