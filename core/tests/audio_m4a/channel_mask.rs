use super::support::*;
use crate::audio_formats::wav_container::mask_and_data;

fn wav_mask_from_m4a(channels: u8) -> u32 {
    let alac = Alac {
        rate: 48_000,
        channels,
        depth: 16,
        frame_length: 256,
    };
    let frames: Vec<Vec<i32>> = (0..300)
        .map(|frame| {
            (0..i32::from(channels))
                .map(|c| (c + 1) * 1000 + frame % 97)
                .collect()
        })
        .collect();
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "in.m4a", &M4a::new(alac, &frames).build());
    let output = dir.path().join("out.wav");
    run(&input, &output, iqleb_core::OutputFormat::Wav).unwrap();
    mask_and_data(&output).0
}

#[test]
fn four_channel_alac_is_labelled_front_left_front_right_centre_back_centre() {
    assert_eq!(wav_mask_from_m4a(4), 0x107);
}

#[test]
fn other_alac_channel_counts_keep_their_standard_masks() {
    for (channels, mask) in [(3, 0x7), (5, 0x37), (6, 0x3F), (7, 0x13F), (8, 0xFF)] {
        assert_eq!(wav_mask_from_m4a(channels), mask, "{channels} channels");
    }
}
