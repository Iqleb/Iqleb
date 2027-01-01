use iqleb_core::{convert, IqlebError, OutputFormat};

use super::support::fixture;
use crate::common::options::options_for;

#[test]
fn a_compressed_output_name_is_refused_before_the_video_is_read() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("out.wav.gz");
    let options = options_for(OutputFormat::Wav);
    let result = convert(&fixture("mkv-h264-flac.mkv"), &output, &options, |_| {});
    assert!(matches!(
        result,
        Err(IqlebError::UnsupportedCompressedOutput { .. })
    ));
    assert!(!output.exists());
}
