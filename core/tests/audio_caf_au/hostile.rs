use iqleb_core::OutputFormat;

use super::super::audio_m4a::support::{stereo, verbatim_packet, Alac};
use super::support::*;
use crate::common::parallel;

const ROUTES: [OutputFormat; 5] = [
    OutputFormat::Wav,
    OutputFormat::Aiff,
    OutputFormat::Flac,
    OutputFormat::Caf,
    OutputFormat::Au,
];

fn small_au() -> Vec<u8> {
    au_file(
        AU_S16,
        8_000,
        2,
        &be(&signal(Depth::S16, 2, 40), 2),
        b"TITLE=x\0\0\0\0",
    )
}

fn small_caf() -> Vec<u8> {
    caf_pcm(
        44_100,
        2,
        16,
        CAF_LITTLE,
        &signal(Depth::S16, 2, 40),
        &[caf_info(&[("title", "x")])],
    )
}

fn small_alac_caf() -> Vec<u8> {
    let (alac, frames) = stereo(48);
    let alac = Alac {
        frame_length: 16,
        ..alac
    };
    let packets: Vec<Vec<u8>> = frames
        .chunks(16)
        .map(|part| verbatim_packet(&alac, part))
        .collect();
    let mut table = 3_i64.to_be_bytes().to_vec();
    table.extend(48_i64.to_be_bytes());
    table.extend([0; 8]);
    for packet in &packets {
        table.push(packet.len() as u8);
    }
    let desc = caf_desc(44_100.0, b"alac", 1, 0, 16, 2, 0);
    caf_file(&[
        caf_chunk(b"desc", &desc),
        caf_chunk(b"kuki", &alac.cookie()),
        caf_chunk(b"pakt", &table),
        caf_data(&packets.concat()),
    ])
}

