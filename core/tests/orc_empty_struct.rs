use crate::common::options::options_for;
use crate::orc_hardening_support::{convert_fixture, inspect_fixture};
use iqleb_core::OutputFormat;

const FOLDER: &str = "empty-struct";

#[test]
fn a_struct_with_no_fields_converts_to_empty_objects_and_keeps_null_parents_null() {
    let csv = convert_fixture(FOLDER, "es.orc", OutputFormat::Csv).unwrap();
    assert_eq!(csv, "id,a\n1,{}\n2,\n3,{}\n");
    let jsonl = convert_fixture(FOLDER, "es.orc", OutputFormat::Jsonl).unwrap();
    assert_eq!(
        jsonl,
        "{\"id\":1,\"a\":{}}\n{\"id\":2,\"a\":null}\n{\"id\":3,\"a\":{}}\n"
    );
}

#[test]
fn a_struct_with_no_fields_converts_to_json_arrow_and_parquet() {
    let json = convert_fixture(FOLDER, "es.orc", OutputFormat::Json).unwrap();
    assert_eq!(
        json,
        "[\n  {\"id\":1,\"a\":{}},\n  {\"id\":2,\"a\":null},\n  {\"id\":3,\"a\":{}}\n]\n"
    );
    for to in [OutputFormat::Arrow, OutputFormat::Parquet] {
        let dir = tempfile::tempdir().unwrap();
        let orc = crate::orc_hardening_support::staged(FOLDER, "es.orc", dir.path());
        let output = orc.with_extension(to.extension());
        let options = options_for(to);
        let report = iqleb_core::convert(&orc, &output, &options, |_| {}).unwrap();
        assert_eq!(report.rows, 3, "{to:?}");
        assert!(output.metadata().unwrap().len() > 0, "{to:?}");
        let wrote_text = report
            .notes
            .iter()
            .any(|note| note.contains("Wrote empty objects ({}) in column 'a' as JSON text"));
        assert_eq!(
            wrote_text,
            to == OutputFormat::Parquet,
            "{to:?}: {:?}",
            report.notes
        );
    }
}

#[test]
fn a_list_of_structs_with_no_fields_and_a_nested_empty_struct_convert() {
    let list = convert_fixture(FOLDER, "es_list.orc", OutputFormat::Jsonl).unwrap();
    assert_eq!(
        list,
        concat!(
            "{\"id\":1,\"l\":[{},{}],\"s\":\"a\"}\n",
            "{\"id\":2,\"l\":null,\"s\":\"b\"}\n",
            "{\"id\":3,\"l\":[],\"s\":\"c\"}\n",
            "{\"id\":4,\"l\":[{},null,{}],\"s\":\"d\"}\n",
            "{\"id\":5,\"l\":[null],\"s\":\"e\"}\n",
        )
    );
    let nested = convert_fixture(FOLDER, "es_nested.orc", OutputFormat::Jsonl).unwrap();
    assert_eq!(
        nested,
        concat!(
            "{\"id\":1,\"s\":{\"k\":{},\"n\":7},\"only\":{\"k\":{}}}\n",
            "{\"id\":2,\"s\":null,\"only\":null}\n",
            "{\"id\":3,\"s\":{\"k\":null,\"n\":8},\"only\":{\"k\":null}}\n",
            "{\"id\":4,\"s\":{\"k\":{},\"n\":null},\"only\":{\"k\":{}}}\n",
        )
    );
}

#[test]
fn a_struct_with_no_fields_spread_over_several_stripes_converts_every_row() {
    let csv = convert_fixture(FOLDER, "es_multistripe.orc", OutputFormat::Csv).unwrap();
    assert_eq!(csv.lines().count(), 2001);
}

#[test]
fn files_with_a_struct_with_no_fields_can_be_inspected() {
    for name in [
        "es.orc",
        "es_list.orc",
        "es_nested.orc",
        "es_multistripe.orc",
    ] {
        let info = inspect_fixture(FOLDER, name).unwrap();
        assert!(info.row_count.unwrap() >= 3, "{name}");
    }
}
