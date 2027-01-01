use std::path::Path;

use iqleb_formats::{InputFormat, OutputFormat};
use iqleb_shell_ext::menu::{every_input_allows, offers, opens_in_excel};

fn input(name: &str) -> InputFormat {
    InputFormat::from_path(Path::new(name)).unwrap()
}

#[test]
fn one_parquet_sqlite_or_json_file_opens_in_excel() {
    for name in [
        "a.parquet",
        "a.db",
        "a.sqlite",
        "a.sqlite3",
        "a.json",
        "a.json.gz",
    ] {
        assert!(opens_in_excel(&[input(name)]), "{name}");
        assert!(every_input_allows(&[input(name)], OutputFormat::Xlsx));
    }
    for name in ["a.csv", "a.jsonl", "a.xlsx", "a.geojson", "a.gpkg", "a.txt"] {
        assert!(!opens_in_excel(&[input(name)]), "{name}");
    }
}

#[test]
fn a_selection_of_several_files_does_not() {
    let json = input("a.json");
    assert!(!opens_in_excel(&[json, json]));
    assert!(!opens_in_excel(&[]));
}

#[test]
fn the_types_with_extra_items_fit_in_a_registry_submenu() {
    for name in ["a.txt", "a.json", "a.parquet", "a.db"] {
        let input = input(name);
        let targets = OutputFormat::ALL
            .into_iter()
            .filter(|&to| offers(input, to))
            .count();
        assert!(
            targets + usize::from(opens_in_excel(&[input])) <= 16,
            "{input:?}"
        );
    }
}
