use iqleb_core::{NoteKind, OutputFormat};

use super::geopackage_support::{blob, wkb_point, Gpkg};
use super::support::{convert_file, dropped_count, staged_bytes};

fn lost(name: &str, content: &[u8]) -> Option<u64> {
    let staged = staged_bytes(name, content);
    let (_, report) = convert_file(&staged.input, OutputFormat::Csv).unwrap();
    dropped_count(&report)
}

#[test]
fn a_geojson_id_beside_an_id_property_loses_nothing() {
    let with = |id: &str| {
        format!(
            r#"{{"type":"FeatureCollection","features":[{{"type":"Feature","id":7,"geometry":null,"properties":{{"id":{id}}}}}]}}"#
        )
    };
    assert_eq!(lost("a.geojson", with("\"A-100\"").as_bytes()), None);
    assert_eq!(lost("b.geojson", with("7").as_bytes()), None);
    assert_eq!(lost("c.geojson", with("\"7\"").as_bytes()), None);
}

#[test]
fn geojson_feature_members_outside_properties_are_counted_as_lost() {
    assert_eq!(
        lost(
            "a.geojson",
            br#"{"type":"FeatureCollection","features":[{"type":"Feature","title":"x","rank":1,"bbox":[1,2,1,2],"geometry":{"type":"Point","coordinates":[1,2]},"properties":{"n":1}}]}"#,
        ),
        Some(2)
    );
    assert_eq!(
        lost(
            "b.geojson",
            br#"{"type":"FeatureCollection","features":[{"type":"Feature","bbox":[1,2,1,2],"geometry":{"type":"Point","coordinates":[1,2]},"properties":{"n":1}}]}"#,
        ),
        None
    );
}

