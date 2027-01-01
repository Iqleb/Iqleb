use crate::orc_hardening_support::{assert_damaged, convert_fixture, inspect_fixture};
use iqleb_core::OutputFormat;

const FOLDER: &str = "decimal-layout";
const READABLE: [&str; 3] = [
    "decimal_layout_legacy.orc",
    "decimal_layout_bloom_filter.orc",
    "decimal_layout_legacy_p19_decimal64_version.orc",
];

fn fixture_names() -> Vec<String> {
    let dir = crate::orc_support_files::fixture_path("orc-hardening", FOLDER);
    let mut names: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".orc"))
        .collect();
    names.sort();
    names
}

#[test]
fn files_whose_decimal_streams_prove_a_writer_layout_convert() {
    for name in READABLE {
        let csv = convert_fixture(FOLDER, name, OutputFormat::Csv).unwrap();
        assert_eq!(csv.lines().count(), 4, "{name}: {csv}");
        assert!(inspect_fixture(FOLDER, name).is_ok(), "{name}");
    }
    let csv = convert_fixture(FOLDER, READABLE[0], OutputFormat::Csv).unwrap();
    assert_eq!(
        csv.lines().skip(1).collect::<Vec<_>>(),
        ["0.34", "-1.50", "99.99"]
    );
}

#[test]
fn every_damaged_decimal_layout_is_refused_as_damaged_by_convert_and_inspect() {
    let names = fixture_names();
    assert_eq!(names.len(), 34);
    let damaged: Vec<_> = names
        .iter()
        .filter(|name| !READABLE.contains(&name.as_str()))
        .collect();
    assert_eq!(damaged.len(), 31);
    for name in damaged {
        let error = convert_fixture(FOLDER, name, OutputFormat::Csv)
            .expect_err(&format!("{name} converted"));
        assert_damaged(&error, name);
        let error = inspect_fixture(FOLDER, name).expect_err(&format!("{name} was inspected"));
        assert_damaged(&error, name);
    }
}
