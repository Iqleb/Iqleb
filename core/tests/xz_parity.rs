use crate::common::options::options_for;
use crate::common::{convert_to, write_file};
use iqleb_core::{convert, OutputFormat};
use std::path::{Path, PathBuf};

const CSV: &str = "id,name,score\n1,Amina,87.5\n2,Omar,63.25\n3,Sara,91.0\n";
const JSONL: &str = "{\"id\":1,\"name\":\"Amina\",\"score\":87.5}\n{\"id\":2,\"name\":\"Omar\",\"score\":63.25}\n{\"id\":3,\"name\":\"Sara\",\"score\":91.0}\n";

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/xz-parity")
        .join(name)
}

fn jsonl_of(input: &Path) -> String {
    std::fs::read_to_string(convert_to(input, OutputFormat::Jsonl)).unwrap()
}

#[test]
fn golden_concatenated_xz_and_lzma_alone_files_decode_to_the_pinned_rows() {
    let dir = tempfile::tempdir().unwrap();
    let plain = write_file(dir.path(), "plain.csv", CSV);
    assert_eq!(jsonl_of(&plain), JSONL);
    for name in ["multi_stream.csv.xz", "data.csv.lzma"] {
        let golden = dir.path().join(name);
        std::fs::copy(fixture(name), &golden).unwrap();
        assert_eq!(jsonl_of(&golden), JSONL, "{name}");
    }
}

#[test]
fn xz_and_lzma_outputs_decode_back_to_the_same_rows() {
    let dir = tempfile::tempdir().unwrap();
    let plain = write_file(dir.path(), "plain.csv", CSV);
    let options = options_for(OutputFormat::Tsv);
    for (name, magic) in [
        ("round.tsv.xz", &[0xFD, b'7', b'z', b'X', b'Z', 0x00][..]),
        ("round.tsv.lzma", &[0x5D][..]),
    ] {
        let encoded = dir.path().join(name);
        convert(&plain, &encoded, &options, |_| {}).expect("convert");
        assert!(
            std::fs::read(&encoded).unwrap().starts_with(magic),
            "{name}"
        );
        assert_eq!(jsonl_of(&encoded), JSONL, "{name}");
    }
}
