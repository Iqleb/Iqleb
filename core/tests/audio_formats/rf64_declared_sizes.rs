use iqleb_core::OutputFormat;

use super::support::{names, rf64_file, run, signal, wav, Depth};

#[test]
fn an_rf64_ds64_size_that_saturates_the_chunk_offset_is_refused() {
    let data = signal(Depth::S16, 2, 100);
    for declared in [u64::MAX, u64::MAX - 1] {
        for target in [OutputFormat::Aiff, OutputFormat::Flac] {
            let dir = tempfile::tempdir().unwrap();
            let input = dir.path().join("a.wav");
            std::fs::write(&input, rf64_file(declared, u32::MAX, &data)).unwrap();
            let output = dir.path().join("b.out");
            let error = run(&input, &output, target).unwrap_err().to_string();
            assert!(error.contains("declares"), "{declared} {target:?}: {error}");
            assert!(names(dir.path()).iter().all(|name| name == "a.wav"));
        }
    }
}

#[test]
fn an_empty_data_chunk_header_ending_exactly_at_the_end_of_the_file_is_found() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("a.wav");
    std::fs::write(&input, wav(8_000, 1, Depth::S16, &[])).unwrap();
    let output = dir.path().join("a.aiff");
    let error = run(&input, &output, OutputFormat::Aiff).unwrap_err();
    assert!(format!("{error:?}").contains("EmptyInput"), "{error:?}");
}

#[test]
fn a_data_chunk_header_cut_one_byte_short_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("a.wav");
    let mut file = wav(8_000, 1, Depth::S16, &[]);
    file.pop();
    std::fs::write(&input, file).unwrap();
    let output = dir.path().join("a.aiff");
    let error = run(&input, &output, OutputFormat::Aiff)
        .unwrap_err()
        .to_string();
    assert!(error.contains("no data chunk"), "{error}");
    assert!(!output.exists());
}

#[test]
fn an_rf64_data_chunk_that_saturates_the_offset_is_refused_without_reading_its_samples_as_chunks() {
    let mut data = b"fmt ".to_vec();
    data.extend(2_u32.to_le_bytes());
    data.extend([0, 0]);
    data.extend([0; 6]);
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("a.wav");
    std::fs::write(&input, rf64_file(u64::MAX, u32::MAX, &data)).unwrap();
    let output = dir.path().join("b.aiff");
    let error = run(&input, &output, OutputFormat::Aiff)
        .unwrap_err()
        .to_string();
    assert!(error.contains("declares"), "{error}");
}
