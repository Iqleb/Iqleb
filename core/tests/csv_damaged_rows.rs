use crate::common::cut_file::assert_cut_is_seen;
use crate::common::unqueued::convert;
use crate::common::{parallel, write_file};
use iqleb_core::{inspect, ConvertOptions, IqlebError, OutputFormat};
use std::path::Path;

const LIBRARY_TEXT: [&str; 3] = ["Csv error", "incorrect number of fields", "unequal lengths"];

fn valid_csv() -> Vec<u8> {
    let mut text = String::from("name,city,team,note\n");
    for row in 0..40 {
        text.push_str(&format!(
            "person{row},town{row},team{},word{row}\n",
            row % 5
        ));
    }
    text.into_bytes()
}

fn refusals(dir: &Path, bytes: &[u8]) -> Vec<IqlebError> {
    let path = write_file(dir, "damaged.csv", bytes);
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };
    let converted = convert(&path, &dir.join("out.jsonl"), &options, |_| {});
    let inspected = inspect(&path, None);
    converted.err().into_iter().chain(inspected.err()).collect()
}

fn assert_iqleb_wording(error: &IqlebError, what: &str) {
    let text = error.to_string();
    for library in LIBRARY_TEXT {
        assert!(!text.contains(library), "{what}: {text}");
    }
    let fields = error.fields();
    assert!(
        !fields.contains(&("detailTag", "foreign".to_string())),
        "{what}: {text}"
    );
}

#[test]
fn seeded_byte_flips_and_cuts_of_a_small_csv_never_get_library_text() {
    let valid = valid_csv();
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let mut damaged = Vec::new();
    for at in 0..valid.len() {
        for value in [b',', b'\n', (next() & 0xFF) as u8] {
            let mut bytes = valid.clone();
            bytes[at] = value;
            damaged.push((format!("byte {at} set to {value}"), bytes));
        }
    }
    for length in 0..valid.len() {
        damaged.push((format!("cut at {length}"), valid[..length].to_vec()));
    }
    let pieces: Vec<_> = damaged.chunks(32).collect();
    parallel::for_each(&pieces, |piece| {
        let dir = tempfile::tempdir().unwrap();
        for (what, bytes) in *piece {
            let errors = refusals(dir.path(), bytes);
            if let Some(length) = what.strip_prefix("cut at ").and_then(|s| s.parse().ok()) {
                assert_cut_is_seen("csv", &valid, length, !errors.is_empty());
            }
            for error in errors {
                assert_iqleb_wording(&error, what);
            }
        }
    });
}
