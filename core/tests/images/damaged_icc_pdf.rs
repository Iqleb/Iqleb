use super::icc_fixtures::{rgb_profile, tagged_jpeg};
use crate::common::options::options_for;
use iqleb_core::{convert, OutputFormat};

fn pdf_of(dir: &std::path::Path, profile: &[u8]) -> Vec<u8> {
    let input = dir.join("tagged.jpg");
    std::fs::write(&input, tagged_jpeg(profile)).unwrap();
    let output = dir.join("out.pdf");
    let options = options_for(OutputFormat::Pdf);
    convert(&input, &output, &options, |_| {}).unwrap();
    std::fs::read(&output).unwrap()
}

fn has_icc(pdf: &[u8]) -> bool {
    pdf.windows(9).any(|window| window == b"/ICCBased")
}

#[test]
fn a_valid_profile_reaches_the_pdf_and_a_damaged_one_does_not() {
    let dir = tempfile::tempdir().unwrap();
    let valid = rgb_profile();
    assert!(has_icc(&pdf_of(dir.path(), &valid)));
    let mut no_signature = valid.clone();
    no_signature[36..40].copy_from_slice(b"xxxx");
    let mut wrong_size = valid.clone();
    wrong_size[..4].copy_from_slice(&99_999_999u32.to_be_bytes());
    for damaged in [
        valid[..200].to_vec(),
        valid[..60].to_vec(),
        no_signature,
        wrong_size,
    ] {
        assert!(!has_icc(&pdf_of(dir.path(), &damaged)));
    }
}
