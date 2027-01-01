use iqleb_core::OutputFormat;

use super::support::{refusal, staged_bytes, text_of};

fn feature(members: &str) -> String {
    format!("{{\"type\":\"Feature\",\"geometry\":null,{members}}}")
}

#[test]
fn a_repeated_key_is_refused_with_its_name_and_place() {
    for (members, expected) in [
        (
            r#""properties":{"a":1,"b":2,"a":3}"#,
            "duplicate key 'a' in an object at line 1, col 66",
        ),
        (
            r#""properties":{"n":{"deep":1,"deep":1}}"#,
            "duplicate key 'deep' in an object at line 1, col 71",
        ),
        (
            r#""properties":{"a":1},"properties":{"b":2}"#,
            "duplicate key 'properties' in an object at line 1, col 76",
        ),
        (
            r#""properties":{"a":1e400,"b":2,"b":3}"#,
            "duplicate key 'b' in an object at line 1, col 70",
        ),
    ] {
        for name in ["a.geojson", "a.json"] {
            let message = refusal(name, feature(members).as_bytes());
            assert!(message.contains(expected), "{name}: {message}");
        }
    }
}

#[test]
fn a_key_repeated_among_many_is_found_on_its_line() {
    let keys: String = (0..40).map(|i| format!("\"k{i}\":{i},\n")).collect();
    let members = format!("\"properties\":{{{keys}\"k7\":0}}");
    let message = refusal("a.geojson", feature(&members).as_bytes());
    assert!(
        message.contains("duplicate key 'k7' in an object at line 41, col 7"),
        "{message}"
    );
}

#[test]
fn the_same_key_in_different_objects_is_no_duplicate() {
    let text = feature(r#""properties":{"type":"x","n":{"type":"y"}}"#);
    let staged = staged_bytes("a.geojson", text.as_bytes());
    assert_eq!(
        text_of(&staged.input, OutputFormat::Csv, None),
        "geometry,type,n\n,x,\"{\"\"type\"\":\"\"y\"\"}\"\n"
    );
}
