use std::path::{Path, PathBuf};

use iqleb_core::{convert, ConvertOptions, OutputFormat};

use super::support::{entries, fixture, CODECS};

fn entry_name(input: &Path, stands_alone: bool) -> String {
    let dir = tempfile::tempdir().unwrap();
    let archive = dir.path().join("packed.zip");
    let options = ConvertOptions {
        to: OutputFormat::Zip,
        input_stands_alone: stands_alone,
        ..ConvertOptions::default()
    };
    convert(input, &archive, &options, |_| {}).unwrap();
    entries(&archive).remove(0).0
}

fn gzip(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/gzip")
        .join(name)
}

#[test]
fn a_compressed_input_without_a_name_gives_an_entry_named_data() {
    for codec in CODECS {
        let input = fixture(&codec.fixture());
        assert_eq!(entry_name(&input, true), "data", "{codec:?}");
        assert_eq!(entry_name(&input, false), "data.csv", "{codec:?}");
    }
    let input = gzip("gzip-anonymous.gz");
    assert_eq!(entry_name(&input, true), "data");
    assert_eq!(entry_name(&input, false), "gzip-anonymous");
}

#[test]
fn a_name_stored_in_a_gzip_file_stays_the_entry_name() {
    let input = gzip("gzip-named.csv.gz");
    assert_eq!(entry_name(&input, true), entry_name(&input, false));
    assert_ne!(entry_name(&input, true), "data");
}
