use super::super::map::{Read, TestMap, Trace};

fn map() -> TestMap {
    TestMap {
        commit: "abc".to_string(),
        functions: vec![
            ("a.rs".to_string(), "|fn a".to_string()),
            ("b.rs".to_string(), " impl B/|fn b".to_string()),
        ],
        traces: vec![Trace {
            binary: "p t".to_string(),
            test: "m::one".to_string(),
            complete: true,
            reads: [
                Read::File("f/x".to_string()),
                Read::Listing("f".to_string()),
                Read::Missing("g".to_string()),
            ]
            .into(),
            functions: [0, 1].into(),
        }],
    }
}

#[test]
fn a_map_reads_back_as_it_was_written() {
    assert_eq!(TestMap::decode(&map().encode()), Ok(map()));
    let empty = TestMap {
        commit: "abc".to_string(),
        functions: Vec::new(),
        traces: Vec::new(),
    };
    assert_eq!(TestMap::decode(&empty.encode()), Ok(empty));
}

#[test]
fn a_damaged_or_foreign_map_is_refused() {
    let text = map().encode();
    let cut = text.find("p t").unwrap();
    for damaged in [
        "",
        "other 1\tabc\t2\n",
        &text.replace("map 1", "map 2"),
        &text.replace("abc\t2", "abc\t9"),
        &text.replace("0 1\n", "0 2\n"),
        &text.replace("ff/x", "zf/x"),
        &text[..cut + 6],
    ] {
        assert!(TestMap::decode(damaged).is_err(), "{damaged}");
    }
}
