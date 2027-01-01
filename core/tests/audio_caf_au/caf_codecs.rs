use iqleb_core::OutputFormat;

use super::super::audio_m4a::support::{pcm_bytes, stereo, verbatim_packet, Alac};
use super::support::*;

pub(super) fn vlq(mut value: u32) -> Vec<u8> {
    let mut out = vec![(value & 0x7F) as u8];
    value >>= 7;
    while value > 0 {
        out.insert(0, (value & 0x7F) as u8 | 0x80);
        value >>= 7;
    }
    out
}

pub(super) fn pakt(valid: i64, priming: i32, remainder: i32, sizes: &[u32]) -> Vec<u8> {
    let mut body = (sizes.len() as i64).to_be_bytes().to_vec();
    body.extend(valid.to_be_bytes());
    body.extend(priming.to_be_bytes());
    body.extend(remainder.to_be_bytes());
    sizes.iter().for_each(|size| body.extend(vlq(*size)));
    caf_chunk(b"pakt", &body)
}

pub(super) fn alac_caf(alac: Alac, frames: &[Vec<i32>], priming: u32, wrapped: bool) -> Vec<u8> {
    let length = alac.frame_length as usize;
    let packets: Vec<Vec<u8>> = frames
        .chunks(length)
        .map(|part| verbatim_packet(&alac, part))
        .collect();
    let sizes: Vec<u32> = packets.iter().map(|packet| packet.len() as u32).collect();
    let remainder = (packets.len() * length - frames.len()) as i32;
    let valid = frames.len() as i64 - i64::from(priming);
    let desc = caf_desc(
        f64::from(alac.rate),
        b"alac",
        u32::from(alac.depth) / 4 + 1,
        0,
        alac.frame_length,
        u32::from(alac.channels),
        0,
    );
    let mut cookie = alac.cookie();
    if wrapped {
        let mut atom = 36_u32.to_be_bytes().to_vec();
        atom.extend(b"alac");
        atom.extend(0_u32.to_be_bytes());
        atom.extend(cookie);
        cookie = atom;
    }
    caf_file(&[
        caf_chunk(b"desc", &desc),
        caf_chunk(b"kuki", &cookie),
        pakt(valid, priming as i32, remainder, &sizes),
        caf_data(&packets.concat()),
    ])
}

#[test]
fn alac_in_caf_decodes_to_the_exact_samples() {
    let (alac, frames) = stereo(2_500);
    for wrapped in [false, true] {
        let file = alac_caf(alac, &frames, 0, wrapped);
        let wav = to_wav(&file, "caf").unwrap();
        assert_eq!(wav.data, pcm_bytes(&frames, 16), "wrapped={wrapped}");
        assert_eq!((wav.rate, wav.channels, wav.bits), (44_100, 2, 16));
    }
}

#[test]
fn priming_and_remainder_frames_are_trimmed() {
    let (alac, frames) = stereo(2_500);
    let file = alac_caf(alac, &frames, 700, false);
    let wav = to_wav(&file, "caf").unwrap();
    assert_eq!(wav.data, pcm_bytes(&frames[700..], 16));
}

#[test]
fn alac_in_caf_converts_to_flac_and_caf() {
    let (alac, frames) = stereo(1_500);
    let file = alac_caf(alac, &frames, 0, false);
    let expected = pcm_bytes(&frames, 16);
    for to in [OutputFormat::Flac, OutputFormat::Caf] {
        let output = convert_to(&file, "caf", to).unwrap();
        assert_eq!(
            to_wav(&output, extension(to)).unwrap().data,
            expected,
            "{to:?}"
        );
    }
}