#[test]
fn geojson_members_on_the_collection_are_counted_as_lost() {
    let feature = r#"{"type":"Feature","geometry":{"type":"Point","coordinates":[1,2]},"properties":{"n":1}}"#;
    let with = |members: &str| {
        format!(r#"{{"type":"FeatureCollection",{members}"features":[{feature},{feature}]}}"#)
    };
    assert_eq!(
        lost(
            "a.geojson",
            with(r#""title":"x","meta":{"a":1,"b":2},"#).as_bytes()
        ),
        Some(2)
    );
    assert_eq!(
        lost(
            "b.geojson",
            with(r#""bbox":[1,2,1,2],"crs":{"type":"name","properties":{"name":"urn:ogc:def:crs:OGC:1.3:CRS84"}},"#)
                .as_bytes()
        ),
        None
    );
}

#[test]
fn a_geojson_collection_name_is_reported_without_counting_as_lost() {
    let content = br#"{"type":"FeatureCollection","name":"places","features":[{"type":"Feature","name":"n","geometry":null,"properties":{}}]}"#;
    assert_eq!(lost("a.geojson", content), Some(1));
    let staged = staged_bytes("b.geojson", content);
    let (_, report) = convert_file(&staged.input, OutputFormat::Csv).unwrap();
    assert!(report
        .notes
        .iter()
        .any(|note| note.contains("; 1 collection name ignored")));
}

#[test]
fn geojson_members_on_a_geometry_are_counted_as_lost() {
    assert_eq!(
        lost(
            "a.geojson",
            br#"{"type":"GeometryCollection","crs":null,"bbox":[1,2,1,2],"title":"x","geometries":[{"type":"Point","coordinates":[1,2],"accuracy":5}]}"#,
        ),
        Some(2)
    );
}

#[test]
fn kml_data_that_shares_a_placemark_field_name_is_counted_as_lost() {
    assert_eq!(
        lost(
            "a.kml",
            br#"<kml xmlns="http://www.opengis.net/kml/2.2"><Placemark><name>P1</name><ExtendedData><Data name="name"><value>Official</value></Data></ExtendedData><Point><coordinates>1,2</coordinates></Point></Placemark></kml>"#,
        ),
        Some(1)
    );
}

#[test]
fn a_second_gpx_link_and_a_repeated_extension_are_counted_as_lost() {
    assert_eq!(
        lost(
            "a.gpx",
            br#"<gpx version="1.1" xmlns="http://www.topografix.com/GPX/1/1"><wpt lat="1" lon="2"><link href="http://a"/><link href="http://b"/><extensions><cat>x</cat><cat>y</cat></extensions></wpt></gpx>"#,
        ),
        Some(2)
    );
}

#[test]
fn gpx_output_keeps_track_and_segment_attributes_that_name_no_track_point() {
    let staged = staged_bytes(
        "a.geojson",
        br#"{"type":"FeatureCollection","features":[{"type":"Feature","geometry":{"type":"LineString","coordinates":[[1,2],[3,4]]},"properties":{"segment":"B7","track":"T8"}},{"type":"Feature","geometry":{"type":"Point","coordinates":[1,2]},"properties":{"segment":"B9"}}]}"#,
    );
    let (output, _) = convert_file(&staged.input, OutputFormat::Gpx).unwrap();
    let gpx = std::fs::read_to_string(output).unwrap();
    for kept in [">B7</segment>", ">T8</track>", ">B9</segment>"] {
        assert!(gpx.contains(kept), "{kept}: {gpx}");
    }
}

#[test]
fn kml_output_keeps_begin_and_end_beside_a_timestamp() {
    let staged = staged_bytes(
        "a.geojson",
        br#"{"type":"Feature","geometry":{"type":"Point","coordinates":[1,2]},"properties":{"begin":"2026-01-02","end":"2026-01-03","time":"2026-01-01T00:00:00Z"}}"#,
    );
    let (output, _) = convert_file(&staged.input, OutputFormat::Kml).unwrap();
    let kml = std::fs::read_to_string(output).unwrap();
    for kept in [
        "<when>2026-01-01T00:00:00Z</when>",
        r#"<Data name="begin"><value>2026-01-02</value></Data>"#,
        r#"<Data name="end"><value>2026-01-03</value></Data>"#,
    ] {
        assert!(kml.contains(kept), "{kept}: {kml}");
    }
}

#[test]
fn kml_addresses_phone_numbers_and_snippets_are_counted_as_lost() {
    assert_eq!(
        lost(
            "a.kml",
            br#"<kml xmlns="http://www.opengis.net/kml/2.2"><Placemark><address>12 Main St</address><phoneNumber>555</phoneNumber><Snippet>s</Snippet><Point><coordinates>1,2</coordinates></Point></Placemark></kml>"#,
        ),
        Some(3)
    );
}

#[test]
fn a_geopackage_that_loses_nothing_has_no_loss_note() {
    let (_dir, path) = Gpkg::simple(4326, vec![Some(blob(4326, &wkb_point(1.0, 2.0)))]).close();
    let (_, report) = convert_file(&path, OutputFormat::Csv).unwrap();
    assert!(report
        .note_details
        .iter()
        .all(|detail| detail.kind != NoteKind::GeodataDropped));
}

#[test]
fn a_checked_crs_on_a_feature_or_geometry_is_not_counted_as_lost() {
    for crs in [
        r#"{"type":"name","properties":{"name":"urn:ogc:def:crs:OGC:1.3:CRS84"}}"#,
        "null",
    ] {
        let feature = format!(
            r#"{{"type":"Feature","crs":{crs},"geometry":{{"type":"Point","coordinates":[1,2]}},"properties":{{"n":1}}}}"#
        );
        assert_eq!(lost("a.geojson", feature.as_bytes()), None, "{crs}");
        let nested = format!(
            r#"{{"type":"FeatureCollection","features":[{{"type":"Feature","crs":{crs},"geometry":{{"type":"Point","crs":{crs},"coordinates":[1,2]}},"properties":{{"n":1}}}}]}}"#
        );
        assert_eq!(lost("a.geojson", nested.as_bytes()), None, "{crs}");
    }
}

#[test]
fn empty_kml_snippets_addresses_and_phone_numbers_are_not_counted_as_lost() {
    assert_eq!(
        lost(
            "a.kml",
            br#"<kml xmlns="http://www.opengis.net/kml/2.2"><Placemark><address/><phoneNumber> </phoneNumber><Snippet maxLines="0"></Snippet><Point><coordinates>1,2</coordinates></Point></Placemark></kml>"#,
        ),
        None
    );
}

fn route(points: &str) -> Vec<u8> {
    format!(r#"<gpx version="1.1" xmlns="http://www.topografix.com/GPX/1/1"><rte><name>R</name>{points}</rte></gpx>"#)
        .into_bytes()
}

#[test]
fn text_on_gpx_route_points_is_counted_as_lost() {
    for (points, expected) in [
        (
            r#"<rtept lat="1" lon="2"><name>Hut</name></rtept><rtept lat="3" lon="4"><name>Peak</name><desc>high</desc></rtept>"#,
            Some(3),
        ),
        (
            r#"<rtept lat="1" lon="2"><link href="http://a"><text>A</text></link><extensions><x><cat>1</cat><dog>2</dog></x></extensions></rtept>"#,
            Some(4),
        ),
        (
            r#"<rtept lat="1" lon="2"><link href="http://a"/></rtept>"#,
            Some(1),
        ),
        (
            r#"<rtept lat="1" lon="2"><name>Hut</name><ele>5<x/></ele></rtept>"#,
            Some(1),
        ),
        (
            r#"<rtept lat="1" lon="2"><desc>a<br/>b</desc></rtept>"#,
            Some(1),
        ),
        (
            r#"<rtept lat="1" lon="2"><extensions><x><rpt lat="3" lon="4"/><rpt lat="5" lon="6"/></x></extensions></rtept>"#,
            Some(2),
        ),
        (
            r#"<rtept lat="1" lon="2"><name>a</name></rtept></rte><rte><rtept lat="3" lon="4"><name>b</name></rtept>"#,
            Some(2),
        ),
        (r#"<rtept lat="1" lon="2"><ele>high</ele></rtept>"#, Some(1)),
        (
            r#"<rtept lat="1" lon="2"><ele>5</ele><name/><cmt> </cmt><link href=""/><extensions/></rtept>"#,
            None,
        ),
    ] {
        assert_eq!(lost("a.gpx", &route(points)), expected, "{points}");
    }
}

#[test]
fn text_on_gpx_track_points_is_counted_when_the_tracks_table_is_written_by_default() {
    assert_eq!(
        lost(
            "a.gpx",
            br#"<gpx version="1.1"><trk><name>T</name><trkseg><trkpt lat="1" lon="2"><name>Hut</name></trkpt></trkseg></trk></gpx>"#,
        ),
        Some(1)
    );
}

#[test]
fn descriptions_of_kml_folders_and_documents_are_counted_as_lost() {
    for (document, folder, expected) in [
        ("about", "inside", Some(2)),
        ("", "inside", Some(1)),
        ("", "<b>inside</b>", Some(1)),
        ("", " ", None),
    ] {
        let kml = format!(
            r#"<kml xmlns="http://www.opengis.net/kml/2.2"><Document><description>{document}</description><Folder><name>F</name><description>{folder}</description><Placemark><description>kept</description><Point><coordinates>1,2</coordinates></Point></Placemark></Folder></Document></kml>"#
        );
        assert_eq!(
            lost("a.kml", kml.as_bytes()),
            expected,
            "{document} {folder}"
        );
    }
}
