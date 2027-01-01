use super::super::audio_m4a::support::{fixture_sample, frames_of, pcm_bytes, verbatim_packet};
use super::caf_codecs::pakt;
use super::packet_tables::alac;
use super::support::*;

const FRAME_LENGTH: u32 = 16;
const FRAMES: usize = 40;
const PACKETS: i64 = 3;

fn written_by_ffmpeg(valid: i64, remainder: i32) -> (Vec<u8>, Vec<Vec<i32>>) {
    let frames = frames_of(2, FRAMES, 16, fixture_sample);
    let packets: Vec<Vec<u8>> = frames
        .chunks(FRAME_LENGTH as usize)
        .map(|part| verbatim_packet(&alac(), part))
        .collect();
    let sizes: Vec<u32> = packets.iter().map(|packet| packet.len() as u32).collect();
    let file = caf_file(&[
        caf_chunk(
            b"desc",
            &caf_desc(44_100.0, b"alac", 0, 0, FRAME_LENGTH, 2, 0),
        ),
        caf_chunk(b"kuki", &alac().cookie()),
        caf_data(&packets.concat()),
        pakt(valid, 0, remainder, &sizes),
    ]);
    (file, frames)
}

#[test]
fn a_valid_frame_count_that_includes_the_last_packets_padding_ends_at_the_last_packet() {
    let (file, frames) = written_by_ffmpeg(PACKETS * i64::from(FRAME_LENGTH), 0);
    assert_eq!(to_wav(&file, "caf").unwrap().data, pcm_bytes(&frames, 16));
}

#[test]
fn a_packet_table_that_states_the_padding_decodes_every_frame() {
    let padding = (PACKETS * i64::from(FRAME_LENGTH)) as i32 - FRAMES as i32;
    let (file, frames) = written_by_ffmpeg(FRAMES as i64, padding);
    assert_eq!(to_wav(&file, "caf").unwrap().data, pcm_bytes(&frames, 16));
}