fn flac_caf(total_in_streaminfo: bool, with_pakt: bool) -> (Vec<u8>, Vec<u8>) {
    let samples = signal(Depth::S16, 2, 6_000);
    let dir = tempfile::tempdir().unwrap();
    let flac = flac_from_wav(dir.path(), &wav(44_100, 2, Depth::S16, &samples), 5);
    let mut streaminfo = flac_blocks(&flac).remove(0).1;
    if !total_in_streaminfo {
        let packed = u64::from_be_bytes(streaminfo[10..18].try_into().unwrap()) & !FLAC_TOTAL_MASK;
        streaminfo[10..18].copy_from_slice(&packed.to_be_bytes());
    }
    let mut cookie = b"fLaC".to_vec();
    cookie.extend(flac_block(0, true, &streaminfo));
    let desc = caf_desc(44_100.0, b"flac", 0, 0, 4096, 2, 16);
    let mut chunks = vec![caf_chunk(b"desc", &desc), caf_chunk(b"kuki", &cookie)];
    if with_pakt {
        chunks.push(pakt(6_000, 0, 0, &[]));
    }
    chunks.push(caf_data(&flac[flac_audio_start(&flac)..]));
    chunks.push(caf_chunk(b"zzzz", b"trailing"));
    (caf_file(&chunks), samples)
}

#[test]
fn flac_in_caf_decodes_to_the_exact_samples_wherever_its_length_is_stated() {
    for (in_streaminfo, in_pakt) in [(true, false), (false, true), (false, false)] {
        let (file, samples) = flac_caf(in_streaminfo, in_pakt);
        assert!(
            to_wav(&file, "caf").unwrap().data == samples,
            "{in_streaminfo} {in_pakt}"
        );
    }
}

#[test]
fn a_packet_table_without_a_valid_frame_count_still_trims_the_priming_frames() {
    let (alac, frames) = stereo(2_500);
    let mut file = alac_caf(alac, &frames, 700, false);
    let at = position_of(&file, b"pakt") + 12 + 8;
    file[at..at + 8].copy_from_slice(&0_i64.to_be_bytes());
    let wav = to_wav(&file, "caf").unwrap();
    assert_eq!(wav.data, pcm_bytes(&frames[700..], 16));
}

type Edit = fn(&mut Vec<u8>);

fn flac_caf_without_cookie(edit: impl FnOnce(&mut Vec<u8>)) -> (Vec<u8>, Vec<u8>) {
    let samples = signal(Depth::S16, 2, 6_000);
    let dir = tempfile::tempdir().unwrap();
    let flac = flac_from_wav(dir.path(), &wav(44_100, 2, Depth::S16, &samples), 5);
    let mut frames = flac[flac_audio_start(&flac)..].to_vec();
    edit(&mut frames);
    let desc = caf_desc(44_100.0, b"flac", 0, 0, 858_993_460, 2, 0);
    let file = caf_file(&[
        caf_chunk(b"desc", &desc),
        caf_data(&frames),
        pakt(-390_451_564, 0, 0, &[]),
    ]);
    (file, samples)
}

#[test]
fn flac_without_a_cookie_is_read_from_its_frames_and_a_false_length_is_ignored() {
    let (file, samples) = flac_caf_without_cookie(|_| {});
    assert_eq!(to_wav(&file, "caf").unwrap().data, samples);
}

#[test]
fn damaged_flac_without_a_cookie_is_refused() {
    let cases: [(Edit, &str); 3] = [
        (
            |frames| {
                let middle = frames.len() / 2;
                frames[middle] ^= 1;
            },
            "checksum",
        ),
        (|frames| frames.truncate(frames.len() - 3), "checksum"),
        (
            |frames| frames[3] &= 0xF1,
            "the first frame does not state its sample size",
        ),
    ];
    for (edit, reason) in cases {
        let (file, _) = flac_caf_without_cookie(edit);
        let error = to_wav(&file, "caf").unwrap_err().to_string();
        assert!(error.contains(reason), "{reason}: {error}");
    }
}

#[test]
fn a_flac_frame_that_runs_past_the_data_chunk_is_refused() {
    let (whole, _) = flac_caf_without_cookie(|_| {});
    let data = position_of(&whole, b"data");
    let table = position_of(&whole, b"pakt");
    let mut file = whole[..table].to_vec();
    let size = (table - data - 12 - 3) as i64;
    file[data + 4..data + 12].copy_from_slice(&size.to_be_bytes());
    let error = to_wav(&file, "caf").unwrap_err().to_string();
    assert!(error.contains("runs past the end"), "{error}");
}
