use super::support::{converted, copy_fixture, every_route_round_trips, to, write};
use iqleb_core::{InputFormat, OutputFormat};

#[test]
fn every_xlsx_and_ods_route_round_trips() {
    for (input, written_as) in [
        (InputFormat::Xlsx, OutputFormat::Xlsx),
        (InputFormat::Ods, OutputFormat::Ods),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let csv = write(dir.path(), "people.csv", b"id,name\n1,Amina\n2,Omar\n");
        let source = converted(&csv, &to(written_as), "source");
        every_route_round_trips(input, &source, &to(OutputFormat::Jsonl));
    }
}

#[test]
fn every_xls_and_xlsb_route_round_trips() {
    for (input, fixture, name) in [
        (InputFormat::Xls, "xls/plain.xls", "plain.xls"),
        (InputFormat::Xlsb, "error-cells/errors.xlsb", "errors.xlsb"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let source = copy_fixture(dir.path(), fixture, name);
        every_route_round_trips(input, &source, &to(OutputFormat::Jsonl));
    }
}
