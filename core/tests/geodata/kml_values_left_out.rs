use iqleb_core::{NoteKind, OutputFormat};

use super::support::{convert_file, staged_bytes, text_of};

fn dropped(document: &str) -> Option<(u64, String)> {
    let kml = format!("<kml><Document>{document}</Document></kml>");
    let staged = staged_bytes("a.kml", kml.as_bytes());
    let (_, report) = convert_file(&staged.input, OutputFormat::Jsonl).unwrap();
    report
        .note_details
        .iter()
        .find(|detail| detail.kind == NoteKind::GeodataDropped)
        .map(|detail| (detail.count.unwrap(), report.notes.join("\n")))
}

fn assert_dropped(document: &str, count: u64, label: &str) {
    let (found, notes) = dropped(document).unwrap_or_else(|| panic!("no note: {document}"));
    assert_eq!(found, count, "{notes}");
    assert!(notes.contains(&format!("{count} {label}")), "{notes}");
}

#[test]
fn custom_elements_of_extended_data_are_counted() {
    assert_dropped(
        r#"<Placemark><ExtendedData xmlns:c="http://example.com"><Data name="a"><value>1</value></Data><c:number>14</c:number><c:area><c:row>3</c:row><c:seat>B</c:seat></c:area></ExtendedData></Placemark>"#,
        3,
        "custom data values",
    );
}

#[test]
fn values_beside_the_columns_of_extended_data_are_counted() {
    assert_dropped(
        r#"<Placemark><ExtendedData><c:pos xmlns:c="urn:c" x="1" y="2"/><c:empty xmlns:c="urn:c"/><SchemaData><SimpleData name="a">1</SimpleData><gx:SimpleArrayData name="hr"><gx:value>86</gx:value><gx:value>87</gx:value></gx:SimpleArrayData></SchemaData></ExtendedData></Placemark>"#,
        3,
        "custom data values",
    );
}

#[test]
fn data_that_no_column_can_take_is_counted() {
    for data in [
        r#"<SimpleData name="a">5</SimpleData>"#,
        "<Data><value>5</value></Data>",
        "<SchemaData><SimpleData>5</SimpleData></SchemaData>",
        r#"<SchemaData><Data name="a"><value>5</value></Data></SchemaData>"#,
    ] {
        assert_dropped(
            &format!("<Placemark><ExtendedData>{data}</ExtendedData></Placemark>"),
            1,
            "custom data values",
        );
    }
}

#[test]
fn a_second_extended_data_fills_columns_too() {
    let staged = staged_bytes(
        "a.kml",
        br#"<kml><Placemark><ExtendedData/><ExtendedData><Data name="a"><value>1</value></Data></ExtendedData></Placemark></kml>"#,
    );
    let text = text_of(&staged.input, OutputFormat::Jsonl, None);
    assert!(text.contains(r#""a":"1""#), "{text}");
}

#[test]
fn arrays_and_angles_of_a_track_are_counted() {
    let track = |extra: &str| {
        format!("<Placemark><gx:Track><gx:coord>1 2 3</gx:coord>{extra}</gx:Track></Placemark>")
    };
    assert_dropped(
        &track(
            r#"<ExtendedData><SchemaData><gx:SimpleArrayData name="hr"><gx:value>86</gx:value><gx:value>87</gx:value></gx:SimpleArrayData></SchemaData></ExtendedData>"#,
        ),
        2,
        "track data values",
    );
    assert_dropped(&track("<gx:angles>45 0 0</gx:angles>"), 1, "track angles");
}

#[test]
fn data_of_a_document_is_counted_without_its_display_name() {
    assert_dropped(
        r#"<ExtendedData><Data name="a"><displayName>A</displayName><value>1</value></Data></ExtendedData><Placemark/>"#,
        1,
        "data values outside placemarks",
    );
}

#[test]
fn authors_and_links_are_counted() {
    let author = "<atom:author><atom:name>Ann</atom:name></atom:author>";
    assert_dropped(&format!("<Placemark>{author}</Placemark>"), 1, "authors");
    assert_dropped(
        r#"<Placemark><atom:link href="http://a"/></Placemark>"#,
        1,
        "links",
    );
}

#[test]
fn a_placemark_with_all_its_data_in_the_row_gives_no_note() {
    assert!(dropped(
        r##"<Placemark><name>A</name><gx:Track><gx:coord>1 2 3</gx:coord><gx:angles/></gx:Track><styleUrl>#s</styleUrl><visibility>0</visibility><ExtendedData><Data name="a"><displayName>A</displayName><value>1</value></Data><SchemaData><SimpleData name="b">2</SimpleData></SchemaData></ExtendedData><Point><altitudeMode>absolute</altitudeMode><coordinates>1,2,3</coordinates></Point></Placemark>"##
    )
    .is_none());
}

#[test]
fn an_element_that_holds_only_spaces_or_a_schema_name_gives_no_note() {
    for empty in [
        "<ExtendedData>\n  </ExtendedData>",
        r##"<ExtendedData><SchemaData schemaUrl="#s"/></ExtendedData>"##,
        "<ExtendedData><SchemaData schemaUrl=\"#s\">\n </SchemaData></ExtendedData>",
    ] {
        let track = format!("<Placemark><gx:Track><gx:coord>1 2 3</gx:coord><gx:angles> </gx:angles>{empty}</gx:Track></Placemark>");
        assert_eq!(dropped(&format!("{empty}{track}")), None, "{empty}");
    }
}
