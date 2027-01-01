use iqleb_core::OutputFormat;

use super::caf_codecs::pakt;
use super::packet_tables::{alac, packets};
use super::support::*;

fn alac_file(cookie: &[u8], desc_channels: u32) -> Vec<u8> {
    let packets = packets();
    let sizes: Vec<u32> = packets.iter().map(|packet| packet.len() as u32).collect();
    caf_file(&[
        caf_chunk(
            b"desc",
            &caf_desc(44_100.0, b"alac", 1, 0, 16, desc_channels, 0),
        ),
        caf_chunk(b"kuki", cookie),
        pakt(48, 0, 0, &sizes),
        caf_data(&packets.concat()),
    ])
}

fn cookie_with(edit: impl FnOnce(&mut Vec<u8>)) -> Vec<u8> {
    let mut cookie = alac().cookie();
    edit(&mut cookie);
    cookie
}

fn refused(file: &[u8]) {
    assert_refused(&convert_bytes(file, "caf", OutputFormat::Wav), "caf");
}

fn clean(file: &[u8]) {
    let outcome = convert_bytes(file, "caf", OutputFormat::Wav);
    assert_converted_or_refused(&outcome, "caf", OutputFormat::Wav);
}

#[test]
fn the_honest_cookie_converts() {
    assert!(
        convert_bytes(&alac_file(&alac().cookie(), 2), "caf", OutputFormat::Wav)
            .result
            .is_ok()
    );
}

#[test]
fn a_cookie_cut_at_any_byte_is_refused() {
    let cookie = alac().cookie();
    for cut in 0..cookie.len() {
        refused(&alac_file(&cookie[..cut], 2));
    }
}

#[test]
fn a_frame_length_that_lies_is_refused() {
    for length in [0_u32, 65_537, 1 << 20, u32::MAX] {
        refused(&alac_file(
            &cookie_with(|c| c[..4].copy_from_slice(&length.to_be_bytes())),
            2,
        ));
    }
}

#[test]
fn a_frame_length_that_disagrees_with_the_desc_chunk_never_overruns() {
    for length in [1_u32, 8, 15, 17, 4_096, 65_536] {
        clean(&alac_file(
            &cookie_with(|c| c[..4].copy_from_slice(&length.to_be_bytes())),
            2,
        ));
    }
}

#[test]
fn a_version_other_than_zero_is_refused() {
    for version in [1_u8, 2, 0x80, 0xFF] {
        refused(&alac_file(&cookie_with(|c| c[4] = version), 2));
    }
}

#[test]
fn a_bit_depth_that_lies_is_refused_by_name() {
    for depth in [0_u8, 1, 8, 12, 15, 17, 23, 25, 31, 33, 64, 0xFF] {
        let error = convert_bytes(
            &alac_file(&cookie_with(|c| c[5] = depth), 2),
            "caf",
            OutputFormat::Wav,
        )
        .result
        .expect_err("converted");
        assert!(
            error.to_string().contains(&format!("{depth}-bit ALAC")),
            "{depth}: {error}"
        );
    }
}

#[test]
fn a_channel_count_that_lies_is_refused() {
    for channels in [0_u8, 3, 8, 9, 32, 0xFF] {
        refused(&alac_file(&cookie_with(|c| c[9] = channels), 2));
    }
}

#[test]
fn a_cookie_and_a_desc_chunk_that_disagree_on_channels_are_refused() {
    for desc_channels in [0, 1, 3, 8, 9, 65_535, 65_536, u32::MAX] {
        refused(&alac_file(&alac().cookie(), desc_channels));
    }
}

#[test]
fn a_rice_limit_that_lies_is_refused() {
    for kb in [0_u8, 32, 33, 0xFF] {
        refused(&alac_file(&cookie_with(|c| c[8] = kb), 2));
    }
}

#[test]
fn rice_parameters_that_lie_never_panic_the_decoder() {
    for (index, value) in [(6, 0_u8), (6, 0xFF), (7, 0), (7, 0xFF), (8, 1), (8, 31)] {
        clean(&alac_file(&cookie_with(|c| c[index] = value), 2));
    }
}

#[test]
fn a_rate_and_a_bit_rate_in_the_cookie_that_lie_change_nothing_but_the_labels() {
    for (at, value) in [(16_usize, u32::MAX), (16, 0), (20, 0), (20, u32::MAX)] {
        clean(&alac_file(
            &cookie_with(|c| c[at..at + 4].copy_from_slice(&value.to_be_bytes())),
            2,
        ));
    }
}

#[test]
fn a_cookie_wrapped_in_atoms_that_lie_about_their_size_is_read_or_refused() {
    for (outer, inner) in [
        (0_u32, 0_u32),
        (1, 1),
        (8, 8),
        (36, 36),
        (u32::MAX, u32::MAX),
    ] {
        let mut wrapped = outer.to_be_bytes().to_vec();
        wrapped.extend(b"frma");
        wrapped.extend(b"alac");
        wrapped.extend(inner.to_be_bytes());
        wrapped.extend(b"alac");
        wrapped.extend(0_u32.to_be_bytes());
        wrapped.extend(alac().cookie());
        clean(&alac_file(&wrapped, 2));
    }
}

