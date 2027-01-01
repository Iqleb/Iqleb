use crate::common::options::options_for;
use crate::orc_support_files::{copy_to, fixture_path, orc_of};
use iqleb_core::{convert, OutputFormat};

fn refusal_of(name: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let orc = copy_to(dir.path(), &fixture_path("orc-damaged-columns", name));
    let options = options_for(OutputFormat::Csv);
    convert(&orc, &dir.path().join("out.csv"), &options, |_| {})
        .expect_err("the damaged column must be refused")
        .to_string()
}

#[test]
fn an_intact_file_with_both_columns_converts() {
    let dir = tempfile::tempdir().unwrap();
    let orc = copy_to(
        dir.path(),
        &fixture_path("orc-damaged-columns", "intact.orc"),
    );
    let options = options_for(OutputFormat::Csv);
    convert(&orc, &dir.path().join("out.csv"), &options, |_| {}).expect("intact file converts");
}

#[test]
fn a_damaged_column_is_refused_by_name() {
    for (name, column) in [
        ("damaged_one.orc", "event_time"),
        ("damaged_two.orc", "price"),
    ] {
        let refusal = refusal_of(name);
        assert!(refusal.contains("could not decode"), "{name}: {refusal}");
        assert!(refusal.contains(column), "{name}: {refusal}");
    }
}

#[test]
fn a_column_named_like_another_sentence_keeps_the_column_sentence() {
    use arrow::array::{ArrayRef, Int64Array, RecordBatch, StringArray};
    use std::sync::Arc;

    let name = "the ORC reader could not decode this file; it is probably damaged";
    let ids: ArrayRef = Arc::new(Int64Array::from_iter_values(0..500));
    let values: ArrayRef = Arc::new(StringArray::from_iter_values(
        (0..500).map(|k| format!("value-{}", k * 1_000_003)),
    ));
    let bytes = orc_of(&RecordBatch::try_from_iter([("id", ids), (name, values)]).unwrap());
    let dir = tempfile::tempdir().unwrap();
    let options = options_for(OutputFormat::Csv);
    let named = format!("column '{name}'");
    let found = (0..bytes.len()).any(|at| {
        let mut spoiled = bytes.clone();
        spoiled[at] = 0xff;
        let orc = dir.path().join("spoiled.orc");
        std::fs::write(&orc, spoiled).unwrap();
        convert(&orc, &dir.path().join("out.csv"), &options, |_| {})
            .is_err_and(|error| error.to_string().contains(&named))
    });
    assert!(found, "no single spoiled byte produced the column sentence");
}

