use iqleb_core::{convert, ConvertOptions, NoteKind, OutputFormat};

use super::support::{convert_file, dropped_count, staged_bytes, text_of};

fn point(properties: &str) -> String {
    format!(
        r#"{{"type":"Feature","properties":{{{properties}}},"geometry":{{"type":"Point","coordinates":[1,2]}}}}"#
    )
}

#[test]
fn columns_with_similar_names_get_elements_of_their_own_and_a_note() {
    let json = point(
        r#""a b":"space","a_b":"under","a:b":"colon","a_b_2":"two","1st":"digit","م²":"power""#,
    );
    let staged = staged_bytes("n.geojson", json.as_bytes());
    let (gpx, report) = convert_file(&staged.input, OutputFormat::Gpx).unwrap();
    let csv = text_of(&gpx, OutputFormat::Csv, None);
    assert_eq!(
        csv.trim_end().replace("\r\n", "\n"),
        "geometry,a_b_3,a_b,a_b_4,a_b_2,_1st,م_\nPOINT (1 2),space,under,colon,two,digit,power"
    );
    assert_eq!(dropped_count(&report), Some(4));
    assert!(report
        .notes
        .join("\n")
        .contains("the exact names of 4 columns"));
}

#[test]
fn a_character_that_older_xml_parsers_refuse_is_changed() {
    let json = point(r#""price€":1,"județ":2,"هل؟":3,"𠀀":4,"जिला":5,"naïve":6,"́a":7"#);
    let staged = staged_bytes("n.geojson", json.as_bytes());
    let (gpx, _) = convert_file(&staged.input, OutputFormat::Gpx).unwrap();
    let csv = text_of(&gpx, OutputFormat::Csv, None);
    assert!(
        csv.starts_with("geometry,price_,jude_,هل_,_,जिला,naïve,_́a"),
        "{csv}"
    );
}

#[test]
fn a_changed_name_is_refused_when_loss_is_refused() {
    let staged = staged_bytes("n.geojson", point(r#""a b":1"#).as_bytes());
    let output = staged.dir.path().join("n.gpx");
    let options = ConvertOptions {
        to: OutputFormat::Gpx,
        fail_on_loss: true,
        ..Default::default()
    };
    let error = convert(&staged.input, &output, &options, |_| {}).unwrap_err();
    assert_eq!(error.kind(), "fidelity-loss");
    assert!(!output.exists());
}

#[test]
fn names_an_element_can_have_and_standard_columns_give_no_note() {
    let staged = staged_bytes(
        "n.geojson",
        point(r#""name":"n","السكان":1,"größe":2,"a.b-c":3,"timestamp":"2026-10-03T10:00:00Z""#)
            .as_bytes(),
    );
    let (gpx, report) = convert_file(&staged.input, OutputFormat::Gpx).unwrap();
    assert!(report
        .note_details
        .iter()
        .all(|detail| detail.kind != NoteKind::GeodataDropped));
    let csv = text_of(&gpx, OutputFormat::Csv, None);
    assert!(
        csv.starts_with("geometry,name,time,السكان,größe,a.b-c"),
        "{csv}"
    );
}

#[test]
fn a_changed_name_that_no_written_row_uses_is_not_counted() {
    let json = r#"{"type":"FeatureCollection","features":[
        {"type":"Feature","properties":{"a b":1},"geometry":null},
        {"type":"Feature","properties":{"c":1},"geometry":{"type":"Point","coordinates":[1,2]}}]}"#;
    let staged = staged_bytes("n.geojson", json.as_bytes());
    let (_, report) = convert_file(&staged.input, OutputFormat::Gpx).unwrap();
    let notes = report.notes.join("\n");
    assert!(notes.contains("1 rows without a geometry"), "{notes}");
    assert!(!notes.contains("the exact names"), "{notes}");
}

#[test]
fn a_timestamp_on_a_route_keeps_its_name() {
    let staged = staged_bytes(
        "r.geojson",
        br#"{"type":"Feature","properties":{"timestamp":"2026-10-03T10:00:00Z"},"geometry":{"type":"LineString","coordinates":[[1,2],[3,4]]}}"#,
    );
    let (gpx, _) = convert_file(&staged.input, OutputFormat::Gpx).unwrap();
    let csv = text_of(&gpx, OutputFormat::Csv, None);
    assert!(csv.starts_with("geometry,timestamp"), "{csv}");
}
