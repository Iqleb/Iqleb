use crate::common::options::options_for;
use crate::common::write_file;
use iqleb_core::{convert, ConvertOptions, OutputFormat};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn unix_second() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

fn wait_two_seconds_on_the_clock() {
    let started = unix_second();
    for _ in 0..500 {
        if unix_second() >= started + 2 {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn convert_into(dir: &Path, name: &str, input: &Path, options: &ConvertOptions) -> PathBuf {
    let output = dir.join(format!("{name}.{}", options.to.extension()));
    convert(input, &output, options, |_| {})
        .unwrap_or_else(|error| panic!("{} to {}: {error}", input.display(), options.to));
    output
}

pub fn assert_all_same_bytes(cases: &[(PathBuf, ConvertOptions)]) {
    let firsts: Vec<_> = cases
        .iter()
        .map(|(input, options)| {
            let dir = tempfile::tempdir().unwrap();
            let output = convert_into(dir.path(), "first", input, options);
            (dir, output)
        })
        .collect();
    wait_two_seconds_on_the_clock();
    for ((input, options), (_dir, first)) in cases.iter().zip(&firsts) {
        let second_dir = tempfile::tempdir().unwrap();
        let copy = second_dir.path().join(input.file_name().unwrap());
        std::fs::copy(input, &copy).unwrap();
        let second = convert_into(second_dir.path(), "second", &copy, options);
        let first = std::fs::read(first).unwrap();
        assert!(!first.is_empty(), "{} wrote nothing", options.to);
        assert!(
            first == std::fs::read(second).unwrap(),
            "{} from {} differs between two conversions",
            options.to,
            input.display()
        );
    }
}

pub fn assert_all_deterministic(inputs: &[PathBuf], to: OutputFormat) {
    let cases: Vec<_> = inputs
        .iter()
        .map(|input| (input.clone(), options_for(to)))
        .collect();
    assert_all_same_bytes(&cases);
}

pub fn assert_deterministic(input: &Path, to: OutputFormat) {
    assert_all_deterministic(&[input.to_path_buf()], to);
}

pub fn wide_csv(dir: &Path) -> PathBuf {
    let header: Vec<String> = (0..24).map(|column| format!("column_{column}")).collect();
    let mut text = header.join(",") + "\n";
    for row in 0..50 {
        let cells: Vec<String> = (0..24)
            .map(|column| match column % 4 {
                0 => format!("{}", row * column),
                1 => format!("{row}.5"),
                2 => format!("\"name, {row}\""),
                _ => format!("2026-03-{:02}", row % 28 + 1),
            })
            .collect();
        text += &(cells.join(",") + "\n");
    }
    write_file(dir, "wide.csv", text)
}

pub fn nested_jsonl(dir: &Path) -> PathBuf {
    let mut text = String::new();
    for row in 0..30 {
        let members: Vec<String> = (0..16)
            .map(|key| format!("\"key_{key}\":{}", row + key))
            .collect();
        text += &format!(
            "{{\"id\":{row},\"object\":{{{}}},\"list\":[{{\"b\":1,\"a\":\"x\"}}],\"extra_{}\":true}}\n",
            members.join(","),
            row % 7
        );
    }
    write_file(dir, "nested.jsonl", text)
}

pub fn tabular_is_deterministic(to: OutputFormat) {
    let dir = tempfile::tempdir().unwrap();
    assert_all_deterministic(&[wide_csv(dir.path()), nested_jsonl(dir.path())], to);
}

pub fn fixture(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(relative)
}
