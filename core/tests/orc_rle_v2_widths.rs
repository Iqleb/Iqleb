use crate::orc_hardening_support::{
    assert_damaged, convert_fixture, inspect_fixture, read_fixture,
};
use iqleb_core::OutputFormat;

const FOLDER: &str = "rle-v2";
const DAMAGED_WIDTHS: [&str; 5] = [
    "rle_v2_smallint_width_24.orc",
    "rle_v2_smallint_width_32.orc",
    "rle_v2_smallint_width_64.orc",
    "rle_v2_int_width_40.orc",
    "rle_v2_int_width_64.orc",
];

#[test]
fn patched_base_runs_with_outliers_convert_in_narrow_columns() {
    for kind in ["smallint", "int"] {
        let csv =
            convert_fixture(FOLDER, &format!("rle_v2_{kind}.orc"), OutputFormat::Csv).unwrap();
        assert_eq!(
            csv,
            read_fixture(FOLDER, &format!("rle_v2_{kind}.csv")),
            "{kind}"
        );
        let info = inspect_fixture(FOLDER, &format!("rle_v2_{kind}.orc")).unwrap();
        assert_eq!(info.row_count, Some(100), "{kind}");
    }
}

#[test]
fn a_patched_base_width_beyond_the_column_width_is_refused() {
    for name in DAMAGED_WIDTHS {
        let error = convert_fixture(FOLDER, name, OutputFormat::Csv).expect_err(name);
        assert_damaged(&error, name);
        let error = inspect_fixture(FOLDER, name).expect_err(name);
        assert_damaged(&error, name);
    }
}
