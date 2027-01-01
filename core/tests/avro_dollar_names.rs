use super::avro_support::{append_avro_bytes, append_avro_long, write_raw_ocf};
use crate::common::options::options_for;
use iqleb_core::{IqlebError, OutputFormat};
use std::path::Path;

const DAMAGED: &str = "expected an Avro object container file: the schema is damaged or not valid";

fn strings(values: &[&str]) -> Vec<u8> {
    let mut payload = Vec::new();
    for value in values {
        append_avro_bytes(&mut payload, value.as_bytes());
    }
    payload
}

fn convert_csv(path: &Path) -> Result<String, IqlebError> {
    let output = path.with_extension("csv");
    let options = options_for(OutputFormat::Csv);
    iqleb_core::convert(path, &output, &options, |_| {})?;
    Ok(std::fs::read_to_string(output).unwrap())
}

fn csv_of(schema: &str, rows: u64, payload: &[u8]) -> Result<String, IqlebError> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("dollar.avro");
    write_raw_ocf(&path, schema, rows, payload);
    convert_csv(&path)
}

fn single_text_schema(namespace: &str, name: &str) -> String {
    format!(
        r#"{{"type":"record","name":"{name}","namespace":"{namespace}","fields":[{{"name":"text","type":"string"}}]}}"#
    )
}

#[test]
fn reflect_namespace_ending_in_a_dollar_converts() {
    let schema = single_text_schema("org.apache.avro.mapred.TestReflectJob$", "Text");
    let csv = csv_of(&schema, 2, &strings(&["hello", "world"])).unwrap();
    assert_eq!(csv, "text\nhello\nworld\n");
}

#[test]
fn dollar_in_a_record_name_and_in_a_dotted_full_name_converts() {
    for schema in [
        single_text_schema("org.example", "Outer$Inner"),
        r#"{"type":"record","name":"org.example.Outer$Inner","fields":[{"name":"text","type":"string"}]}"#.to_string(),
        single_text_schema("$", "T"),
    ] {
        let csv = csv_of(&schema, 1, &strings(&["x"])).unwrap();
        assert_eq!(csv, "text\nx\n", "{schema}");
    }
}

#[test]
fn field_names_are_untouched_by_the_name_rewrite() {
    let schema = r#"{"type":"record","name":"R$","fields":[{"name":"a_d","type":"string"},{"name":"b__c","type":"string"}]}"#;
    let csv = csv_of(schema, 1, &strings(&["x", "y"])).unwrap();
    assert_eq!(csv, "a_d,b__c\nx,y\n");
}

#[test]
fn named_references_normalise_identically_everywhere() {
    let schema = r#"{"type":"record","name":"R$","namespace":"a.b$","fields":[
        {"name":"first","type":{"type":"enum","name":"Kind$","symbols":["P","Q"]}},
        {"name":"second","type":"a.b$.Kind$"},
        {"name":"third","type":["null","Kind$"]},
        {"name":"fourth","type":{"type":"array","items":"Kind$"}},
        {"name":"fifth","type":{"type":"map","values":"a.b$.Kind$"}}
    ]}"#;
    let mut payload = Vec::new();
    for value in [0, 1, 1, 0, 1, 0, 0, 1] {
        append_avro_long(&mut payload, value);
    }
    append_avro_bytes(&mut payload, b"k");
    append_avro_long(&mut payload, 0);
    append_avro_long(&mut payload, 0);
    let csv = csv_of(schema, 1, &payload).unwrap();
    assert!(
        csv.starts_with("first,second,third,fourth,fifth\nP,Q,P,"),
        "{csv}"
    );
}

#[test]
fn fixed_logical_types_and_aliases_with_dollars_convert() {
    let schema = r#"{"type":"record","name":"R$","aliases":["Old$"],"fields":[
        {"name":"d","type":{"type":"int","logicalType":"date"}},
        {"name":"f","type":{"type":"fixed","name":"Pair$","size":2,"aliases":["Duo$"]}},
        {"name":"g","type":"Pair$"}
    ]}"#;
    let mut payload = Vec::new();
    append_avro_long(&mut payload, 19000);
    payload.extend(b"ab");
    payload.extend(b"cd");
    let csv = csv_of(schema, 1, &payload).unwrap();
    assert!(csv.starts_with("d,f,g\n2022-01-08,"), "{csv}");
}

