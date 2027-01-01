use iqleb_core::OutputFormat;

use super::support::{refusal, staged_bytes, text_of};

const POINT: &str =
    r#"{"geometry":{"coordinates":[1,2],"type":"Point"},"properties":{"n":7},"type":"Feature"}"#;

fn rows(json: &str) -> String {
    let staged = staged_bytes("in.json", json.as_bytes());
    text_of(&staged.input, OutputFormat::Jsonl, None)
}

#[test]
fn json_whose_type_is_below_the_top_level_is_read_as_json() {
    for (json, expected) in [
        (
            r#"{"rows":[{"type":"Feature","a":1},{"type":"Bug","a":2}]}"#,
            "{\"type\":\"Feature\",\"a\":1}\n{\"type\":\"Bug\",\"a\":2}\n",
        ),
        (
            r#"{"rows":[{"kind":{"type":"FeatureCollection"}}]}"#,
            "{\"kind\":{\"type\":\"FeatureCollection\"}}\n",
        ),
        (
            r#"{"note":"\"type\":\"Feature\"","rows":[{"n":1}]}"#,
            "{\"n\":1}\n",
        ),
        (
            r#"{"type":{"type":"Feature"},"rows":[{"n":1}]}"#,
            "{\"n\":1}\n",
        ),
        (
            r#"{"type":5,"kind":"Feature","rows":[{"n":1}]}"#,
            "{\"n\":1}\n",
        ),
        (
            r#"{"kind":"type","name":"Feature","rows":[{"n":1}]}"#,
            "{\"n\":1}\n",
        ),
        (
            r#"{"features":[{"type":"Feature","n":1}],"type":"list"}"#,
            "{\"type\":\"Feature\",\"n\":1}\n",
        ),
        (
            r#"{"features":[{"type":"Feature","n":1}]}"#,
            "{\"type\":\"Feature\",\"n\":1}\n",
        ),
    ] {
        assert_eq!(rows(json), expected, "{json}");
    }
}

#[test]
fn a_top_level_type_makes_geojson_wherever_it_stands() {
    let many = vec![POINT; 200].join(",");
    for json in [
        POINT.to_owned(),
        format!("\u{feff} \n{POINT}"),
        format!(r#"{{ "type" : "FeatureCollection", "features": [{POINT}]}}"#),
        format!(
            r#"{{"crs":null,"name":"a \"b\" }}","type":"FeatureCollection","features":[{POINT}]}}"#
        ),
        format!(r#"{{"features":[{many}],"name":"sorted","type":"FeatureCollection"}}"#),
    ] {
        let first = rows(&json);
        assert!(
            first.starts_with("{\"geometry\":\"POINT (1 2)\",\"n\":7}\n"),
            "{json:.80}: {first:.200}"
        );
    }
}

#[test]
fn a_second_top_level_type_makes_geojson_that_is_refused() {
    let twice = POINT.replacen('{', r#"{"type":null,"#, 1);
    let error = refusal("in.json", twice.as_bytes());
    assert!(
        error.contains("a GeoJSON file: duplicate key 'type'"),
        "{error}"
    );
}

#[test]
fn only_a_features_member_is_searched_past_the_first_four_kibibytes() {
    let long = "x".repeat(5_000);
    let after_text = format!(r#"{{"note":"{long}","type":"Feature","rows":[{{"n":1}}]}}"#);
    assert_eq!(rows(&after_text), "{\"n\":1}\n");
    let late = format!(
        r#"{{"features":[{{"geometry":null,"properties":{{"note":"{long}"}},"type":"Feature"}}],"type":"FeatureCollection"}}"#
    );
    assert_eq!(
        rows(&late),
        format!("{{\"geometry\":null,\"note\":\"{long}\"}}\n")
    );
}

#[test]
fn a_feature_after_the_end_of_the_first_value_does_not_count() {
    let two = format!(r#"{{"rows":[{{"n":1}}]}}{POINT}"#);
    let error = refusal("in.json", two.as_bytes());
    assert!(!error.contains("GeoJSON"), "{error}");
}
