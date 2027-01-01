use super::support::{kmz, refusal};

#[test]
fn a_projected_geojson_refuses_naming_the_coordinate_system() {
    let message = refusal(
        "projected.geojson",
        br#"{"type":"FeatureCollection","crs":{"type":"name","properties":{"name":"urn:ogc:def:crs:EPSG::3857"}},"features":[]}"#,
    );
    assert!(message.contains("urn:ogc:def:crs:EPSG::3857"), "{message}");
    assert!(message.contains("never reprojects"), "{message}");
}

#[test]
fn a_legacy_epsg_4326_name_refuses_because_its_axis_order_is_ambiguous() {
    let message = refusal(
        "epsg.geojson",
        br#"{"type":"Point","coordinates":[1,2],"crs":{"type":"name","properties":{"name":"EPSG:4326"}}}"#,
    );
    assert!(message.contains("EPSG:4326"), "{message}");
}

#[test]
fn a_coordinate_system_named_below_the_top_level_is_refused_too() {
    let crs = r#""crs":{"type":"name","properties":{"name":"EPSG:3857"}}"#;
    let point = r#"{"type":"Point","coordinates":[1,2]}"#;
    let projected = format!(r#"{{"type":"Point",{crs},"coordinates":[1,2]}}"#);
    let collection = format!(r#"{{"type":"GeometryCollection","geometries":[{projected}]}}"#);
    for feature in [
        format!(r#"{{"type":"Feature",{crs},"properties":{{}},"geometry":{point}}}"#),
        format!(r#"{{"type":"Feature","properties":{{}},"geometry":{projected}}}"#),
        format!(r#"{{"type":"Feature","properties":{{}},"geometry":{collection}}}"#),
    ] {
        let file = format!(
            r#"{{"type":"FeatureCollection","features":[{{"type":"Feature","properties":{{}},"geometry":{point}}},{feature}]}}"#
        );
        for text in [&file, &feature] {
            let message = refusal("nested.geojson", text.as_bytes());
            assert!(message.contains("EPSG:3857"), "{text}: {message}");
        }
    }
    assert!(refusal("member.geojson", collection.as_bytes()).contains("EPSG:3857"));
}

#[test]
fn malformed_geojson_is_refused() {
    assert!(refusal("bad.geojson", b"{\"type\":").contains("damaged"));
    assert!(refusal("array.geojson", b"[1,2]").contains("not a GeoJSON object"));
    assert!(refusal("typeless.geojson", b"{}").contains("no 'type'"));
    assert!(
        refusal("wrong.geojson", br#"{"type":"Banana","coordinates":[1,2]}"#).contains("Banana")
    );
}

#[test]
fn a_position_with_too_few_or_too_many_elements_is_refused() {
    assert!(
        refusal("one.geojson", br#"{"type":"Point","coordinates":[1]}"#).contains("1 elements")
    );
    assert!(refusal(
        "five.geojson",
        br#"{"type":"Point","coordinates":[1,2,3,4,5]}"#
    )
    .contains("5 elements"));
    assert!(refusal(
        "text.geojson",
        br#"{"type":"Point","coordinates":["a","b"]}"#
    )
    .contains("not a finite number"));
}

#[test]
fn deeply_nested_json_is_refused_within_the_depth_limit() {
    let text = format!("{}{}", "[".repeat(300), "]".repeat(300));
    assert!(refusal("deep.geojson", text.as_bytes()).contains("nested more than 128 levels"));
}

#[test]
fn geometry_collections_nested_past_the_limit_are_refused() {
    let mut text = String::from(r#"{"type":"Point","coordinates":[1,2]}"#);
    for _ in 0..40 {
        text = format!(r#"{{"type":"GeometryCollection","geometries":[{text}]}}"#);
    }
    assert!(refusal("nest.geojson", text.as_bytes()).contains("nested deeper than 16"));
}

#[test]
fn a_property_named_geometry_is_refused_by_name() {
    let message = refusal(
        "clash.geojson",
        br#"{"type":"Feature","geometry":null,"properties":{"geometry":"x"}}"#,
    );
    assert!(message.contains("'geometry'"), "{message}");
}

#[test]
fn an_entity_declaration_is_refused_and_nothing_is_read() {
    let message = refusal(
        "xxe.kml",
        br#"<?xml version="1.0"?><!DOCTYPE kml [<!ENTITY x SYSTEM "file:///etc/passwd">]><kml><Placemark><name>&x;</name></Placemark></kml>"#,
    );
    assert!(
        message.contains("entity declarations and external entities are refused"),
        "{message}"
    );
}

#[test]
fn an_undeclared_entity_reference_is_refused() {
    let message = refusal(
        "ref.kml",
        b"<kml><Placemark><name>&nope;</name></Placemark></kml>",
    );
    assert!(message.contains("&nope;"), "{message}");
}

#[test]
fn only_utf8_xml_is_read() {
    assert!(refusal(
        "latin.kml",
        br#"<?xml version="1.0" encoding="ISO-8859-1"?><kml/>"#
    )
    .contains("iso-8859-1"));
    assert!(refusal("wide.gpx", &[0xFF, 0xFE, b'<', 0]).contains("UTF-16"));
}

#[test]
fn a_gpx_point_without_or_outside_its_coordinates_is_refused() {
    assert!(refusal("nolat.gpx", br#"<gpx><wpt lon="1"/></gpx>"#).contains("no lat"));
    let message = refusal("far.gpx", br#"<gpx><wpt lat="91" lon="1"/></gpx>"#);
    assert!(message.contains("lat '91'"), "{message}");
}

#[test]
fn a_file_of_the_wrong_kind_is_refused_by_its_root_element() {
    assert!(refusal("not.gpx", b"<kml/>").contains("not <gpx>"));
    assert!(refusal("not.kml", b"<gpx/>").contains("not <kml>"));
}

#[test]
fn a_malformed_coordinate_tuple_is_refused() {
    let message = refusal(
        "tuple.kml",
        b"<kml><Placemark><Point><coordinates>1,2,3,4</coordinates></Point></Placemark></kml>",
    );
    assert!(message.contains("1,2,3,4"), "{message}");
    assert!(refusal(
        "nan.kml",
        b"<kml><Placemark><Point><coordinates>a,b</coordinates></Point></Placemark></kml>"
    )
    .contains("not a finite number"));
}

#[test]
fn xml_nested_past_the_limit_is_refused() {
    let text = format!("{}{}", "<a>".repeat(200), "</a>".repeat(200));
    assert!(refusal("deep.kml", text.as_bytes()).contains("nested deeper than 128"));
}

#[test]
fn an_unclosed_document_is_refused() {
    assert!(refusal("cut.gpx", b"<gpx><wpt lat=\"1\" lon=\"2\">")
        .contains("before every element is closed"));
}

#[test]
fn an_archive_without_a_kml_entry_is_refused() {
    let bytes = kmz(&[("notes.txt", "hello")]);
    assert!(refusal("none.kmz", &bytes).contains("no .kml file"));
}

#[test]
fn a_kmz_that_is_not_a_zip_is_refused() {
    assert!(refusal("fake.kmz", b"not a zip at all").contains("not a readable ZIP"));
}

#[test]
fn an_oversized_attribute_value_is_refused() {
    let big = "x".repeat(17 * 1024 * 1024);
    let text = format!(r#"{{"type":"Feature","geometry":null,"properties":{{"v":"{big}"}}}}"#);
    assert!(refusal("big.geojson", text.as_bytes()).contains("-byte limit"));
}

#[test]
fn an_empty_file_is_reported_as_empty() {
    assert!(refusal("empty.geojson", b"  \n").contains("no data"));
}
