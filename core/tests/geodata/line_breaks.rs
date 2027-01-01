use iqleb_core::OutputFormat;

use super::support::{convert_file, staged_bytes, text_of};

fn round_trip(to: OutputFormat, properties: &str) -> (String, String) {
    let json = format!(
        r#"{{"type":"Feature","properties":{{{properties}}},"geometry":{{"type":"Point","coordinates":[1,2]}}}}"#
    );
    let staged = staged_bytes("b.geojson", json.as_bytes());
    let (output, _) = convert_file(&staged.input, to).unwrap();
    let text = std::fs::read_to_string(&output).unwrap();
    (text, text_of(&output, OutputFormat::Jsonl, None))
}

#[test]
fn a_gpx_link_keeps_its_line_breaks_and_tabs() {
    let link = r#""link":"http://a\n\t\r\n/b""#;
    let (gpx, back) = round_trip(OutputFormat::Gpx, link);
    assert!(
        gpx.contains(r#"<link href="http://a&#10;&#9;&#13;&#10;/b">"#),
        "{gpx}"
    );
    assert!(back.contains(link), "{back}");
}

#[test]
fn a_kml_property_name_keeps_its_line_breaks_and_tabs() {
    let property = r#""a\nb\tc\r\nd":"x""#;
    let (kml, back) = round_trip(OutputFormat::Kml, property);
    assert!(
        kml.contains(r#"<Data name="a&#10;b&#9;c&#13;&#10;d">"#),
        "{kml}"
    );
    assert!(back.contains(property), "{back}");
}

#[test]
fn an_element_text_keeps_its_carriage_returns() {
    for to in [OutputFormat::Gpx, OutputFormat::Kml] {
        let properties = r#""name":"a\rb","s":"x\r\ny\n\tz""#;
        let (xml, back) = round_trip(to, properties);
        assert!(xml.contains("<name>a&#13;b</name>"), "{xml}");
        assert!(xml.contains(">x&#13;\ny\n\tz</"), "{xml}");
        assert!(back.contains(properties), "{back}");
    }
}