fn files() -> [(&'static str, Vec<u8>); 3] {
    [
        ("au", small_au()),
        ("caf", small_caf()),
        ("caf", small_alac_caf()),
    ]
}

#[test]
fn every_file_converts_before_it_is_damaged() {
    for (extension, file) in files() {
        for to in ROUTES {
            assert!(
                convert_bytes(&file, extension, to).result.is_ok(),
                "{extension} {to:?}"
            );
        }
    }
}

#[test]
fn a_file_cut_at_any_length_is_refused_and_leaves_nothing() {
    for (extension, file) in files() {
        for cut in 0..file.len() {
            assert_refused(
                &convert_bytes(&file[..cut], extension, OutputFormat::Wav),
                extension,
            );
        }
    }
}

#[test]
fn any_flipped_byte_converts_or_refuses_cleanly() {
    for (extension, file) in files() {
        parallel::for_each(&Vec::from_iter(0..file.len()), |&at| {
            for mask in [0x01, 0x80, 0xFF] {
                let mut damaged = file.clone();
                damaged[at] ^= mask;
                for to in [OutputFormat::Wav, OutputFormat::Flac, OutputFormat::Au] {
                    assert_converted_or_refused(
                        &convert_bytes(&damaged, extension, to),
                        extension,
                        to,
                    );
                }
            }
        });
    }
}

fn au_with(edit: impl FnOnce(&mut Vec<u8>)) -> Vec<u8> {
    let mut file = small_au();
    edit(&mut file);
    file
}

fn put(file: &mut [u8], at: usize, value: u32) {
    file[at..at + 4].copy_from_slice(&value.to_be_bytes());
}

#[test]
fn au_header_fields_that_lie_are_refused() {
    let lies: [(&str, Vec<u8>); 7] = [
        ("offset inside the header", au_with(|f| put(f, 4, 8))),
        ("offset past the end", au_with(|f| put(f, 4, 0xFFFF_FFF0))),
        ("size past the end", au_with(|f| put(f, 8, 100_000))),
        ("zero channels", au_with(|f| put(f, 20, 0))),
        ("channels beyond 16 bits", au_with(|f| put(f, 20, 70_000))),
        ("zero rate", au_with(|f| put(f, 16, 0))),
        ("absurd rate", au_with(|f| put(f, 16, u32::MAX))),
    ];
    for (name, file) in lies {
        println!("{name}");
        assert_refused(&convert_bytes(&file, "au", OutputFormat::Wav), "au");
    }
}

#[test]
fn an_empty_au_data_chunk_is_refused() {
    let file = au_file(AU_S16, 8_000, 1, &[], &[]);
    assert_refused(&convert_bytes(&file, "au", OutputFormat::Wav), "au");
}

fn caf_with(edit: impl FnOnce(&mut Vec<u8>)) -> Vec<u8> {
    let mut file = small_caf();
    edit(&mut file);
    file
}

fn put_size(file: &mut [u8], chunk: &[u8; 4], size: i64) {
    let at = file.windows(4).position(|window| window == chunk).unwrap() + 4;
    file[at..at + 8].copy_from_slice(&size.to_be_bytes());
}

#[test]
fn caf_chunk_sizes_that_lie_are_refused() {
    let lies: [Vec<u8>; 8] = [
        caf_with(|f| put_size(f, b"data", i64::MAX)),
        caf_with(|f| put_size(f, b"data", 1 << 40)),
        caf_with(|f| put_size(f, b"data", -2)),
        caf_with(|f| put_size(f, b"data", 3)),
        caf_with(|f| put_size(f, b"desc", 16)),
        caf_with(|f| put_size(f, b"desc", i64::MIN)),
        caf_with(|f| put_size(f, b"info", 1 << 33)),
        caf_with(|f| put_size(f, b"info", -1)),
    ];
    for file in lies {
        assert_refused(&convert_bytes(&file, "caf", OutputFormat::Wav), "caf");
    }
}

#[test]
fn caf_structure_that_is_missing_or_misordered_is_refused() {
    let desc = caf_chunk(
        b"desc",
        &caf_desc(44_100.0, b"lpcm", CAF_LITTLE, 2, 1, 1, 16),
    );
    let cases = [
        caf_file(&[]),
        caf_file(std::slice::from_ref(&desc)),
        caf_file(&[caf_data(&[0; 8])]),
        caf_file(&[caf_data(&[0; 8]), desc.clone()]),
        caf_file(&[caf_chunk(b"free", &[0; 4]), desc.clone(), caf_data(&[0; 8])]),
        caf_file(&[caf_chunk(b"desc", &[0; 31]), caf_data(&[0; 8])]),
    ];
    for file in cases {
        assert_refused(&convert_bytes(&file, "caf", OutputFormat::Wav), "caf");
    }
}

#[test]
fn a_caf_with_a_huge_chunk_count_stays_within_bounds() {
    let mut chunks = vec![caf_chunk(
        b"desc",
        &caf_desc(44_100.0, b"lpcm", CAF_LITTLE, 2, 1, 1, 16),
    )];
    chunks.extend((0..70_000).map(|_| caf_chunk(b"free", &[])));
    chunks.push(caf_data(&[0; 16]));
    let outcome = convert_bytes(&caf_file(&chunks), "caf", OutputFormat::Wav);
    assert_converted_or_refused(&outcome, "caf", OutputFormat::Wav);
}

fn alac_with(edit: impl FnOnce(&mut Vec<u8>)) -> Vec<u8> {
    let mut file = small_alac_caf();
    edit(&mut file);
    file
}

#[test]
fn alac_packet_tables_that_lie_are_refused() {
    let at = |file: &[u8]| position_of(file, b"pakt") + 12;
    let lies = [
        alac_with(|f| {
            let at = at(f);
            f[at..at + 8].copy_from_slice(&(1_i64 << 40).to_be_bytes());
        }),
        alac_with(|f| {
            let at = at(f);
            f[at..at + 8].copy_from_slice(&(-1_i64).to_be_bytes());
        }),
        alac_with(|f| {
            let at = at(f);
            f[at + 24] = 0xFF;
            f[at + 25] = 0xFF;
            f[at + 26] = 0xFF;
        }),
        alac_with(|f| {
            let at = at(f);
            f[at + 24] = 0;
        }),
    ];
    for file in lies {
        assert_refused(&convert_bytes(&file, "caf", OutputFormat::Wav), "caf");
    }
}

#[test]
fn alac_without_a_cookie_or_packet_table_is_refused() {
    let file = small_alac_caf();
    let drop = |kind: &[u8; 4]| {
        let mut file = file.clone();
        let at = file.windows(4).position(|window| window == kind).unwrap();
        file[at..at + 4].copy_from_slice(b"free");
        file
    };
    for kind in [b"kuki", b"pakt"] {
        assert_refused(&convert_bytes(&drop(kind), "caf", OutputFormat::Wav), "caf");
    }
}

#[test]
fn random_alac_and_flac_payloads_never_panic() {
    let mut state = 0x2545_F491_u32;
    for length in 1..300 {
        let payload: Vec<u8> = (0..length)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                state as u8
            })
            .collect();
        let mut table = 1_i64.to_be_bytes().to_vec();
        table.extend(16_i64.to_be_bytes());
        table.extend([0; 8]);
        table.push(length.min(127) as u8);
        let (alac, _) = stereo(0);
        let alac = Alac {
            frame_length: 16,
            ..alac
        };
        let file = caf_file(&[
            caf_chunk(b"desc", &caf_desc(44_100.0, b"alac", 1, 0, 16, 2, 0)),
            caf_chunk(b"kuki", &alac.cookie()),
            caf_chunk(b"pakt", &table),
            caf_data(&payload),
        ]);
        assert_converted_or_refused(
            &convert_bytes(&file, "caf", OutputFormat::Wav),
            "caf",
            OutputFormat::Wav,
        );
        let mut cookie = b"fLaC".to_vec();
        cookie.extend(flac_block(0, true, &[0; 34]));
        let file = caf_file(&[
            caf_chunk(b"desc", &caf_desc(44_100.0, b"flac", 0, 0, 4096, 2, 16)),
            caf_chunk(b"kuki", &cookie),
            caf_data(&payload),
        ]);
        assert_converted_or_refused(
            &convert_bytes(&file, "caf", OutputFormat::Wav),
            "caf",
            OutputFormat::Wav,
        );
    }
}
