use std::fs::File;
use std::io::{Seek, SeekFrom, Write};
use std::path::Path;

use iqleb_core::video::{Container, VideoLimits};

use super::support::*;

const PACKET: u64 = 16 << 20;

fn write_sparse_mp4(path: &Path, packets: usize) {
    let ftyp = bx(b"ftyp", b"isom\0\0\0\0isomiso2");
    let first = ftyp.len() as u64 + 16;
    let mut mp4 = Mp4::samples(0, 0);
    mp4.sizes = Sizes::Table(vec![PACKET as u32; packets]);
    mp4.stts = vec![(packets as u32, 40)];
    mp4.wide_chunks = Some((0..packets as u64).map(|i| first + i * PACKET).collect());
    let mut file = File::create(path).unwrap();
    file.write_all(&ftyp).unwrap();
    file.write_all(&1_u32.to_be_bytes()).unwrap();
    file.write_all(b"mdat").unwrap();
    file.write_all(&(16 + packets as u64 * PACKET).to_be_bytes())
        .unwrap();
    file.seek(SeekFrom::Current((packets as u64 * PACKET) as i64))
        .unwrap();
    file.write_all(&mp4.moov()).unwrap();
}

fn write_sparse_mkv(path: &Path, packets: usize) {
    let mut file = File::create(path).unwrap();
    file.write_all(&Mkv::new().build()).unwrap();
    file.write_all(&ebml_id(0x1F43_B675)).unwrap();
    file.write_all(&[0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF])
        .unwrap();
    file.write_all(&el_uint(0xE7, 0)).unwrap();
    for i in 0..packets {
        let mut header = ebml_id(0xA3);
        header.push(0x01);
        header.extend(&(PACKET + 4).to_be_bytes()[1..]);
        header.extend(ebml_size(1));
        header.extend(((i * 40) as i16).to_be_bytes());
        header.push(0x80);
        file.write_all(&header).unwrap();
        file.seek(SeekFrom::Current(PACKET as i64)).unwrap();
    }
    let end = file.stream_position().unwrap();
    file.set_len(end).unwrap();
}

fn convert_and_check(input: &Path, target: Container, packets: usize) {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join(format!("out.{}", target.name()));
    let limits = VideoLimits {
        memory_bytes: Some(512 << 20),
        ..VideoLimits::default()
    };
    let report = run_file(
        input,
        &output,
        target,
        &limits,
        &iqleb_core::ConversionCancellation::new(),
        |_| {},
    )
    .unwrap();
    assert_eq!(report.packets_copied, packets as u64);
    assert!(report.output_bytes >= packets as u64 * PACKET);
    let (_, read) = read_all(&output, &VideoLimits::default()).unwrap();
    assert_eq!(read.len(), packets);
    assert!(read.iter().all(|packet| packet.data.len() as u64 == PACKET));
}

#[test]
#[ignore = "slow: writes about 2.3 GB to the temp directory"]
fn an_mp4_over_2_gib_converts_to_matroska_with_every_packet() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("big.mp4");
    write_sparse_mp4(&input, 144);
    convert_and_check(&input, Container::Mkv, 144);
}

#[test]
#[ignore = "slow: writes about 4.6 GB to the temp directory"]
fn an_mp4_over_4_gib_converts_to_matroska_with_every_packet() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("big.mp4");
    write_sparse_mp4(&input, 288);
    convert_and_check(&input, Container::Mkv, 288);
}

#[test]
#[ignore = "slow: writes about 4.6 GB to the temp directory"]
fn a_matroska_file_over_4_gib_converts_to_mp4_with_every_packet() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("big.mkv");
    write_sparse_mkv(&input, 288);
    convert_and_check(&input, Container::Mp4, 288);
}
