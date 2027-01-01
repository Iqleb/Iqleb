use crate::orc_hardening_support::{convert_fixture, inspect_fixture, DAMAGED};
use iqleb_core::OutputFormat;

const FOLDER: &str = "null-root-union";

#[test]
fn rows_that_are_null_at_the_root_read_as_null_cells_and_leave_the_other_rows_in_place() {
    let csv = convert_fixture(FOLDER, "null_root_rows.orc", OutputFormat::Csv).unwrap();
    assert_eq!(csv, "id,name\n1,a\n,\n3,c\n,\n5,\n6,f\n");
    let jsonl = convert_fixture(FOLDER, "null_root_rows.orc", OutputFormat::Jsonl).unwrap();
    assert_eq!(
        jsonl,
        concat!(
            "{\"id\":1,\"name\":\"a\"}\n",
            "{\"id\":null,\"name\":null}\n",
            "{\"id\":3,\"name\":\"c\"}\n",
            "{\"id\":null,\"name\":null}\n",
            "{\"id\":5,\"name\":null}\n",
            "{\"id\":6,\"name\":\"f\"}\n"
        )
    );
}

#[test]
fn inspect_counts_the_null_root_rows() {
    let info = inspect_fixture(FOLDER, "null_root_rows.orc").unwrap();
    assert_eq!(info.row_count, Some(6));
}

#[test]
fn a_union_column_written_by_orc_cpp_is_refused_as_a_union_and_not_as_damage() {
    let message = convert_fixture(FOLDER, "union_int_string.orc", OutputFormat::Csv)
        .unwrap_err()
        .to_string();
    assert!(
        message.contains("uses an Arrow type (a union) that Iqleb can't convert yet"),
        "{message}"
    );
    assert!(!message.contains(DAMAGED), "{message}");
}
