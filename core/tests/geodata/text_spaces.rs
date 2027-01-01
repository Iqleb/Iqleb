use iqleb_core::{NoteKind, OutputFormat};

use super::support::{convert_file, dropped_count, staged_bytes, text_of};

fn json_of(name: &str, xml: &str, table: Option<&str>) -> String {
    let staged = staged_bytes(name, xml.as_bytes());
    text_of(&staged.input, OutputFormat::Jsonl, table)
}

fn kml(placemark: &str) -> String {
    format!(
        r#"<kml xmlns="http://www.opengis.net/kml/2.2"><Document><Placemark>{placemark}<Point><coordinates> 1,2 </coordinates></Point></Placemark></Document></kml>"#
    )
}

fn gpx(point: &str) -> String {
    format!(
        r#"<gpx version="1.1" xmlns="http://www.topografix.com/GPX/1/1"><wpt lat="2" lon="1">{point}</wpt></gpx>"#
    )
}

#[test]
fn spaces_and_empty_strings_survive_a_round_trip_through_kml_kmz_and_gpx() {
    let staged = staged_bytes(
        "ws.geojson",
        br#"{"type":"FeatureCollection","features":[
        {"type":"Feature","properties":{"name":" N ","code":"  007  ","empty":"","blank":"  ","lines":"\r\n a\t\r"},"geometry":{"type":"Point","coordinates":[1,2]}},
        {"type":"Feature","properties":{"name":"","code":null,"empty":"x","blank":null,"lines":"b"},"geometry":{"type":"Point","coordinates":[1,2]}}]}"#,
    );
    let direct = text_of(&staged.input, OutputFormat::Jsonl, None);
    assert!(direct.contains(r#""code":"  007  ","empty":"","blank":"  ","lines":"\r\n a\t\r""#));
    for to in [OutputFormat::Kml, OutputFormat::Kmz, OutputFormat::Gpx] {
        let (output, _) = convert_file(&staged.input, to).unwrap();
        let back = text_of(&output, OutputFormat::Jsonl, None);
        assert_eq!(back, direct, "{to:?}");
    }
}

#[test]
fn text_of_simple_data_and_of_a_placemark_is_kept_as_written() {
    let xml = kml(
        r##"<name> N</name><description></description><ExtendedData><SchemaData schemaUrl="#s"><SimpleData name="a"> 1 </SimpleData><SimpleData name="b"/></SchemaData><Data name="c"><value/></Data><Data name="d"/></ExtendedData>"##,
    );
    assert_eq!(
        json_of("a.kml", &xml, None),
        "{\"geometry\":\"POINT (1 2)\",\"name\":\" N\",\"description\":\"\",\"c\":\"\",\"a\":\" 1 \",\"b\":\"\"}\n"
    );
}

#[test]
fn numbers_and_times_lose_the_spaces_around_them() {
    let xml = gpx(
        r#"<ele> 5 </ele><time> 2026-04-09T10:00:00Z </time><link href="http://a"/><sat> 4 </sat><hdop> </hdop>"#,
    );
    assert_eq!(
        json_of("a.gpx", &xml, None),
        "{\"geometry\":\"POINT Z (1 2 5)\",\"link\":\"http://a\",\"ele\":5.0,\"time\":\"2026-04-09T10:00:00Z\",\"sat\":4}\n"
    );
    let xml = kml("<TimeStamp><when> 2026-04-09 </when></TimeStamp>");
    assert_eq!(
        json_of("a.kml", &xml, None),
        "{\"geometry\":\"POINT (1 2)\",\"timestamp\":\"2026-04-09\"}\n"
    );
}

#[test]
fn an_element_that_holds_elements_or_attributes_gives_no_text_of_its_own() {
    let xml = gpx(
        "\n  <name>A</name>\n  <extensions>\n    <x>\n      <hr>9</hr>\n      <rpt lat=\"1\" lon=\"2\"/>\n    </x>\n  </extensions>\n",
    );
    assert_eq!(
        json_of("a.gpx", &xml, None),
        "{\"geometry\":\"POINT (1 2)\",\"name\":\"A\",\"hr\":\"9\"}\n"
    );
}

#[test]
fn an_empty_value_never_hides_a_real_one_of_the_same_column_and_is_no_loss() {
    for (name, first, second) in [
        ("a.gpx", "<name/>", "<name>real</name>"),
        (
            "a.gpx",
            "<name/>",
            "<extensions><name>real</name></extensions>",
        ),
        (
            "a.gpx",
            "<extensions><name></name></extensions>",
            "<extensions><name>real</name></extensions>",
        ),
        (
            "a.kml",
            "<name/>",
            r#"<ExtendedData><Data name="name"><value>real</value></Data></ExtendedData>"#,
        ),
        (
            "a.kml",
            r#"<ExtendedData><Data name="name"><value/></Data></ExtendedData>"#,
            "<name>real</name>",
        ),
    ] {
        for body in [[first, second].concat(), [second, first].concat()] {
            let xml = if name == "a.gpx" {
                gpx(&body)
            } else {
                kml(&body)
            };
            let staged = staged_bytes(name, xml.as_bytes());
            let (output, report) = convert_file(&staged.input, OutputFormat::Jsonl).unwrap();
            assert_eq!(
                std::fs::read_to_string(output).unwrap(),
                "{\"geometry\":\"POINT (1 2)\",\"name\":\"real\"}\n",
                "{body}"
            );
            assert!(
                report
                    .note_details
                    .iter()
                    .all(|detail| detail.kind != NoteKind::GeodataDropped),
                "{body}"
            );
        }
    }
}

#[test]
fn a_namespace_declaration_is_no_attribute_and_blank_elements_with_attributes_give_nothing() {
    let xml =
        gpx(r#"<extensions><x:code xmlns:x="u"></x:code><mark only="1">   </mark></extensions>"#);
    assert_eq!(
        json_of("a.gpx", &xml, None),
        "{\"geometry\":\"POINT (1 2)\",\"code\":\"\"}\n"
    );
}

#[test]
fn namespace_declarations_count_towards_the_attribute_limit() {
    for (count, refused) in [(256, false), (257, true)] {
        let names: String = (0..count)
            .map(|at| format!(r#" xmlns:n{at}="u{at}""#))
            .collect();
        let xml = gpx(&format!("<extensions><code{names}>1</code></extensions>"));
        let staged = staged_bytes("a.gpx", xml.as_bytes());
        let result = convert_file(&staged.input, OutputFormat::Jsonl);
        assert_eq!(result.is_err(), refused, "{count}");
        if let Err(error) = result {
            assert!(
                error.to_string().contains("more than 256 attributes"),
                "{error}"
            );
        }
    }
}

#[test]
fn a_blank_value_never_hides_a_real_one_and_counts_as_a_further_value() {
    for body in [
        "<name> </name><extensions><name>real</name></extensions>",
        "<name/><extensions><name>real</name><name> </name></extensions>",
    ] {
        let staged = staged_bytes("a.gpx", gpx(body).as_bytes());
        let (output, report) = convert_file(&staged.input, OutputFormat::Jsonl).unwrap();
        assert_eq!(
            std::fs::read_to_string(output).unwrap(),
            "{\"geometry\":\"POINT (1 2)\",\"name\":\"real\"}\n",
            "{body}"
        );
        assert_eq!(dropped_count(&report), Some(1), "{body}");
    }
}

#[test]
fn an_element_that_gpx_does_not_define_gives_no_column() {
    assert_eq!(
        json_of("a.gpx", &gpx("<foo> 1 </foo><name>A</name>"), None),
        "{\"geometry\":\"POINT (1 2)\",\"name\":\"A\"}\n"
    );
}
