use crate::common::options::options_for;
use crate::common::{inspect, schema_of};
use crate::orc_support_files::{copy_to, disagreements, fixture_path, orc_to_csv};

#[test]
fn decimal64_v2_file_converts_with_the_values_pyarrow_reads() {
    let dir = tempfile::tempdir().unwrap();
    let orc = copy_to(
        dir.path(),
        &fixture_path("orc-decimals", "decimal64_v2.orc"),
    );
    let expected = [
        "a,b,c,d,e",
        "17292380420,24,36164.16,0.03,0.01",
        "17292380421,38,63351.70,0.08,0.01",
        "17292380421,28,42673.96,0.09,0.06",
        "17292380421,40,76677.60,0.05,0.04",
        "17292380421,2,2096.48,0.07,0.07",
        "17292380421,42,45284.82,0.07,0.05",
        "17292380421,10,18572.90,0.01,0.08",
        "17292380422,12,14836.80,0.09,0.06",
        "17292380422,41,82152.52,0.07,0.02",
        "17292380422,38,47240.84,0.10,0.00",
        "",
    ]
    .join("\n");
    assert_eq!(orc_to_csv(&orc), expected);
}

#[test]
fn decimal64_v2_file_can_be_inspected() {
    let dir = tempfile::tempdir().unwrap();
    let orc = copy_to(
        dir.path(),
        &fixture_path("orc-decimals", "decimal64_v2.orc"),
    );
    let info = inspect(&orc);
    let names: Vec<_> = schema_of(&info).into_iter().map(|(name, _)| name).collect();
    assert_eq!(names, ["a", "b", "c", "d", "e"]);
    assert_eq!(info.row_count, Some(10));
    assert_eq!(info.sample.len(), 10);
}

#[test]
fn committed_pyorc_decimals_of_every_narrow_precision_match_what_pyarrow_reads() {
    let dir = fixture_path("orc-generated", "");
    let (checked, wrong) = disagreements(&dir, "dec_");
    assert!(checked >= 6, "only {checked} decimal fixtures found");
    assert!(wrong.is_empty(), "wrong decimals in {wrong:?}");
}

#[test]
fn a_decimal_whose_declared_scale_is_far_above_its_precision_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let orc = copy_to(
        dir.path(),
        &fixture_path("orc-decimals", "precision18_scale200.orc"),
    );
    let options = options_for(iqleb_core::OutputFormat::Csv);
    let error = iqleb_core::convert(&orc, &dir.path().join("out.csv"), &options, |_| {})
        .expect_err("a scale of 200 on an 18-digit decimal is damage");
    assert!(error.to_string().contains("could not decode"), "{error}");
}
