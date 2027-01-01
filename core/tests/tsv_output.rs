use crate::common;

use common::{convert_to, write_file};
use iqleb_core::OutputFormat;

#[test]
fn tsv_output_round_trips_tabs_quotes_nulls_and_headers() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "records.csv",
        "id,text,missing\n1,\"comma, tab\tand \"\"quote\"\"\",\n2,plain,value\n",
    );

    let tsv = convert_to(&input, OutputFormat::Tsv);
    assert_eq!(tsv.extension().and_then(|ext| ext.to_str()), Some("tsv"));
    assert_eq!(
        std::fs::read_to_string(&tsv).unwrap(),
        "id\ttext\tmissing\n1\t\"comma, tab\tand \"\"quote\"\"\"\t\n2\tplain\tvalue\n"
    );

    let jsonl = convert_to(&tsv, OutputFormat::Jsonl);
    assert_eq!(
        std::fs::read_to_string(jsonl).unwrap(),
        "{\"id\":1,\"text\":\"comma, tab\\tand \\\"quote\\\"\",\"missing\":null}\n\
         {\"id\":2,\"text\":\"plain\",\"missing\":\"value\"}\n"
    );
}
