use std::path::Path;

use iqleb_core::{ConvertOptions, OutputFormat};

use super::support::{run, run_with};

const KIND: &str = "audioEndMissing";
const END_OF_STREAM: u8 = 4;

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/ogg-vorbis")
            .join(name),
    )
    .unwrap()
}

fn page_starts(bytes: &[u8]) -> Vec<usize> {
    let mut starts = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        starts.push(at);
        let segments = usize::from(bytes[at + 26]);
        let lacing = &bytes[at + 27..at + 27 + segments];
        at += 27 + segments + lacing.iter().map(|&lace| usize::from(lace)).sum::<usize>();
    }
    starts
}

fn cut_before_the_last_page() -> Vec<u8> {
    let mut bytes = fixture("stereo-tagged.ogg");
    let last = *page_starts(&bytes).last().unwrap();
    assert_ne!(bytes[last + 5] & END_OF_STREAM, 0);
    bytes.truncate(last);
    bytes
}

#[test]
fn an_ogg_file_without_its_last_page_converts_with_a_note() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["cut.ogg", "cut.oga"] {
        let input = dir.path().join(name);
        std::fs::write(&input, cut_before_the_last_page()).unwrap();
        let report = run(&input, &dir.path().join("out.wav"), OutputFormat::Wav).unwrap();
        assert!(
            report
                .note_details
                .iter()
                .any(|detail| detail.kind.code() == KIND && detail.kind.is_loss()),
            "{:?}",
            report.notes
        );
        assert!(
            report
                .notes
                .iter()
                .any(|note| note.contains("the end is missing")),
            "{:?}",
            report.notes
        );
    }
}

#[test]
fn a_missing_end_is_refused_with_fail_on_loss() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("cut.ogg");
    let output = dir.path().join("out.flac");
    std::fs::write(&input, cut_before_the_last_page()).unwrap();
    let options = ConvertOptions {
        to: OutputFormat::Flac,
        fail_on_loss: true,
        ..Default::default()
    };
    let error = run_with(&input, &output, &options).unwrap_err();
    assert!(error.to_string().contains(KIND), "{error}");
    assert!(!output.exists());
}

#[test]
fn a_whole_ogg_file_gets_no_note_about_its_end() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["stereo-tagged.ogg", "mono-22050.oga"] {
        let input = dir.path().join(name);
        std::fs::write(&input, fixture(name)).unwrap();
        let report = run(&input, &dir.path().join("out.wav"), OutputFormat::Wav).unwrap();
        assert!(
            report
                .note_details
                .iter()
                .all(|detail| detail.kind.code() != KIND),
            "{name}: {:?}",
            report.notes
        );
    }
}
