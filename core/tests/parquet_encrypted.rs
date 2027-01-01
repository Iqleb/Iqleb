use crate::common::options::options_for;
use iqleb_core::{convert, inspect, IqlebError, OutputFormat};
use std::path::Path;

const TRAILER_LENGTH: usize = 4;
const SIGNATURE_LENGTH: usize = 28;
const ENCRYPTION_ALGORITHM: [u8; 5] = [0x7C, 0x1C, 0x00, 0x00, 0x00];
const ENCRYPTED_COLUMN: [u8; 10] = [0x39, 0x1C, 0x19, 0x1C, 0x8C, 0x00, 0x00, 0x00, 0x00, 0x00];

fn with_trailer(body: &[u8], magic: &[u8; 4]) -> Vec<u8> {
    let mut file = magic.to_vec();
    file.extend(body);
    file.extend((body.len() as u32).to_le_bytes());
    file.extend(magic);
    file
}

fn plaintext_footer(fields: &[u8], signature: usize) -> Vec<u8> {
    let mut footer = vec![0x15, 0x02];
    footer.extend(fields);
    footer.extend(vec![0xAB; signature]);
    with_trailer(&footer, b"PAR1")
}

fn assert_encrypted_refusal(error: IqlebError, name: &str) {
    assert_eq!(error.kind(), "document-refused", "{error}");
    let text = error.to_string();
    assert!(text.contains(name), "{text}");
    assert!(text.contains("(encrypted at "), "{text}");
    assert!(
        text.contains("Iqleb reads only unencrypted Parquet"),
        "{text}"
    );
    for forbidden in ["isn't valid", "bad data", "feature is disabled"] {
        assert!(!text.contains(forbidden), "{forbidden}: {text}");
    }
}

fn assert_every_entry_point_refuses(dir: &Path, name: &str, bytes: &[u8]) {
    let input = dir.join(name);
    std::fs::write(&input, bytes).unwrap();
    let output = dir.join("out.csv");
    let options = options_for(OutputFormat::Csv);
    let error = convert(&input, &output, &options, |_| {}).expect_err("convert");
    assert_encrypted_refusal(error, name);
    assert!(!output.exists());
    assert_encrypted_refusal(inspect(&input, None).expect_err("inspect"), name);
}

#[test]
fn an_encrypted_footer_is_refused_as_encrypted() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = with_trailer(&[0x5A; 40], b"PARE");
    assert_every_entry_point_refuses(dir.path(), "enc_footer.parquet", &bytes);
}

#[test]
fn an_encrypted_footer_with_a_lying_length_is_refused_as_encrypted() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = with_trailer(&[0x5A; 40], b"PARE");
    let at = bytes.len() - 8;
    bytes[at..at + TRAILER_LENGTH].copy_from_slice(&u32::MAX.to_le_bytes());
    assert_every_entry_point_refuses(dir.path(), "lie.parquet", &bytes);
}

#[test]
fn a_plaintext_footer_with_an_encryption_algorithm_is_refused_as_encrypted() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = plaintext_footer(&ENCRYPTION_ALGORITHM, SIGNATURE_LENGTH);
    assert_every_entry_point_refuses(dir.path(), "enc_plain.parquet", &bytes);
}

#[test]
fn a_plaintext_footer_with_encrypted_column_metadata_is_refused_as_encrypted() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = plaintext_footer(&ENCRYPTED_COLUMN, 0);
    assert_every_entry_point_refuses(dir.path(), "enc_column.parquet", &bytes);
}

#[test]
fn a_structural_error_after_the_encryption_algorithm_is_still_refused_as_encrypted() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = plaintext_footer(&ENCRYPTION_ALGORITHM[..4], 0);
    assert_every_entry_point_refuses(dir.path(), "enc_damaged.parquet", &bytes);
}
