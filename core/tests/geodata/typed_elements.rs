use iqleb_core::OutputFormat;

use super::support::{convert_file, staged_bytes, text_of};

const POINT: &str = r#"{"type":"Point","coordinates":[1,2]}"#;
const LINE: &str = r#"{"type":"LineString","coordinates":[[1,2],[3,4]]}"#;

fn feature(geometry: &str, properties: &str) -> String {
    format!(r#"{{"type":"Feature","properties":{{{properties}}},"geometry":{geometry}}}"#)
}

fn written(to: OutputFormat, features: &[String]) -> (String, String) {
    let json = format!(
        r#"{{"type":"FeatureCollection","features":[{}]}}"#,
        features.join(",")
    );
    let staged = staged_bytes("t.geojson", json.as_bytes());
    let (output, report) = convert_file(&staged.input, to).unwrap();
    assert!(!report.notes.join("\n").contains("not written"));
    let text = std::fs::read_to_string(&output).unwrap();
    (text, text_of(&output, OutputFormat::Csv, None))
}

fn point(to: OutputFormat, properties: &str) -> (String, String) {
    written(to, &[feature(POINT, properties)])
}

fn extension(name: &str, value: &str) -> String {
    format!(r#"<{name} xmlns="https://github.com/Iqleb/Iqleb">{value}</{name}>"#)
}

fn data(name: &str, value: &str) -> String {
    format!(r#"<Data name="{name}"><value>{value}</value></Data>"#)
}

#[test]
fn a_value_that_a_gpx_element_cannot_hold_is_an_extension_value_and_reads_back() {
    for (name, value) in [
        ("ele", "high"),
        ("ele", "1e5"),
        ("geoidheight", "NaN"),
        ("hdop", "inf"),
        ("vdop", "1,5"),
        ("pdop", "."),
        ("ageofdgpsdata", "2 s"),
        ("magvar", "360"),
        ("magvar", "-1"),
        ("sat", "5.5"),
        ("sat", "-5"),
        ("fix", "4d"),
        ("time", "35"),
    ] {
        let (gpx, csv) = point(OutputFormat::Gpx, &format!(r#""{name}":"{value}""#));
        let expected = format!("<extensions>{}</extensions>", extension(name, value));
        assert!(gpx.contains(&expected), "{gpx}");
        assert_eq!(gpx.matches(&format!("<{name}")).count(), 1, "{gpx}");
        assert!(csv.starts_with(&format!("geometry,{name}\n")), "{csv}");
        assert!(
            csv.replace('"', "").ends_with(&format!(",{value}\n")),
            "{csv}"
        );
    }
}

#[test]
fn a_value_that_a_gpx_element_can_hold_stays_there() {
    for (name, value, text) in [
        ("ele", r#""-1.5""#, "-1.5"),
        ("geoidheight", "35.0", "35.0"),
        ("hdop", "1e-7", "0.0000001"),
        ("magvar", "0", "0"),
        ("magvar", r#""359.9""#, "359.9"),
        ("sat", "5.0", "5"),
        ("fix", r#""dgps""#, "dgps"),
        ("name", r#""""#, ""),
    ] {
        let (gpx, _) = point(OutputFormat::Gpx, &format!(r#""{name}":{value}"#));
        assert!(
            gpx.contains(&format!("<{name}>{text}</{name}></wpt>")),
            "{gpx}"
        );
    }
}

#[test]
fn a_gpx_line_number_that_is_no_number_is_an_extension_value() {
    let line = |number: &str| {
        written(
            OutputFormat::Gpx,
            &[feature(LINE, &format!(r#""number":{number}"#))],
        )
    };
    let (gpx, csv) = line(r#""7b""#);
    assert!(gpx.contains(&extension("number", "7b")), "{gpx}");
    assert!(csv.starts_with("geometry,number\n"), "{csv}");
    assert!(csv.ends_with(",7b\n"), "{csv}");
    assert!(line("7").0.contains("<number>7</number>"));
}

#[test]
fn an_empty_text_is_not_written_into_a_typed_element() {
    let (gpx, _) = point(
        OutputFormat::Gpx,
        r#""link":" ","link_text":"L","ele":"","time":"","fix":"","sat":"""#,
    );
    let expected = [
        ("link", " "),
        ("link_text", "L"),
        ("ele", ""),
        ("time", ""),
        ("fix", ""),
        ("sat", ""),
    ]
    .map(|(name, value)| extension(name, value))
    .concat();
    assert!(
        gpx.contains(&format!("<extensions>{expected}</extensions></wpt>")),
        "{gpx}"
    );
    let (kml, _) = point(
        OutputFormat::Kml,
        r#""folder":"","begin":"","end":" ","timestamp":"""#,
    );
    let expected = [
        ("folder", ""),
        ("begin", ""),
        ("end", " "),
        ("timestamp", ""),
    ]
    .map(|(name, value)| data(name, value))
    .concat();
    assert!(
        kml.contains(&format!(
            "<Document>\n<Placemark><ExtendedData>{expected}</ExtendedData>"
        )),
        "{kml}"
    );
}

#[test]
fn only_a_date_and_time_is_a_gpx_time() {
    for (text, fits) in [
        ("2026-10-03T10:00:00", true),
        ("2026-10-03T10:00:00.25Z", true),
        ("2024-02-29T23:59:59-14:00", true),
        ("2026-10-03T24:00:00Z", true),
        ("-0044-03-15T00:00:00Z", true),
        ("12026-10-03T10:00:00Z", true),
        ("2026-10-03", false),
        ("2026-10-03 10:00:00", false),
        ("2026-10-03T10:00Z", false),
        ("2026-10-03T10:00:60Z", false),
        ("2026-10-03T10:00:00.Z", false),
        ("2026-10-03T10:00:00z", false),
        ("2026-10-03T10:00:00+14:01", false),
        ("2026-02-29T10:00:00Z", false),
        ("0000-01-01T00:00:00Z", false),
        ("02026-10-03T10:00:00Z", false),
    ] {
        let (gpx, csv) = point(OutputFormat::Gpx, &format!(r#""time":"{text}""#));
        assert_eq!(gpx.contains(&format!("<time>{text}</time>")), fits, "{gpx}");
        assert!(csv.starts_with("geometry,time\n"), "{csv}");
        assert!(csv.ends_with(&format!(",{text}\n")), "{csv}");
    }
}

#[test]
fn a_kml_time_is_a_year_a_month_a_date_or_a_date_and_time() {
    for (text, fits) in [
        ("2026", true),
        ("2026-05:00", true),
        ("2026-10", true),
        ("2026-10-03", true),
        ("2026-10-03Z", true),
        ("2026-10-03T10:00:00Z", true),
        ("35", false),
        ("2026-13", false),
        ("2026-10-3", false),
        ("2026-10-03T10", false),
        ("morning", false),
    ] {
        for (column, element) in [("timestamp", "when"), ("begin", "begin"), ("end", "end")] {
            let (kml, csv) = point(OutputFormat::Kml, &format!(r#""{column}":"{text}""#));
            let typed = format!("<{element}>{text}</{element}>");
            assert_eq!(kml.contains(&typed), fits, "{kml}");
            assert_eq!(kml.contains(&data(column, text)), !fits, "{kml}");
            assert!(csv.starts_with(&format!("geometry,{column}\n")), "{csv}");
            assert!(csv.ends_with(&format!(",{text}\n")), "{csv}");
        }
    }
}

#[test]
fn a_column_of_both_kinds_reads_back_as_one_column() {
    for (to, column, good) in [
        (OutputFormat::Gpx, "time", "2026-10-03T10:00:00Z"),
        (OutputFormat::Gpx, "ele", "5"),
        (OutputFormat::Kml, "timestamp", "2026-10-03"),
        (OutputFormat::Kml, "begin", "2026"),
    ] {
        let rows = [good, "noon", good]
            .map(|value| feature(POINT, &format!(r#""name":"n","{column}":"{value}""#)));
        let (_, csv) = written(to, &rows);
        let values: Vec<&str> = csv
            .lines()
            .map(|line| line.rsplit(',').find(|cell| *cell != "n").unwrap())
            .collect();
        assert_eq!(values, [column, good, "noon", good], "{csv}");
    }
}

#[test]
fn a_time_that_does_not_fit_keeps_its_own_column_name() {
    let (gpx, csv) = point(OutputFormat::Gpx, r#""timestamp":"2026""#);
    assert!(gpx.contains(&extension("timestamp", "2026")), "{gpx}");
    assert!(csv.starts_with("geometry,timestamp\n"), "{csv}");
    let (kml, csv) = point(OutputFormat::Kml, r#""time":"noon""#);
    assert!(kml.contains(&data("time", "noon")), "{kml}");
    assert!(csv.starts_with("geometry,time\n"), "{csv}");
}

#[test]
fn a_kml_span_is_kept_beside_a_time_that_does_not_fit() {
    let (kml, _) = point(
        OutputFormat::Kml,
        r#""time":"noon","timestamp":"2026","begin":"2025","end":"late""#,
    );
    assert!(
        kml.contains("<TimeSpan><begin>2025</begin></TimeSpan>"),
        "{kml}"
    );
    for (column, value) in [("time", "noon"), ("timestamp", "2026"), ("end", "late")] {
        assert!(kml.contains(&data(column, value)), "{kml}");
    }
}