mod struct_fields {
    use crate::common::{self, options::options_for};
    use crate::orc_support_files::uncompressed_orc;
    use iqleb_core::{ConvertOptions, Family, IqlebError, OutputFormat};
    use orc_rust::proto::{self, r#type::Kind, stream::Kind as StreamKind};
    use prost::Message;
    use std::path::Path;

    const ROWS: u8 = 3;
    const RUN_OFF_THE_END: [u8; 4] = [0xfd, 0x80, 0x80, 0x80];

    enum Node {
        Long(Vec<u8>),
        Timestamp(Vec<u8>, Vec<u8>),
        Text(Vec<u8>, Vec<u8>),
        Group(Option<Vec<u8>>, Vec<(&'static str, Node)>),
        Nullable(Vec<u8>, Box<Node>),
        List(Vec<u8>, Box<Node>),
        Map(Vec<u8>, Box<Node>, Box<Node>),
    }

    fn literals(values: &[u8]) -> Vec<u8> {
        std::iter::once(0u8.wrapping_sub(values.len() as u8))
            .chain(values.iter().copied())
            .collect()
    }

    fn intact() -> Vec<u8> {
        literals(&vec![0; usize::from(ROWS)])
    }

    fn long() -> Node {
        Node::Long(intact())
    }

    fn runs(count: usize, value: u8) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut left = count;
        while left >= 3 {
            let run = left.min(130);
            bytes.extend([(run - 3) as u8, 0, value]);
            left -= run;
        }
        bytes.extend(literals(&vec![value; left]));
        bytes
    }

    fn timestamp() -> Node {
        Node::Timestamp(intact(), intact())
    }

    fn damaged_timestamp() -> Node {
        Node::Timestamp(intact(), RUN_OFF_THE_END.to_vec())
    }

    fn group(fields: Vec<(&'static str, Node)>) -> Node {
        Node::Group(None, fields)
    }

    #[derive(Default)]
    struct Parts {
        types: Vec<proto::Type>,
        streams: Vec<proto::Stream>,
        data: Vec<u8>,
    }

    impl Parts {
        fn stream(&mut self, column: u32, kind: StreamKind, bytes: &[u8]) {
            self.streams.push(proto::Stream {
                kind: Some(kind as i32),
                column: Some(column),
                length: Some(bytes.len() as u64),
            });
            self.data.extend(bytes);
        }

        fn add(&mut self, node: &Node) -> u32 {
            if let Node::Nullable(present, inner) = node {
                let id = self.add(inner);
                self.stream(id, StreamKind::Present, present);
                return id;
            }
            let id = self.types.len() as u32;
            self.types.push(proto::Type::default());
            let (kind, subtypes, names) = match node {
                Node::Long(data) => {
                    self.stream(id, StreamKind::Data, data);
                    (Kind::Long, vec![], vec![])
                }
                Node::Timestamp(data, secondary) => {
                    self.stream(id, StreamKind::Data, data);
                    self.stream(id, StreamKind::Secondary, secondary);
                    (Kind::Timestamp, vec![], vec![])
                }
                Node::Text(data, lengths) => {
                    self.stream(id, StreamKind::Data, data);
                    self.stream(id, StreamKind::Length, lengths);
                    (Kind::String, vec![], vec![])
                }
                Node::Group(present, fields) => {
                    if let Some(present) = present {
                        self.stream(id, StreamKind::Present, present);
                    }
                    let subtypes = fields.iter().map(|(_, field)| self.add(field)).collect();
                    let names = fields.iter().map(|(name, _)| name.to_string()).collect();
                    (Kind::Struct, subtypes, names)
                }
                Node::List(lengths, item) => {
                    self.stream(id, StreamKind::Length, lengths);
                    (Kind::List, vec![self.add(item)], vec![])
                }
                Node::Map(lengths, key, value) => {
                    self.stream(id, StreamKind::Length, lengths);
                    let subtypes = vec![self.add(key), self.add(value)];
                    (Kind::Map, subtypes, vec![])
                }
                Node::Nullable(..) => unreachable!(),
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

    fn orc(fields: Vec<(&'static str, Node)>) -> Vec<u8> {
        orc_of(u64::from(ROWS), fields)
    }

    fn orc_of(rows: u64, fields: Vec<(&'static str, Node)>) -> Vec<u8> {
        orc_rooted(rows, group(fields))
    }

    fn orc_rooted(rows: u64, root: Node) -> Vec<u8> {
        orc_led(rows, root, Vec::new())
    }

    fn orc_led(rows: u64, root: Node, lead: Vec<proto::Stream>) -> Vec<u8> {
        let mut bytes = b"ORC".to_vec();
        let mut parts = Parts::default();
        parts.add(&root);
        let stripe_footer = proto::StripeFooter {
            streams: lead.into_iter().chain(parts.streams).collect(),
            columns: parts
                .types
                .iter()
                .map(|_| proto::ColumnEncoding {
                    kind: Some(proto::column_encoding::Kind::Direct as i32),
                    dictionary_size: None,
                    bloom_encoding: None,
                })
                .collect(),
            writer_timezone: Some("UTC".to_string()),
            ..Default::default()
        }
        .encode_to_vec();
        let stripe = proto::StripeInformation {
            offset: Some(bytes.len() as u64),
            index_length: Some(0),
            data_length: Some(parts.data.len() as u64),
            footer_length: Some(stripe_footer.len() as u64),
            number_of_rows: Some(rows),
            ..Default::default()
        };
        bytes.extend(parts.data);
        bytes.extend(stripe_footer);
        let footer = proto::Footer {
            header_length: Some(3),
            content_length: Some(bytes.len() as u64),
            number_of_rows: Some(rows),
            stripes: vec![stripe],
            types: parts.types,
            ..Default::default()
        };
        uncompressed_orc(bytes, &footer, Some(6))
    }

    fn assert_names(error: &IqlebError, column: &str) {
        let fields = error.fields();
        assert!(
            fields.contains(&("detailTag", "orc-column-undecodable".to_string())),
            "{error}"
        );
        assert!(fields.contains(&("column", column.to_string())), "{error}");
        assert!(
            error
                .to_string()
                .contains(&format!("could not decode column '{column}';")),
            "{error}"
        );
    }

    fn assert_every_command_names(path: &Path, column: &str) {
        for to in OutputFormat::ALL
            .into_iter()
            .filter(|to| to.family() == Family::Tabular && !to.is_geodata())
        {
            let options = options_for(to);
            let output = path.with_extension(format!("out.{}", to.extension()));
            let error = iqleb_core::convert(path, &output, &options, |_| {})
                .expect_err("the file is refused");
            assert_names(&error, column);
            assert!(!output.exists());
        }
        assert_names(&iqleb_core::inspect(path, None).unwrap_err(), column);
    }

    fn refuses(fields: Vec<(&'static str, Node)>, column: &str) {
        refuses_rows(u64::from(ROWS), fields, column);
    }

    fn refuses_rows(rows: u64, fields: Vec<(&'static str, Node)>, column: &str) {
        let dir = tempfile::tempdir().unwrap();
        let path = common::write_file(dir.path(), "struct.orc", orc_of(rows, fields));
        if let Ok(csv) = converted(&path) {
            panic!("converted instead of refusing:\n{csv}");
        }
        assert_every_command_names(&path, column);
    }

    fn converted(path: &Path) -> Result<String, IqlebError> {
        let output = path.with_extension("csv");
        let options = options_for(OutputFormat::Csv);
        iqleb_core::convert(path, &output, &options, |_| {})?;
        Ok(std::fs::read_to_string(output).unwrap())
    }

    #[test]
    fn an_intact_struct_with_a_timestamp_field_converts() {
        let dir = tempfile::tempdir().unwrap();
        let fields = vec![
            ("key", long()),
            ("person", group(vec![("id", long()), ("when", timestamp())])),
        ];
        let path = common::write_file(dir.path(), "intact.orc", orc(fields));
        common::convert_to(&path, OutputFormat::Csv);
    }

    #[test]
    fn damage_in_a_struct_field_is_named_by_its_path() {
        refuses(
            vec![
                ("key", long()),
                (
                    "person",
                    group(vec![("id", long()), ("when", damaged_timestamp())]),
                ),
            ],
            "person.when",
        );
    }

    #[test]
    fn damage_two_structs_deep_is_named_by_every_level() {
        let inner = group(vec![("id", long()), ("when", damaged_timestamp())]);
        let outer = group(vec![("x", long()), ("b", inner)]);
        refuses(vec![("a", outer)], "a.b.when");
    }

    #[test]
    fn the_first_damaged_field_in_file_order_is_named() {
        let person = group(vec![
            ("id", long()),
            ("first", damaged_timestamp()),
            ("second", damaged_timestamp()),
        ]);
        refuses(vec![("person", person)], "person.first");
    }

    #[test]
    fn null_rows_that_outnumber_the_fields_name_the_first_field() {
        let short = || literals(&[0, 0]);
        let person = Node::Group(
            Some(vec![0xff, 0xe0]),
            vec![
                ("id", Node::Long(short())),
                ("when", Node::Timestamp(intact(), short())),
            ],
        );
        refuses(vec![("key", long()), ("person", person)], "person.id");
    }

    #[test]
    fn a_damaged_field_named_like_an_iqleb_sentence_is_named_verbatim() {
        let field = "the ORC reader could not decode this file; it is probably damaged";
        let person = group(vec![("id", long()), (field, damaged_timestamp())]);
        refuses(vec![("person", person)], &format!("person.{field}"));
    }

    #[test]
    fn a_bad_string_after_a_field_damaged_in_a_later_batch_is_named_by_the_text_refusal() {
        let rows = 8_200;
        let mut secondary = runs(8_192, 0);
        secondary.extend(RUN_OFF_THE_END);
        let mut text = vec![0xff];
        text.extend(vec![b'a'; rows - 1]);
        let person = group(vec![
            ("when", Node::Timestamp(runs(rows, 0), secondary)),
            ("name", Node::Text(text, runs(rows, 1))),
        ]);
        let dir = tempfile::tempdir().unwrap();
        let path = common::write_file(
            dir.path(),
            "order.orc",
            orc_of(rows as u64, vec![("person", person)]),
        );
        for error in [
            iqleb_core::convert(
                &path,
                &path.with_extension("csv"),
                &ConvertOptions::default(),
                |_| {},
            )
            .expect_err("the file is refused"),
            iqleb_core::inspect(&path, None).unwrap_err(),
        ] {
            let fields = error.fields();
            assert!(
                fields.contains(&("detailTag", "column-text-not-utf8".to_string())),
                "{error}"
            );
            assert!(
                fields.contains(&("column", "person.name".to_string())),
                "{error}"
            );
        }
    }

    mod present_streams {
        use super::*;

        fn nullable(present: &[u8], data: Node) -> Node {
            Node::Nullable(present.to_vec(), Box::new(data))
        }

        fn longs(count: usize) -> Node {
            Node::Long(runs(count, 0))
        }

        fn keys(count: u8) -> Node {
            Node::Long(literals(&(0..count).map(|key| key * 2).collect::<Vec<_>>()))
        }

        fn bytes_of(count: usize, value: u8) -> Vec<u8> {
            let mut bytes = Vec::new();
            let mut left = count;
            while left >= 3 {
                let run = left.min(130);
                bytes.extend([(run - 3) as u8, value]);
                left -= run;
            }
            bytes.extend(literals(&vec![value; left]));
            bytes
        }

        fn converts(rows: u64, fields: Vec<(&'static str, Node)>) -> String {
            let dir = tempfile::tempdir().unwrap();
            let path = common::write_file(dir.path(), "valid.orc", orc_of(rows, fields));
            iqleb_core::inspect(&path, None).expect("inspect reads the file");
            converted(&path).expect("the file converts")
        }

        #[test]
        fn an_empty_present_stream_of_a_leaf_is_refused() {
            refuses(
                vec![
                    ("key", long()),
                    ("v", nullable(&[], Node::Long(literals(&[2, 4, 6])))),
                ],
                "v",
            );
        }

        #[test]
        fn a_present_run_that_runs_off_the_end_is_refused() {
            refuses(
                vec![
                    ("key", long()),
                    (
                        "v",
                        nullable(&[0xfe, 0xa0], Node::Long(literals(&[2, 4, 6]))),
                    ),
                ],
                "v",
            );
        }

        #[test]
        fn an_empty_present_stream_of_a_struct_is_refused() {
            let person = Node::Group(Some(vec![]), vec![("id", long())]);
            refuses(vec![("key", long()), ("person", person)], "person");
        }

        #[test]
        fn a_present_stream_that_ends_in_a_later_batch_is_refused() {
            let rows = 8_200;
            refuses_rows(
                rows as u64,
                vec![("v", nullable(&bytes_of(1_024, 0xff), longs(rows)))],
                "v",
            );
        }

        #[test]
        fn a_present_stream_that_covers_every_row_converts() {
            let rows = 8_200;
            let csv = converts(
                rows as u64,
                vec![("v", nullable(&bytes_of(1_025, 0xff), longs(rows)))],
            );
            assert_eq!(csv.lines().count(), rows + 1);
        }

        #[test]
        fn a_field_present_stream_shorter_than_the_present_struct_rows_is_refused() {
            let person = Node::Group(
                Some(bytes_of(2, 0xff)),
                vec![("id", nullable(&[0xff, 0xff], longs(16)))],
            );
            refuses_rows(16, vec![("person", person)], "person.id");
        }

        #[test]
        fn a_field_present_stream_that_covers_the_present_struct_rows_converts() {
            let person = Node::Group(
                Some(vec![0xfe, 0xff, 0x00]),
                vec![("id", nullable(&[0xff, 0xff], longs(8)))],
            );
            let csv = converts(16, vec![("person", person)]);
            assert_eq!(csv.lines().count(), 17);
        }

        #[test]
        fn an_item_present_stream_shorter_than_the_list_lengths_is_refused() {
            let tags = Node::List(
                literals(&[3, 3, 3]),
                Box::new(nullable(&[0xff, 0xff], longs(9))),
            );
            refuses(vec![("key", long()), ("tags", tags)], "tags");
        }

        #[test]
        fn an_item_present_stream_that_covers_the_list_lengths_converts() {
            let tags = Node::List(
                literals(&[3, 3, 2]),
                Box::new(nullable(&[0xff, 0xff], longs(8))),
            );
            converts(u64::from(ROWS), vec![("key", long()), ("tags", tags)]);
        }

        #[test]
        fn a_value_present_stream_shorter_than_the_map_lengths_is_refused() {
            let attrs = Node::Map(
                literals(&[3, 3, 3]),
                Box::new(keys(9)),
                Box::new(nullable(&[0xff, 0xff], longs(9))),
            );
            refuses(vec![("key", long()), ("attrs", attrs)], "attrs");
        }

        #[test]
        fn a_key_present_stream_shorter_than_the_map_lengths_is_refused() {
            let attrs = Node::Map(
                literals(&[3, 3, 3]),
                Box::new(nullable(&[0xff, 0xff], keys(9))),
                Box::new(longs(9)),
            );
            refuses(vec![("key", long()), ("attrs", attrs)], "attrs");
        }

        #[test]
        fn length_values_after_the_last_list_row_are_left_unread() {
            let tags = Node::List(
                literals(&[3, 3, 3, 3]),
                Box::new(nullable(&[0xff, 0xff], longs(9))),
            );
            refuses(vec![("key", long()), ("tags", tags)], "tags");
        }

        fn overflowing_offsets(
            root_present: Option<Vec<u8>>,
        ) -> (tempfile::TempDir, std::path::PathBuf) {
            let lead = proto::Stream {
                kind: Some(StreamKind::RowIndex as i32),
                column: Some(0),
                length: Some(u64::MAX),
            };
            let root = Node::Group(
                root_present,
                vec![
                    ("key", long()),
                    ("v", nullable(&[], Node::Long(literals(&[2, 4, 6])))),
                ],
            );
            let dir = tempfile::tempdir().unwrap();
            let bytes = orc_led(u64::from(ROWS), root, vec![lead]);
            let path = common::write_file(dir.path(), "led.orc", bytes);
            (dir, path)
        }

        #[test]
        fn stream_offsets_that_overflow_leave_present_streams_to_the_decoder() {
            let (_dir, path) = overflowing_offsets(None);
            assert_every_command_names(&path, "key");
        }

        #[test]
        fn a_root_present_stream_past_overflowing_offsets_is_left_to_the_decoder() {
            let (_dir, path) = overflowing_offsets(Some(vec![0xff, 0xff]));
            assert_every_command_names(&path, "key");
        }

        #[test]
        fn struct_items_under_overflowing_list_lengths_name_their_field() {
            let half = [[0x80; 9].as_slice(), &[0x01]].concat();
            let lengths = [&[0xfd], half.as_slice(), &half, &[1]].concat();
            let item = group(vec![("a", nullable(&[0xff, 0xff], longs(8)))]);
            let tags = Node::List(lengths, Box::new(item));
            let root = group(vec![("key", long()), ("s", group(vec![("tags", tags)]))]);
            let dir = tempfile::tempdir().unwrap();
            let path =
                common::write_file(dir.path(), "wide.orc", orc_rooted(u64::from(ROWS), root));
            assert_every_command_names(&path, "s.tags.a");
        }

        #[test]
        fn a_value_present_stream_that_covers_the_map_lengths_converts() {
            let attrs = Node::Map(
                literals(&[3, 3, 2]),
                Box::new(keys(8)),
                Box::new(nullable(&[0xff, 0xff], longs(8))),
            );
            converts(u64::from(ROWS), vec![("key", long()), ("attrs", attrs)]);
        }

        #[test]
        fn bytes_after_the_last_present_row_are_left_unread() {
            let csv = converts(
                u64::from(ROWS),
                vec![(
                    "v",
                    nullable(&[0xff, 0xa0, 0xfe], Node::Long(literals(&[2, 4]))),
                )],
            );
            assert_eq!(csv, "v\n1\n\"\"\n2\n");
        }

        #[test]
        fn an_empty_present_stream_of_the_root_struct_is_refused() {
            let dir = tempfile::tempdir().unwrap();
            let root = Node::Group(Some(vec![]), vec![("v", long())]);
            let path = common::write_file(dir.path(), "root.orc", orc_rooted(3, root));
            if let Ok(csv) = converted(&path) {
                panic!("converted instead of refusing:\n{csv}");
            }
            for error in [
                converted(&path).unwrap_err(),
                iqleb_core::inspect(&path, None).unwrap_err(),
            ] {
                assert!(
                    error.to_string().contains(
                        "the ORC reader could not decode this file; it is probably damaged"
                    ),
                    "{error}"
                );
            }
        }

        #[test]
        fn a_leaf_named_like_an_iqleb_sentence_is_named_verbatim() {
            let name = "the ORC reader could not decode this file; it is probably damaged";
            refuses(
                vec![(name, nullable(&[], Node::Long(literals(&[2, 4, 6]))))],
                name,
            );
        }
    }
}
