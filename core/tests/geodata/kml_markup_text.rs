use iqleb_core::{NoteKind, OutputFormat};

use super::support::{convert_file, staged_bytes, text_of};

fn row(placemark: &str) -> serde_json::Value {
    let kml = format!(
        "<kml xmlns=\"http://www.opengis.net/kml/2.2\"><Document><Placemark>{placemark}<Point><coordinates>1,2</coordinates></Point></Placemark></Document></kml>"
    );
    let staged = staged_bytes("m.kml", kml.as_bytes());
    serde_json::from_str(&text_of(&staged.input, OutputFormat::Jsonl, None)).unwrap()
}

#[test]
fn a_description_with_tags_and_no_cdata_is_kept_as_written() {
    let html = r#"Some<br/>HTML <i>Interesting</i> &amp; <a href="http://x">link</a>"#;
    let row = row(&format!("<description>\r\n {html}\r\n</description>"));
    assert_eq!(row["description"], html);
}

#[test]
fn a_name_and_data_values_with_tags_are_kept_as_written() {
    let row = row(
        "<name>A <b>bold</b> name</name><ExtendedData><Data name=\"k\"><displayName>K</displayName><value><b>v</b></value></Data><SchemaData><SimpleData name=\"s\">x<sub>2</sub></SimpleData></SchemaData></ExtendedData>",
    );
    assert_eq!(row["name"], "A <b>bold</b> name");
    assert_eq!(row["k"], "<b>v</b>");
    assert_eq!(row["s"], "x<sub>2</sub>");
}

#[test]
fn an_end_tag_with_spaces_gives_none_of_itself_to_the_value() {
    let row = row("<description>a<br/></description \n >");
    assert_eq!(row["description"], "a<br/>");
}

#[test]
fn a_gpx_extension_named_like_a_kml_text_element_keeps_its_columns() {
    let staged = staged_bytes(
        "a.gpx",
        br#"<gpx><wpt lat="1" lon="2"><extensions><value><hr>80</hr></value></extensions></wpt></gpx>"#,
    );
    let row: serde_json::Value =
        serde_json::from_str(&text_of(&staged.input, OutputFormat::Jsonl, None)).unwrap();
    assert_eq!(row["hr"], "80");
}

#[test]
fn nested_text_elements_give_the_text_of_the_outer_one_once() {
    let html = "a<name>b<description>c<i/></description></name>";
    let row = row(&format!("<description>{html}</description>"));
    assert_eq!(row["description"], html);
    assert!(row.get("name").is_none(), "{row}");
}

#[test]
fn text_without_elements_still_has_its_references_resolved() {
    let row = row("<description>a &lt;b&gt; &amp;amp; <![CDATA[<i>c</i>]]></description>");
    assert_eq!(row["description"], "a <b> &amp; <i>c</i>");
}

#[test]
fn html_inside_a_description_is_not_counted_as_kml() {
    let staged = staged_bytes(
        "a.kml",
        b"<kml><Placemark><description><address>Street 1</address></description></Placemark></kml>",
    );
    let (_, report) = convert_file(&staged.input, OutputFormat::Jsonl).unwrap();
    assert!(report
        .note_details
        .iter()
        .all(|detail| detail.kind != NoteKind::GeodataDropped));
}
