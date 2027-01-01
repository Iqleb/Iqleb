use crate::edge_cases_geojson::Source;

pub(super) const GPX: Source = Source {
    name: "case.gpx",
    whole: r#"<gpx version="1.1"><wpt lat="1" lon="2"><name>x</name></wpt></gpx>"#,
};
pub(super) const KML: Source = Source {
    name: "case.kml",
    whole: r#"<kml><Placemark><name>x</name><Point><coordinates>2,1</coordinates></Point></Placemark></kml>"#,
};
const SOURCES: [Source; 2] = [GPX, KML];

#[test]
fn a_byte_order_mark_and_every_line_ending_read_one_row() {
    for source in SOURCES {
        source.reads_one_row(format!("\u{feff}{}", source.whole));
        for ending in ["\n", "\r\n", "\r"] {
            source.reads_one_row(source.whole.replace("><", &format!(">{ending}<")));
        }
    }
}

#[test]
fn utf16_other_encodings_and_invalid_utf8_are_refused() {
    for source in SOURCES {
        for bytes in source.utf16() {
            source.refuses(bytes);
        }
        source.refuses(format!(
            "<?xml version=\"1.0\" encoding=\"Shift_JIS\"?>{}",
            source.whole
        ));
        source.refuses(source.with_byte(source.whole.find(">x<").unwrap() + 1, 0xFF));
    }
}

#[test]
fn entity_declarations_and_unknown_entities_are_refused() {
    for source in SOURCES {
        source.refuses(format!("<!DOCTYPE d [<!ENTITY a \"b\">]>{}", source.whole));
        for reference in ["&a;", "&#0;", "&#x110000;", "&#99999999999;", "&"] {
            source.refuses_with(">x<", &format!(">{reference}<"));
        }
    }
}

#[test]
fn damaged_structure_is_refused() {
    for source in SOURCES {
        let whole = source.whole;
        for text in [
            format!("{whole}{whole}"),
            format!("</a>{whole}"),
            whole.replacen("</name>", "</nope>", 1),
            "<a/>".to_owned(),
            "<a b=1/>".to_owned(),
        ] {
            source.refuses(text);
        }
    }
}

#[test]
fn deeply_nested_elements_and_too_many_attributes_are_refused() {
    let nested = format!(">{}{}<", "<a>".repeat(100_000), "</a>".repeat(100_000));
    let attributes: String = (0..1000).map(|at| format!(" a{at}=\"\"")).collect();
    for source in SOURCES {
        source.refuses_with(">x<", &nested);
        source.refuses_with("<name>", &format!("<name{attributes}>"));
    }
}

#[test]
fn damaged_coordinates_return_a_clean_result() {
    for value in ["", "x", "NaN", "inf", "1e999", "9223372036854775807", "-"] {
        GPX.settles_with("lat=\"1\"", &format!("lat=\"{value}\""));
        KML.settles_with("2,1", &format!("{value},1"));
    }
}

#[test]
fn a_document_with_no_points_is_refused() {
    GPX.refuses("<gpx></gpx>");
    GPX.refuses("<gpx/>");
}
