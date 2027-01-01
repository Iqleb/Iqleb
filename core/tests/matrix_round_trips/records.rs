use super::support::{converted, copy_fixture, every_route_round_trips, to, write};
use iqleb_core::{ConvertOptions, CsvOptions, FixedWidths, InputFormat, OutputFormat};
use std::sync::Arc;

#[test]
fn every_vcard_and_icalendar_route_round_trips() {
    for (input, name, text) in [
        (
            InputFormat::Vcard,
            "contacts.vcf",
            "BEGIN:VCARD\r\nVERSION:4.0\r\nFN:Amina\r\nEND:VCARD\r\nBEGIN:VCARD\r\nVERSION:4.0\r\nFN:Omar\r\nEND:VCARD\r\n",
        ),
        (
            InputFormat::Icalendar,
            "calendar.ics",
            "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:e1\r\nDTSTART:20260122T110000Z\r\nSUMMARY:Review\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let source = write(dir.path(), name, text.as_bytes());
        every_route_round_trips(input, &source, &to(OutputFormat::Jsonl));
    }
}

fn fixed_width(
    dir: &std::path::Path,
    name: &str,
    to: OutputFormat,
) -> (std::path::PathBuf, ConvertOptions) {
    let source = write(
        dir,
        name,
        b"id    name price\n1     Ada     3.50\n22    Bo     10.00\n",
    );
    let options = ConvertOptions {
        to,
        csv: CsvOptions {
            fixed_widths: Some(Arc::new(FixedWidths::parse("6,5,8").unwrap())),
            ..Default::default()
        },
        ..Default::default()
    };
    (source, options)
}

#[test]
fn every_fixed_width_route_round_trips() {
    for name in ["prices.fwf", "prices.dat", "prices.txt"] {
        let dir = tempfile::tempdir().unwrap();
        let (source, options) = fixed_width(dir.path(), name, OutputFormat::Jsonl);
        let input = InputFormat::from_path(&source).unwrap();
        every_route_round_trips(input, &source, &options);
    }
}

#[test]
fn fixed_width_converts_to_delimited_text() {
    let dir = tempfile::tempdir().unwrap();
    let (source, options) = fixed_width(dir.path(), "prices.fwf", OutputFormat::DelimitedText);
    converted(&source, &options, "made");
}

#[test]
fn fixed_width_txt_refuses_delimited_text_as_its_row_does() {
    let dir = tempfile::tempdir().unwrap();
    let (source, options) = fixed_width(dir.path(), "prices.txt", OutputFormat::DelimitedText);
    assert!(!iqleb_core::allowed_outputs(InputFormat::Txt).contains(&OutputFormat::DelimitedText));
    let error =
        iqleb_core::convert(&source, &dir.path().join("out.txt"), &options, |_| {}).unwrap_err();
    assert!(
        error.to_string().contains("already in that format"),
        "{error}"
    );
}

#[test]
fn every_html_table_route_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let source = write(
        dir.path(),
        "page.html-tables",
        b"<table><tr><th>id</th><th>name</th></tr><tr><td>1</td><td>Amina</td></tr><tr><td>2</td><td>Omar</td></tr></table>",
    );
    every_route_round_trips(InputFormat::HtmlTables, &source, &to(OutputFormat::Jsonl));
}

#[test]
fn every_dbf_stata_xml_and_xpt_route_round_trips() {
    for (input, fixture, name) in [
        (
            InputFormat::Stata,
            "stata/numbers_118_le.dta",
            "numbers.dta",
        ),
        (InputFormat::Xml, "xml_records/catalog.xml", "catalog.xml"),
        (InputFormat::Xpt, "xpt/numbers_v5.xpt", "numbers.xpt"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let source = copy_fixture(dir.path(), fixture, name);
        every_route_round_trips(input, &source, &to(OutputFormat::Jsonl));
    }
    let dir = tempfile::tempdir().unwrap();
    let source = write(
        dir.path(),
        "layer.dbf",
        &crate::geodata::shapefile_support::simple_dbf(2),
    );
    every_route_round_trips(InputFormat::Dbf, &source, &to(OutputFormat::Jsonl));
}

#[test]
fn fixed_width_streams_to_delimited_text() {
    let dir = tempfile::tempdir().unwrap();
    let (source, options) = fixed_width(dir.path(), "prices.fwf", OutputFormat::DelimitedText);
    let mut out = Vec::new();
    iqleb_core::convert_to_writer(&source, &options, &mut out, |_| {}).unwrap();
    assert_eq!(
        String::from_utf8(out).unwrap(),
        "id,name,price\n1,Ada,3.50\n22,Bo,10.00\n"
    );
}

#[test]
fn fixed_width_txt_refuses_streamed_delimited_text() {
    let dir = tempfile::tempdir().unwrap();
    let (source, options) = fixed_width(dir.path(), "prices.txt", OutputFormat::DelimitedText);
    let error = iqleb_core::convert_to_writer(&source, &options, Vec::new(), |_| {}).unwrap_err();
    assert!(
        error.to_string().contains("already in that format"),
        "{error}"
    );
}
