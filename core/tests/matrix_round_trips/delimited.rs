use super::support::{every_route_round_trips, to, write};
use iqleb_core::{InputFormat, OutputFormat};

const ROWS: &str = "id,name,score\n1,Amina,87.5\n2,Omar,63.25\n";

#[test]
fn every_tsv_psv_and_txt_route_round_trips() {
    for (input, name, delimiter) in [
        (InputFormat::Tsv, "people.tsv", "\t"),
        (InputFormat::Psv, "people.psv", "|"),
        (InputFormat::Txt, "people.txt", ";"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let source = write(dir.path(), name, ROWS.replace(',', delimiter).as_bytes());
        every_route_round_trips(input, &source, &to(OutputFormat::Jsonl));
    }
}
