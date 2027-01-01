use iqleb_core::OutputFormat;

use super::support::*;

#[test]
fn a_flipped_byte_anywhere_in_flac_audio_is_refused() {
    let file = flac_file(2, 12_000);
    let start = flac_audio_start(&file);
    let mut at = start;
    while at < file.len() {
        let mut damaged = file.clone();
        damaged[at] ^= 0x10;
        assert_refused(&convert_bytes(&damaged, "flac", OutputFormat::Wav), "flac");
        at += 61;
    }
    let mut last = file.clone();
    *last.last_mut().unwrap() ^= 1;
    assert_refused(&convert_bytes(&last, "flac", OutputFormat::Aiff), "flac");
}

#[test]
fn a_corrupt_frame_in_the_middle_publishes_nothing_for_every_target() {
    let file = flac_file(2, 40_000);
    let middle = flac_audio_start(&file) + (file.len() - flac_audio_start(&file)) / 2;
    let mut damaged = file.clone();
    damaged[middle] ^= 0xFF;
    assert_refused_everywhere(&damaged, "flac");
}

#[test]
fn a_flipped_byte_in_flac_metadata_converts_or_is_refused_cleanly() {
    let file = flac_file(2, 3_000);
    for at in 4..flac_audio_start(&file) {
        let mut damaged = file.clone();
        damaged[at] ^= 0x41;
        assert_every_route_clean(&damaged, "flac");
    }
}

#[test]
fn flipped_bytes_in_wav_and_aiff_sample_data_convert_with_the_same_length() {
    for (file, extension) in [(wav_file(2, 5_000), "wav"), (aiff_file(2, 5_000), "aiff")] {
        let honest = convert_bytes(&file, extension, OutputFormat::Flac)
            .output
            .unwrap();
        let mut damaged = file.clone();
        let middle = file.len() / 2;
        damaged[middle] ^= 0xFF;
        let outcome = convert_bytes(&damaged, extension, OutputFormat::Flac);
        let output = outcome.output.expect("sample data has no checksum to fail");
        assert_ne!(output, honest);
        assert_eq!(flac_streaminfo(&output).3, flac_streaminfo(&honest).3);
    }
}

#[test]
fn a_flipped_byte_in_every_wav_and_aiff_header_byte_is_clean() {
    for (file, extension, header) in [(wav_file(1, 40), "wav", 48), (aiff_file(1, 40), "aiff", 64)]
    {
        for at in 0..header {
            let mut damaged = file.clone();
            damaged[at] ^= 0xA5;
            assert_every_route_clean(&damaged, extension);
        }
    }
}