#[test]
fn a_cookie_longer_than_its_fields_ignores_the_tail() {
    let mut long = alac().cookie();
    long.extend([0xEE; 64]);
    assert!(
        convert_bytes(&alac_file(&long, 2), "caf", OutputFormat::Wav)
            .result
            .is_ok()
    );
}

#[test]
fn a_cookie_chunk_at_the_size_cap_is_read_and_one_byte_over_is_refused() {
    let mut at_cap = alac().cookie();
    at_cap.resize(8 << 20, 0);
    assert!(
        convert_bytes(&alac_file(&at_cap, 2), "caf", OutputFormat::Wav)
            .result
            .is_ok()
    );
    let mut over = alac().cookie();
    over.resize((8 << 20) + 1, 0);
    let error = convert_bytes(&alac_file(&over, 2), "caf", OutputFormat::Wav)
        .result
        .expect_err("converted");
    assert!(error.to_string().contains("kuki chunk"), "{error}");
}

#[test]
fn a_kuki_chunk_that_comes_after_the_data_is_never_used() {
    let packets = packets();
    let sizes: Vec<u32> = packets.iter().map(|packet| packet.len() as u32).collect();
    let file = caf_file(&[
        caf_chunk(b"desc", &caf_desc(44_100.0, b"alac", 1, 0, 16, 2, 0)),
        pakt(48, 0, 0, &sizes),
        caf_data(&packets.concat()),
        caf_chunk(b"kuki", &alac().cookie()),
    ]);
    assert!(convert_bytes(&file, "caf", OutputFormat::Wav)
        .result
        .is_ok());
}

fn flac_cookie(blocks: &[(u8, bool, Vec<u8>)]) -> Vec<u8> {
    let mut cookie = b"fLaC".to_vec();
    for (kind, last, body) in blocks {
        cookie.extend(flac_block(*kind, *last, body));
    }
    cookie
}

fn streaminfo(rate: u32, channels: u8, bits: u8, total: u64) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend(4096_u16.to_be_bytes());
    body.extend(4096_u16.to_be_bytes());
    body.extend([0; 6]);
    let packed =
        u64::from(rate) << 44 | u64::from(channels - 1) << 41 | u64::from(bits - 1) << 36 | total;
    body.extend(packed.to_be_bytes());
    body.extend([0; 16]);
    body
}

fn flac_file(cookie: &[u8], channels: u32) -> Vec<u8> {
    caf_file(&[
        caf_chunk(
            b"desc",
            &caf_desc(44_100.0, b"flac", 0, 0, 4096, channels, 16),
        ),
        caf_chunk(b"kuki", cookie),
        caf_data(&[0xFF, 0xF8, 0, 0, 0, 0, 0, 0, 0, 0]),
    ])
}

#[test]
fn a_flac_cookie_that_is_not_a_flac_stream_is_refused() {
    for cookie in [
        vec![],
        b"fLa".to_vec(),
        b"OggS".to_vec(),
        b"fLaX\0\0\0\0".to_vec(),
        vec![0; 34],
        vec![0xFF; 33],
        vec![0xFF; 35],
    ] {
        refused(&flac_file(&cookie, 2));
    }
}

#[test]
fn a_flac_cookie_without_streaminfo_is_refused() {
    refused(&flac_file(&flac_cookie(&[]), 2));
    refused(&flac_file(&flac_cookie(&[(4, true, vec![0; 8])]), 2));
    refused(&flac_file(
        &flac_cookie(&[(1, false, vec![0; 3]), (3, true, vec![0; 3])]),
        2,
    ));
}

#[test]
fn a_flac_cookie_whose_blocks_lie_about_their_size_is_refused() {
    let mut cookie = b"fLaC".to_vec();
    cookie.extend([0x00, 0xFF, 0xFF, 0xFF]);
    cookie.extend([0; 34]);
    refused(&flac_file(&cookie, 2));
    let mut cookie = b"fLaC".to_vec();
    for _ in 0..4 {
        cookie.extend([0x01, 0, 0, 0]);
    }
    refused(&flac_file(&cookie, 2));
}

#[test]
fn flac_streaminfo_fields_that_lie_are_refused_or_converted_cleanly() {
    for (rate, channels, bits, total) in [
        (0, 2, 16, 0),
        (1_048_575, 2, 16, 0),
        (44_100, 1, 16, 1 << 35),
        (44_100, 8, 16, 0),
        (44_100, 2, 4, 0),
        (44_100, 2, 32, 0),
        (44_100, 2, 16, (1 << 36) - 1),
    ] {
        let cookie = flac_cookie(&[(0, true, streaminfo(rate, channels, bits, total))]);
        clean(&flac_file(&cookie, 2));
    }
}

#[test]
fn flac_streaminfo_that_disagrees_with_the_desc_chunk_on_channels_is_clean() {
    let cookie = flac_cookie(&[(0, true, streaminfo(44_100, 2, 16, 0))]);
    for channels in [0, 1, 3, 9, 65_536, u32::MAX] {
        clean(&flac_file(&cookie, channels));
    }
}

#[test]
fn a_bare_streaminfo_cookie_is_read_as_streaminfo() {
    clean(&flac_file(&streaminfo(44_100, 2, 16, 0), 2));
}
