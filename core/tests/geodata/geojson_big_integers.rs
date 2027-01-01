use iqleb_core::OutputFormat;

use super::support::{refusal, staged_bytes, text_of};

const HUGE: &str = "123456789012345678901234567890";
const BELOW_I64: &str = "-9223372036854775809";

fn jsonl(name: &str, json: &str) -> String {
    let staged = staged_bytes(name, json.as_bytes());
    text_of(&staged.input, OutputFormat::Jsonl, None)
}

fn feature(members: &str) -> String {
    format!(r#"{{"type":"Feature","geometry":null,{members}}}"#)
}

#[test]
fn a_whole_number_beyond_64_bits_keeps_its_digits_as_text() {
    let past_float_range = "9".repeat(400);
    for number in [
        HUGE,
        BELOW_I64,
        "18446744073709551616",
        past_float_range.as_str(),
    ] {
        assert_eq!(
            jsonl(
                "a.geojson",
                &feature(&format!(r#""id":{number},"properties":{{"v":{number}}}"#))
            ),
            format!("{{\"geometry\":null,\"id\":\"{number}\",\"v\":\"{number}\"}}\n")
        );
    }
}

#[test]
fn a_whole_number_beyond_64_bits_reads_the_same_as_in_plain_json() {
    for number in [HUGE, BELOW_I64] {
        let geojson = jsonl(
            "a.geojson",
            &feature(&format!(r#""properties":{{"v":{number}}}"#)),
        );
        let json = jsonl(
            "rows.json",
            &format!(r#"[{{"geometry":null,"v":{number}}}]"#),
        );
        assert_eq!(geojson, json);
    }
}

#[test]
fn a_nested_whole_number_beyond_64_bits_keeps_its_digits() {
    let staged = staged_bytes(
        "a.geojson",
        feature(&format!(
            r#""properties":{{"o":{{"n":{HUGE},"m":[{BELOW_I64},1]}},"l":["12",{HUGE}]}}"#
        ))
        .as_bytes(),
    );
    assert_eq!(
        text_of(&staged.input, OutputFormat::Tsv, None).replace("\"\"", "'"),
        format!("geometry\to\tl\n\t\"{{'n':{HUGE},'m':[{BELOW_I64},1]}}\"\t\"['12',{HUGE}]\"\n")
    );
}

#[test]
fn a_column_that_mixes_a_huge_whole_number_with_others_is_text() {
    let json = format!(
        r#"{{"type":"FeatureCollection","features":[{},{},{}]}}"#,
        feature(r#""properties":{"s":"7 \" 8","v":5}"#),
        feature(&format!(r#""properties":{{"v":{HUGE}}}"#)),
        feature(r#""properties":{"v":2.5}"#),
    );
    let staged = staged_bytes("a.geojson", json.as_bytes());
    assert_eq!(
        text_of(&staged.input, OutputFormat::Csv, None),
        format!("geometry,s,v\n,\"7 \"\" 8\",5\n,,{HUGE}\n,,2.5\n")
    );
}

#[test]
fn other_numbers_keep_their_types() {
    assert_eq!(
        jsonl(
            "a.geojson",
            &feature(r#""properties":{"i":-9223372036854775808,"f":2.5,"e":1e20,"z":-0}"#)
        ),
        "{\"geometry\":null,\"i\":-9223372036854775808,\"f\":2.5,\"e\":1e+20,\"z\":-0.0}\n"
    );
}

#[test]
fn a_number_no_float_can_hold_stays_as_text() {
    assert_eq!(
        jsonl(
            "a.geojson",
            &feature(r#""properties":{"big":-1.5e400,"small":1e-400}"#)
        ),
        "{\"geometry\":null,\"big\":\"-1.5e400\",\"small\":\"1e-400\"}\n"
    );
}

#[test]
fn a_coordinate_beyond_the_float_range_is_refused_as_a_coordinate() {
    assert!(
        refusal("a.geojson", br#"{"type":"Point","coordinates":[1e400,2]}"#)
            .contains("a position holds a value that is not a finite number")
    );
}