#[test]
fn names_that_differ_only_by_dollar_or_by_the_escape_text_stay_distinct() {
    let schema = r#"{"type":"record","name":"R","fields":[
        {"name":"a","type":{"type":"enum","name":"A$","symbols":["X"]}},
        {"name":"b","type":{"type":"enum","name":"A_d","symbols":["Y"]}},
        {"name":"c","type":"A$"},
        {"name":"d","type":"A_d"},
        {"name":"e","type":{"type":"enum","name":"Z","symbols":["W"]}},
        {"name":"f","type":{"type":"enum","name":"Z$","symbols":["V"]}}
    ]}"#;
    let mut payload = Vec::new();
    for _ in 0..6 {
        append_avro_long(&mut payload, 0);
    }
    assert_eq!(
        csv_of(schema, 1, &payload).unwrap(),
        "a,b,c,d,e,f\nX,Y,X,Y,W,V\n"
    );
}

#[test]
fn a_name_declared_twice_is_refused_with_the_existing_sentence() {
    let schema = r#"{"type":"record","name":"R","fields":[
        {"name":"a","type":{"type":"enum","name":"A$","symbols":["X"]}},
        {"name":"b","type":{"type":"enum","name":"A$","symbols":["Y"]}}
    ]}"#;
    let error = csv_of(schema, 0, &[]).unwrap_err();
    assert!(error.to_string().ends_with(DAMAGED), "{error}");
}

#[test]
fn dollar_in_a_field_or_symbol_and_other_bad_characters_stay_refused() {
    let cases = [
        r#"{"type":"record","name":"R","fields":[{"name":"a$b","type":"string"}]}"#,
        r#"{"type":"record","name":"R$","fields":[{"name":"a$b","type":"string"}]}"#,
        r#"{"type":"record","name":"R$","fields":[{"name":"a","type":{"type":"enum","name":"E","symbols":["A$"]}}]}"#,
        r#"{"type":"record","name":"R-x$","fields":[{"name":"a","type":"string"}]}"#,
        r#"{"type":"record","name":"1R$","fields":[{"name":"a","type":"string"}]}"#,
        r#"{"type":"record","name":"R$","namespace":"a-b","fields":[{"name":"a","type":"string"}]}"#,
        r#"{"type":"record","name":"R$","fields":[{"name":"a","type":"Missing$"}]}"#,
        r#"{"type":"record","name":"R$"}"#,
    ];
    for schema in cases {
        let error = csv_of(schema, 0, &[]).unwrap_err();
        assert_eq!(error.kind(), "invalid-data", "{schema}: {error}");
        assert!(error.to_string().ends_with(DAMAGED), "{schema}: {error}");
    }
}

#[test]
fn a_recursive_schema_with_dollar_names_is_still_refused_as_recursive() {
    let schema =
        r#"{"type":"record","name":"Node$","fields":[{"name":"next","type":["null","Node$"]}]}"#;
    let error = csv_of(schema, 0, &[]).unwrap_err();
    assert!(error.to_string().contains("recursive"), "{error}");
    assert!(
        error
            .to_string()
            .contains("Avro schema 'Node_d' refers to itself"),
        "{error}"
    );
}

#[test]
fn a_rewritten_name_that_holds_an_underscore_shows_both_escapes() {
    let schema =
        r#"{"type":"record","name":"N_x$","fields":[{"name":"next","type":["null","N_x$"]}]}"#;
    let error = csv_of(schema, 0, &[]).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("Avro schema 'N__x_d' refers to itself"),
        "{error}"
    );
}

