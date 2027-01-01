use iqleb_core::OutputFormat;

use super::support::*;

#[test]
fn a_wav_data_chunk_declaring_far_more_than_the_file_is_refused() {
    for size in [0x7FFF_FFFF, 0xFFFF_FFFE, 0x8000_0000, 4_000_000] {
        let file = with_wav_data_size(wav_file(2, 500), size);
        assert_refused_everywhere(&file, "wav");
    }
}

#[test]
fn an_rf64_ds64_size_far_larger_than_the_file_is_refused() {
    let data = signal(Depth::S16, 2, 200);
    for size in [1 << 63, 1 << 40, data.len() as u64 + 4] {
        let file = rf64_file(size, u32::MAX, &data);
        assert_refused_everywhere(&file, "wav");
    }
}

#[test]
fn an_rf64_whose_ds64_size_matches_the_data_converts() {
    let data = signal(Depth::S16, 2, 200);
    let file = rf64_file(data.len() as u64, u32::MAX, &data);
    for to in targets("wav") {
        assert!(convert_bytes(&file, "wav", to).result.is_ok());
    }
}

#[test]
fn an_rf64_without_a_ds64_chunk_before_its_data_is_refused() {
    let mut file = wav_file(2, 100);
    file[..4].copy_from_slice(b"RF64");
    let file = with_wav_data_size(file, u32::MAX);
    assert_refused_everywhere(&file, "wav");
}

#[test]
fn an_aiff_declaring_more_frames_than_its_sound_chunk_holds_is_refused() {
    for frames in [u32::MAX, 0x8000_0000, 100_000_000, 501] {
        let data = swapped(&signal(Depth::S16, 2, 500), 2);
        let file = aiff_with(RATE_44100, 2, frames, 16, None, &[], &data);
        assert_refused_everywhere(&file, "aiff");
        let outcome = convert_bytes(&file, "aiff", OutputFormat::Wav);
        assert_eq!(outcome.result.unwrap_err().kind(), "read-failed");
    }
}

#[test]
fn an_aiff_sound_chunk_offset_beyond_the_file_is_refused() {
    let mut file = aiff_file(2, 100);
    let ssnd = position_of(&file, b"SSND");
    file[ssnd + 8..ssnd + 12].copy_from_slice(&u32::MAX.to_be_bytes());
    assert_refused_everywhere(&file, "aiff");
}

#[test]
fn a_flac_declaring_far_more_samples_than_it_holds_is_refused() {
    for total in [FLAC_TOTAL_MASK, 1 << 35, 1 << 33, 1 << 20] {
        let file = with_flac_streaminfo(flac_file(2, 2_000), |packed| {
            packed & !FLAC_TOTAL_MASK | total
        });
        assert_refused_everywhere(&file, "flac");
    }
}

#[test]
fn a_flac_declaring_fewer_samples_than_it_holds_is_refused() {
    let file = with_flac_streaminfo(flac_file(2, 8_000), |packed| {
        packed & !FLAC_TOTAL_MASK | 100
    });
    assert_refused_everywhere(&file, "flac");
}

#[test]
fn a_flac_with_an_undeclared_length_still_converts_every_frame() {
    let file = with_flac_streaminfo(flac_file(2, 9_000), |packed| packed & !FLAC_TOTAL_MASK);
    let outcome = convert_bytes(&file, "flac", OutputFormat::Wav);
    assert_eq!(parse_wav(&outcome.output.unwrap()).data.len(), 9_000 * 4);
    assert!(convert_bytes(&file, "flac", OutputFormat::Aiff)
        .result
        .is_ok());
}
