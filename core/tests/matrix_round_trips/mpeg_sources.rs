use super::support::fixture;

#[allow(dead_code)]
#[path = "../video_mpeg/ts_edit.rs"]
mod ts_edit;

use ts_edit::{crc32, timestamp, Ts};

const PMT_PID: u16 = 0x100;
const AUDIO_PID: u16 = 0x101;
const MPEG_AUDIO: u8 = 0x03;
const PACK_HEADER: [u8; 14] = [0, 0, 1, 0xBA, 0x44, 0, 4, 0, 4, 1, 1, 0x89, 0xC3, 0xF8];

fn mp3_frames() -> Vec<u8> {
    let file = std::fs::read(fixture("mp3/cbr_stereo.mp3")).unwrap();
    let first = file
        .windows(2)
        .position(|pair| pair[0] == 0xFF && pair[1] & 0xE0 == 0xE0)
        .unwrap();
    file[first..].to_vec()
}

pub fn mp3_transport_stream() -> Vec<u8> {
    let mut ts = Ts {
        prefix: 0,
        units: Vec::new(),
    };
    let pat = [0x00, 0xB0, 13, 0, 1, 0xC1, 0, 0, 0, 1, 0xE1, 0x00];
    let pat = ts.section_packet(0, 0, &pat);
    let pmt = ts.pmt_unit(PMT_PID, 1, 0, &[(MPEG_AUDIO, AUDIO_PID)]);
    ts.units.extend([pat, pmt]);
    ts.push_pes(AUDIO_PID, 0xC0, Some(90_000), &mp3_frames());
    ts.bytes()
}

pub fn mp3_program_stream() -> Vec<u8> {
    let mut stream = PACK_HEADER.to_vec();
    for (index, chunk) in mp3_frames().chunks(2_000).enumerate() {
        let length = (chunk.len() + 8) as u16;
        stream.extend([0, 0, 1, 0xC0]);
        stream.extend(length.to_be_bytes());
        stream.extend([0x80, 0x80, 5]);
        stream.extend(timestamp(0x20, 90_000 + 11_000 * index as u64));
        stream.extend_from_slice(chunk);
    }
    stream
}

fn program_stream_map() -> Vec<u8> {
    let mut map = vec![
        0, 0, 1, 0xBC, 0, 18, 0xE0, 0xFF, 0, 0, 0, 8, 0x1B, 0xE0, 0, 0, 0x0F, 0xC0, 0, 0,
    ];
    let crc = crc32(&map);
    map.extend(crc.to_be_bytes());
    map
}

fn pes_packets(ts: &Ts) -> Vec<Vec<u8>> {
    let elementary = [ts.video_pid(), ts.audio_pid()];
    let mut open: std::collections::BTreeMap<u16, usize> = Default::default();
    let mut packets: Vec<Vec<u8>> = Vec::new();
    for index in 0..ts.units.len() {
        let pid = ts.pid(index);
        if !elementary.contains(&pid) {
            continue;
        }
        let Some(offset) = ts.payload_offset(index) else {
            continue;
        };
        if ts.starts_unit(index) {
            open.insert(pid, packets.len());
            packets.push(Vec::new());
        }
        if let Some(&packet) = open.get(&pid) {
            packets[packet].extend_from_slice(&ts.packet(index)[offset..]);
        }
    }
    packets
}

pub fn h264_aac_program_stream() -> Vec<u8> {
    let ts = Ts::parse(&std::fs::read(fixture("video/ts-h264-aac-adts.ts")).unwrap());
    let mut stream = PACK_HEADER.to_vec();
    stream.extend(program_stream_map());
    for mut packet in pes_packets(&ts) {
        packet[3] = if packet[3] >= 0xE0 { 0xE0 } else { 0xC0 };
        let length = u16::try_from(packet.len() - 6).unwrap();
        packet[4..6].copy_from_slice(&length.to_be_bytes());
        stream.extend(packet);
    }
    stream
}