#[test]
fn a_schema_that_parses_today_is_not_rewritten() {
    let schema = r#"{"type":"record","name":"R_d","namespace":"a__b","doc":"cost in $","fields":[{"name":"a_d","type":"string","doc":"$"}]}"#;
    assert_eq!(csv_of(schema, 1, &strings(&["x"])).unwrap(), "a_d\nx\n");
}

#[test]
fn memory_guards_see_the_same_schema_for_a_dollar_name_as_for_its_plain_twin() {
    let dir = tempfile::tempdir().unwrap();
    let mut payload = Vec::new();
    append_avro_long(&mut payload, 1 << 40);
    let outcome = |name: &str| {
        let path = dir.path().join(format!("{}.avro", name.replace('$', "S")));
        let schema = format!(
            r#"{{"type":"record","name":"{name}","fields":[{{"name":"v","type":{{"type":"array","items":"null"}}}}]}}"#
        );
        write_raw_ocf(&path, &schema, 1, &payload);
        let error = convert_csv(&path).unwrap_err();
        (
            error.kind(),
            error.to_string().replace(path.to_str().unwrap(), "F"),
        )
    };
    let plain = outcome("Plain");
    assert_eq!(outcome("Plain$"), plain);
    assert!(
        plain.1.contains("items") || plain.1.contains("budget"),
        "{}",
        plain.1
    );
}

#[test]
fn a_type_object_that_names_or_nests_its_type_normalises_too() {
    let schema = r#"{"type":"record","name":"R$","fields":[
        {"name":"a","type":{"type":"enum","name":"K$","symbols":["P"]}},
        {"name":"b","type":{"type":"K$"}},
        {"name":"c","type":{"type":{"type":"enum","name":"L$","symbols":["Q"]}}},
        {"name":"d","type":{"type":["null","L$"]}}
    ]}"#;
    let mut payload = Vec::new();
    for value in [0, 0, 0, 1, 0] {
        append_avro_long(&mut payload, value);
    }
    assert_eq!(csv_of(schema, 1, &payload).unwrap(), "a,b,c,d\nP,P,Q,Q\n");
}

#[test]
fn a_schema_that_parses_keeps_its_names_in_messages() {
    let schema = r#"{"type":"record","name":"Node_x","doc":"$","fields":[{"name":"next","type":["null","Node_x"]}]}"#;
    let error = csv_of(schema, 0, &[]).unwrap_err();
    assert!(error.to_string().contains("'Node_x'"), "{error}");
}

#[test]
fn a_name_equal_to_the_rewrite_of_another_name_stays_a_separate_type() {
    let schema = r#"{"type":"record","name":"R","namespace":"x","fields":[
        {"name":"a","type":{"type":"enum","name":"A$","symbols":["P"]}},
        {"name":"b","type":{"type":"enum","name":"Ad","symbols":["Q"]}},
        {"name":"c","type":{"type":"enum","name":"a$b","symbols":["S"]}},
        {"name":"d","type":{"type":"enum","name":"adb","symbols":["T"]}},
        {"name":"i","type":{"type":"enum","name":"E","namespace":"n.B$","symbols":["U"]}},
        {"name":"j","type":{"type":"enum","name":"E","namespace":"n.Bd","symbols":["V"]}},
        {"name":"e","type":"x.A$"},
        {"name":"f","type":"x.Ad"},
        {"name":"g","type":"a$b"},
        {"name":"h","type":"adb"},
        {"name":"k","type":"n.B$.E"},
        {"name":"l","type":"n.Bd.E"},
        {"name":"m","type":{"type":"enum","name":"C$$","symbols":["W"]}},
        {"name":"n","type":{"type":"enum","name":"C_","symbols":["X"]}},
        {"name":"o","type":"C$$"},
        {"name":"p","type":"C_"}
    ]}"#;
    let payload = vec![0; 16];
    assert_eq!(
        csv_of(schema, 1, &payload).unwrap(),
        "a,b,c,d,i,j,e,f,g,h,k,l,m,n,o,p\nP,Q,S,T,U,V,P,Q,S,T,U,V,W,X,W,X\n"
    );
}
